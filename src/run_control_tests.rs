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
