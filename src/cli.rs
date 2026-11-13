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

    /// Generate an OpenFOAM case directory for a given meshing profile.
    New {
        /// Output path for the new OpenFOAM case.
        path: std::path::PathBuf,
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

pub async fn run(args: Args) -> Result<()> {
    match args.command {
        Command::Check => check().await,
        Command::New {
            path,
            overwrite,
            geometry,
            scale,
            layers,
            solidcraft,
        } => new(path, overwrite, geometry, scale, layers, solidcraft).await,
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
    let version = of::openfoam_version().map_err(|e| {
        let msg = e.to_string();
        let missing = matches!(
            e.downcast::<FluidcraftError>(),
            Ok(FluidcraftError::OpenfoamMissing)
        );
        anyhow::anyhow!(
            "{}",
            if missing {
                "OpenFOAM not found. Install it, then re-run `fluidcraft check`.".to_string()
            } else {
                msg
            }
        )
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
            of::create_case_with_geometry(&path, overwrite, Some(profile)).await?;
            println!(
                "Created OpenFOAM case with geometry {} at {}",
                geometry_path,
                path.display()
            );
        }
        None => {
            of::create_case(&path, overwrite).await?;
            println!("Created OpenFOAM case at {}", path.display());
        }
    }
    Ok(())
}

async fn mesh(path: std::path::PathBuf) -> Result<()> {
    of::mesh(&path).await?;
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
            geometry::step_to_stl(&input, &out, &bin, scale)?;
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
