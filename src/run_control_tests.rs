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

/// `new --solve-settings` with `json`: the refusal, read with the command
/// line before anything is written.
fn refusal(json: &str) -> String {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = dir.path().join("case");
    let error = Args::try_parse_from([
        "fluidcraft",
        "new",
        &case.display().to_string(),
        "--solve-settings",
        json,
    ])
    .unwrap_err()
    .to_string();
    assert!(!case.exists(), "{json}");
    error
}

/// A run that cannot work (a time step, stop time or count that is not
/// positive, a stop time not after the start) is refused before anything
/// is written, with a message that says what to change.
#[test]
fn a_run_that_cannot_work_is_refused_before_anything_is_written() {
    for (run, says) in [
        (
            r#""time_step":0,"stop_time":1,"save_interval":{"seconds":0.1}"#,
            "Run control: the time step must be more than 0 s",
        ),
        (
            r#""time_step":-0.001,"stop_time":1,"save_interval":{"seconds":0.1}"#,
            "Run control: the time step must be more than 0 s",
        ),
        (
            r#""time_step":0.001,"stop_time":0,"save_interval":{"seconds":0.1}"#,
            "Run control: the stop time must be after the start (0 s)",
        ),
        (
            r#""time_step":0.001,"stop_time":-2,"save_interval":{"seconds":0.1}"#,
            "Run control: the stop time must be after the start (0 s)",
        ),
        (
            r#""time_step":0.001,"stop_time":1,"time_steps":0,"save_interval":{"seconds":0.1}"#,
            "Run control: the number of time steps must be at least 1",
        ),
        (
            r#""time_step":0.001,"stop_time":1,"save_interval":{"seconds":0}"#,
            "Run control: the save interval must be more than 0 s",
        ),
        (
            r#""time_step":0.001,"stop_time":1,"save_interval":{"time_steps":0}"#,
            "Run control: the save interval must be at least 1 time step",
        ),
    ] {
        let json = format!(r#"{{"run_control":{{{run}}}}}"#);
        let error = refusal(&json);
        assert!(error.contains(says), "{json}: {error}");
    }
}

/// The case writer refuses a run that cannot work itself, for the callers
/// that don't read a command line (a document's settings), before it
/// creates the case folder.
#[tokio::test]
async fn the_case_writer_refuses_a_run_that_cannot_work() {
    use crate::run_control::{RunControl, SaveInterval};
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = dir.path().join("case");
    let solve = crate::solve_settings::SolveSettings {
        run_control: Some(RunControl {
            time_step: 0.001,
            stop_time: -1.,
            time_steps: None,
            save_interval: SaveInterval::Seconds(0.01),
        }),
        ..Default::default()
    };
    let error = crate::of::create_case_with_setup(
        &case,
        false,
        None,
        None,
        &crate::of::CaseOptions {
            solve,
            ..Default::default()
        },
    )
    .await
    .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("the stop time must be after the start"),
        "{error:#}"
    );
    assert!(!case.exists());
}

/// A mistyped or missing run-control key, or a save interval in an unknown
/// unit, is refused with a message that names it.
#[test]
fn an_unknown_or_missing_key_is_refused_by_name() {
    for (json, names) in [
        (
            r#"{"run_control":{"time_step":0.001,"stop_time":1,"save_interval":{"seconds":0.1},"keep":40}}"#,
            "unknown field `keep`",
        ),
        (
            r#"{"run_control":{"time_stepp":0.001,"stop_time":1,"save_interval":{"seconds":0.1}}}"#,
            "unknown field `time_stepp`",
        ),
        (
            r#"{"run_control":{"time_step":0.001,"save_interval":{"seconds":0.1}}}"#,
            "missing field `stop_time`",
        ),
        (
            r#"{"run_control":{"time_step":0.001,"stop_time":1,"save_interval":{"minutes":1}}}"#,
            "unknown variant `minutes`",
        ),
        (
            r#"{"run_control":{"time_step":0.001,"stop_time":1,"time_steps":2.5,"save_interval":{"seconds":0.1}}}"#,
            "time_steps",
        ),
        (
            r#"{"run_control":{"time_step":0.001,"stop_time":1,"save_interval":{"seconds":0.1},"stop_time":2}}"#,
            "`stop_time` is assigned twice",
        ),
    ] {
        let error = refusal(json);
        assert!(error.contains(names), "{json}: {error}");
    }
}

fn control(
    time_step: f64,
    stop_time: f64,
    save: crate::run_control::SaveInterval,
) -> crate::run_control::RunControl {
    crate::run_control::RunControl {
        time_step,
        stop_time,
        time_steps: None,
        save_interval: save,
    }
}

/// The times a run saves, as OpenFOAM picks them with a fixed time step:
/// with an interval in seconds, the time step nearest each multiple of it
/// (`runTime`); in time steps, every so many steps. The run's own last
/// time step is saved only when it falls on one.
#[test]
fn the_saved_times_follow_the_solver() {
    use crate::run_control::SaveInterval::{Seconds, TimeSteps};
    for (run, count, first, last) in [
        // A whole number of time steps: every 5th step.
        (
            control(0.001, 0.05, Seconds(0.005)),
            10,
            vec![0.005, 0.01, 0.015],
            0.05,
        ),
        (
            control(0.001, 0.05, TimeSteps(5)),
            10,
            vec![0.005, 0.01, 0.015],
            0.05,
        ),
        // 2.5 time steps: the nearest steps, 2 or 3 apart.
        (
            control(0.001, 0.02, Seconds(0.0025)),
            8,
            vec![0.002, 0.005, 0.007, 0.01],
            0.02,
        ),
        // The stop time between saves: the last save is before it.
        (
            control(0.001, 0.012, Seconds(0.005)),
            2,
            vec![0.005, 0.01],
            0.01,
        ),
        (
            control(0.001, 0.012, TimeSteps(5)),
            2,
            vec![0.005, 0.01],
            0.01,
        ),
        // An interval shorter than the time step saves every step.
        (
            control(0.01, 0.05, Seconds(0.004)),
            5,
            vec![0.01, 0.02, 0.03],
            0.05,
        ),
        // The vortex-shedding study (#157): 2.5 s, saved every 5 ms.
        (
            control(0.0005, 2.5, Seconds(0.005)),
            500,
            vec![0.005, 0.01],
            2.5,
        ),
    ] {
        let saved = run.saved_times();
        assert_eq!(saved.count, count, "{run:?}");
        for (got, want) in saved.first.iter().zip(&first) {
            assert!((got - want).abs() < 1e-12, "{run:?}: {:?}", saved.first);
        }
        assert!(
            saved.first.len() >= first.len().min(count as usize),
            "{run:?}"
        );
        assert!(
            (saved.last.unwrap() - last).abs() < 1e-12,
            "{run:?}: {saved:?}"
        );
    }
    // A step cap ends the run first: 30 steps of 1 ms, saved every 5 ms.
    let capped = crate::run_control::RunControl {
        time_steps: Some(30),
        ..control(0.001, 1., Seconds(0.005))
    };
    let saved = capped.saved_times();
    assert_eq!(saved.count, 6);
    assert!((saved.last.unwrap() - 0.03).abs() < 1e-12, "{saved:?}");
    // Too short to reach the first save: nothing is saved.
    let saved = control(0.001, 0.003, Seconds(0.005)).saved_times();
    assert_eq!((saved.count, saved.last), (0, None));
}

/// A run too long to step through (30 million time steps) is counted with
/// the same rule.
#[test]
fn the_saved_times_of_a_very_long_run_are_counted_too() {
    use crate::run_control::SaveInterval::{Seconds, TimeSteps};
    for (run, count, first, last) in [
        (control(1e-6, 30., Seconds(0.0025)), 12_000, 0.0025, 30.),
        (control(1e-6, 30., TimeSteps(2500)), 12_000, 0.0025, 30.),
        (control(1e-6, 30., Seconds(5e-7)), 30_000_000, 1e-6, 30.),
        (control(1e-6, 30.001, Seconds(0.0025)), 12_000, 0.0025, 30.),
    ] {
        let saved = run.saved_times();
        assert_eq!(saved.count, count, "{run:?}");
        assert_eq!(saved.first.len(), crate::run_control::SavedTimes::FIRST);
        assert!((saved.first[0] - first).abs() < 1e-12, "{saved:?}");
        assert!((saved.first[1] - 2. * first).abs() < 1e-12, "{saved:?}");
        assert!((saved.last.unwrap() - last).abs() < 1e-9, "{saved:?}");
    }
}

/// The report `new` prints for a case written with `json`'s run control.
async fn report(json: &str) -> Vec<String> {
    let (_dir, case) = created(&["--solve-settings", json]).await;
    let solve: crate::solve_settings::SolveSettings = serde_json::from_str(json).unwrap();
    solve.run_control.unwrap().report(&case)
}

/// `new` estimates how many times the run saves and roughly how much disk
/// they take, from the background mesh's cells and the fields saved.
#[tokio::test]
async fn the_saved_times_and_their_disk_use_are_estimated() {
    // The baseline box: 10 × 10 × 10 cells, laminar (U, p and the face
    // fluxes), 10 saved times.
    let lines = report(
        r#"{"run_control":{"time_step":0.001,"stop_time":0.05,"save_interval":{"seconds":0.005}}}"#,
    )
    .await;
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("50 time steps of 0.001 s"), "{lines:?}");
    assert!(
        lines[0].contains("10 saved times, the last at 0.05 s"),
        "{lines:?}"
    );
    assert!(lines[0].contains("roughly 770 kB"), "{lines:?}");
    assert!(lines[0].contains("1000-cell background mesh"), "{lines:?}");
}

/// A save interval in seconds that is not a whole number of time steps is
/// allowed, with a warning naming the times that will be saved.
#[tokio::test]
async fn a_save_interval_between_time_steps_warns_with_the_saved_times() {
    let lines = report(
        r#"{"run_control":{"time_step":0.001,"stop_time":0.02,"save_interval":{"seconds":0.0025}}}"#,
    )
    .await;
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(
        lines[0],
        "Warning: the save interval (0.0025 s) is not a whole number of time steps (0.001 s), \
         so each save is at the time step nearest a multiple of it: \
         the flow is saved at 0.002, 0.005, 0.007, 0.01, 0.012, 0.015, … 0.02 s."
    );
    assert!(lines[1].contains("8 saved times"), "{lines:?}");
    for whole in [
        r#"{"run_control":{"time_step":0.001,"stop_time":0.02,"save_interval":{"seconds":0.003}}}"#,
        r#"{"run_control":{"time_step":0.001,"stop_time":0.02,"save_interval":{"time_steps":3}}}"#,
    ] {
        let lines = report(whole).await;
        assert_eq!(lines.len(), 1, "{whole}: {lines:?}");
    }
}

/// With k-omega SST a saved time also holds k, omega and nut: 10 values a
/// cell instead of 7.
#[tokio::test]
async fn a_turbulent_run_saves_more_per_cell() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let stl = dir.path().join("fluid.stl");
    std::fs::write(
        &stl,
        crate::internal_flow::fixtures::cylinder(5., 30., 32).to_ascii(),
    )
    .unwrap();
    let stl = stl.display().to_string();
    let flow = r#"{"cell_size":0.001,"wall_layers":0,"momentum":{"model":"k_omega_sst","turbulence_intensity":0.05,"mixing_length":0.0007},"boundaries":{"inlet":{"type":"velocity_inlet","speed":1},"outlet":{"type":"pressure_outlet","pressure_pa":0},"wall":{"type":"wall"}}}"#;
    let json =
        r#"{"run_control":{"time_step":0.001,"stop_time":0.01,"save_interval":{"time_steps":1}}}"#;
    let (_dir, case) = created(&[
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
        "--solve-settings",
        json,
    ])
    .await;
    assert_eq!(entry(&case, "deltaT"), "0.001");
    assert_eq!(entry(&case, "adjustTimeStep"), "no");
    let solve: crate::solve_settings::SolveSettings = serde_json::from_str(json).unwrap();
    let lines = solve.run_control.unwrap().report(&case);
    let line = &lines[0];
    // "… (<size> each for the <cells>-cell background mesh; …"
    let cells: f64 = line
        .split("-cell background mesh")
        .next()
        .and_then(|l| l.rsplit(' ').next())
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("{line}"));
    // "(<n> <unit> each": two significant digits of cells × 10 values × 11 B.
    let each = line
        .split(" each")
        .next()
        .unwrap()
        .rsplit('(')
        .next()
        .unwrap();
    let (n, unit) = each.split_once(' ').unwrap();
    let scale = match unit {
        "kB" => 1e3,
        "MB" => 1e6,
        _ => panic!("{line}"),
    };
    let written = n.parse::<f64>().unwrap() * scale;
    let want = cells * 10. * 11.;
    assert!((written / want - 1.).abs() < 0.05, "{want} B: {line}");
}

/// Run control is saved only when set, in seconds and counts, the step
/// cap only when given, and reads back the same.
#[test]
fn run_control_is_saved_only_when_set() {
    use crate::run_control::{RunControl, SaveInterval};
    use crate::solve_settings::SolveSettings;
    use serde_json::json;
    let capped = RunControl {
        time_step: 0.0005,
        stop_time: 2.5,
        time_steps: Some(4000),
        save_interval: SaveInterval::Seconds(0.005),
    };
    let uncapped = RunControl {
        time_steps: None,
        save_interval: SaveInterval::TimeSteps(10),
        ..capped
    };
    for (settings, saved) in [
        (SolveSettings::default(), json!({})),
        (
            SolveSettings {
                run_control: Some(capped),
                ..Default::default()
            },
            json!({"run_control": {"time_step": 0.0005, "stop_time": 2.5, "time_steps": 4000, "save_interval": {"seconds": 0.005}}}),
        ),
        (
            SolveSettings {
                run_control: Some(uncapped),
                ..Default::default()
            },
            json!({"run_control": {"time_step": 0.0005, "stop_time": 2.5, "save_interval": {"time_steps": 10}}}),
        ),
    ] {
        assert_eq!(serde_json::to_value(settings).unwrap(), saved);
        assert_eq!(
            serde_json::from_value::<SolveSettings>(saved).unwrap(),
            settings
        );
    }
}

/// The closed form gives what stepping through the run gives, for runs of
/// every kind: intervals in seconds that are whole numbers of time steps or
/// not, shorter than half a time step or than one, longer than the run, in
/// time steps, with and without a step cap.
#[test]
fn the_closed_form_counts_what_stepping_saves() {
    use crate::run_control::SaveInterval::{Seconds, TimeSteps};
    let runs = [
        control(0.001, 0.05, Seconds(0.005)),
        control(0.001, 0.02, Seconds(0.0025)),
        control(0.001, 0.0123, Seconds(0.0025)),
        control(0.001, 0.012, Seconds(0.005)),
        control(0.01, 0.05, Seconds(0.004)),
        control(0.01, 0.05, Seconds(0.01)),
        control(0.01, 0.05, Seconds(0.0151)),
        control(0.001, 0.003, Seconds(0.005)),
        control(0.0005, 2.5, Seconds(0.005)),
        control(0.003, 0.1, Seconds(0.007)),
        control(0.001, 0.05, TimeSteps(5)),
        control(0.001, 0.012, TimeSteps(5)),
        control(0.001, 0.003, TimeSteps(5)),
        control(0.002, 1., TimeSteps(7)),
        crate::run_control::RunControl {
            time_steps: Some(30),
            ..control(0.001, 1., Seconds(0.0045))
        },
    ];
    for run in runs {
        let stepped = run.stepped();
        assert_eq!(run.steps(), stepped.steps, "{run:?}");
        let counted = run.counted(run.steps());
        assert_eq!(counted.steps, stepped.steps, "{run:?}");
        assert_eq!(counted.count, stepped.count, "{run:?}");
        assert_eq!(counted.first.len(), stepped.first.len(), "{run:?}");
        for (a, b) in counted.first.iter().zip(&stepped.first) {
            assert!((a - b).abs() < 1e-12, "{run:?}: {counted:?} {stepped:?}");
        }
        match (counted.last, stepped.last) {
            (Some(a), Some(b)) => assert!((a - b).abs() < 1e-12, "{run:?}"),
            (a, b) => assert_eq!(a, b, "{run:?}"),
        }
        assert_eq!(
            run.saved_times(),
            stepped,
            "{run:?}: short runs are stepped"
        );
    }
}

/// A time step is taken only while the time is more than half a step
/// before the end time (OpenFOAM's `Time::running`): 0.5 s steps to 1.25 s
/// stop at 1 s.
#[test]
fn a_time_step_is_taken_only_more_than_half_a_step_before_the_end() {
    let run = control(0.5, 1.25, crate::run_control::SaveInterval::TimeSteps(1));
    let saved = run.saved_times();
    assert_eq!((saved.steps, saved.count, saved.last), (2, 2, Some(1.)));
    assert_eq!(run.steps(), 2);
}

/// Whole numbers of time steps, to the rounding of the typed decimals.
#[test]
fn whole_numbers_of_time_steps() {
    for (interval, time_step, whole) in [
        (0.005, 0.001, true),
        (0.003, 0.001, true),
        (0.005, 0.0005, true),
        (0.007, 0.0007, true),
        (0.1, 0.1, true),
        (0.0025, 0.001, false),
        (0.0015, 0.001, false),
        (0.0004, 0.001, false),
        // A million steps, off by 1e-10 of that: rounding, so whole.
        (1.0000000001, 1e-6, true),
        // Off by 1e-6 of a step in ten: not whole.
        (0.010000001, 0.001, false),
    ] {
        assert_eq!(
            super::whole_steps(interval, time_step),
            whole,
            "{interval} / {time_step}"
        );
    }
}

/// Sizes to two significant digits, up to terabytes.
#[test]
fn sizes_are_given_to_two_significant_digits() {
    for (n, text) in [
        (0., "0.0 B"),
        (7.74, "7.7 B"),
        (9.96, "10 B"),
        (999., "1.0 kB"),
        (994., "990 B"),
        (999.6, "1.0 kB"),
        (77_000., "77 kB"),
        (770_000., "770 kB"),
        (1.234e9, "1.2 GB"),
        (5e15, "5000 TB"),
    ] {
        assert_eq!(super::bytes(n), text, "{n}");
    }
}

/// A case without blocks in its background mesh (or without one, or no
/// case) gives no disk estimate; the saved times are still reported.
#[test]
fn no_background_mesh_no_disk_estimate() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let run = control(0.001, 0.01, crate::run_control::SaveInterval::TimeSteps(5));
    let without = run.report(dir.path());
    std::fs::create_dir_all(dir.path().join("system")).unwrap();
    std::fs::write(dir.path().join("system/blockMeshDict"), "blocks\n(\n);\n").unwrap();
    let empty = run.report(dir.path());
    // No case yet (the Solve dialog before the case is written).
    let no_case = run.report_in(None);
    for lines in [without, empty, no_case] {
        assert_eq!(
            lines,
            ["Run control: 10 time steps of 0.001 s to 0.01 s; 2 saved times, the last at 0.01 s."]
        );
    }
    std::fs::write(
        dir.path().join("system/blockMeshDict"),
        "blocks\n(\n    hex (0 1 2 3 4 5 6 7) (2 3 4) simpleGrading (1 1 1)\n    hex (0 1 2 3 4 5 6 7) (1 1 1) simpleGrading (1 1 1)\n);\n",
    )
    .unwrap();
    assert_eq!(super::background_cells(dir.path()), Some(25));
}

/// A warning lists every saved time when there are only a few, with no
/// "…", and says when nothing is saved.
#[test]
fn a_short_runs_warning_lists_its_few_saved_times() {
    use crate::run_control::SaveInterval::Seconds;
    let dir = crate::test_dirs::tempdir().unwrap();
    let few = control(0.001, 0.006, Seconds(0.0025)).report(dir.path());
    assert!(
        few[0].ends_with("the flow is saved at 0.002, 0.005 s."),
        "{few:?}"
    );
    let six = control(0.001, 0.015, Seconds(0.0025)).report(dir.path());
    assert!(
        six[0].ends_with("the flow is saved at 0.002, 0.005, 0.007, 0.01, 0.012, 0.015 s."),
        "{six:?}"
    );
    let one = control(0.001, 0.002, Seconds(0.0025)).report(dir.path());
    assert!(one[0].ends_with("the flow is saved at 0.002 s."), "{one:?}");
    assert!(one[1].ends_with("; 1 saved time, at 0.002 s."), "{one:?}");
    let none = control(0.001, 0.001, Seconds(0.0025)).report(dir.path());
    assert!(
        none[0].ends_with("nothing is saved before the run ends."),
        "{none:?}"
    );
    assert!(none[1].contains("no saved times"), "{none:?}");
}

/// The longest run that is stepped through, exactly 20 million time steps
/// (1 µs to 20 s), is stepped to its end.
#[test]
fn the_longest_stepped_run_is_stepped_to_its_end() {
    let run = control(1e-6, 20., crate::run_control::SaveInterval::Seconds(0.5));
    assert_eq!(run.steps(), super::LONGEST_STEPPED_RUN);
    let saved = run.saved_times();
    assert_eq!(saved.steps, super::LONGEST_STEPPED_RUN);
    assert_eq!(saved.count, 40);
    assert!((saved.last.unwrap() - 20.).abs() < 1e-9, "{saved:?}");
}

/// Summing 20 million time steps can fall short of their product, and the
/// solver then takes one more step: 0.1 ms steps to 2000.00005 s count
/// 20 million time steps but sum to 1999.9999996 s after them, below the
/// end less half a step, so the run takes step 20 000 001 (1e-4, 3e-4,
/// 1.1e-6 and 2.3e-5 s steps all do; each costs the same 20 million steps).
#[test]
fn a_stepped_run_takes_the_step_its_summed_time_falls_short_by() {
    let run = control(
        1e-4,
        2000.00005,
        crate::run_control::SaveInterval::Seconds(500.),
    );
    assert_eq!(run.steps(), super::LONGEST_STEPPED_RUN);
    assert_eq!(run.saved_times().steps, super::LONGEST_STEPPED_RUN + 1);
}
