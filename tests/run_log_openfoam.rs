//! Opt-in: the Log (#251) of a real mesh and parallel solve, run as the app
//! runs them, has every command with its ranks, output, exit status and
//! duration, and the Case folder's file is the same.
//!
//! Source the OpenFOAM Foundation 14 environment, then run
//! `cargo test --release --test run_log_openfoam -- --ignored --nocapture`.
mod common;
#[path = "../src/test_dirs.rs"]
mod test_dirs;

use fluidcraft::{
    cli::{Command, ParallelSpec},
    of::Backend,
    run_log,
    workspace::Job,
};

#[test]
#[ignore = "requires OpenFOAM 14 tools on PATH"]
fn a_real_mesh_and_solve_are_logged_in_full() {
    let _lock = common::openfoam_lock::openfoam_lock();
    let dir = test_dirs::tempdir().unwrap();
    let case = dir.path().join("Scenario 1");
    let log = run_log::Log::default();
    log.set_case(Some(&case));
    let run = |command: Command| {
        let mut job = run_log::scope_sync(&log, || Job::start(command)).unwrap();
        loop {
            if let Some(outcome) = job.poll() {
                break outcome;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    };
    let new = <fluidcraft::cli::Args as clap::Parser>::parse_from([
        "fluidcraft".as_ref(),
        "new".as_ref(),
        case.as_os_str(),
    ]);
    run(new.command).unwrap();
    // A few steps are enough to see a solve.
    let control = case.join("system/controlDict");
    let text = std::fs::read_to_string(&control).unwrap();
    let delta: f64 = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("deltaT"))
        .and_then(|v| v.trim().trim_end_matches(';').parse().ok())
        .unwrap();
    let text: Vec<String> = (text.lines())
        .map(|l| match l.trim().starts_with("endTime") {
            true => format!("endTime {};", 5.0 * delta),
            false => l.to_owned(),
        })
        .collect();
    std::fs::write(&control, text.join("\n") + "\n").unwrap();

    run(Command::Mesh { path: case.clone() }).unwrap();
    let solved = run(Command::Solve {
        path: case.clone(),
        solver: "foamRun".into(),
        backend: Backend::Cpu,
        parallel: ParallelSpec::Count(2),
    });

    let saved = std::fs::read_to_string(case.join(run_log::LOG_FILE)).unwrap();
    println!("{saved}");
    solved.unwrap();
    let mut at = 0;
    for expected in [
        "[app] Wrote ",
        "[blockMesh] $ blockMesh -case ",
        "[blockMesh] Ended: exit status 0, after ",
        "[snappyHexMesh] $ snappyHexMesh -case ",
        "[snappyHexMesh] Ended: exit status 0, after ",
        "[checkMesh] $ checkMesh -case ",
        "[checkMesh] Mesh OK.",
        "[checkMesh] Ended: exit status 0, after ",
        "[decomposePar] $ decomposePar -case ",
        "[decomposePar] Ended: exit status 0, after ",
        "[foamRun] $ mpirun -np 2 foamRun -case ",
        "[foamRun] on 2 ranks",
        "Solving for p, Initial residual = ",
        "[foamRun] Ended: exit status 0, after ",
        "[reconstructPar] $ reconstructPar -case ",
        "[reconstructPar] Ended: exit status 0, after ",
    ] {
        let found = saved[at..].find(expected);
        at += found.unwrap_or_else(|| panic!("{expected} is missing or out of order"));
    }
    let out = dir.path().join("exported.log");
    log.export(&out).unwrap();
    assert_eq!(std::fs::read_to_string(out).unwrap(), saved);
}
