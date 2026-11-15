//! Fluidcraft — a CFD application with an OpenFOAM backend.
//!
//! Linux-native, parallel, and GPU-capable. Mesh creation is the core focus;
//! the solver backend is OpenFOAM, invoked as a subprocess library.
//!
//! See `roadmap.md` for the full project plan.

use fluidcraft::{cancellation, cli};

use anyhow::Result;
use clap::Parser;

#[tokio::main]
async fn main() -> Result<()> {
    let args = cli::Args::parse();
    cancellation::with_signals(cli::run(args)).await
}
