//! Apply setup edits to an existing case (#104): the setup files of the open
//! case are generated again from the current settings, and only files whose
//! contents change are rewritten. The mesh and solved results are never
//! removed; the caller marks them stale from [`CaseUpdate`].
use anyhow::{ensure, Context, Result};
use std::path::{Path, PathBuf};

/// The settings an existing case is brought up to date with.
pub struct CaseSettings<'a> {
    /// The explicit setup, or `None` for the baseline box templates.
    pub setup: Option<&'a crate::domain::Setup>,
    /// External flow around an imported part: generate prism wall layers.
    pub layers: bool,
    /// The fluid at its operating temperature.
    pub material: Option<&'a crate::materials::Snapshot>,
    /// Internal flow: a named-region STL (and its unit scale) that replaces
    /// the case's fluid region, after its boundary regions were renamed.
    pub surface: Option<(&'a Path, f64)>,
    /// External flow: the source model the case was made from (#237). When
    /// the case has no surface STL, it is re-imported from here instead of
    /// falling back to a plain box; `None` keeps the box fallback for cases
    /// with no model at all.
    pub source: Option<SourceModel<'a>>,
    /// The fluid's starting velocity and pressure (#151).
    pub initial: crate::initial::Initial,
    /// The Environment's absolute pressure, Pa: an absolute boundary
    /// pressure is written less it (#150).
    pub environment_pressure_pa: f64,
    /// The Scenario's Solve settings (#157).
    pub solve: crate::solve_settings::SolveSettings,
    /// The External volume's faces (#182) when its size is not set (the
    /// generated box); a setup holds its own.
    pub faces: crate::domain::ExternalFaces,
}

/// The source model an External-flow case was made from (#237). When the
/// case's surface STL is missing, the update re-imports it from here rather
/// than meshing a plain box; a source that is missing or cannot be converted
/// refuses the update.
#[derive(Clone, Copy)]
pub struct SourceModel<'a> {
    /// The source file as the document stores it: a STEP model or an STL.
    pub path: &'a Path,
    /// The unit scale the case was made with (1.0 = leave as it is).
    pub scale: f32,
    /// The solidcraft CLI for STEP conversion, when one is named; `None`
    /// finds it as [`crate::geometry::locate_solidcraft`] does.
    pub solidcraft: Option<&'a Path>,
}

/// What [`update_case`] did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CaseUpdate {
    /// Case-relative files rewritten because their contents changed.
    pub changed: Vec<String>,
    /// A mesh input (mesh dictionary or surface) changed.
    pub mesh_changed: bool,
    /// The case already had a mesh.
    pub has_mesh: bool,
    /// The case already had solved results (a time directory after 0).
    pub has_results: bool,
    /// What the command line reports for a case written with run control
    /// (#160): a warning when its save interval in seconds is not a whole
    /// number of time steps, then its saved times and their disk use. Only
    /// when the controlDict or the background mesh was rewritten.
    pub notes: Vec<String>,
}

impl CaseUpdate {
    /// The existing mesh no longer matches the case files.
    pub fn mesh_stale(&self) -> bool {
        self.mesh_changed && self.has_mesh
    }
    /// The existing results no longer match the case files.
    pub fn results_stale(&self) -> bool {
        !self.changed.is_empty() && self.has_results
    }
}

/// An update that failed: what it had already done to the case when it
/// stopped (nothing, when the files are written all or nothing), so the
/// caller can still mark the mesh and results stale from it.
#[derive(Debug)]
pub struct PartialUpdate {
    pub update: CaseUpdate,
    pub error: anyhow::Error,
}

impl std::fmt::Display for PartialUpdate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:#}", self.error)?;
        if !self.update.changed.is_empty() {
            write!(f, "; already replaced: {}", self.update.changed.join(", "))?;
        }
        Ok(())
    }
}

impl std::error::Error for PartialUpdate {}

/// The update did not start because another operation holds the case lock:
/// worth trying again shortly.
pub fn is_lock_contention(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        cause
            .downcast_ref::<std::io::Error>()
            .is_some_and(|e| e.kind() == std::io::ErrorKind::AlreadyExists)
    })
}

/// Whether `case` is a case Fluidcraft created (it has its setup files).
pub fn is_created(case: &Path) -> bool {
    case.join("system/controlDict").is_file()
}

/// Bring the setup files of the created case `case` up to date with
/// `settings`, under the case lock. All or nothing up to the rename phase:
/// every changed file is written and synced to a temporary file first, so a
/// failure while writing changes nothing. Then all are renamed in and their
/// folders synced; a rename failing part-way returns a [`PartialUpdate`]
/// naming the files already replaced (the rest keep their old contents).
/// Leftover temporary files from an interrupted update are removed first.
/// The mesh, time directories and other files are kept.
pub fn update_case(case: &Path, settings: &CaseSettings) -> Result<CaseUpdate> {
    ensure!(
        is_created(case),
        "The case files have not been created yet: {}",
        case.display()
    );
    let _lock = crate::reports::RunLock::acquire(case)?;
    // A crash between writing and renaming leaves temporary files: under the
    // lock no update is running, so any found now are stale.
    remove_leftovers(case);
    let files = generate(case, settings)?;
    let mut update = CaseUpdate {
        has_mesh: case.join("constant/polyMesh/boundary").is_file(),
        has_results: has_results(case),
        ..Default::default()
    };
    // All or nothing: every changed file is first written and synced beside
    // its target; only when all of them are on disk are they renamed in.
    let mut staged = Vec::new();
    for (path, text) in files {
        let target = case.join(&path);
        if std::fs::read(&target).ok().as_deref() == Some(text.as_bytes()) {
            continue;
        }
        match stage(&target, text.as_bytes()).with_context(|| format!("writing {path}")) {
            Ok(temporary) => staged.push((path, temporary, target)),
            Err(error) => {
                for (_, temporary, _) in &staged {
                    let _ = std::fs::remove_file(temporary);
                }
                return Err(PartialUpdate { update, error }.into());
            }
        }
    }
    let mut staged = staged.into_iter();
    for (path, temporary, target) in staged.by_ref() {
        if let Err(error) =
            std::fs::rename(&temporary, &target).with_context(|| format!("replacing {path}"))
        {
            let _ = std::fs::remove_file(&temporary);
            for (_, temporary, _) in staged {
                let _ = std::fs::remove_file(temporary);
            }
            // The files renamed before this one are in the update.
            return Err(PartialUpdate { update, error }.into());
        }
        if path.starts_with("constant/geometry/") || is_mesh_dictionary(&path) {
            update.mesh_changed = true;
        }
        crate::run_log::wrote(&target);
        update.changed.push(path);
    }
    // Make the renames themselves durable: sync each folder they happened in.
    let folders: std::collections::BTreeSet<PathBuf> = update
        .changed
        .iter()
        .filter_map(|path| case.join(path).parent().map(Path::to_path_buf))
        .collect();
    for folder in folders {
        if let Ok(dir) = std::fs::File::open(&folder) {
            let _ = dir.sync_all();
        }
    }
    if let Some(run) = &settings.solve.run_control {
        let reported = ["system/controlDict", "system/blockMeshDict"];
        if update
            .changed
            .iter()
            .any(|path| reported.contains(&path.as_str()))
        {
            update.notes = run.report(case);
        }
    }
    Ok(update)
}

/// The suffix of a file being written by an update, before its rename.
const TEMPORARY_SUFFIX: &str = ".fluidcraft-update";

/// Remove temporary update files from the folders updates write to.
fn remove_leftovers(case: &Path) {
    for folder in ["", "system", "constant", "constant/geometry", "0"] {
        let Ok(entries) = std::fs::read_dir(case.join(folder)) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.')
                && name.ends_with(TEMPORARY_SUFFIX)
                && entry.file_type().is_ok_and(|t| t.is_file())
                && std::fs::remove_file(entry.path()).is_ok()
            {
                crate::run_log::deleted(&entry.path());
            }
        }
    }
}

fn is_mesh_dictionary(path: &str) -> bool {
    matches!(path, "system/blockMeshDict" | "system/snappyHexMeshDict")
}

/// Whether the case has a solved time directory (a number above zero),
/// serial or decomposed.
pub fn has_results(case: &Path) -> bool {
    let solved = |dir: &Path| {
        std::fs::read_dir(dir).is_ok_and(|entries| {
            entries.flatten().any(|e| {
                e.path().is_dir()
                    && e.file_name()
                        .to_str()
                        .and_then(|n| n.parse::<f64>().ok())
                        .is_some_and(|t| t > 0.)
            })
        })
    };
    solved(case) || solved(&case.join("processor0"))
}

/// Write `bytes` to a temporary file beside `target` and sync it to disk;
/// returns the temporary file, for the caller to rename over `target`.
fn stage(target: &Path, bytes: &[u8]) -> Result<PathBuf> {
    use std::io::Write;
    let parent = target.parent().context("case file without a folder")?;
    std::fs::create_dir_all(parent)?;
    let name = target
        .file_name()
        .context("case file without a name")?
        .to_string_lossy();
    let temporary = parent.join(format!(".{name}{TEMPORARY_SUFFIX}"));
    let written = (|| {
        let mut file = std::fs::File::create(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()
    })();
    if let Err(error) = written {
        if temporary.is_file() {
            let _ = std::fs::remove_file(&temporary);
        }
        return Err(error.into());
    }
    Ok(temporary)
}

/// Every setup file the settings decide, by case-relative path.
fn generate(case: &Path, settings: &CaseSettings) -> Result<Vec<(String, String)>> {
    settings.solve.validate()?;
    let mut files = Vec::new();
    // Outlet pressures are in Pa; 0/p takes them as p/ρ with the fluid's
    // density, the one its transport properties are written with. Without a
    // fluid only 0 Pa can be written (#171).
    let inputs = crate::initial::FieldInputs {
        density_kg_m3: settings.material.map(|m| m.density_kg_m3),
        initial: settings.initial,
        environment_pressure_pa: settings.environment_pressure_pa,
    };
    match settings
        .setup
        .and_then(|s| s.internal.as_ref().map(|f| (s, f)))
    {
        Some((setup, flow)) => {
            let surface = match settings.surface {
                Some((path, scale)) => (crate::internal_flow::FluidRegion::read(path)?, scale),
                None => {
                    let path = case
                        .join("constant/geometry")
                        .join(crate::internal_flow::SURFACE_FILE);
                    ensure!(
                        path.is_file(),
                        "This case was created for External flow. Internal flow needs the fluid region with named boundary regions: name the faces in Geometry."
                    );
                    (crate::internal_flow::FluidRegion::read(&path)?, 1.)
                }
            };
            let prepared = crate::internal_flow::prepare(&surface.0, surface.1, flow, &inputs)?;
            files.extend([
                (
                    format!("constant/geometry/{}", crate::internal_flow::SURFACE_FILE),
                    prepared.surface,
                ),
                ("system/blockMeshDict".into(), prepared.block_mesh_dict),
                (
                    "system/snappyHexMeshDict".into(),
                    prepared.snappy_hex_mesh_dict,
                ),
                (
                    "system/controlDict".into(),
                    settings.solve.control_dict(&prepared.control_dict),
                ),
                (
                    "system/fvSchemes".into(),
                    settings.solve.fv_schemes(&prepared.fv_schemes),
                ),
                (
                    "system/fvSolution".into(),
                    settings.solve.fv_solution(&prepared.fv_solution),
                ),
                ("0/U".into(), prepared.u),
                ("0/p".into(), prepared.p),
                (
                    crate::external_volume::CASE_RECORD.into(),
                    String::from_utf8(serde_json::to_vec_pretty(setup)?)?,
                ),
            ]);
        }
        None => {
            let part = match external_surface(case)? {
                Some(part) => Some(part),
                // #237: a saved design whose surface STL went missing is
                // re-imported from its source model; only a case with no
                // model at all keeps the plain-box fallback.
                None => settings
                    .source
                    .map(|source| reimport_surface(case, source))
                    .transpose()?,
            };
            let (block, snappy) = match &part {
                Some((stem, path)) => {
                    let mesh = crate::geometry::read_stl(path)?;
                    let (min, max) = mesh.bounding_box();
                    let bbox = crate::meshing::BoundingBox {
                        min: min.map(f64::from),
                        max: max.map(f64::from),
                    };
                    crate::of::external_dicts(&bbox, stem, settings.layers, settings.setup)?
                }
                None => {
                    if let Some(setup) = settings.setup {
                        setup.validate(None)?;
                    }
                    crate::of::box_dicts(settings.setup)
                }
            };
            let [u, p, nut, nu_tilda] = crate::of::external_fields(
                part.as_ref().map(|(stem, _)| stem.as_str()),
                settings.setup,
                &settings.faces,
                &inputs,
            )?;
            files.extend([
                ("system/blockMeshDict".into(), block),
                ("system/snappyHexMeshDict".into(), snappy),
                ("0/U".into(), u),
                ("0/p".into(), p),
                ("0/nut".into(), nut),
                ("0/nuTilda".into(), nu_tilda),
                (
                    "system/fvSchemes".into(),
                    crate::of::external_fv_schemes(&settings.solve),
                ),
                // Run mode (#48): fvSolution depends on it (SIMPLE with
                // the residual controls for steady runs), so it is
                // regenerated like the other solver-control dictionaries.
                (
                    "system/fvSolution".into(),
                    settings.solve.fv_solution(crate::of::FV_SOLUTION),
                ),
            ]);
            // Run control (#160): written when set, and the generated
            // controlDict again when it was set before; otherwise left as
            // it is, as before.
            let run_control_before = std::fs::read_to_string(case.join("system/controlDict"))
                .is_ok_and(|dict| dict.starts_with(crate::run_control::MARKER));
            if settings.solve.run_control.is_some()
                || settings.solve.is_steady()
                || run_control_before
            {
                files.push((
                    "system/controlDict".into(),
                    crate::of::external_control_dict(&settings.solve),
                ));
            }
            if let Some(setup) = settings.setup {
                files.push((
                    crate::external_volume::CASE_RECORD.into(),
                    String::from_utf8(serde_json::to_vec_pretty(setup)?)?,
                ));
            }
        }
    }
    if let Some(snapshot) = settings.material {
        files.extend(
            crate::materials::case_files(snapshot)?.map(|(path, text)| (path.to_string(), text)),
        );
    }
    Ok(files)
}

/// Re-import the source model of an External-flow case whose surface STL is
/// missing (#237): convert it to the normalized ASCII STL the case expects,
/// `constant/geometry/<stem>.stl`, under the name it was created with. The
/// surface is only written when the case has none, so a good one is never
/// replaced; a missing or unconvertible source refuses the update rather
/// than meshing a plain box.
fn reimport_surface(case: &Path, source: SourceModel<'_>) -> Result<(String, PathBuf)> {
    let stem = crate::of::imported_surface_name(source.path);
    let target = case.join("constant/geometry").join(format!("{stem}.stl"));
    ensure!(
        source.path.is_file(),
        "The case's surface model is missing and its stored source was not found: {}. Import the geometry again in Geometry.",
        source.path.display()
    );
    (|| -> Result<()> {
        match crate::geometry::SourceKind::of(source.path)? {
            crate::geometry::SourceKind::Step => {
                let bin = crate::geometry::locate_solidcraft(source.solidcraft)?;
                crate::geometry::step_to_stl_sync(source.path, &target, &bin, source.scale)
            }
            crate::geometry::SourceKind::Stl => {
                crate::geometry::stl_to_stl(source.path, &target, source.scale)
            }
        }
    })()
    .with_context(|| {
        format!(
            "The case's surface model could not be re-imported from {}",
            source.path.display()
        )
    })?;
    Ok((stem, target))
}

/// The imported part of an external-flow case: `constant/geometry/<stem>.stl`.
/// Also where the command line's clearance warning finds the model (#191).
pub(crate) fn external_surface(case: &Path) -> Result<Option<(String, PathBuf)>> {
    let dir = case.join("constant/geometry");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Ok(None);
    };
    let mut parts = Vec::new();
    let mut fluid_region = false;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == crate::internal_flow::SURFACE_FILE {
            fluid_region = true;
        } else if let Some(stem) = name.strip_suffix(".stl") {
            parts.push((stem.to_string(), path));
        }
    }
    ensure!(
        parts.len() <= 1,
        "This case has more than one imported surface; the case files were not updated."
    );
    ensure!(
        !(fluid_region && parts.is_empty()),
        "This case was created for Internal flow; External flow needs the case created again with File → New."
    );
    Ok(parts.pop())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Setup;
    use crate::internal_flow::{fixtures::cylinder, Boundary, InternalFlow};

    fn water(temperature: f64) -> crate::materials::Snapshot {
        crate::materials::builtin("water")
            .unwrap()
            .evaluate(temperature, None)
            .unwrap()
    }

    fn duct() -> InternalFlow {
        InternalFlow {
            cell_size: 0.001,
            wall_layers: 0,
            ..Default::default()
        }
    }

    /// An internal-flow case as the app creates it: a 5 mm × 30 mm duct of water.
    async fn internal_case(dir: &Path) -> (PathBuf, Setup) {
        let stl = dir.join("fluid.stl");
        std::fs::write(&stl, cylinder(5., 30., 32).to_ascii()).unwrap();
        let setup = Setup {
            internal: Some(duct()),
            ..Default::default()
        };
        let profile = crate::of::GeometryProfile {
            input: stl,
            scale: 0.001,
            solidcraft: None,
            add_layers: false,
        };
        let case = dir.join("case");
        crate::of::create_case_with_setup(
            &case,
            false,
            Some(profile),
            Some(&setup),
            &Default::default(),
        )
        .await
        .unwrap();
        crate::materials::write_case(&case, &water(293.15)).unwrap();
        (case, setup)
    }

    /// A box case as the app creates it, of water: the baseline box
    /// without `setup`.
    async fn box_case(case: &Path, setup: Option<&Setup>) {
        crate::of::create_case_with_setup(case, false, None, setup, &Default::default())
            .await
            .unwrap();
        crate::materials::write_case(case, &water(293.15)).unwrap();
    }

    /// A mesh and a solved time in `case`, so updates mark them stale.
    fn mesh_and_results(case: &Path) {
        std::fs::create_dir_all(case.join("constant/polyMesh")).unwrap();
        std::fs::write(case.join("constant/polyMesh/boundary"), "mesh").unwrap();
        std::fs::create_dir_all(case.join("0.5")).unwrap();
    }

    fn settings<'a>(
        setup: Option<&'a Setup>,
        material: &'a crate::materials::Snapshot,
    ) -> CaseSettings<'a> {
        CaseSettings {
            setup,
            layers: false,
            material: Some(material),
            surface: None,
            source: None,
            initial: Default::default(),
            environment_pressure_pa: crate::material_library::DEFAULT_PRESSURE_PA,
            solve: Default::default(),
            faces: Default::default(),
        }
    }

    /// Run control set (#160) rewrites `system/controlDict` alone, in box
    /// and internal-flow cases; unset again, the generated one comes back.
    /// The mesh stays current and solved results go stale.
    #[tokio::test]
    async fn run_control_rewrites_the_control_dict_alone() {
        use crate::run_control::{RunControl, SaveInterval};
        use crate::solve_settings::SolveSettings;
        let dir = crate::test_dirs::tempdir().unwrap();
        let material = water(293.15);
        let (internal, setup) = internal_case(dir.path()).await;
        let boxed = dir.path().join("box");
        box_case(&boxed, None).await;
        let run = SolveSettings {
            run_control: Some(RunControl {
                time_step: 0.001,
                stop_time: 2.5,
                time_steps: None,
                save_interval: SaveInterval::TimeSteps(5),
            }),
            ..Default::default()
        };
        for (case, setup) in [(&internal, Some(&setup)), (&boxed, None)] {
            mesh_and_results(case);
            let control = || std::fs::read_to_string(case.join("system/controlDict")).unwrap();
            let generated = control();
            let update = |solve| {
                update_case(
                    case,
                    &CaseSettings {
                        solve,
                        ..settings(setup, &material)
                    },
                )
                .unwrap()
            };
            let set = update(run);
            assert_eq!(set.changed, ["system/controlDict"], "{}", case.display());
            assert!(!set.mesh_stale());
            assert!(set.results_stale());
            assert!(
                control().starts_with(crate::run_control::MARKER),
                "{}",
                control()
            );
            assert!(
                control().contains("deltaT          0.001;"),
                "{}",
                control()
            );
            let unset = update(SolveSettings::default());
            assert_eq!(unset.changed, ["system/controlDict"], "{}", case.display());
            assert_eq!(control(), generated, "{}", case.display());
            assert!(update(SolveSettings::default()).changed.is_empty());
        }
    }

    /// A run control that cannot work is refused before any file changes.
    #[tokio::test]
    async fn a_run_that_cannot_work_changes_no_file() {
        use crate::run_control::{RunControl, SaveInterval};
        let dir = crate::test_dirs::tempdir().unwrap();
        let material = water(293.15);
        let (case, setup) = internal_case(dir.path()).await;
        let before = std::fs::read_to_string(case.join("system/controlDict")).unwrap();
        let solve = crate::solve_settings::SolveSettings {
            run_control: Some(RunControl {
                time_step: 0.,
                stop_time: 1.,
                time_steps: None,
                save_interval: SaveInterval::Seconds(0.1),
            }),
            ..Default::default()
        };
        let error = update_case(
            &case,
            &CaseSettings {
                solve,
                ..settings(Some(&setup), &material)
            },
        )
        .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("the time step must be more than 0 s"),
            "{error}"
        );
        assert_eq!(
            std::fs::read_to_string(case.join("system/controlDict")).unwrap(),
            before
        );
    }

    /// With run control unset, a box case's controlDict that Fluidcraft did
    /// not write with run control (edited by hand) is left as it is, as
    /// before #160.
    #[tokio::test]
    async fn run_control_unset_leaves_an_edited_box_control_dict() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let material = water(293.15);
        let boxed = dir.path().join("box");
        box_case(&boxed, None).await;
        let edited = "/* edited by hand */\nendTime 7;\n";
        std::fs::write(boxed.join("system/controlDict"), edited).unwrap();
        let update = update_case(&boxed, &settings(None, &material)).unwrap();
        assert!(!update.changed.contains(&"system/controlDict".to_owned()));
        assert_eq!(
            std::fs::read_to_string(boxed.join("system/controlDict")).unwrap(),
            edited
        );
    }

    /// A change of advection (#158) rewrites `system/fvSchemes` alone, in
    /// box and internal-flow cases; the mesh stays current and solved
    /// results go stale. Back at the default, velocity is second order again.
    #[tokio::test]
    async fn a_changed_advection_rewrites_the_schemes_alone() {
        use crate::solve_settings::{Advection, SolveSettings};
        let dir = crate::test_dirs::tempdir().unwrap();
        let material = water(293.15);
        let (internal, setup) = internal_case(dir.path()).await;
        let boxed = dir.path().join("box");
        box_case(&boxed, None).await;
        let first = SolveSettings {
            advection: Advection::FirstOrder,
            ..Default::default()
        };
        for (case, setup) in [(&internal, Some(&setup)), (&boxed, None)] {
            mesh_and_results(case);
            let schemes = || std::fs::read_to_string(case.join("system/fvSchemes")).unwrap();
            for (solve, scheme) in [
                (first, "div(phi,U)      Gauss upwind;"),
                (
                    SolveSettings::default(),
                    "div(phi,U)      Gauss linearUpwind grad(U);",
                ),
            ] {
                let update = update_case(
                    case,
                    &CaseSettings {
                        solve,
                        ..settings(setup, &material)
                    },
                )
                .unwrap();
                assert_eq!(update.changed, ["system/fvSchemes"], "{}", case.display());
                assert!(!update.mesh_stale());
                assert!(update.results_stale());
                assert!(schemes().contains(scheme), "{}", schemes());
            }
        }
    }

    #[tokio::test]
    async fn the_same_settings_rewrite_nothing() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (case, setup) = internal_case(dir.path()).await;
        let material = water(293.15);
        let update = update_case(&case, &settings(Some(&setup), &material)).unwrap();
        assert_eq!(update.changed, Vec::<String>::new());

        // The baseline box and an explicit box are reproduced too.
        for explicit in [None, Some(Setup::default())] {
            let case = dir
                .path()
                .join(format!("box-{}", u8::from(explicit.is_some())));
            box_case(&case, explicit.as_ref()).await;
            let update = update_case(&case, &settings(explicit.as_ref(), &material)).unwrap();
            assert_eq!(update.changed, Vec::<String>::new());
        }
    }

    #[tokio::test]
    async fn an_external_part_case_is_reproduced_and_its_wall_layers_follow_the_setting() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let stl = dir.path().join("part.stl");
        let mut part = cylinder(5., 30., 16);
        let triangles = part.regions.drain(..).flat_map(|r| r.triangles).collect();
        part.regions.push(crate::internal_flow::Region {
            name: "part".into(),
            triangles,
        });
        std::fs::write(&stl, part.to_ascii()).unwrap();
        let case = dir.path().join("case");
        let profile = crate::of::GeometryProfile {
            input: stl,
            scale: 0.001,
            solidcraft: None,
            add_layers: false,
        };
        crate::of::create_case_with_setup(&case, false, Some(profile), None, &Default::default())
            .await
            .unwrap();
        let material = water(293.15);
        crate::materials::write_case(&case, &material).unwrap();
        let update = update_case(&case, &settings(None, &material)).unwrap();
        assert_eq!(update.changed, Vec::<String>::new());
        // A set initial velocity (#151) rewrites 0/U alone; the
        // mesh stays current.
        let moving = CaseSettings {
            initial: crate::initial::Initial {
                velocity: [0.3, 0.0, 0.0],
                pressure_pa: 0.0,
            },
            ..settings(None, &material)
        };
        let update = update_case(&case, &moving).unwrap();
        assert_eq!(update.changed, ["0/U"]);
        assert!(!update.mesh_changed);
        assert!(std::fs::read_to_string(case.join("0/U"))
            .unwrap()
            .contains("internalField uniform (0.3 0 0);"));
        update_case(&case, &settings(None, &material)).unwrap();
        let layers = CaseSettings {
            layers: true,
            ..settings(None, &material)
        };
        let update = update_case(&case, &layers).unwrap();
        assert_eq!(update.changed, ["system/snappyHexMeshDict"]);
        assert!(update.mesh_changed && !update.mesh_stale());
    }

    /// A face set to a wall (#182) rewrites the fields whose condition
    /// differs and the saved setup; the mesh stays current and solved
    /// results go stale. Back at Slip, the fields are as before.
    #[tokio::test]
    async fn a_changed_face_rewrites_its_fields_but_not_the_mesh() {
        use crate::domain::Face;
        use crate::internal_flow::Boundary;
        let dir = crate::test_dirs::tempdir().unwrap();
        let material = water(293.15);
        let case = dir.path().join("box");
        let mut setup = Setup::default();
        box_case(&case, Some(&setup)).await;
        mesh_and_results(&case);
        let u = || std::fs::read_to_string(case.join("0/U")).unwrap();
        let slip = u();
        setup.faces.set(Face::YMin, Boundary::Wall {});
        let update = update_case(&case, &settings(Some(&setup), &material)).unwrap();
        assert_eq!(
            update.changed,
            ["0/U", "0/nuTilda", "fluidcraft-domain.json"]
        );
        assert!(!update.mesh_stale() && update.results_stale());
        assert!(u().contains("yMin { type noSlip; }"), "{}", u());
        setup.faces.set(Face::YMin, Boundary::Slip {});
        update_case(&case, &settings(Some(&setup), &material)).unwrap();
        assert_eq!(u(), slip);
    }

    /// The generated box (no set size) takes the faces too (#182): the
    /// inlet moved to z-max is written there, and back at the default the
    /// fields are as before. Nothing else changes.
    #[tokio::test]
    async fn the_generated_box_takes_the_faces() {
        use crate::domain::{ExternalFaces, Face};
        use crate::internal_flow::Boundary;
        let dir = crate::test_dirs::tempdir().unwrap();
        let material = water(293.15);
        let case = dir.path().join("box");
        box_case(&case, None).await;
        let u = || std::fs::read_to_string(case.join("0/U")).unwrap();
        let before = u();
        let mut faces = ExternalFaces::default();
        faces.set(Face::XMin, Boundary::Slip {});
        faces.set(Face::ZMax, Boundary::velocity(0.5));
        let update = update_case(
            &case,
            &CaseSettings {
                faces,
                ..settings(None, &material)
            },
        )
        .unwrap();
        assert_eq!(update.changed, ["0/U", "0/nuTilda"]);
        assert!(
            u().contains("zMax { type fixedValue; value uniform (0 0 -0.5); }"),
            "{}",
            u()
        );
        assert!(u().contains("xMin { type slip; }"), "{}", u());
        update_case(&case, &settings(None, &material)).unwrap();
        assert_eq!(u(), before);
    }

    /// Run control written again from the document (#157 story 13) comes
    /// back with the command line's report: the warning naming the saved
    /// times when the save interval in seconds is not a whole number of
    /// time steps, and the saved times and their disk use. Nothing is
    /// reported without run control, or when nothing was written.
    #[tokio::test]
    async fn a_written_run_control_reports_its_saved_times() {
        use crate::run_control::{RunControl, SaveInterval};
        let dir = crate::test_dirs::tempdir().unwrap();
        let material = water(293.15);
        let case = dir.path().join("box");
        box_case(&case, None).await;
        let run = |save_interval| CaseSettings {
            solve: crate::solve_settings::SolveSettings {
                run_control: Some(RunControl {
                    time_step: 0.003,
                    stop_time: 0.1,
                    time_steps: None,
                    save_interval,
                }),
                ..Default::default()
            },
            ..settings(None, &material)
        };
        let uneven = update_case(&case, &run(SaveInterval::Seconds(0.01))).unwrap();
        assert_eq!(uneven.notes.len(), 2, "{:?}", uneven.notes);
        assert!(
            uneven.notes[0].starts_with(
                "Warning: the save interval (0.01 s) is not a whole number of time steps (0.003 s)"
            ),
            "{:?}",
            uneven.notes
        );
        assert!(
            uneven.notes[1].starts_with("Run control: 33 time steps"),
            "{:?}",
            uneven.notes
        );
        assert!(uneven.notes[1].contains("on disk"), "{:?}", uneven.notes);
        assert!(update_case(&case, &run(SaveInterval::Seconds(0.01)))
            .unwrap()
            .notes
            .is_empty());
        let even = update_case(&case, &run(SaveInterval::TimeSteps(3))).unwrap();
        assert_eq!(even.notes.len(), 1, "{:?}", even.notes);
        assert!(
            even.notes[0].starts_with("Run control:"),
            "{:?}",
            even.notes
        );
        assert!(update_case(&case, &settings(None, &material))
            .unwrap()
            .notes
            .is_empty());
    }

    #[tokio::test]
    async fn a_temperature_edit_rewrites_the_fluid_properties_only() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (case, setup) = internal_case(dir.path()).await;
        let before = std::fs::read_to_string(case.join("constant/transportProperties")).unwrap();
        let material = water(313.15);
        let update = update_case(&case, &settings(Some(&setup), &material)).unwrap();
        assert_eq!(
            update.changed,
            ["constant/transportProperties", "fluidcraft-material.json"]
        );
        assert!(!update.mesh_changed);
        let after = std::fs::read_to_string(case.join("constant/transportProperties")).unwrap();
        assert_ne!(before, after);
        let snapshot: serde_json::Value =
            serde_json::from_slice(&std::fs::read(case.join("fluidcraft-material.json")).unwrap())
                .unwrap();
        assert_eq!(snapshot["temperature_k"], 313.15);
    }

    #[tokio::test]
    async fn an_inlet_edit_rewrites_the_fields_and_run_length_but_not_the_mesh() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (case, mut setup) = internal_case(dir.path()).await;
        setup
            .internal
            .as_mut()
            .unwrap()
            .boundaries
            .insert("inlet".into(), Boundary::velocity(0.25));
        let material = water(293.15);
        let before = std::fs::read_to_string(case.join("0/U")).unwrap();
        let update = update_case(&case, &settings(Some(&setup), &material)).unwrap();
        assert_eq!(
            update.changed,
            ["system/controlDict", "0/U", "fluidcraft-domain.json"]
        );
        assert!(!update.mesh_changed);
        assert_ne!(std::fs::read_to_string(case.join("0/U")).unwrap(), before);
    }

    #[tokio::test]
    async fn a_cell_size_edit_keeps_the_mesh_and_results_and_says_they_are_stale() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (case, mut setup) = internal_case(dir.path()).await;
        // A meshed and solved case.
        std::fs::create_dir_all(case.join("constant/polyMesh")).unwrap();
        std::fs::write(case.join("constant/polyMesh/boundary"), "mesh").unwrap();
        std::fs::create_dir_all(case.join("0.5")).unwrap();
        std::fs::write(case.join("0.5/U"), "result").unwrap();
        setup.internal.as_mut().unwrap().cell_size = 0.0008;
        let material = water(293.15);
        let update = update_case(&case, &settings(Some(&setup), &material)).unwrap();
        assert!(update.changed.contains(&"system/blockMeshDict".to_string()));
        assert!(update.mesh_stale() && update.results_stale());
        assert_eq!(
            std::fs::read_to_string(case.join("constant/polyMesh/boundary")).unwrap(),
            "mesh"
        );
        assert_eq!(
            std::fs::read_to_string(case.join("0.5/U")).unwrap(),
            "result"
        );
    }

    #[tokio::test]
    async fn renamed_regions_replace_the_fluid_region() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (case, mut setup) = internal_case(dir.path()).await;
        let mut surface = cylinder(5., 30., 32);
        for region in &mut surface.regions {
            if region.name == "wall" {
                region.name = "pipe_wall".into();
            }
        }
        let renamed = dir.path().join("renamed.stl");
        std::fs::write(&renamed, surface.to_ascii()).unwrap();
        let flow = setup.internal.as_mut().unwrap();
        flow.boundaries.remove("wall");
        flow.boundaries
            .insert("pipe_wall".into(), Boundary::Wall {});
        let material = water(293.15);
        let update = update_case(
            &case,
            &CaseSettings {
                surface: Some((&renamed, 0.001)),
                ..settings(Some(&setup), &material)
            },
        )
        .unwrap();
        assert!(update.mesh_changed);
        let snappy = std::fs::read_to_string(case.join("system/snappyHexMeshDict")).unwrap();
        assert!(snappy.contains("pipe_wall"));
    }

    /// Temporary update files left anywhere in the case.
    fn leftovers(dir: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                found.extend(leftovers(&path));
            } else if name.ends_with(".fluidcraft-update") {
                found.push(path);
            }
        }
        found
    }

    #[tokio::test]
    async fn a_rename_failing_midway_says_what_was_already_replaced() {
        // Two files change; one rename fails (its target became a non-empty
        // folder). Whatever was replaced before it is named in the message.
        let mut any_replaced = false;
        for blocked in ["constant/transportProperties", "fluidcraft-material.json"] {
            let dir = crate::test_dirs::tempdir().unwrap();
            let (case, setup) = internal_case(dir.path()).await;
            update_case(&case, &settings(Some(&setup), &water(293.15))).unwrap();
            let other = if blocked == "fluidcraft-material.json" {
                "constant/transportProperties"
            } else {
                "fluidcraft-material.json"
            };
            let other_before = std::fs::read(case.join(other)).unwrap();
            let target = case.join(blocked);
            std::fs::remove_file(&target).unwrap();
            std::fs::create_dir(&target).unwrap();
            std::fs::write(target.join("keep"), "x").unwrap();
            let error = update_case(&case, &settings(Some(&setup), &water(313.15))).unwrap_err();
            let partial = error
                .downcast_ref::<PartialUpdate>()
                .expect("the update's state");
            let replaced = std::fs::read(case.join(other)).unwrap() != other_before;
            assert_eq!(
                partial.update.changed.contains(&other.to_string()),
                replaced,
                "{blocked}"
            );
            let message = format!("{error:#}");
            any_replaced |= replaced;
            if replaced {
                assert!(
                    message.contains(&format!("already replaced: {other}")),
                    "{message}"
                );
            }
            assert!(leftovers(&case).is_empty(), "{:?}", leftovers(&case));
        }
        assert!(
            any_replaced,
            "one order replaces a file before the failing one"
        );
    }

    #[tokio::test]
    async fn leftover_temporary_files_are_removed_by_the_next_update() {
        // A crash between writing and renaming leaves temporary files.
        let dir = crate::test_dirs::tempdir().unwrap();
        let (case, setup) = internal_case(dir.path()).await;
        for stray in [
            "constant/.transportProperties.fluidcraft-update",
            "system/.controlDict.fluidcraft-update",
        ] {
            std::fs::write(case.join(stray), "half written").unwrap();
        }
        update_case(&case, &settings(Some(&setup), &water(293.15))).unwrap();
        assert!(leftovers(&case).is_empty(), "{:?}", leftovers(&case));
    }

    #[tokio::test]
    async fn a_failed_update_changes_no_file() {
        // A temperature change rewrites two files; whichever one cannot be
        // written, the other must not have been replaced either.
        for blocked in ["constant/transportProperties", "fluidcraft-material.json"] {
            let dir = crate::test_dirs::tempdir().unwrap();
            let (case, setup) = internal_case(dir.path()).await;
            let material = water(293.15);
            update_case(&case, &settings(Some(&setup), &material)).unwrap();
            let read = |p: &str| std::fs::read(case.join(p)).unwrap();
            let before = (
                read("constant/transportProperties"),
                read("fluidcraft-material.json"),
            );
            let target = case.join(blocked);
            let name = target.file_name().unwrap().to_string_lossy().into_owned();
            // A folder where the temporary file would go: writing it fails.
            std::fs::create_dir(target.with_file_name(format!(".{name}.fluidcraft-update")))
                .unwrap();
            let warmer = water(313.15);
            let error = update_case(&case, &settings(Some(&setup), &warmer)).unwrap_err();
            assert_eq!(
                (
                    read("constant/transportProperties"),
                    read("fluidcraft-material.json")
                ),
                before,
                "{blocked} blocked: {error:#}"
            );
            let partial = error
                .downcast_ref::<PartialUpdate>()
                .expect("the update's state");
            assert!(partial.update.changed.is_empty(), "{:?}", partial.update);
            // The folder the test put in the way is the only thing left.
            assert!(leftovers(&case).is_empty(), "{:?}", leftovers(&case));
        }
    }

    #[tokio::test]
    async fn only_created_and_unlocked_cases_are_updated() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let material = water(293.15);
        let error = update_case(dir.path(), &settings(None, &material)).unwrap_err();
        assert!(error.to_string().contains("not been created"), "{error}");
        let (case, setup) = internal_case(dir.path()).await;
        let _held = crate::reports::RunLock::acquire(&case).unwrap();
        let changed = water(313.15);
        assert!(update_case(&case, &settings(Some(&setup), &changed)).is_err());
        drop(_held);
        // A flow type the case's files cannot give is refused, not guessed.
        let error = update_case(&case, &settings(None, &material)).unwrap_err();
        assert!(error.to_string().contains("Internal flow"), "{error}");
    }

    /// An External-flow case made from a source STL outside the case, of
    /// water, as the app creates it.
    async fn external_source_case(dir: &Path) -> (PathBuf, PathBuf) {
        let source = dir.join("part.stl");
        std::fs::write(
            &source,
            crate::internal_flow::fixtures::cylinder(5., 20., 16).to_ascii(),
        )
        .unwrap();
        let case = dir.join("case");
        let profile = crate::of::GeometryProfile {
            input: source.clone(),
            scale: 1.0,
            solidcraft: None,
            add_layers: false,
        };
        crate::of::create_case_with_setup(&case, false, Some(profile), None, &Default::default())
            .await
            .unwrap();
        crate::materials::write_case(&case, &water(293.15)).unwrap();
        (case, source)
    }

    /// #237: an External-flow case whose surface STL went missing is
    /// re-imported from its source model; the case files keep naming the
    /// surface and no plain-box dictionary is written.
    #[tokio::test]
    async fn a_missing_surface_is_reimported_from_its_source() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let material = water(293.15);
        let (case, source) = external_source_case(dir.path()).await;
        let surface = case.join("constant/geometry/part.stl");
        assert!(surface.is_file());
        std::fs::remove_file(&surface).unwrap();
        let update = update_case(
            &case,
            &CaseSettings {
                source: Some(SourceModel {
                    path: &source,
                    scale: 1.0,
                    solidcraft: None,
                }),
                ..settings(None, &material)
            },
        )
        .unwrap();
        // The surface is back under the name the case was created with, and
        // the dictionaries still mesh it: nothing fell back to the box.
        assert!(surface.is_file());
        let snappy = std::fs::read_to_string(case.join("system/snappyHexMeshDict")).unwrap();
        assert!(snappy.contains("part.stl"), "{snappy}");
        assert!(update.changed.is_empty(), "{:?}", update.changed);
    }

    /// #237: with the stored source gone too, the update refuses instead of
    /// meshing a plain box; the case files keep naming the missing surface.
    #[tokio::test]
    async fn a_missing_source_refuses_the_update() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let material = water(293.15);
        let (case, _source) = external_source_case(dir.path()).await;
        std::fs::remove_file(case.join("constant/geometry/part.stl")).unwrap();
        let gone = dir.path().join("gone.stl");
        let error = update_case(
            &case,
            &CaseSettings {
                source: Some(SourceModel {
                    path: &gone,
                    scale: 1.0,
                    solidcraft: None,
                }),
                ..settings(None, &material)
            },
        )
        .unwrap_err();
        let text = format!("{error:#}");
        assert!(
            text.contains("Import the geometry again in Geometry"),
            "{text}"
        );
        // Nothing was rewritten: the dictionaries still name the surface.
        let snappy = std::fs::read_to_string(case.join("system/snappyHexMeshDict")).unwrap();
        assert!(snappy.contains("part.stl"), "{snappy}");
    }

    /// #237: a STEP source whose converter cannot be found refuses the
    /// update instead of meshing a plain box.
    #[tokio::test]
    async fn a_step_source_without_a_converter_refuses() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let material = water(293.15);
        let (case, _source) = external_source_case(dir.path()).await;
        std::fs::remove_file(case.join("constant/geometry/part.stl")).unwrap();
        let step = dir.path().join("part.step");
        std::fs::write(&step, "ISO-10303-21;").unwrap();
        let error = update_case(
            &case,
            &CaseSettings {
                source: Some(SourceModel {
                    path: &step,
                    scale: 1.0,
                    solidcraft: Some(&dir.path().join("solidcraft-cli")),
                }),
                ..settings(None, &material)
            },
        )
        .unwrap_err();
        let text = format!("{error:#}");
        assert!(text.contains("solidcraft"), "{text}");
        assert!(text.contains("re-imported"), "{text}");
    }
}
