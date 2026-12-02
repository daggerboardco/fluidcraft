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
        /// Explicit domain/BC setup as JSON; otherwise historical defaults.
        #[arg(long, value_parser = parse_domain)]
        domain: Option<Box<crate::domain::Setup>>,
        /// Internal flow (docs/adr/0002) as JSON: mesh the inside of the
        /// --geometry Fluid region STL; each named solid becomes a patch, e.g.
        /// {"cell_size":0.0005,"wall_layers":3,"boundaries":{"inlet":{"type":"velocity_inlet","speed":0.1},"outlet":{"type":"pressure_outlet","pressure":0},"wall":{"type":"wall"}}}
        #[arg(long, value_parser = parse_internal_flow, conflicts_with_all = ["domain", "layers"], requires = "geometry")]
        internal_flow: Option<Box<crate::internal_flow::InternalFlow>>,
        /// Output path for the new OpenFOAM case.
        path: std::path::PathBuf,
        /// Built-in fluid: water, dry_air or liquid_sodium.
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
        /// 1 (the default) means a single-process solve.
        #[arg(long, default_value_t = 1)]
        parallel: usize,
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
    /// face (`face_1`, `face_2`, …) in the model's units, for naming boundary
    /// regions. Prints each face's area, centre, planar normal and guessed name.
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

fn parse_domain(text: &str) -> std::result::Result<Box<crate::domain::Setup>, String> {
    let setup: crate::domain::Setup = serde_json::from_str(text).map_err(|e| e.to_string())?;
    setup.validate(None).map_err(|e| e.to_string())?;
    Ok(Box::new(setup))
}

fn parse_internal_flow(
    text: &str,
) -> std::result::Result<Box<crate::internal_flow::InternalFlow>, String> {
    let flow: crate::internal_flow::InternalFlow =
        serde_json::from_str(text).map_err(|e| e.to_string())?;
    flow.validate().map_err(|e| e.to_string())?;
    Ok(Box::new(flow))
}

pub async fn run(args: Args) -> Result<()> {
    crate::cancellation::check()?;
    match args.command {
        Command::Check => check().await,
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
            let domain = match internal_flow {
                Some(flow) => Some(Box::new(crate::domain::Setup {
                    internal: Some(*flow),
                    ..Default::default()
                })),
                None => domain,
            };
            if let Some(setup) = &domain {
                setup.validate(None)?;
            }
            anyhow::ensure!(
                domain.is_none() || !overwrite,
                "Explicit domain setup requires a fresh case"
            );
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
            let result = new(
                path.clone(),
                overwrite,
                geometry,
                scale,
                layers,
                solidcraft,
                domain.as_deref(),
            )
            .await;
            lock.retain_on_uncertain_cleanup(&result);
            result?;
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
    geometry: Option<std::path::PathBuf>,
    scale: f32,
    layers: bool,
    solidcraft: Option<std::path::PathBuf>,
    domain: Option<&crate::domain::Setup>,
) -> Result<()> {
    match geometry {
        Some(input) => {
            let profile = of::GeometryProfile {
                input,
                scale,
                add_layers: layers,
                solidcraft,
            };
            let geometry_path = profile.input.display().to_string();
            of::create_case_with_setup(&path, overwrite, Some(profile), domain).await?;
            println!(
                "Created OpenFOAM case with geometry {} at {}",
                geometry_path,
                path.display()
            );
        }
        None => {
            of::create_case_with_setup(&path, overwrite, None, domain).await?;
            println!("Created OpenFOAM case at {}", path.display());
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
    parallel: usize,
) -> Result<()> {
    anyhow::ensure!(parallel >= 1, "parallel rank count must be at least one");
    let solver = of::solver_for_backend(solver, backend);
    crate::reports::execute(&path, &solver, parallel).await?;
    println!(
        "Solve complete for {} (backend={}, ranks={})",
        path.display(),
        match backend {
            of::Backend::Cpu => "cpu",
            of::Backend::Gpu => "gpu",
        },
        parallel
    );
    Ok(())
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
    let run = crate::reports::execute(&path, solver, ranks).await?;
    print_residual_report(&path, solver, &run, threshold);
    if run.converged(threshold) {
        println!("RESIDUAL CHECK PASSED: max final residual <= {threshold:e} ({ranks} ranks)");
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
            let faces = crate::step_faces::step_to_faces(&input, &bin).await?;
            std::fs::write(&out, crate::step_faces::tagged_surface(&faces).to_ascii())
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

#[cfg(test)]
mod internal_flow_tests {
    use super::*;

    #[tokio::test]
    async fn internal_flow_requires_a_fluid_and_creates_nothing_without_one() {
        let dir = tempfile::tempdir().unwrap();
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

    /// The window hands over its fluid already evaluated at the Environment
    /// (outside the data: at the nearest end); the case keeps both
    /// temperatures, and --fluid cannot be given with it.
    #[tokio::test]
    async fn an_evaluated_material_is_written_as_given() {
        let dir = tempfile::tempdir().unwrap();
        let case = dir.path().join("case");
        let snapshot = crate::materials::builtin("water")
            .unwrap()
            .evaluate_clamped(400.0)
            .unwrap();
        let command = |fluid: Option<String>, path: std::path::PathBuf| Command::New {
            domain: None,
            internal_flow: None,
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
}
