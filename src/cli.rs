//! Command-line interface for Fluidcraft.

use crate::error::FluidcraftError;
use crate::geometry;
use crate::of;
use anyhow::{Context, Result};
use clap::{Parser, Subcommand};

/// A CFD application with an OpenFOAM backend.
#[derive(Parser, Debug)]
#[command(name = "fluidcraft", version, about, long_about = None)]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Locate and validate the OpenFOAM installation.
    Check,

    /// Set up solver: install openfoam.org's pinned OpenFOAM on Ubuntu or
    /// Arch with one admin prompt (docs/adr/0018), or report whether it is
    /// needed.
    SetupSolver {
        /// How to get admin rights: the desktop's password prompt
        /// (pkexec), `sudo -n` (never asks; for headless runs), or none
        /// when already root. Default: none as root, else pkexec.
        #[arg(long, value_enum)]
        admin: Option<AdminArg>,
        /// Only report the solver's state; exit status 0 when it is ready.
        #[arg(long)]
        status: bool,
        /// The OpenFOAM etc/bashrc Preferences → OpenFOAM names, if any.
        #[arg(long)]
        bashrc: Option<std::path::PathBuf>,
    },

    /// Evaluate a custom sourced fluid table without creating a case.
    Fluid {
        #[arg(long, conflicts_with = "name", required_unless_present = "name")]
        definition: Option<std::path::PathBuf>,
        #[arg(
            long,
            conflicts_with = "definition",
            required_unless_present = "definition"
        )]
        name: Option<String>,
        #[arg(long)]
        temperature_k: f64,
    },

    /// Generate an OpenFOAM case directory for a given meshing profile.
    New {
        /// The External volume's size and its faces' Boundary conditions as
        /// JSON; otherwise the generated box with a Velocity inlet on x-min,
        /// a Pressure outlet on x-max and Slip/Symmetry on the other faces.
        /// `"fit": true`, without the box's corners, fluid point and cell
        /// size, fits the box around the --geometry model with the app's Fit
        /// to model (#17's clearances, its cell size and refinement region).
        /// `faces` gives any of the six faces (x-min, x-max, y-min, y-max,
        /// z-min, z-max) a condition of Internal flow's types, e.g.
        /// {"z-min":{"type":"wall"},"y-min":{"type":"velocity_inlet","speed":2}};
        /// faces left out keep the default. Pressures are static gage Pa
        /// (`pressure_pa`), written to 0/p as p/ρ with the fluid's density,
        /// or the default transport properties' without --fluid. The older
        /// `inlet_velocity` (x-min) and `outlet_pressure_pa` (x-max; or
        /// kinematic `outlet_pressure`, m²/s²) are still taken for a face
        /// `faces` leaves out.
        #[arg(long, value_parser = parse_domain)]
        domain: Option<Box<SetupJson>>,
        /// Internal flow (docs/adr/0002) as JSON: mesh the inside of the
        /// --geometry Fluid region STL; each named solid becomes a patch, e.g.
        /// {"cell_size":0.0005,"wall_layers":3,"boundaries":{"inlet":{"type":"velocity_inlet","speed":0.1},"outlet":{"type":"pressure_outlet","pressure_pa":0},"wall":{"type":"wall"}}}
        /// (`pressure_pa`: static gage Pa; an older kinematic `pressure`,
        /// m²/s², is still taken and written as given).
        #[arg(long, value_parser = parse_internal_flow, conflicts_with_all = ["domain", "layers"], requires = "geometry")]
        internal_flow: Option<Box<SetupJson>>,
        /// The window's External volume faces (#182) for the generated box,
        /// when its size is not set (with `--domain` they are the setup's).
        /// Not a command-line option: the command line gives faces in
        /// `--domain`.
        #[arg(skip)]
        faces: Option<Box<crate::domain::ExternalFaces>>,
        /// Initial conditions as JSON (#151), e.g.
        /// {"velocity":[0.1,0,0],"pressure_pa":0}: the fluid's starting
        /// velocity (m/s) and static gage pressure (Pa, written to 0/p as
        /// p/ρ like the outlet pressure). Default: at rest at 0 Pa.
        #[arg(long, value_parser = parse_initial)]
        initial: Option<Box<crate::initial::Initial>>,
        /// The Scenario's Solve settings as JSON (#157), e.g.
        /// {"advection":"first_order"}: `advection` is `second_order` (the
        /// default) or `first_order` (docs/adr/0026); `run_control` sets a
        /// transient run's time step, stop time, optional `time_steps` cap
        /// and `save_interval` (`{"seconds":…}` or `{"time_steps":…}`), in
        /// seconds (docs/solve-settings.md, #160). A key left out takes its
        /// default; an unknown key or value is refused.
        #[arg(long, value_parser = parse_solve_settings)]
        solve_settings: Option<Box<crate::solve_settings::SolveSettings>>,
        /// The Environment's absolute pressure in Pa (#150): an absolute
        /// boundary pressure is written less it. Default 101325.
        #[arg(long, value_parser = parse_environment_pressure)]
        environment_pressure_pa: Option<f64>,
        /// Output path for the new OpenFOAM case.
        path: std::path::PathBuf,
        /// Built-in fluid: a Default library id (data/fluids/library.json),
        /// such as water, dry_air or ethylene_glycol_50.
        #[arg(long, requires = "temperature_k", conflicts_with = "fluid_file")]
        fluid: Option<String>,
        /// Sourced JSON fluid definition (temperature required).
        #[arg(long, requires = "temperature_k")]
        fluid_file: Option<std::path::PathBuf>,
        #[arg(long)]
        temperature_k: Option<f64>,
        /// Recorded constant-property overrides, with reason, as JSON.
        #[arg(long)]
        fluid_overrides: Option<std::path::PathBuf>,
        /// The window's fluid, already evaluated from the study's Local copy
        /// at its Environment (not a command-line option).
        #[arg(skip)]
        material: Option<Box<crate::materials::Snapshot>>,
        /// Overwrite an existing case directory (refused by default).
        #[arg(long)]
        overwrite: bool,
        /// Import a STEP model and generate a meshing case around it.
        #[arg(long)]
        geometry: Option<std::path::PathBuf>,
        /// Unit scale for the imported STL (1.0 = as-is, 0.001 = mm -> m).
        #[arg(long, default_value_t = 1.0)]
        scale: f32,
        /// Add prism boundary-layer inflation layers.
        #[arg(long)]
        layers: bool,
        /// Path to the solidcraft-cli binary (else $FLUIDCRAFT_SOLIDCRAFT / PATH).
        #[arg(long)]
        solidcraft: Option<std::path::PathBuf>,
    },

    /// Run the meshing pipeline (blockMesh + snappyHexMesh).
    Mesh {
        /// Path to the OpenFOAM case directory.
        path: std::path::PathBuf,
    },

    /// Run a solver over an OpenFOAM case directory.
    Solve {
        /// Path to the OpenFOAM case directory.
        path: std::path::PathBuf,
        /// Solver executable (Foundation 14: foamRun uses controlDict solver).
        #[arg(long, default_value = "foamRun")]
        solver: String,
        /// Accelerator backend: `cpu` (default) or `gpu`.
        #[arg(long, value_parser = of::parse_backend, default_value = "cpu")]
        backend: of::Backend,
        /// Run in parallel across this many ranks (decomposePar + -parallel).
        /// A rank is one solver process working on its part of the mesh.
        /// The default, `auto`, is chosen for this computer and this case: no
        /// more than every physical core but one (so it stays responsive), and
        /// no more than the mesh can use efficiently — a small mesh gets fewer
        /// ranks. A number fixes the count; 1 runs serially (#289).
        #[arg(long, default_value = "auto", value_parser = parse_parallel)]
        parallel: ParallelSpec,
    },

    /// Inspect saved residuals without launching tools or modifying the case.
    Results {
        path: std::path::PathBuf,
        /// Read an existing solver log instead of the saved run report.
        #[arg(long)]
        log: Option<std::path::PathBuf>,
        /// Residual diagnostic threshold (not physical convergence).
        #[arg(long, default_value_t = 1e-5)]
        threshold: f64,
    },
    /// Print a one-shot read-only residual summary (not live job control).
    Monitor {
        path: std::path::PathBuf,
        #[arg(long)]
        log: Option<std::path::PathBuf>,
        #[arg(long, default_value_t = 1e-5)]
        threshold: f64,
    },

    /// Decompose a case and run a solver in parallel (MPI), then reconstruct.
    Parallel {
        /// Path to the OpenFOAM case directory.
        path: std::path::PathBuf,
        /// Solver executable (Foundation 14: foamRun uses controlDict solver).
        #[arg(long, default_value = "foamRun")]
        solver: String,
        /// Number of ranks (one selects serial execution).
        #[arg(long, default_value_t = 2)]
        ranks: usize,
        /// Convergence threshold for the verdict (default 1e-5).
        #[arg(long, default_value_t = 1e-5)]
        threshold: f64,
    },

    /// Import a STEP model into a triangulated surface (STL).
    Geometry {
        #[command(subcommand)]
        command: GeometryCommand,
    },

    /// Example cases (docs/examples.md).
    Example {
        #[command(subcommand)]
        command: ExampleCommand,
    },
}

#[derive(Subcommand, Debug)]
pub enum ExampleCommand {
    /// Build an example from its definition: import the Fluid region's STEP
    /// faces, create, mesh and solve the base run, set up the variants and
    /// write a document that opens at Results, with its reference check.
    Build {
        /// Example directory holding example.json and its STEP files.
        dir: std::path::PathBuf,
        /// New or empty output directory.
        #[arg(long)]
        out: std::path::PathBuf,
        /// Ranks for the base run (default: the definition's).
        #[arg(long)]
        ranks: Option<usize>,
        /// STEP converter (default: $FLUIDCRAFT_SOLIDCRAFT or solidcraft-cli on PATH).
        #[arg(long)]
        solidcraft: Option<std::path::PathBuf>,
        /// Record the reference check without failing on it (to establish new
        /// reference values).
        #[arg(long)]
        no_check: bool,
        /// Keep the working cases under OUT/work.
        #[arg(long)]
        keep_work: bool,
    },
    /// Pack a built example into its reproducible Example pack
    /// `<OUT>/<id>-<version>.tar.gz` and write its manifest `<id>-<version>.json`
    /// with the size and SHA-256 the app pins (docs/examples.md#example-packs).
    Pack {
        /// The built example (the `--out` of `example build`).
        built: std::path::PathBuf,
        /// Directory for the pack and its manifest.
        #[arg(long)]
        out: std::path::PathBuf,
        /// Pack version: the app version it is released with.
        #[arg(long, default_value = env!("CARGO_PKG_VERSION"))]
        version: String,
        /// Release download URL the manifest records, before `/v<version>/<file>`.
        #[arg(long, default_value = crate::example_pack::RELEASE_URL)]
        base_url: String,
        /// Also pin the pack in this catalogue (normally examples/catalogue.json).
        #[arg(long)]
        catalogue: Option<std::path::PathBuf>,
    },
}

#[derive(Subcommand, Debug)]
pub enum GeometryCommand {
    /// Convert a STEP file to a normalized ASCII STL via solidcraft.
    Convert {
        /// Input STEP file.
        input: std::path::PathBuf,
        /// Output STL file (normalized ASCII).
        #[arg(long, short)]
        out: std::path::PathBuf,
        /// Unit scale applied to vertices (1.0 = as-is, 0.001 = mm->m).
        #[arg(long, default_value_t = 1.0)]
        scale: f32,
        /// Path to the solidcraft-cli binary (else $FLUIDCRAFT_SOLIDCRAFT / PATH).
        #[arg(long)]
        solidcraft: Option<std::path::PathBuf>,
    },
    /// Split a STEP model into its faces: an ASCII STL with one solid per
    /// face, named with its body (`face_1_body_1`, `face_2_body_1`, …), in
    /// the model's units, for naming boundary regions. Prints each face's
    /// area, centre, planar normal and guessed name.
    Faces {
        /// Input STEP file.
        input: std::path::PathBuf,
        /// Output face-tagged ASCII STL.
        #[arg(long, short)]
        out: std::path::PathBuf,
        /// Path to the solidcraft-cli binary (else $FLUIDCRAFT_SOLIDCRAFT / PATH).
        #[arg(long)]
        solidcraft: Option<std::path::PathBuf>,
    },
}

/// A `--domain` or `--internal-flow` setup as given, read once the fluid
/// is known: an older kinematic outlet pressure (m²/s²) becomes Pa with
/// the density the case is written with, so 0/p gets the value given
/// (#171). The window hands over its setup in Pa ([`SetupJson::from`]).
#[derive(Clone, Debug, PartialEq)]
pub struct SetupJson(pub serde_json::Value);

impl From<&crate::domain::Setup> for SetupJson {
    fn from(setup: &crate::domain::Setup) -> Self {
        Self(serde_json::to_value(setup).expect("a setup is plain data"))
    }
}

impl SetupJson {
    /// How the External volume is sized: `"fit": true` fits it around the
    /// model once its size is known during case creation (#190).
    pub fn sizing(&self) -> crate::external_volume::Sizing {
        if self.0.get("fit") == Some(&serde_json::Value::Bool(true)) {
            crate::external_volume::Sizing::FitToModel
        } else {
            crate::external_volume::Sizing::Given
        }
    }
    /// The domain setup, older kinematic pressures converted with
    /// `density_kg_m3`. With `fit`, the box, its fluid point and its cell
    /// size are the default setup's until Fit replaces them.
    pub fn setup(&self, density_kg_m3: f64) -> Result<crate::domain::Setup> {
        let mut value = self.0.clone();
        if let Some(map) = value.as_object_mut() {
            if map.remove("fit") == Some(serde_json::Value::Bool(true)) {
                let placeholder = serde_json::to_value(crate::domain::Setup::default())?;
                for key in crate::external_volume::FIT_SETS {
                    map.insert(key.into(), placeholder[key].clone());
                }
            }
        }
        crate::pressure::migrate_setup(&mut value, density_kg_m3)?;
        Ok(serde_json::from_value(value)?)
    }
    /// The internal flow, older kinematic pressures converted with
    /// `density_kg_m3`.
    pub fn internal_flow(&self, density_kg_m3: f64) -> Result<crate::internal_flow::InternalFlow> {
        let mut value = self.0.clone();
        crate::pressure::migrate_internal_flow(&mut value, density_kg_m3);
        Ok(serde_json::from_value(value)?)
    }
}

/// Refuse JSON with a key given twice in one object: a JSON value keeps
/// only the last, which would silently drop a region's boundary.
fn unique_keys(text: &str) -> std::result::Result<(), String> {
    use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
    struct Unique;
    impl<'de> Deserialize<'de> for Unique {
        fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
            d.deserialize_any(Unique)
        }
    }
    impl<'de> Visitor<'de> for Unique {
        type Value = Unique;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("JSON")
        }
        fn visit_bool<E>(self, _: bool) -> std::result::Result<Unique, E> {
            Ok(Unique)
        }
        fn visit_i64<E>(self, _: i64) -> std::result::Result<Unique, E> {
            Ok(Unique)
        }
        fn visit_u64<E>(self, _: u64) -> std::result::Result<Unique, E> {
            Ok(Unique)
        }
        fn visit_f64<E>(self, _: f64) -> std::result::Result<Unique, E> {
            Ok(Unique)
        }
        fn visit_str<E>(self, _: &str) -> std::result::Result<Unique, E> {
            Ok(Unique)
        }
        fn visit_unit<E>(self) -> std::result::Result<Unique, E> {
            Ok(Unique)
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<Unique, A::Error> {
            while seq.next_element::<Unique>()?.is_some() {}
            Ok(Unique)
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<Unique, A::Error> {
            let mut keys = std::collections::BTreeSet::new();
            while let Some(key) = map.next_key::<String>()? {
                if !keys.insert(key.clone()) {
                    return Err(serde::de::Error::custom(format!(
                        "`{key}` is assigned twice"
                    )));
                }
                map.next_value::<Unique>()?;
            }
            Ok(Unique)
        }
    }
    serde_json::from_str::<Unique>(text)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn parse_domain(text: &str) -> std::result::Result<Box<SetupJson>, String> {
    unique_keys(text)?;
    let json = SetupJson(serde_json::from_str(text).map_err(|e| e.to_string())?);
    refuse_fit_with_what_it_sets(&json)?;
    // Checked now with the default density; read again once the fluid is known.
    let setup = json
        .setup(crate::pressure::DEFAULT_PROPERTIES_DENSITY)
        .map_err(|e| e.to_string())?;
    // Whether a model is given is checked once all of the command line is
    // read.
    (setup.validate_before_model(json.sizing(), true)).map_err(|e| e.to_string())?;
    Ok(Box::new(json))
}

/// Refuse `fit` (#190) that is not true or false, or given with a key Fit
/// sets from the model ([`crate::external_volume::FIT_SETS`]), naming both.
fn refuse_fit_with_what_it_sets(json: &SetupJson) -> std::result::Result<(), String> {
    match json.0.get("fit") {
        None | Some(serde_json::Value::Bool(false)) => return Ok(()),
        Some(serde_json::Value::Bool(true)) => {}
        Some(_) => return Err("`fit` must be true or false".into()),
    }
    let given: Vec<String> = (crate::external_volume::FIT_SETS.iter())
        .filter(|key| json.0.get(**key).is_some())
        .map(|key| format!("`{key}`"))
        .collect();
    let Some((last, rest)) = given.split_last() else {
        return Ok(());
    };
    let (named, verb) = if rest.is_empty() {
        (last.clone(), "is")
    } else {
        (format!("{} and {last}", rest.join(", ")), "are")
    };
    Err(format!(
        "{named} {verb} given with `fit`: Fit to model sets the External volume's extents, its retained fluid point and its cell size from the model. Leave out {named} to fit the box, or `fit` to give the box yourself"
    ))
}

fn parse_environment_pressure(text: &str) -> std::result::Result<f64, String> {
    let value: f64 = text.parse().map_err(|e| format!("{e}"))?;
    if value.is_finite() && value > 0.0 && value <= crate::material_library::MAX_PRESSURE_PA {
        Ok(value)
    } else {
        Err(format!(
            "the Environment pressure must be above 0 Pa and at most {:e} Pa",
            crate::material_library::MAX_PRESSURE_PA
        ))
    }
}

/// The `--parallel` value (#289/#290): `auto` picks the rank count for this
/// computer and this case when the solve starts, or a number fixes it.
#[derive(Clone, Debug, PartialEq)]
pub enum ParallelSpec {
    /// Resolve from the hardware and the case's domain size at solve time.
    Auto,
    /// An explicit rank count.
    Count(usize),
}

impl ParallelSpec {
    /// The rank count this spec resolves to for a case (#289/#290): an
    /// explicit count as given, or `auto` from this computer's hardware
    /// capped by the case's domain size. The `auto` resolution reads the
    /// case's mesh, so it is done once the case is known — at solve time,
    /// not at parse time.
    pub fn resolve(&self, case: &std::path::Path) -> usize {
        match self {
            ParallelSpec::Count(n) => *n,
            ParallelSpec::Auto => {
                let hardware = crate::hardware::auto_solver_cores();
                let cells = crate::hardware::case_cell_count(case);
                crate::hardware::auto_ranks_for(hardware, cells)
            }
        }
    }
}

/// The `--parallel` value (#289): `auto` for the rank count resolved at solve
/// time from this computer and the case's domain size ([`solve`]), or a
/// number. The count itself is checked by [`solve`].
fn parse_parallel(text: &str) -> std::result::Result<ParallelSpec, String> {
    if text == "auto" {
        Ok(ParallelSpec::Auto)
    } else {
        text.parse::<usize>()
            .map(ParallelSpec::Count)
            .map_err(|e| format!("the rank count must be a number or `auto`: {e}"))
    }
}

fn parse_initial(text: &str) -> std::result::Result<Box<crate::initial::Initial>, String> {
    unique_keys(text)?;
    let initial: crate::initial::Initial = serde_json::from_str(text).map_err(|e| e.to_string())?;
    initial.validate().map_err(|e| e.to_string())?;
    Ok(Box::new(initial))
}

fn parse_solve_settings(
    text: &str,
) -> std::result::Result<Box<crate::solve_settings::SolveSettings>, String> {
    unique_keys(text)?;
    let settings: crate::solve_settings::SolveSettings =
        serde_json::from_str(text).map_err(|e| format!("Solve settings: {e}"))?;
    settings.validate().map_err(|e| e.to_string())?;
    Ok(Box::new(settings))
}

fn parse_internal_flow(text: &str) -> std::result::Result<Box<SetupJson>, String> {
    unique_keys(text)?;
    let json = SetupJson(serde_json::from_str(text).map_err(|e| e.to_string())?);
    // Named rather than refused as an unknown key (#157 story 25).
    if json.0.get("outer_faces").is_some() {
        return Err(crate::domain::INTERNAL_FLOW_OUTER_FACES.to_owned());
    }
    if json.0.get("faces").is_some() {
        return Err(crate::domain::INTERNAL_FLOW_FACES.to_owned());
    }
    if json.0.get("fit").is_some() {
        return Err(crate::external_volume::FIT_INTERNAL_FLOW.to_owned());
    }
    let flow = json
        .internal_flow(crate::pressure::DEFAULT_PROPERTIES_DENSITY)
        .map_err(|e| e.to_string())?;
    flow.validate().map_err(|e| e.to_string())?;
    Ok(Box::new(json))
}

pub async fn run(args: Args) -> Result<()> {
    crate::cancellation::check()?;
    match args.command {
        Command::Check => check().await,
        Command::SetupSolver {
            admin,
            status,
            bashrc,
        } => setup_solver(admin, status, bashrc.as_deref()).await,
        Command::Fluid {
            definition,
            name,
            temperature_k,
        } => {
            let d: crate::materials::Definition = if let Some(file) = definition {
                serde_json::from_slice(&std::fs::read(file)?)?
            } else {
                crate::materials::builtin(name.as_deref().expect("clap requires fluid"))?
            };
            println!(
                "{}",
                serde_json::to_string_pretty(&d.evaluate(temperature_k, None)?)?
            );
            Ok(())
        }
        Command::New {
            domain,
            internal_flow,
            faces,
            initial,
            solve_settings,
            environment_pressure_pa,
            path,
            overwrite,
            geometry,
            scale,
            layers,
            solidcraft,
            fluid,
            fluid_file,
            temperature_k,
            fluid_overrides,
            material: evaluated,
        } => {
            // The default transport properties are air; internal-flow cases name their fluid.
            anyhow::ensure!(
                internal_flow.is_none()
                    || fluid.is_some()
                    || fluid_file.is_some()
                    || evaluated.is_some(),
                "Internal flow requires --fluid (or --fluid-file) with --temperature-k"
            );
            anyhow::ensure!(
                (domain.is_none() && internal_flow.is_none()) || !overwrite,
                "Explicit domain setup requires a fresh case"
            );
            // Fit to model (#190) sizes the box from the model.
            let sizing = domain.as_ref().map(|d| d.sizing());
            // Evaluate before case creation, so invalid material input cannot overwrite a case.
            anyhow::ensure!(
                fluid.is_some()
                    || fluid_file.is_some()
                    || (temperature_k.is_none() && fluid_overrides.is_none()),
                "temperature/overrides require a fluid selection"
            );
            anyhow::ensure!(
                evaluated.is_none() || (fluid.is_none() && fluid_file.is_none()),
                "an evaluated material excludes --fluid and --fluid-file"
            );
            let definition = if let Some(file) = fluid_file {
                Some(serde_json::from_slice::<crate::materials::Definition>(
                    &std::fs::read(file)?,
                )?)
            } else {
                fluid
                    .as_deref()
                    .map(crate::materials::builtin)
                    .transpose()?
            };
            let material = if let Some(snapshot) = evaluated {
                Some(*snapshot)
            } else if let Some(definition) = definition {
                let overrides = fluid_overrides
                    .map(|p| -> Result<crate::materials::Overrides> {
                        Ok(serde_json::from_slice(&std::fs::read(p)?)?)
                    })
                    .transpose()?;
                Some(
                    definition
                        .evaluate(temperature_k.expect("clap requires temperature"), overrides)?,
                )
            } else {
                None
            };
            // Outlet pressures are written as p/ρ with the density of the
            // fluid the case gets: the chosen one, else the default
            // transport properties' (#171). An older kinematic value given
            // here is converted with the same density, so it is written as
            // given.
            let density = material
                .as_ref()
                .map_or(crate::pressure::DEFAULT_PROPERTIES_DENSITY, |m| {
                    m.density_kg_m3
                });
            let domain = match (internal_flow, domain) {
                (Some(flow), _) => Some(crate::domain::Setup {
                    internal: Some(flow.internal_flow(density)?),
                    ..Default::default()
                }),
                (None, Some(domain)) => Some(domain.setup(density)?),
                (None, None) => None,
            };
            // Before anything is written; Fit's box and regions are
            // checked once it has sized the box.
            if let Some(setup) = &domain {
                let sizing = sizing.unwrap_or(crate::external_volume::Sizing::Given);
                setup.validate_before_model(sizing, geometry.is_some())?;
            }
            if geometry.is_some() {
                crate::geometry::validate_scale(scale)?;
            }
            crate::cancellation::check()?;
            std::fs::create_dir_all(&path)?;
            let mut lock = crate::reports::RunLock::acquire(&path)?;
            anyhow::ensure!(material.is_some() || !path.join("fluidcraft-material.json").exists(),
                "existing material snapshot requires explicit fluid selection when regenerating; use a fresh case for historical defaults");
            for filename in ["physicalProperties", "thermophysicalProperties"] {
                anyhow::ensure!(!path.join("constant").join(filename).exists(),
                    "existing higher-priority property dictionary conflicts with generated transport properties; use a fresh case");
            }
            let faces = faces.map(|f| *f).unwrap_or_default();
            // External flow's faces without an inflow or a pressure are
            // written; Solve is what they block (docs/adr/0010, #182).
            let incomplete = match &domain {
                Some(setup) if setup.internal.is_some() => None,
                Some(setup) => setup.faces.missing(),
                None => faces.missing(),
            };
            let result = new(
                path.clone(),
                overwrite,
                geometry.map(|input| of::GeometryProfile {
                    input,
                    scale,
                    add_layers: layers,
                    solidcraft,
                }),
                domain
                    .as_ref()
                    .map(|d| (d, sizing.unwrap_or(crate::external_volume::Sizing::Given))),
                &of::CaseOptions {
                    inputs: crate::initial::FieldInputs {
                        density_kg_m3: Some(density),
                        initial: initial.map(|i| *i).unwrap_or_default(),
                        environment_pressure_pa: environment_pressure_pa
                            .unwrap_or(crate::material_library::DEFAULT_PRESSURE_PA),
                    },
                    solve: solve_settings.map(|s| *s).unwrap_or_default(),
                    faces,
                },
            )
            .await;
            lock.retain_on_uncertain_cleanup(&result);
            result?;
            if let Some(why) = incomplete {
                println!("{why} The case is written and can be meshed; Solve needs it.");
            }
            crate::cancellation::check()?;
            if let Some(snapshot) = material {
                crate::materials::write_case(&path, &snapshot)?;
            }
            Ok(())
        }
        Command::Mesh { path } => mesh(path).await,
        Command::Solve {
            path,
            solver,
            backend,
            parallel,
        } => solve(path, &solver, backend, parallel).await,
        Command::Results {
            path,
            log,
            threshold,
        }
        | Command::Monitor {
            path,
            log,
            threshold,
        } => results(path, log, threshold),
        Command::Parallel {
            path,
            solver,
            ranks,
            threshold,
        } => parallel(path, &solver, ranks, threshold).await,
        Command::Geometry { command } => geometry(command).await,
        Command::Example {
            command:
                ExampleCommand::Pack {
                    built,
                    out,
                    version,
                    base_url,
                    catalogue,
                },
        } => {
            let written = crate::example_pack::write_pack(&built, &out, &version, &base_url)?;
            if let Some(path) = catalogue {
                let mut pinned = crate::example_pack::Catalogue::parse(
                    &std::fs::read_to_string(&path)
                        .map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?,
                )?;
                pinned.upsert(written.entry.clone());
                std::fs::write(&path, pinned.to_json())?;
            }
            let e = &written.entry;
            println!(
                "{}\n  {} bytes\n  sha256 {}\n  url {}\n  manifest {}",
                written.archive.display(),
                e.size,
                e.sha256,
                e.url,
                written.manifest.display()
            );
            Ok(())
        }
        Command::Example {
            command:
                ExampleCommand::Build {
                    dir,
                    out,
                    ranks,
                    solidcraft,
                    no_check,
                    keep_work,
                },
        } => {
            let report = crate::example::build(
                &dir,
                &out,
                &crate::example::BuildOptions {
                    ranks,
                    solidcraft,
                    no_check,
                    keep_work,
                },
            )
            .await?;
            let m = report.measured;
            println!(
                "Example `{}`: {} cells, {} rank(s), t = {} s\n  pressure drop {:.5e} m²/s²\n  outlet mean velocity {:.5e} m/s\n  midplane max |U| {:.5e} m/s\n  change over the last half flow-through {:.3} %",
                report.id,
                report.cells,
                report.ranks,
                report.end_time,
                m.pressure_drop,
                m.outlet_mean_velocity,
                m.midplane_max_speed,
                100. * report.steady_change
            );
            if report.failures.is_empty() {
                println!("REFERENCE CHECK PASSED");
            } else {
                println!(
                    "REFERENCE CHECK NOT MET (--no-check):\n  {}",
                    report.failures.join("\n  ")
                );
            }
            Ok(())
        }
    }
}

/// Verify OpenFOAM is available and report the version.
/// `setup-solver --admin`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum AdminArg {
    Pkexec,
    Sudo,
    None,
}

async fn setup_solver(
    admin: Option<AdminArg>,
    status_only: bool,
    bashrc: Option<&std::path::Path>,
) -> Result<()> {
    use crate::solver_setup::{self, Elevation, Host, Solver};
    let elevation = match admin {
        Some(AdminArg::Pkexec) => Elevation::Pkexec,
        Some(AdminArg::Sudo) => Elevation::Sudo,
        Some(AdminArg::None) => Elevation::AlreadyRoot,
        None => Elevation::for_this_process(),
    };
    let host = solver_setup::System { elevation };
    if status_only {
        let install = crate::launch::select_for_host(bashrc);
        let state = solver_setup::status(&install, || host.installed_pack());
        println!("{}", install.describe());
        return match state {
            Solver::Ready => {
                println!("The solver is ready.");
                Ok(())
            }
            Solver::Missing => anyhow::bail!("No supported OpenFOAM found: run fluidcraft setup-solver."),
            Solver::Unsupported(text) => anyhow::bail!("{text}"),
            Solver::Outdated { installed } => anyhow::bail!(
                "OpenFOAM 14 pack {installed} is installed; this Fluidcraft is tested with pack {}. Run fluidcraft setup-solver to upgrade it.",
                solver_setup::PACK
            ),
        };
    }
    let sink = crate::progress::Sink::default();
    let printer = {
        let sink = sink.clone();
        tokio::spawn(async move {
            let (mut step, mut line) = (None, None);
            loop {
                let progress = sink.lock().map(|p| p.clone()).unwrap_or_default();
                if progress.step != step {
                    step = progress.step.clone();
                    if let Some(step) = &step {
                        eprintln!("==> {step}");
                    }
                }
                let last = progress.tail.back().cloned();
                if last.is_some() && last != line {
                    line = last;
                    eprintln!("    {}", line.as_deref().unwrap_or_default());
                }
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
        })
    };
    let outcome = crate::progress::with_sink(sink, solver_setup::run(&host)).await;
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    printer.abort();
    setup_result(outcome?)
}

/// Exit status of a run that may pass when tried again later: a download
/// failed (`EX_TEMPFAIL` in sysexits.h). Every other failure exits with 1.
pub const EXIT_TRY_AGAIN: u8 = 75;

/// A failure that may pass when tried again later ([`EXIT_TRY_AGAIN`]).
#[derive(Debug)]
pub struct TryAgain(pub String);

impl std::fmt::Display for TryAgain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for TryAgain {}

/// The process exit status for `error`.
pub fn exit_code(error: &anyhow::Error) -> u8 {
    if error.chain().any(|e| e.is::<TryAgain>()) {
        EXIT_TRY_AGAIN
    } else {
        1
    }
}

/// Set up solver's outcome as the command's result: its sentences, printed
/// on success, else the error; a failed download is [`TryAgain`].
fn setup_result(outcome: crate::solver_setup::Outcome) -> Result<()> {
    let mut text = outcome.headline();
    for more in [
        outcome.explanation(),
        outcome.detail().map(|d| format!("Details: {d}")),
    ]
    .into_iter()
    .flatten()
    {
        text.push(' ');
        text.push_str(&more);
    }
    match outcome {
        crate::solver_setup::Outcome::Installed => {
            println!("{text}");
            Ok(())
        }
        outcome if outcome.download_failed() => Err(TryAgain(text).into()),
        _ => anyhow::bail!("{text}"),
    }
}

async fn check() -> Result<()> {
    let version = of::openfoam_version().await.map_err(|e| {
        if matches!(
            e.downcast_ref::<FluidcraftError>(),
            Some(FluidcraftError::OpenfoamMissing)
        ) {
            e.context("OpenFOAM not found. Install it, then re-run fluidcraft check.")
        } else {
            e
        }
    })?;
    println!("OpenFOAM found: {version}");
    Ok(())
}

async fn new(
    path: std::path::PathBuf,
    overwrite: bool,
    geometry: Option<of::GeometryProfile>,
    // The explicit setup, if any, and how its External volume is sized.
    domain: Option<(&crate::domain::Setup, crate::external_volume::Sizing)>,
    // The density pressures are written with, the initial conditions, the
    // Scenario's Solve settings and the baseline box's side groups.
    options: &of::CaseOptions,
) -> Result<()> {
    use crate::external_volume::Sizing;
    match (geometry, domain) {
        (Some(profile), Some((setup, Sizing::FitToModel))) => {
            let geometry_path = profile.input.display().to_string();
            let fitted = of::create_case_fitted_to_model(&path, profile, setup, options).await?;
            println!(
                "Created OpenFOAM case with geometry {} at {}",
                geometry_path,
                path.display()
            );
            let metres = crate::units::Unit::Metre;
            println!(
                "{}",
                crate::external_volume::fitted_text(&fitted.setup, metres)
            );
            // The cells near the model, as the app warns of them: a
            // warning, never a refusal.
            if let Some(warning) = fitted.warning {
                eprintln!("{warning}");
            }
        }
        (None, Some((_, Sizing::FitToModel))) => {
            anyhow::bail!(crate::external_volume::FIT_NEEDS_MODEL)
        }
        (geometry, domain) => {
            let domain = domain.map(|(setup, _)| setup);
            let geometry_path = geometry.as_ref().map(|p| p.input.display().to_string());
            of::create_case_with_setup(&path, overwrite, geometry, domain, options).await?;
            match geometry_path {
                Some(geometry_path) => println!(
                    "Created OpenFOAM case with geometry {} at {}",
                    geometry_path,
                    path.display()
                ),
                None => println!("Created OpenFOAM case at {}", path.display()),
            }
        }
    }
    // Run control (#160): the saved times and their disk use.
    if let Some(run) = &options.solve.run_control {
        for line in run.report(&path) {
            println!("{line}");
        }
    }
    Ok(())
}

async fn mesh(path: std::path::PathBuf) -> Result<()> {
    let mut lock = crate::reports::RunLock::acquire(&path)?;
    let result = of::mesh(&path).await;
    lock.retain_on_uncertain_cleanup(&result);
    result?;
    println!("Meshing complete for {}", path.display());
    Ok(())
}

async fn solve(
    path: std::path::PathBuf,
    solver: &str,
    backend: of::Backend,
    parallel: ParallelSpec,
) -> Result<()> {
    // `auto` is resolved here, once the case is known: the hardware default,
    // capped by the domain size so a small mesh does not pay parallel overhead
    // it cannot recover (#290). An explicit count is used as given.
    if let ParallelSpec::Count(n) = &parallel {
        anyhow::ensure!(*n >= 1, "parallel rank count must be at least one");
    }
    let ranks = parallel.resolve(&path);
    let solver = of::solver_for_backend(solver, backend);
    warn_of_short_clearances(&path);
    crate::reports::execute(&path, &solver, ranks).await?;
    println!(
        "Solve complete for {} (backend={}, ranks={})",
        path.display(),
        match backend {
            of::Backend::Cpu => "cpu",
            of::Backend::Gpu => "gpu",
        },
        ranks
    );
    Ok(())
}

/// Print on stderr, before a run, the app's Solve warnings for each side of
/// the case's External volume closer to the model than #17 asks (#191).
/// The run goes on whatever this finds, or fails to read.
fn warn_of_short_clearances(case: &std::path::Path) {
    for warning in crate::external_volume::case_warnings(case) {
        eprintln!("{warning}");
    }
}

/// Inspect an existing report or explicitly selected log; never execute a tool.
fn results(
    path: std::path::PathBuf,
    log: Option<std::path::PathBuf>,
    threshold: f64,
) -> Result<()> {
    crate::reports::validate_threshold(threshold)?;
    let run = crate::reports::inspect(&path, log.as_deref())?;
    print_residual_report(&path, "saved output", &run, threshold);
    anyhow::ensure!(
        run.converged(threshold),
        "RESIDUAL CHECK FAILED: not all recorded residuals meet the threshold"
    );
    println!("RESIDUAL CHECK PASSED (not physical convergence or accuracy)");
    Ok(())
}

/// Run a solver in parallel and report the convergence verdict.
async fn parallel(
    path: std::path::PathBuf,
    solver: &str,
    ranks: usize,
    threshold: f64,
) -> Result<()> {
    crate::reports::validate_threshold(threshold)?;
    warn_of_short_clearances(&path);
    let run = crate::reports::execute(&path, solver, ranks).await?;
    print_residual_report(&path, solver, &run, threshold);
    if run.converged(threshold) {
        // #295: a single-rank run says "1 rank", not "1 ranks".
        let count = match ranks {
            1 => "1 rank".to_owned(),
            n => format!("{n} ranks"),
        };
        println!("RESIDUAL CHECK PASSED: max final residual <= {threshold:e} ({count})");
        Ok(())
    } else {
        Err(anyhow::anyhow!(
            "RESIDUAL CHECK FAILED: parallel run did not reach threshold {threshold:e}"
        ))
    }
}

/// Print a human-readable residual report for a solved case.
fn print_residual_report(
    path: &std::path::Path,
    solver: &str,
    run: &of::RunResult,
    threshold: f64,
) {
    println!("Residual report for {} (solver={})", path.display(), solver);
    if let Some(max) = run.max_final_residual() {
        println!("  max final residual: {max:e}");
    } else {
        println!("  max final residual: (none parsed)");
    }
    for entry in &run.residuals {
        println!(
            "  {:<12} initial={:?} final={:?}",
            entry.field,
            entry.initial_residual.map(|v| format!("{v:e}")),
            entry.final_residual.map(|v| format!("{v:e}")),
        );
    }
    println!(
        "  all-recorded-residuals-below@{threshold:e}: {}",
        run.converged(threshold)
    );
}

/// Run a geometry subcommand.
async fn geometry(command: GeometryCommand) -> Result<()> {
    match command {
        GeometryCommand::Convert {
            input,
            out,
            scale,
            solidcraft,
        } => {
            let bin = geometry::locate_solidcraft(solidcraft.as_deref())?;
            geometry::step_to_stl(&input, &out, &bin, scale).await?;
            let mesh = geometry::read_stl(&out)?;
            println!(
                "Converted {} -> {} ({} triangles, scale {})",
                input.display(),
                out.display(),
                mesh.triangles.len(),
                scale
            );
            Ok(())
        }
        GeometryCommand::Faces {
            input,
            out,
            solidcraft,
        } => {
            let bin = geometry::locate_solidcraft(solidcraft.as_deref())?;
            // Each face's name says its body too (#39), so bodies that
            // touch stay apart in the preview.
            let (faces, bodies) =
                crate::step_faces::step_to_faces_with_bodies(&input, &bin).await?;
            let tagged = crate::step_faces::tagged_surface_with_bodies(&faces, &bodies);
            std::fs::write(&out, tagged.to_ascii())
                .with_context(|| format!("writing {}", out.display()))?;
            let names = crate::step_faces::guess_names(&faces);
            println!("{} faces -> {}", faces.len(), out.display());
            for (i, (face, name)) in faces.iter().zip(&names).enumerate() {
                let s = face.summary();
                let c = s.centroid;
                let normal = s.normal.map_or("curved".to_string(), |n| {
                    format!("planar, normal ({:.3}, {:.3}, {:.3})", n[0], n[1], n[2])
                });
                println!(
                    "  face_{}: area {:.4}, centre ({:.4}, {:.4}, {:.4}), {normal}; guess {name}",
                    i + 1,
                    s.area,
                    c[0],
                    c[1],
                    c[2]
                );
            }
            Ok(())
        }
    }
}

/// `fluidcraft geometry faces` (#39, #163): a model of two touching solids
/// is written with every face, each named with its body.
#[cfg(all(test, unix))]
mod geometry_faces_tests {
    use super::*;

    #[tokio::test]
    async fn faces_of_a_two_body_model_name_their_bodies() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let fake = crate::step_faces::tests::fake_converter(
            dir.path(),
            &crate::step_faces::tests::two_touching_bodies(),
        );
        let input = dir.path().join("two.step");
        std::fs::write(&input, b"ISO-10303-21;").unwrap();
        let out = dir.path().join("faces.stl");
        geometry(GeometryCommand::Faces {
            input,
            out: out.clone(),
            solidcraft: Some(fake),
        })
        .await
        .unwrap();
        let surface = crate::internal_flow::FluidRegion::read(&out).unwrap();
        let names = surface.region_names();
        assert_eq!(names.len(), 12);
        assert_eq!(names[0], "face_1_body_1");
        assert_eq!(names[6], "face_7_body_2");
        assert_eq!(
            crate::step_faces::bodies_from_names(&surface),
            Some([[0; 6], [1; 6]].concat())
        );
    }
}

#[cfg(test)]
mod internal_flow_tests {
    use super::*;

    #[tokio::test]
    async fn internal_flow_requires_a_fluid_and_creates_nothing_without_one() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let stl = dir.path().join("fluid.stl");
        std::fs::write(
            &stl,
            crate::internal_flow::fixtures::cylinder(5., 30., 32).to_ascii(),
        )
        .unwrap();
        let case = dir.path().join("case");
        let flow = r#"{"cell_size":0.001,"wall_layers":3,"boundaries":{"inlet":{"type":"velocity_inlet","speed":0.1},"outlet":{"type":"pressure_outlet","pressure":0},"wall":{"type":"wall"}}}"#;
        let args = |fluid: bool| {
            let mut argv = vec![
                "fluidcraft".to_string(),
                "new".into(),
                case.display().to_string(),
                "--geometry".into(),
                stl.display().to_string(),
                "--scale".into(),
                "0.001".into(),
                "--internal-flow".into(),
                flow.into(),
            ];
            if fluid {
                argv.extend(["--fluid", "water", "--temperature-k", "293.15"].map(String::from));
            }
            Args::try_parse_from(argv).unwrap()
        };
        let error = format!("{:#}", run(args(false)).await.unwrap_err());
        assert!(error.contains("--fluid"), "{error}");
        assert!(!case.exists());
        run(args(true)).await.unwrap();
        assert!(case.join("fluidcraft-material.json").exists());
        let duplicate = flow.replace(
            r#""wall":{"type":"wall"}"#,
            r#""wall":{"type":"wall"},"wall":{"type":"wall"}"#,
        );
        let error = Args::try_parse_from([
            "fluidcraft",
            "new",
            "other",
            "--geometry",
            "fluid.stl",
            "--internal-flow",
            &duplicate,
        ])
        .unwrap_err()
        .to_string();
        assert!(error.contains("assigned twice"), "{error}");
    }

    /// #151: `--initial` takes the fluid's starting velocity and gage
    /// pressure; unknown or repeated keys are refused.
    #[test]
    fn initial_conditions_are_read_strictly() {
        let initial = super::parse_initial(r#"{"velocity":[0.1,0,0],"pressure_pa":5}"#).unwrap();
        assert_eq!(initial.velocity, [0.1, 0.0, 0.0]);
        assert_eq!(initial.pressure_pa, 5.0);
        assert!(super::parse_initial(r#"{"temperature":300}"#).is_err());
        let error = super::parse_initial(r#"{"pressure_pa":1,"pressure_pa":2}"#).unwrap_err();
        assert!(error.contains("assigned twice"), "{error}");
        assert!(super::parse_initial(r#"{"velocity":[1e999,0,0]}"#).is_err());
    }

    /// #171: `outlet_pressure_pa` is a static gage pressure written as p/ρ
    /// with the fluid's density; an older kinematic `outlet_pressure` keeps
    /// its meaning and is written as given.
    #[tokio::test]
    async fn outlet_pressure_in_pa_is_written_with_the_fluids_density() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let rho = crate::materials::builtin("water")
            .unwrap()
            .evaluate(293.15, None)
            .unwrap()
            .density_kg_m3;
        let box_setup = |pressure: &str| {
            format!(
                r#"{{"envelope_min":[0,0,0],"envelope_max":[1,1,1],"fluid_point":[0.05,0.05,0.05],"cell_size":0.1,"inlet_velocity":[0.25,0,0],{pressure}}}"#
            )
        };
        let written = |case: &std::path::Path| -> f64 {
            let p = std::fs::read_to_string(case.join("0/p")).unwrap();
            let line = p.lines().find(|l| l.starts_with("xMax")).unwrap();
            let value = line.split("uniform ").nth(1).unwrap();
            value.trim_end_matches("; }").parse().unwrap()
        };
        let new_case = |name: &str, domain: String, fluid: bool| {
            let case = dir.path().join(name);
            let mut argv = vec![
                "fluidcraft".to_string(),
                "new".into(),
                case.display().to_string(),
                "--domain".into(),
                domain,
            ];
            if fluid {
                argv.extend(["--fluid", "water", "--temperature-k", "293.15"].map(String::from));
            }
            (case, Args::try_parse_from(argv).unwrap())
        };
        // In Pa, with water: 998.2 Pa is about 1 m²/s².
        let (case, args) = new_case("pa", box_setup(r#""outlet_pressure_pa":998.2"#), true);
        run(args).await.unwrap();
        assert!((written(&case) - 998.2 / rho).abs() < 1e-12);
        // The older kinematic value, with and without a fluid: as given.
        for (name, fluid) in [("old-water", true), ("old-default", false)] {
            let (case, args) = new_case(name, box_setup(r#""outlet_pressure":2.0"#), fluid);
            run(args).await.unwrap();
            assert!((written(&case) - 2.0).abs() <= 2.0 * 1e-12, "{name}");
            // The case's setup holds it in Pa, with that density.
            let saved: serde_json::Value = serde_json::from_slice(
                &std::fs::read(case.join("fluidcraft-domain.json")).unwrap(),
            )
            .unwrap();
            let density = if fluid {
                rho
            } else {
                crate::pressure::DEFAULT_PROPERTIES_DENSITY
            };
            assert_eq!(
                saved["faces"]["x-max"]["pressure_pa"],
                serde_json::json!(2.0 * density)
            );
            assert!(saved.get("outlet_pressure").is_none(), "{saved}");
        }
        // A key given twice is refused, not silently taken last.
        let twice = box_setup(r#""outlet_pressure_pa":1,"outlet_pressure_pa":2"#);
        let error = Args::try_parse_from(["fluidcraft", "new", "x", "--domain", &twice])
            .unwrap_err()
            .to_string();
        assert!(error.contains("assigned twice"), "{error}");
        // An older pressure that is not a number, or given with one in Pa, is
        // refused rather than dropped.
        for given in [
            r#""outlet_pressure":"2""#,
            r#""outlet_pressure":2.0,"outlet_pressure_pa":5.0"#,
        ] {
            let setup = box_setup(given);
            let error = Args::try_parse_from(["fluidcraft", "new", "x", "--domain", &setup])
                .unwrap_err()
                .to_string();
            assert!(error.contains("outlet pressure"), "{given}: {error}");
        }
    }

    /// `new --domain` takes refinement regions (#130): the case is meshed
    /// finer inside them and keeps them; a mistyped or impossible region is
    /// refused when the command line is read, before anything is written.
    #[tokio::test]
    async fn domain_refinement_regions_reach_the_case() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let domain = |regions: &str| {
            format!(
                r#"{{"envelope_min":[0,0,0],"envelope_max":[0.08,0.04,0.03],"fluid_point":[0.002,0.002,0.002],"cell_size":0.0016,"inlet_velocity":[1,0,0],"refinement_regions":[{regions}]}}"#
            )
        };
        let wake = r#"{"name":"wake","shape":"box","min":[0.02,0.01,0.0],"max":[0.07,0.03,0.02],"cell_size":0.0004}"#;
        let case = dir.path().join("case");
        let args = Args::try_parse_from([
            "fluidcraft",
            "new",
            &case.display().to_string(),
            "--domain",
            &domain(wake),
        ])
        .unwrap();
        run(args).await.unwrap();
        let dict = std::fs::read_to_string(case.join("system/snappyHexMeshDict")).unwrap();
        let dict = dict.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            dict.contains("region_wake { mode inside; level 2; }"),
            "{dict}"
        );
        let saved: serde_json::Value =
            serde_json::from_slice(&std::fs::read(case.join("fluidcraft-domain.json")).unwrap())
                .unwrap();
        assert_eq!(
            saved["refinement_regions"],
            serde_json::from_str::<serde_json::Value>(&format!("[{wake}]")).unwrap()
        );
        for (region, says) in [
            (wake.replace("cell_size", "cellsize"), "unknown field"),
            (
                wake.replace("0.0004", "0.002"),
                "smaller than the base cell size",
            ),
            (
                wake.replace("[0.02,0.01,0.0]", "[0.1,0.01,0.0]")
                    .replace("[0.07,", "[0.2,"),
                "outside the External volume",
            ),
            (wake.replace("\"wake\"", "\"wake; }\""), "only letters"),
            (format!("{wake},{wake}"), "unique"),
        ] {
            let error =
                Args::try_parse_from(["fluidcraft", "new", "x", "--domain", &domain(&region)])
                    .unwrap_err()
                    .to_string();
            assert!(error.contains(says), "{region}: {error}");
        }
    }

    /// The window hands over its fluid already evaluated at the Environment
    /// (outside the data: at the nearest end); the case keeps both
    /// temperatures, and --fluid cannot be given with it.
    #[tokio::test]
    async fn an_evaluated_material_is_written_as_given() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let case = dir.path().join("case");
        let snapshot = crate::materials::builtin("water")
            .unwrap()
            .evaluate_clamped(400.0)
            .unwrap();
        let command = |fluid: Option<String>, path: std::path::PathBuf| Command::New {
            domain: None,
            internal_flow: None,
            faces: None,
            initial: None,
            solve_settings: None,
            environment_pressure_pa: None,
            path,
            fluid: fluid.clone(),
            fluid_file: None,
            temperature_k: fluid.map(|_| 293.15),
            fluid_overrides: None,
            material: Some(Box::new(snapshot.clone())),
            overwrite: false,
            geometry: None,
            scale: 1.0,
            layers: false,
            solidcraft: None,
        };
        let other = dir.path().join("other");
        let error = run(Args {
            command: command(Some("water".into()), other.clone()),
        })
        .await
        .unwrap_err();
        assert!(
            format!("{error:#}").contains("excludes --fluid"),
            "{error:#}"
        );
        assert!(!other.exists());
        run(Args {
            command: command(None, case.clone()),
        })
        .await
        .unwrap();
        let written: serde_json::Value =
            serde_json::from_slice(&std::fs::read(case.join("fluidcraft-material.json")).unwrap())
                .unwrap();
        assert_eq!(written["temperature_k"], 368.15);
        assert_eq!(written["environment_temperature_k"], 400.0);
        assert_eq!(written["density_kg_m3"], snapshot.density_kg_m3);
    }

    /// A refused Environment pressure says the accepted range, not only
    /// its lower end.
    #[test]
    fn the_environment_pressure_error_states_its_range() {
        assert_eq!(parse_environment_pressure("101325"), Ok(101325.0));
        for text in ["0", "-5", "2e9", "inf"] {
            assert_eq!(
                parse_environment_pressure(text),
                Err("the Environment pressure must be above 0 Pa and at most 1e9 Pa".into()),
                "{text}"
            );
        }
    }
}

/// The Scenario's Solve settings on the command line (#158): `new
/// --solve-settings` JSON reaches the written case.
#[cfg(test)]
mod solve_settings_tests {
    use super::*;

    /// `new` with `args` after the case path; the case's `system/fvSchemes`.
    async fn schemes(args: &[&str]) -> String {
        let dir = crate::test_dirs::tempdir().unwrap();
        let case = dir.path().join("case");
        let case_arg = case.display().to_string();
        let all = ["fluidcraft", "new", case_arg.as_str()]
            .into_iter()
            .chain(args.iter().copied());
        run(Args::try_parse_from(all).unwrap()).await.unwrap();
        std::fs::read_to_string(case.join("system/fvSchemes")).unwrap()
    }

    const SECOND_ORDER: &str = "    div(phi,U)      Gauss linearUpwind grad(U);\n";

    /// With nothing set, velocity is carried with second-order advection
    /// (docs/adr/0026); never in its bounded form, as every run is transient.
    #[tokio::test]
    async fn with_nothing_set_velocity_is_second_order() {
        let written = schemes(&[]).await;
        assert!(written.contains(SECOND_ORDER), "{written}");
        assert!(!written.contains("upwind;"), "{written}");
        assert!(!written.contains("bounded"), "{written}");
    }

    /// First order must be chosen; it writes the upwind scheme velocity had
    /// before #158, with or without an explicit domain.
    #[tokio::test]
    async fn first_order_writes_upwind_for_velocity() {
        const FIRST: &str = r#"{"advection":"first_order"}"#;
        const UPWIND: &str = "    div(phi,U)      Gauss upwind;\n";
        let domain = r#"{"envelope_min":[0,0,0],"envelope_max":[1,1,1],"fluid_point":[0.05,0.05,0.05],"cell_size":0.1,"inlet_velocity":[0.25,0,0]}"#;
        for args in [
            vec!["--solve-settings", FIRST],
            vec!["--domain", domain, "--solve-settings", FIRST],
        ] {
            let written = schemes(&args).await;
            assert!(written.contains(UPWIND), "{args:?}: {written}");
            assert!(!written.contains("linearUpwind"), "{args:?}: {written}");
        }
        let second = schemes(&["--solve-settings", r#"{"advection":"second_order"}"#]).await;
        assert!(second.contains(SECOND_ORDER), "{second}");
    }

    /// Internal flow with k-omega SST: advection sets velocity's scheme
    /// only; k and omega keep the schemes they had before #158.
    #[tokio::test]
    async fn turbulence_keeps_its_schemes_whatever_the_advection() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let stl = dir.path().join("fluid.stl");
        std::fs::write(
            &stl,
            crate::internal_flow::fixtures::cylinder(5., 30., 32).to_ascii(),
        )
        .unwrap();
        let stl = stl.display().to_string();
        let flow = r#"{"cell_size":0.001,"wall_layers":0,"momentum":{"model":"k_omega_sst","turbulence_intensity":0.05,"mixing_length":0.0007},"boundaries":{"inlet":{"type":"velocity_inlet","speed":1},"outlet":{"type":"pressure_outlet","pressure_pa":0},"wall":{"type":"wall"}}}"#;
        let internal = [
            "--geometry",
            stl.as_str(),
            "--scale",
            "0.001",
            "--internal-flow",
            flow,
            "--fluid",
            "water",
            "--temperature-k",
            "293.15",
        ];
        const TURBULENCE: [&str; 2] = [
            "    div(phi,k)      Gauss limitedLinear 1;\n",
            "    div(phi,omega)  Gauss limitedLinear 1;\n",
        ];
        let default = schemes(&internal).await;
        assert!(default.contains(SECOND_ORDER), "{default}");
        let first = [
            &internal[..],
            &["--solve-settings", r#"{"advection":"first_order"}"#],
        ]
        .concat();
        let first = schemes(&first).await;
        assert!(
            first.contains("    div(phi,U)      Gauss upwind;\n"),
            "{first}"
        );
        for written in [&default, &first] {
            for line in TURBULENCE {
                assert!(written.contains(line), "{line}: {written}");
            }
            assert!(!written.contains("bounded"), "{written}");
        }
    }

    /// A mistyped key or value is refused when the command line is read,
    /// before anything is written, with a message that names it.
    #[test]
    fn an_unknown_key_or_value_is_refused_by_name() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let case = dir.path().join("case");
        for (given, names) in [
            (r#"{"advektion":"first_order"}"#, "advektion"),
            (r#"{"advection":"third_order"}"#, "third_order"),
            (r#"{"advection":1}"#, "advection"),
            (
                r#"{"advection":"first_order","advection":"second_order"}"#,
                "`advection` is assigned twice",
            ),
        ] {
            let error = Args::try_parse_from([
                "fluidcraft",
                "new",
                &case.display().to_string(),
                "--solve-settings",
                given,
            ])
            .unwrap_err()
            .to_string();
            assert!(error.contains(names), "{given}: {error}");
            assert!(
                error.contains("Solve settings") || error.contains("assigned twice"),
                "{given}: {error}"
            );
            assert!(!case.exists(), "{given}");
        }
    }
}

#[cfg(test)]
mod setup_solver_tests {
    use super::*;
    use crate::solver_setup::{Outcome, UBUNTU_STEPS};

    fn failed(step: usize) -> Outcome {
        let step = UBUNTU_STEPS[step];
        Outcome::Failed {
            step: Some(step.label),
            installing: !step.can_cancel,
            downloading: step.downloads,
            detail: "E: Failed to fetch".into(),
        }
    }

    #[test]
    fn a_failed_download_exits_with_its_own_status() {
        // The install test tries a download failure again (docs/adr/0020).
        let error = setup_result(failed(2)).unwrap_err();
        assert_eq!(exit_code(&error), EXIT_TRY_AGAIN);
        assert!(
            error
                .to_string()
                .starts_with("Set up solver failed at this step: Downloading"),
            "{error}"
        );
        let error = setup_result(failed(1)).unwrap_err();
        assert_eq!(exit_code(&error), EXIT_TRY_AGAIN);
    }

    #[test]
    fn any_other_failure_exits_with_status_1() {
        for outcome in [
            failed(0),
            failed(3),
            Outcome::Dismissed,
            Outcome::NotAllowed("sudo: a password is required".into()),
        ] {
            let error = setup_result(outcome).unwrap_err();
            assert_eq!(exit_code(&error), 1, "{error}");
        }
        assert!(setup_result(Outcome::Installed).is_ok());
        assert_eq!(exit_code(&anyhow::anyhow!("anything else")), 1);
    }

    #[test]
    fn a_package_the_source_doesnt_offer_is_not_tried_again() {
        // Trying again can't pass (#108): exit 1, and the text doesn't
        // blame the network.
        let error = setup_result(Outcome::NotOffered(
            "E: Unable to locate package openfoam14".into(),
        ))
        .unwrap_err();
        assert_eq!(exit_code(&error), 1);
        let text = error.to_string();
        assert!(
            text.starts_with(
                "openfoam.org's package source doesn't offer OpenFOAM 14 for this system."
            ),
            "{text}"
        );
        assert!(
            text.ends_with("Details: E: Unable to locate package openfoam14"),
            "{text}"
        );
        assert!(!text.contains("network"), "{text}");
    }

    #[test]
    fn the_status_survives_added_context() {
        let error = setup_result(failed(2))
            .unwrap_err()
            .context("while testing");
        assert_eq!(exit_code(&error), EXIT_TRY_AGAIN);
    }
}

#[cfg(test)]
mod parse_parallel_tests {
    use super::{parse_parallel, ParallelSpec};

    /// #289: `auto` resolves to a rank count at solve time; a number passes
    /// through; anything else is refused.
    #[test]
    fn auto_resolves_to_at_least_one_rank_and_numbers_pass_through() {
        assert_eq!(parse_parallel("auto").unwrap(), ParallelSpec::Auto);
        assert_eq!(parse_parallel("4").unwrap(), ParallelSpec::Count(4));
        assert_eq!(parse_parallel("1").unwrap(), ParallelSpec::Count(1));
        let err = parse_parallel("many").unwrap_err();
        assert!(err.contains("auto"), "{err}");
    }
}

#[cfg(test)]
#[path = "cli_faces_tests.rs"]
mod faces_tests;

#[cfg(test)]
#[path = "cli_fit_tests.rs"]
mod fit_tests;
