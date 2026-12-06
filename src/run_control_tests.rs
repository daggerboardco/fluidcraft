//! Transient run control (#160) at the case-writer seam: `fluidcraft new
//! --solve-settings` JSON with `run_control` reaches the case's
//! `system/controlDict`.
use crate::cli::{run, Args};
use clap::Parser;

/// `new` with `args` after the case path; the case folder (kept alive by the
/// returned temporary folder).
async fn created(args: &[&str]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = dir.path().join("case");
    let case_arg = case.display().to_string();
    let all = ["fluidcraft", "new", case_arg.as_str()]
        .into_iter()
        .chain(args.iter().copied());
    run(Args::try_parse_from(all).unwrap()).await.unwrap();
    (dir, case)
}

/// The value of `key` in the case's controlDict (`key   value;`).
fn entry(case: &std::path::Path, key: &str) -> String {
    let dict = std::fs::read_to_string(case.join("system/controlDict")).unwrap();
    let values: Vec<_> = dict
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            (words.next() == Some(key)).then(|| words.collect::<Vec<_>>().join(" "))
        })
        .collect();
    assert_eq!(values.len(), 1, "{key} in {dict}");
    values[0].trim_end_matches(';').to_owned()
}

/// Time step, stop time and a save interval in seconds are written as a
/// fixed time step that never deletes saved times.
#[tokio::test]
async fn time_step_stop_time_and_a_save_interval_in_seconds_are_written() {
    let (_dir, case) = created(&[
        "--solve-settings",
        r#"{"run_control":{"time_step":0.001,"stop_time":2.5,"save_interval":{"seconds":0.005}}}"#,
    ])
    .await;
    assert_eq!(entry(&case, "deltaT"), "0.001");
    assert_eq!(entry(&case, "endTime"), "2.5");
    assert_eq!(entry(&case, "writeControl"), "runTime");
    assert_eq!(entry(&case, "writeInterval"), "0.005");
    assert_eq!(entry(&case, "adjustTimeStep"), "no");
    assert_eq!(entry(&case, "purgeWrite"), "0");
    assert_eq!(entry(&case, "startTime"), "0");
    assert_eq!(entry(&case, "stopAt"), "endTime");
}

/// A save interval in time steps saves every so many steps; a step cap
/// shorter than the stop time ends the run at its last step, and a longer
/// one leaves the stop time.
#[tokio::test]
async fn a_save_interval_in_time_steps_and_a_step_cap_are_written() {
    let (_dir, case) = created(&[
        "--solve-settings",
        r#"{"run_control":{"time_step":0.002,"stop_time":2.5,"time_steps":300,"save_interval":{"time_steps":10}}}"#,
    ])
    .await;
    assert_eq!(entry(&case, "deltaT"), "0.002");
    assert_eq!(entry(&case, "endTime"), "0.6");
    assert_eq!(entry(&case, "writeControl"), "timeStep");
    assert_eq!(entry(&case, "writeInterval"), "10");
    assert_eq!(entry(&case, "adjustTimeStep"), "no");
    let (_dir, case) = created(&[
        "--solve-settings",
        r#"{"run_control":{"time_step":0.002,"stop_time":0.5,"time_steps":300,"save_interval":{"time_steps":10}}}"#,
    ])
    .await;
    assert_eq!(entry(&case, "endTime"), "0.5");
}

/// A capped end time is written as the value it stands for, without the
/// rounding error of the product (3 × 0.1 s is 0.3 s, not
/// 0.30000000000000004 s).
#[tokio::test]
async fn a_capped_end_time_is_written_without_rounding_error() {
    let (_dir, case) = created(&[
        "--solve-settings",
        r#"{"run_control":{"time_step":0.1,"stop_time":1,"time_steps":3,"save_interval":{"time_steps":1}}}"#,
    ])
    .await;
    assert_eq!(entry(&case, "endTime"), "0.3");
}

/// With run control unset, the controlDict written is the generated one:
/// its time step adjusts to the Courant number and old saved times are
/// purged, as before #160 (docs/adr/0026).
#[tokio::test]
async fn with_run_control_unset_the_generated_control_dict_is_written() {
    let read =
        |case: &std::path::Path| std::fs::read_to_string(case.join("system/controlDict")).unwrap();
    let (_dir, nothing) = created(&[]).await;
    let (_dir, advection) = created(&["--solve-settings", r#"{"advection":"first_order"}"#]).await;
    let generated = read(&nothing);
    assert_eq!(read(&advection), generated);
    assert!(generated.starts_with("/* Fluidcraft default controlDict */"));
    assert_eq!(entry(&nothing, "deltaT"), "0.0001");
    assert_eq!(entry(&nothing, "endTime"), "1.0");
    assert_eq!(entry(&nothing, "writeControl"), "adjustableRunTime");
    assert_eq!(entry(&nothing, "writeInterval"), "0.001");
    assert_eq!(entry(&nothing, "purgeWrite"), "20");
    assert_eq!(entry(&nothing, "adjustTimeStep"), "yes");
    assert!(!generated.contains(crate::run_control::MARKER));
}
