//! Command-line interface for Fluidcraft.

use crate::error::FluidcraftError;
use crate::geometry;
use crate::of;
use anyhow::Result;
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
        /// Output path for the new OpenFOAM case.
        path: std::path::PathBuf,
        /// Built-in fluid: water, dry_air, therminol_66 or liquid_sodium.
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
}

fn parse_domain(text: &str) -> std::result::Result<Box<crate::domain::Setup>, String> {
    let setup: crate::domain::Setup = serde_json::from_str(text).map_err(|e| e.to_string())?;
    setup.validate(None).map_err(|e| e.to_string())?;
    Ok(Box::new(setup))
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
        } => {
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
            let material = if let Some(definition) = definition {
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
    }
}
