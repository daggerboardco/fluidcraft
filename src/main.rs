//! Fluidcraft — a CFD application with an OpenFOAM backend.
//!
//! Linux-native, parallel, and GPU-capable. Mesh creation is the core focus;
//! the solver backend is OpenFOAM, invoked as a subprocess library.
//!
//! See `roadmap.md` for the full project plan.

pub mod cancellation;
pub mod cli;
pub mod error;
pub mod geometry;
pub mod materials;
pub mod meshing;
pub mod of;
pub mod reports;

use anyhow::Result;
use clap::Parser;

#[tokio::main]
async fn main() -> Result<()> {
    let args = cli::Args::parse();
    if matches!(
        &args.command,
        cli::Command::Solve { .. } | cli::Command::Parallel { .. } | cli::Command::Mesh { .. }
    ) {
        cancellation::with_signals(cli::run(args)).await
    } else {
        cli::run(args).await
    }
}
