//! Example cases (CONTEXT.md: Example case): the definition kept in the
//! repository, the builder that regenerates the solved example from it, and
//! the reference values its base run is checked against (docs/examples.md).
//!
//! The builder imports the Fluid region's faces from STEP, names them from the
//! definition, creates, meshes and solves the base run, records the variants
//! as unsolved scenarios and writes one native document that opens at Results.
use crate::{
    document::{AssetKind, Document},
    domain::Setup,
    history::{History, Status},
    internal_flow::{Boundary, InternalFlow},
    of::{self, GeometryProfile},
    step_faces::{self, FaceFingerprint},
};
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

/// Version of the definition and of the built layout.
pub const FORMAT: u32 = 1;
/// The definition's file name inside an example directory and a built example.
pub const DEFINITION: &str = "example.json";
/// The built example's measured values ([`Report`]).
pub const REPORT: &str = "reference.json";
/// Results stage index in the app's study-order stage list (Geometry,
/// Physics, Boundary conditions, Mesh, Solve, Results); the document opens
/// there. Saved as the view's `study_stage`.
pub const RESULTS_STAGE: u64 = 5;
/// The same stage in the stage list before the study order, saved as the
/// view's `stage` so earlier versions open at Results too.
pub const LEGACY_RESULTS_STAGE: u64 = 6;
/// Region names the app colours itself; any other name takes a palette
/// colour in the order of `face_name_choices`.
const STANDARD_FACE_NAMES: [&str; 3] = ["inlet", "outlet", "wall"];
/// Largest relative change of every reference quantity between the last two
/// writes (half a flow-through apart) for the base run to count as steady.
pub const STEADY_TOLERANCE: f64 = 0.005;

/// One example's definition, `examples/<id>/example.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub format: u32,
    /// File-name stem of the built document: lowercase letters, digits and `-`.
    pub id: String,
    pub title: String,
    pub description: String,
    /// SPDX licence of the geometry.
    pub license: String,
    /// The Fluid region: one closed body, in `unit_scale` units.
    pub fluid_region: String,
    /// The solid walls around the fluid, shipped for reference; not meshed.
    pub walls: String,
    /// Metres per model unit (0.001 for millimetres).
    pub unit_scale: f64,
    /// Built-in fluid name and its temperature.
    pub fluid: String,
    pub temperature_k: f64,
    /// Ranks the base run is built with by default and the document's rank
    /// count for the variants.
    pub ranks: usize,
    /// The Fluid region's faces in the converter's order: each face's region
    /// name and its fingerprint (area in model units², centre in model units).
    pub faces: Vec<Face>,
    pub base: Variant,
    /// Set up, never solved by the builder.
    pub variants: Vec<Variant>,
    pub reference: Reference,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Face {
    pub name: String,
    pub area: f64,
    pub centre: [f64; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Variant {
    /// Scenario name in the simulation history.
    pub name: String,
    pub description: String,
    pub internal: InternalFlow,
}

/// The base run's reference values.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reference {
    /// Kinematic pressure drop, area-weighted inlet mean minus the outlet's
    /// fixed value [m²/s²].
    pub pressure_drop: Expected,
    /// Outlet flux over outlet area, Q / A [m/s], from the cell velocities
    /// next to the outlet: a mass-conservation sanity check (docs/examples.md).
    pub outlet_mean_velocity: Expected,
    /// Largest |U| on the Results stage's default section, the pipe's
    /// midplane [m/s].
    pub midplane_max_speed: Expected,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expected {
    pub value: f64,
    pub relative_tolerance: f64,
}

impl Expected {
    pub fn contains(&self, measured: f64) -> bool {
        (measured - self.value).abs() <= self.relative_tolerance * self.value.abs()
    }
}

/// Reference quantities measured on a solved case.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Measured {
    pub pressure_drop: f64,
    pub outlet_mean_velocity: f64,
    pub midplane_max_speed: f64,
}

impl Measured {
    fn values(&self) -> [(&'static str, f64); 3] {
        [
            ("pressure drop", self.pressure_drop),
            ("outlet mean velocity", self.outlet_mean_velocity),
            ("midplane max |U|", self.midplane_max_speed),
        ]
    }
    /// Largest relative change of any quantity from `previous`.
    pub fn change_from(&self, previous: &Measured) -> f64 {
        self.values()
            .iter()
            .zip(previous.values())
            .map(|((_, a), (_, b))| ((a - b) / a).abs())
            .fold(0., f64::max)
    }
}

/// Whether the base run is steady: no reference quantity changed by more
/// than [`STEADY_TOLERANCE`] between its last two writes.
pub fn is_steady(measured: &Measured, previous: &Measured) -> bool {
    measured.change_from(previous) <= STEADY_TOLERANCE
}

/// Fluidcraft's licence, copied into every built example.
pub const LICENSE_TEXT: &str = include_str!("../LICENSE");

/// The built example's NOTICE: the copyright holder as in licensing.md, the
/// geometry's licence and the provenance of the results.
pub fn notice(definition: &Definition, fluidcraft_version: &str, openfoam_version: &str) -> String {
    format!(
        "{title}\nCopyright (c) 2026 The Fluidcraft Authors.\n\nThe geometry ({fluid}, {walls}) is the Fluidcraft owner's own work, licensed {license}; see LICENSE.\nThe solved results were generated by Fluidcraft {fluidcraft_version} with OpenFOAM {openfoam_version}.\n",
        title = definition.title,
        fluid = definition.fluid_region,
        walls = definition.walls,
        license = definition.license,
    )
}

/// The OpenFOAM version for the report, or `unknown` when it cannot be read.
pub fn version_or_unknown(version: Result<String>) -> String {
    match version {
        Ok(v) if !v.trim().is_empty() => v.trim().to_string(),
        _ => "unknown".into(),
    }
}

impl Reference {
    /// One line per quantity outside its tolerance; empty when all agree.
    pub fn failures(&self, measured: &Measured) -> Vec<String> {
        [
            (&self.pressure_drop, measured.values()[0]),
            (&self.outlet_mean_velocity, measured.values()[1]),
            (&self.midplane_max_speed, measured.values()[2]),
        ]
        .into_iter()
        .filter(|(e, (_, m))| !e.contains(*m))
        .map(|(e, (name, m))| {
            format!(
                "{name} {m:.6e} differs from the reference {:.6e} by {:.2} % (tolerance {:.2} %)",
                e.value,
                100. * (m - e.value).abs() / e.value.abs(),
                100. * e.relative_tolerance
            )
        })
        .collect()
    }
}

/// The density of the built-in fluid `fluid` at `temperature_k`, as an
/// example's case is written with it.
fn density(fluid: &str, temperature_k: f64) -> Result<f64> {
    Ok(crate::materials::builtin(fluid)?
        .evaluate(temperature_k, None)?
        .density_kg_m3)
}

fn plain_file(name: &str) -> bool {
    let path = Path::new(name);
    path.components().count() == 1 && matches!(path.components().next(), Some(Component::Normal(_)))
}

impl Definition {
    pub fn read(dir: &Path) -> Result<Self> {
        let path = dir.join(DEFINITION);
        let text = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
        let mut value: serde_json::Value =
            serde_json::from_slice(&text).with_context(|| format!("parsing {}", path.display()))?;
        // An older definition gives outlet pressures as kinematic values
        // (m²/s²): they become Pa with the example's own fluid (#171).
        if let (Some(fluid), Some(temperature_k)) =
            (value["fluid"].as_str(), value["temperature_k"].as_f64())
        {
            if let Ok(density) = density(fluid, temperature_k) {
                crate::pressure::migrate_internal_flow(&mut value["base"]["internal"], density);
                for variant in value["variants"].as_array_mut().into_iter().flatten() {
                    crate::pressure::migrate_internal_flow(&mut variant["internal"], density);
                }
            }
        }
        let definition: Self =
            serde_json::from_value(value).with_context(|| format!("parsing {}", path.display()))?;
        definition.validate()?;
        Ok(definition)
    }

    /// The density of the example's fluid at its temperature, kg/m³: what
    /// its outlet pressures are written with.
    pub fn density(&self) -> Result<f64> {
        density(&self.fluid, self.temperature_k)
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.format == FORMAT,
            "unsupported example format {}",
            self.format
        );
        ensure!(
            !self.id.is_empty()
                && self
                    .id
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
            "example id must use lowercase letters, digits and `-`"
        );
        for file in [&self.fluid_region, &self.walls] {
            ensure!(
                plain_file(file) && file.to_ascii_lowercase().ends_with(".step"),
                "`{file}` must be a STEP file name inside the example directory"
            );
        }
        ensure!(
            self.unit_scale.is_finite() && self.unit_scale > 0.,
            "unit scale must be positive"
        );
        ensure!(
            self.temperature_k.is_finite() && self.temperature_k > 0.,
            "temperature must be positive"
        );
        ensure!(self.ranks >= 1, "ranks must be at least 1");
        ensure!(!self.faces.is_empty(), "the example names no faces");
        for face in &self.faces {
            crate::internal_flow::validate_region_name(&face.name)?;
            ensure!(
                face.area.is_finite()
                    && face.area > 0.
                    && face.centre.iter().all(|c| c.is_finite()),
                "face fingerprints must be finite with a positive area"
            );
        }
        let regions = self.region_names();
        let regions: Vec<&str> = regions.iter().map(String::as_str).collect();
        let mut names = std::collections::BTreeSet::new();
        for variant in std::iter::once(&self.base).chain(&self.variants) {
            ensure!(
                !variant.name.trim().is_empty() && names.insert(variant.name.trim()),
                "every variant needs its own name"
            );
            variant
                .internal
                .validate()
                .with_context(|| format!("variant `{}`", variant.name))?;
            variant
                .internal
                .validate_region_names(&regions)
                .with_context(|| format!("variant `{}`", variant.name))?;
        }
        ensure!(
            self.base
                .internal
                .boundaries
                .values()
                .filter(|b| matches!(b, Boundary::VelocityInlet { .. }))
                .count()
                == 1
                && self
                    .base
                    .internal
                    .boundaries
                    .values()
                    .filter(|b| matches!(b, Boundary::PressureOutlet { .. }))
                    .count()
                    == 1,
            "the base run's reference values need exactly one velocity inlet and one pressure outlet"
        );
        for e in [
            &self.reference.pressure_drop,
            &self.reference.outlet_mean_velocity,
            &self.reference.midplane_max_speed,
        ] {
            ensure!(
                e.value.is_finite()
                    && e.value != 0.
                    && e.relative_tolerance > 0.
                    && e.relative_tolerance <= 0.5,
                "reference values need a nonzero value and a relative tolerance in (0, 0.5]"
            );
        }
        Ok(())
    }

    /// Region names in the order of their first face.
    pub fn region_names(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for face in &self.faces {
            if !out.contains(&face.name) {
                out.push(face.name.clone());
            }
        }
        out
    }

    pub fn face_names(&self) -> Vec<String> {
        self.faces.iter().map(|f| f.name.clone()).collect()
    }

    /// Custom region names in face order: the app's colour order for the
    /// names that are not inlet, outlet or wall.
    pub fn face_name_choices(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for face in &self.faces {
            if !STANDARD_FACE_NAMES.contains(&face.name.as_str()) && !out.contains(&face.name) {
                out.push(face.name.clone());
            }
        }
        out
    }

    pub fn fingerprints(&self) -> Vec<FaceFingerprint> {
        self.faces
            .iter()
            .map(|f| [f.area, f.centre[0], f.centre[1], f.centre[2]])
            .collect()
    }

    /// The app's document setup for `variant`: the same metadata the app
    /// writes for a STEP model with named faces and internal flow.
    pub fn setup_metadata(&self, variant: &Variant) -> Result<serde_json::Value> {
        let setup = Setup {
            internal: Some(variant.internal.clone()),
            ..Default::default()
        };
        let mut domain = serde_json::to_value(&setup)?;
        domain["internal"] = serde_json::to_value(&setup.internal)?;
        Ok(serde_json::json!({
            "scale": self.unit_scale as f32,
            "layers": false,
            "fluid": self.fluid,
            "temperature": self.temperature_k,
            "ranks": self.ranks,
            "domain_enabled": true,
            "face_names": self.face_names(),
            "face_name_choices": self.face_name_choices(),
            "face_fingerprints": self.fingerprints(),
            "domain_setup": domain,
        }))
    }
}

/// What `build` measured and decided; written as [`REPORT`].
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    pub format: u32,
    pub id: String,
    pub fluidcraft_version: String,
    pub openfoam_version: String,
    pub cells: usize,
    pub ranks: usize,
    /// Simulated time of the measured write [s] and one flow-through [s].
    pub end_time: String,
    pub flow_through: f64,
    pub measured: Measured,
    /// The same quantities half a flow-through earlier, and the largest
    /// relative change since.
    pub previous: Measured,
    pub steady_change: f64,
    pub reference: Reference,
    /// Empty when every quantity is within its tolerance.
    pub failures: Vec<String>,
}

/// Measure the reference quantities on `case` at `time`.
/// `density_kg_m3` is the fluid's: the outlet's pressure (Pa) is compared
/// with the solver's kinematic pressure as p/ρ.
pub fn measure(
    case: &Path,
    time: &str,
    flow: &InternalFlow,
    density_kg_m3: f64,
) -> Result<Measured> {
    use crate::fields::{self, Limits, Progress};
    let (limits, progress) = (Limits::default(), Progress::default());
    let mesh = fields::load_mesh(case, &limits, &progress)?;
    let p = fields::load_field(&mesh, time, "p", &limits, &progress)?;
    let u = fields::load_vectors(&mesh, time, "U", &limits, &progress)?;
    let speed = fields::load_field(&mesh, time, "U", &limits, &progress)?;
    let (mut inlet, mut outlet) = (None, None);
    for (name, boundary) in &flow.boundaries {
        match boundary {
            b if b.is_inflow() => inlet = Some(name),
            Boundary::PressureOutlet { pressure_pa, .. } => {
                outlet = Some((
                    name,
                    crate::pressure::kinematic(*pressure_pa, density_kg_m3),
                ))
            }
            _ => {}
        }
    }
    let (inlet, (outlet, outlet_pressure)) = (
        inlet.context("no velocity inlet")?,
        outlet.context("no pressure outlet")?,
    );
    let (axis, offset) = crate::section::default_plane(&mesh.bounds);
    let midplane = crate::flow_metrics::section_stats(
        &mesh,
        &speed,
        crate::section::Plane::axis(axis, offset),
    )?;
    Ok(Measured {
        pressure_drop: crate::flow_metrics::patch_mean(&mesh, &p.values, inlet)? - outlet_pressure,
        outlet_mean_velocity: crate::flow_metrics::patch_normal_velocity(&mesh, &u, outlet)?,
        midplane_max_speed: midplane.max,
    })
}

/// The document view the example opens with: Results (study order, and
/// the older index for earlier versions), Slice 1 on the default plane of
/// the mesh and selected, and every geometry piece shown.
pub fn view(case: &Path) -> Result<serde_json::Value> {
    use crate::fields::{self, Limits, Progress};
    let mesh = fields::load_mesh(case, &Limits::default(), &Progress::default())?;
    let mut slices = crate::slices::Slices::default();
    slices
        .add_default(&mesh.bounds)
        .context("adding the default plane")?;
    Ok(serde_json::json!({
        "stage": LEGACY_RESULTS_STAGE,
        "study_stage": RESULTS_STAGE,
        "slices": slices.value(),
        "geometry": crate::geometry_tree::Hidden::default().value(),
    }))
}

/// Options of [`build`].
#[derive(Clone, Debug, Default)]
pub struct BuildOptions {
    /// Ranks of the base run; `None` uses the definition's.
    pub ranks: Option<usize>,
    /// STEP converter; `None` finds `solidcraft-cli` as `geometry faces` does.
    pub solidcraft: Option<PathBuf>,
    /// Record the reference check without failing the build on it, for
    /// establishing new reference values.
    pub no_check: bool,
    /// Keep the working cases under `<out>/work` (removed by default).
    pub keep_work: bool,
}

/// Solver write times of `case`, ascending, excluding `0`.
fn write_times(case: &Path) -> Result<Vec<String>> {
    let mut times: Vec<(f64, String)> = crate::fields::times(case)?
        .into_iter()
        .filter_map(|t| t.parse::<f64>().ok().filter(|v| *v > 0.).map(|v| (v, t)))
        .collect();
    times.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(times.into_iter().map(|(_, t)| t).collect())
}

/// Create one variant's case (unmeshed) in `case`.
async fn create_case(
    definition: &Definition,
    variant: &Variant,
    stl: &Path,
    case: &Path,
) -> Result<()> {
    let setup = Setup {
        internal: Some(variant.internal.clone()),
        ..Default::default()
    };
    of::create_case_with_setup(
        case,
        false,
        Some(GeometryProfile {
            input: stl.to_path_buf(),
            scale: definition.unit_scale as f32,
            solidcraft: None,
            add_layers: false,
        }),
        Some(&setup),
        &of::CaseOptions {
            inputs: crate::initial::FieldInputs::with_density(definition.density()?),
            ..Default::default()
        },
    )
    .await
    .with_context(|| format!("creating the case of `{}`", variant.name))?;
    let snapshot =
        crate::materials::builtin(&definition.fluid)?.evaluate(definition.temperature_k, None)?;
    crate::materials::write_case(case, &snapshot)
}

/// Build the example in `dir` into the new or empty directory `out`
/// (layout: docs/examples.md#built-example). The build is written to the
/// sibling `<out>.tmp` and renamed to `out` only when it succeeds; a failed
/// build leaves `<out>.tmp` for diagnosis and `out` untouched.
pub async fn build(dir: &Path, out: &Path, options: &BuildOptions) -> Result<Report> {
    let definition = Definition::read(dir)?;
    let ranks = options.ranks.unwrap_or(definition.ranks);
    ensure!(ranks >= 1, "ranks must be at least 1");
    if out.exists() {
        ensure!(
            std::fs::read_dir(out)?.next().is_none(),
            "{} is not empty; build into a new or empty directory",
            out.display()
        );
    }
    let name = out
        .file_name()
        .context("the output directory needs a name")?
        .to_string_lossy();
    let tmp = out.with_file_name(format!("{name}.tmp"));
    ensure!(
        !tmp.exists(),
        "{} is left from an earlier build; remove it first",
        tmp.display()
    );
    std::fs::create_dir_all(&tmp)?;
    let report = build_into(dir, &tmp, &definition, ranks, options)
        .await
        .with_context(|| {
            format!(
                "the build failed; its partial output is in {}",
                tmp.display()
            )
        })?;
    if out.exists() {
        std::fs::remove_dir(out)?;
    }
    std::fs::rename(&tmp, out)?;
    Ok(report)
}

async fn build_into(
    dir: &Path,
    out: &Path,
    definition: &Definition,
    ranks: usize,
    options: &BuildOptions,
) -> Result<Report> {
    let geometry = out.join("geometry");
    std::fs::create_dir_all(&geometry)?;
    for file in [&definition.fluid_region, &definition.walls] {
        std::fs::copy(dir.join(file), geometry.join(file))
            .with_context(|| format!("copying {file}"))?;
    }
    std::fs::copy(dir.join(DEFINITION), out.join(DEFINITION))?;

    // The app's STEP-face import: faces, fingerprint check, named regions.
    eprintln!("Importing the faces of {}", definition.fluid_region);
    let solidcraft = crate::geometry::locate_solidcraft(options.solidcraft.as_deref())?;
    let step = geometry.join(&definition.fluid_region);
    let faces = step_faces::step_to_faces(&step, &solidcraft).await?;
    let summaries: Vec<_> = faces.iter().map(|f| f.summary()).collect();
    ensure!(
        step_faces::fingerprints_match(&definition.fingerprints(), &summaries),
        "the faces of {} do not match the definition's fingerprints ({} faces in the model, {} named)",
        definition.fluid_region,
        summaries.len(),
        definition.faces.len()
    );
    let surface = step_faces::named_region(&faces, &definition.face_names())?;
    let stl = geometry.join(Path::new(&definition.fluid_region).with_extension("stl"));
    std::fs::write(&stl, surface.to_ascii())?;

    let work = out.join("work");
    let base = work.join("base");
    eprintln!("Creating the base run: {}", definition.base.name);
    create_case(definition, &definition.base, &stl, &base).await?;
    let flow_through = crate::internal_flow::flow_through_time(
        &surface.scaled(definition.unit_scale)?,
        &definition.base.internal,
    );
    eprintln!("Meshing");
    {
        let mut lock = crate::reports::RunLock::acquire(&base)?;
        let result = of::mesh(&base).await;
        lock.retain_on_uncertain_cleanup(&result);
        result?;
    }
    eprintln!("Solving on {ranks} rank(s): 3 flow-through times of {flow_through:.3} s");
    crate::reports::execute(&base, "foamRun", ranks).await?;
    if ranks > 1 {
        // A parallel solve reconstructs its last write only; the steadiness
        // check needs the one before.
        let decomposed = write_times(&base.join("processor0"))?;
        ensure!(
            decomposed.len() >= 2,
            "the base run wrote fewer than two times"
        );
        of::reconstruct_time(&base, &decomposed[decomposed.len() - 2]).await?;
    }
    let times = write_times(&base)?;
    ensure!(times.len() >= 2, "the base run wrote fewer than two times");
    let (last, before) = (&times[times.len() - 1], &times[times.len() - 2]);
    let density = definition.density()?;
    let measured = measure(&base, last, &definition.base.internal, density)?;
    let previous = measure(&base, before, &definition.base.internal, density)?;
    let steady_change = measured.change_from(&previous);
    let failures = definition.reference.failures(&measured);
    let cells = crate::fields::load_mesh(
        &base,
        &crate::fields::Limits::default(),
        &crate::fields::Progress::default(),
    )?
    .cells;
    let report = Report {
        format: FORMAT,
        id: definition.id.clone(),
        fluidcraft_version: env!("CARGO_PKG_VERSION").into(),
        openfoam_version: version_or_unknown(of::openfoam_version().await),
        cells,
        ranks,
        end_time: last.clone(),
        flow_through,
        measured,
        previous,
        steady_change,
        reference: definition.reference.clone(),
        failures: failures.clone(),
    };
    std::fs::write(out.join(REPORT), serde_json::to_vec_pretty(&report)?)?;
    ensure!(
        is_steady(&measured, &previous),
        "the base run is not steady: its reference values changed by {:.2} % over the last half flow-through (at most {:.2} %)",
        100. * steady_change,
        100. * STEADY_TOLERANCE
    );
    if !options.no_check && !failures.is_empty() {
        bail!(
            "the base run does not reproduce the reference values:\n{}",
            failures.join("\n")
        );
    }

    // Keep the mesh, the initial fields and the final solution only.
    for entry in std::fs::read_dir(&base)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("processor") || (times.contains(&name) && &name != last) {
            std::fs::remove_dir_all(entry.path())?;
        }
    }

    eprintln!("Writing the document");
    let mut document = Document::new(&definition.title, Default::default())?;
    document.set_setup(definition.setup_metadata(&definition.base)?);
    document.set_view(view(&base)?);
    crate::document_case::capture(&mut document, &base)?;
    document.add_file("source/geometry.step", AssetKind::SourceGeometry, &step)?;
    let mut history = History::default();
    let base_id = history.add_scenario(
        &definition.base.name,
        definition.setup_metadata(&definition.base)?,
    )?;
    let mut variant_ids = Vec::new();
    for (i, variant) in definition.variants.iter().enumerate() {
        let id = history.add_scenario(&variant.name, definition.setup_metadata(variant)?)?;
        let case = work.join(format!("variant-{}", i + 1));
        create_case(definition, variant, &stl, &case).await?;
        let mut frozen = Document::new("Scenario", Default::default())?;
        crate::document_case::capture(&mut frozen, &case)?;
        for (name, asset) in &frozen.manifest().assets.clone() {
            let relative = name.strip_prefix("case/").context("case asset")?;
            let mut bytes = Vec::new();
            frozen.read_asset(name, &mut bytes)?;
            document.add_reader(
                &format!("scenarios/{id}/{relative}"),
                asset.kind.clone(),
                &bytes[..],
            )?;
        }
        document.add_file(
            &format!("scenario-sources/{id}/geometry.step"),
            AssetKind::SourceGeometry,
            &step,
        )?;
        variant_ids.push(id);
    }
    let assets = document
        .manifest()
        .assets
        .iter()
        .filter(|(name, _)| name.starts_with("case/") || name.starts_with("source/"))
        .map(|(name, asset)| (name.clone(), asset.clone()))
        .collect();
    let recorded_at = std::env::var("SOURCE_DATE_EPOCH").unwrap_or_else(|_| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
            .to_string()
    });
    let captured = history.scenarios()[&base_id].clone();
    history.record(
        base_id,
        captured,
        &format!("{} run", definition.base.name),
        Status::Completed,
        &recorded_at,
        assets,
    )?;
    history.save_to(&mut document)?;
    document.add_reader(
        "analysis/active-scenario.json",
        AssetKind::Analysis,
        &serde_json::to_vec(&Some(base_id))?[..],
    )?;
    document.save(&out.join(format!("{}.flc", definition.id)))?;
    std::fs::write(
        out.join("NOTICE"),
        notice(
            definition,
            &report.fluidcraft_version,
            &report.openfoam_version,
        ),
    )?;
    std::fs::write(out.join("LICENSE"), LICENSE_TEXT)?;
    if !options.keep_work {
        std::fs::remove_dir_all(&work)?;
    }
    eprintln!(
        "Built {}.flc with {} variant(s) set up: scenarios {:?}",
        definition.id,
        variant_ids.len(),
        variant_ids
    );
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pipe() -> Definition {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/pipe");
        Definition::read(&dir).expect("examples/pipe/example.json")
    }

    #[test]
    fn pipe_definition_names_every_face_and_its_variants() {
        let d = pipe();
        assert_eq!(d.region_names(), ["outlet", "wall", "inlet"]);
        assert_eq!(d.faces.len(), 9);
        assert_eq!(d.base.internal.cell_size, 0.0005);
        assert_eq!(d.base.internal.wall_layers, 3);
        assert!(d.base.internal.momentum.is_laminar());
        assert_eq!(d.base.internal.boundaries["inlet"], Boundary::velocity(0.1));
        assert_eq!(d.variants.len(), 2);
        let speeds: Vec<f64> = d
            .variants
            .iter()
            .map(|v| match v.internal.boundaries["inlet"] {
                Boundary::VelocityInlet { speed, .. } => speed,
                _ => panic!(),
            })
            .collect();
        assert_eq!(speeds, [0.25, 1.0]);
        assert!(d.variants[0].internal.momentum.is_laminar());
        assert_eq!(
            d.variants[1].internal.momentum,
            crate::internal_flow::Momentum::KOmegaSst {
                turbulence_intensity: 0.05,
                mixing_length: Some(0.0007)
            }
        );
        assert!(d.variants[1].internal.wall_layers > d.base.internal.wall_layers);
        assert!(d.variants[0].name.contains("ransitional"));
    }

    /// The install test's small case (#111): the pipe's geometry and base run
    /// on a coarse mesh, solved on one rank, not a catalogued example.
    #[test]
    fn install_test_case_is_a_small_pipe_with_loose_sanity_ranges() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let dir = root.join("tests/fixtures/install-pipe");
        let case = Definition::read(&dir).expect("tests/fixtures/install-pipe/example.json");
        let pipe = pipe();
        assert_ne!(case.id, pipe.id);
        assert_eq!(case.faces, pipe.faces);
        assert_eq!(case.base.internal.boundaries, pipe.base.internal.boundaries);
        assert_eq!(case.base.internal.momentum, pipe.base.internal.momentum);
        assert!(case.base.internal.cell_size >= 4. * pipe.base.internal.cell_size);
        assert_eq!(case.ranks, 1);
        assert!(case.variants.is_empty());
        // Mass conservation: the inlet and outlet caps have the same area, so
        // the outlet's mean velocity is the inlet speed.
        let area = |name: &str| case.faces.iter().find(|f| f.name == name).unwrap().area;
        assert_eq!(area("inlet"), area("outlet"));
        let r = &case.reference;
        assert_eq!(r.outlet_mean_velocity.value, 0.1);
        assert!(r.outlet_mean_velocity.relative_tolerance <= 0.05);
        // The midplane peak lies between the mean speed (plug flow) and twice
        // it (developed laminar flow).
        let (m, t) = (
            r.midplane_max_speed.value,
            r.midplane_max_speed.relative_tolerance,
        );
        assert!((m * (1. - t) - 0.1).abs() < 0.002 && (m * (1. + t) - 0.2).abs() < 0.002);
        let catalogue = std::fs::read_to_string(root.join("examples/catalogue.json")).unwrap();
        assert!(!catalogue.contains(&case.id));
    }

    /// The turbulent variant's first cell sits where its y+-insensitive wall
    /// functions are accurate (docs/internal-flow.md#wall-treatment): at
    /// Re = 10,000 one wall unit is ν / u_τ with u_τ = U √(f/8) and Blasius f,
    /// and the first cell centre should be between y+ 1 and 3, inside the
    /// straight-pipe check's mean y+ gate (1–10) and below the 3–12 band where
    /// ADR 0013 found wall treatment least accurate.
    #[test]
    fn the_turbulent_variant_puts_the_first_cell_centre_at_y_plus_1_to_3() {
        let d = pipe();
        let flow = &d.variants[1].internal;
        let (speed, diameter, nu): (f64, f64, f64) = (1.0, 0.01, 1.0e-6);
        let f = 0.316 * (speed * diameter / nu).powf(-0.25);
        let wall_unit = nu / (speed * (f / 8.).sqrt());
        let y_plus = 0.5 * flow.first_layer_height(flow.cell_size) / wall_unit;
        assert!(
            (1.0..3.0).contains(&y_plus),
            "first cell centre at y+ {y_plus:.2}"
        );
    }

    #[test]
    fn definition_errors_are_named() {
        let good = pipe();
        let mut d = good.clone();
        d.faces[0].name = "exit".into();
        assert!(d.validate().unwrap_err().to_string().contains("variant"));
        let mut d = good.clone();
        d.variants[0].name = d.base.name.clone();
        assert!(d.validate().is_err());
        let mut d = good.clone();
        d.fluid_region = "../fluid.step".into();
        assert!(d.validate().is_err());
        let mut d = good.clone();
        d.reference.pressure_drop.relative_tolerance = 0.;
        assert!(d.validate().is_err());
        let mut d = good;
        d.id = "Pipe Example".into();
        assert!(d.validate().is_err());
        assert!(
            serde_json::from_str::<Expected>(r#"{"value":1,"relative_tolerance":0.1,"x":1}"#)
                .is_err()
        );
    }

    #[test]
    fn setup_metadata_is_what_the_app_saves_for_named_step_faces() {
        let d = pipe();
        let m = d.setup_metadata(&d.variants[1]).unwrap();
        assert_eq!(m["domain_enabled"], true);
        assert_eq!(m["face_names"].as_array().unwrap().len(), 9);
        assert_eq!(m["face_fingerprints"][0].as_array().unwrap().len(), 4);
        // inlet, outlet and wall take the app's own colours.
        assert_eq!(m["face_name_choices"], serde_json::json!([]));
        assert_eq!(m["fluid"], "water");
        assert!((m["temperature"].as_f64().unwrap() - 293.15).abs() < 1e-9);
        let mut custom = d.clone();
        custom.faces[0].name = "bleed".into();
        custom.faces[1].name = "bleed".into();
        assert_eq!(custom.face_name_choices(), vec!["bleed".to_string()]);
        assert_eq!(
            m["domain_setup"]["internal"]["momentum"]["model"],
            "k_omega_sst"
        );
        let base = d.setup_metadata(&d.base).unwrap();
        assert!(base["domain_setup"]["internal"].get("momentum").is_none());
        assert!((m["scale"].as_f64().unwrap() - 0.001).abs() < 1e-9);
    }

    #[test]
    fn reference_check_names_each_quantity_outside_its_tolerance() {
        let d = pipe();
        let r = &d.reference;
        let exact = Measured {
            pressure_drop: r.pressure_drop.value,
            outlet_mean_velocity: r.outlet_mean_velocity.value,
            midplane_max_speed: r.midplane_max_speed.value,
        };
        assert!(r.failures(&exact).is_empty());
        let off = Measured {
            pressure_drop: r.pressure_drop.value * (1. + 2. * r.pressure_drop.relative_tolerance),
            ..exact
        };
        let failures = r.failures(&off);
        assert_eq!(failures.len(), 1);
        assert!(failures[0].starts_with("pressure drop"), "{failures:?}");
        assert!(off.change_from(&exact) > 0. && exact.change_from(&exact) == 0.);
    }

    fn measured(p: f64, u: f64, m: f64) -> Measured {
        Measured {
            pressure_drop: p,
            outlet_mean_velocity: u,
            midplane_max_speed: m,
        }
    }

    #[test]
    fn change_is_the_largest_relative_change_from_the_newer_value() {
        let now = measured(1., 2., 4.);
        let before = measured(0.999, 1.994, 3.992);
        // 0.1 %, 0.3 % and 0.2 % of the newer values: the largest is 0.3 %.
        assert!((now.change_from(&before) - 0.003).abs() < 1e-12);
        assert!((measured(1., 1., 1.).change_from(&measured(0.995, 1., 1.)) - 0.005).abs() < 1e-12);
    }

    #[test]
    fn steady_means_at_most_half_a_percent_change() {
        let now = measured(1., 1., 1.);
        assert!(is_steady(&now, &measured(1., 1., 0.99501)));
        assert!(!is_steady(&now, &measured(1., 1., 0.99499)));
        assert!(is_steady(&now, &now));
        assert!(!is_steady(&now, &measured(1.00501, 1., 1.)));
    }

    #[test]
    fn notice_names_the_copyright_holder_and_licence() {
        let d = pipe();
        let text = notice(&d, "0.1.0", "14");
        assert!(
            text.contains("Copyright (c) 2026 The Fluidcraft Authors"),
            "{text}"
        );
        assert!(
            text.contains("Apache-2.0") && text.contains("OpenFOAM 14"),
            "{text}"
        );
        assert!(LICENSE_TEXT.contains("Apache License") && LICENSE_TEXT.contains("Version 2.0"));
    }

    #[test]
    fn a_missing_openfoam_version_is_recorded_as_unknown() {
        assert_eq!(version_or_unknown(Ok("14".into())), "14");
        assert_eq!(version_or_unknown(Ok(" ".into())), "unknown");
        assert_eq!(
            version_or_unknown(Err(anyhow::anyhow!("no OpenFOAM"))),
            "unknown"
        );
    }

    #[tokio::test]
    async fn a_failed_build_leaves_no_output_directory() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/pipe");
        let root = crate::test_dirs::tempdir().unwrap();
        let out = root.path().join("pipe");
        let options = BuildOptions {
            solidcraft: Some(root.path().join("missing-solidcraft-cli")),
            ..Default::default()
        };
        let err = build(&dir, &out, &options).await.unwrap_err();
        assert!(!out.exists(), "partial output published");
        assert!(format!("{err:#}").contains("pipe.tmp"), "{err:#}");
        // The partial build is kept for diagnosis and blocks the next build.
        assert!(root.path().join("pipe.tmp").is_dir());
        let again = build(&dir, &out, &options).await.unwrap_err();
        assert!(again.to_string().contains("pipe.tmp"), "{again}");
    }

    #[tokio::test]
    async fn an_existing_output_is_refused() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/pipe");
        let root = crate::test_dirs::tempdir().unwrap();
        std::fs::write(root.path().join("keep"), "x").unwrap();
        let err = build(&dir, root.path(), &BuildOptions::default())
            .await
            .unwrap_err();
        assert!(err.to_string().contains("not empty"), "{err}");
        assert!(root.path().join("keep").is_file());
    }
}
