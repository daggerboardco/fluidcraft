//! Fluidcraft — a CFD application with an OpenFOAM backend.
//!
//! Linux-native, parallel, and GPU-capable. Mesh creation is the core focus;
//! the solver backend is OpenFOAM, invoked as a subprocess library.
//!
//! See `roadmap.md` for the full project plan.

use fluidcraft::{cancellation, cli, workspace::Launch};

use clap::Parser;
use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    let args = cli::Args::parse();
    // An OpenFOAM operation runs in the OpenFOAM the app would use, loaded
    // the same way (the app's jobs run the same `Launch::run`).
    let launch = Launch::for_this_process(&args.command);
    match cancellation::with_signals(launch.run(args.command)).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // As `main` returning the error prints it.
            eprintln!("Error: {error:?}");
            ExitCode::from(cli::exit_code(&error))
        }
    }
}
