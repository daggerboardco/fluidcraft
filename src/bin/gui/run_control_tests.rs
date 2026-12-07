//! Run control (#160) in the document: saved only when set, opened and
//! saved unchanged, written into the case, and left alone by Change length
//! units.
use crate::Workspace;
use fluidcraft::run_control::{RunControl, SaveInterval};
use fluidcraft::units::UnitSystem;
use serde_json::json;

/// `saved` opened as a study's setup.
fn opened(saved: &serde_json::Value) -> Workspace {
    let mut app = Workspace::default();
    app.apply_setup_value(saved, false);
    app
}

/// The `system/controlDict` of the case `app` creates.
fn created_control_dict(app: &mut Workspace) -> String {
    let dir = crate::test_dirs::tempdir().unwrap();
    app.case = dir.path().join("case").to_string_lossy().into_owned();
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(fluidcraft::cli::run(fluidcraft::cli::Args {
            command: app.create_command(),
        }))
        .unwrap();
    std::fs::read_to_string(dir.path().join("case/system/controlDict")).unwrap()
}

const SHEDDING: RunControl = RunControl {
    time_step: 0.0005,
    stop_time: 2.5,
    time_steps: Some(4000),
    save_interval: SaveInterval::Seconds(0.005),
};

fn saved_run_control() -> serde_json::Value {
    json!({"time_step": 0.0005, "stop_time": 2.5, "time_steps": 4000, "save_interval": {"seconds": 0.005}})
}

/// A study saved with run control opens with it, saves it unchanged and
/// creates its case with it.
#[test]
fn run_control_opens_saves_unchanged_and_reaches_the_case() {
    let saved = json!({"ranks": 2, "solve_settings": {"run_control": saved_run_control()}});
    let mut app = opened(&saved);
    assert_eq!(app.solve_settings.settings.run_control, Some(SHEDDING));
    assert_eq!(app.setup_value(), saved);
    let dict = created_control_dict(&mut app);
    assert!(dict.contains("deltaT          0.0005;"), "{dict}");
    assert!(dict.contains("endTime         2;"), "{dict}");
    assert!(dict.contains("writeInterval   0.005;"), "{dict}");
    assert!(dict.contains("adjustTimeStep  no;"), "{dict}");
}

/// Run control is saved only when set: a new study and an older study save
/// none, and their case keeps the generated controlDict.
#[test]
fn run_control_is_saved_only_when_set() {
    let older = json!({"ranks": 2, "domain_enabled": false});
    let mut app = opened(&older);
    assert_eq!(app.solve_settings.settings.run_control, None);
    assert_eq!(app.setup_value(), older);
    let dict = created_control_dict(&mut app);
    assert!(dict.contains("adjustTimeStep  yes;"), "{dict}");
    app.solve_settings.settings.run_control = Some(SHEDDING);
    assert_eq!(
        app.setup_value()["solve_settings"],
        json!({"run_control": saved_run_control()})
    );
    app.solve_settings.settings.run_control = None;
    let saved = app.setup_value();
    assert!(
        saved
            .get("solve_settings")
            .is_none_or(|s| s.get("run_control").is_none()),
        "{saved}"
    );
}

/// Changing length units (Preferences → Units) and Model unit… with Resize
/// the setup with the model (#172) change lengths only: run control is in
/// seconds and counts, so it is the same after either, its Undo and its
/// Redo.
#[test]
fn changing_length_units_leaves_run_control_alone() {
    for resize in [false, true] {
        let mut app = opened(&json!({"solve_settings": {"run_control": saved_run_control()}}));
        if resize {
            assert!(app.resize_model_with_setup(app.scale * 10.0));
        } else {
            assert!(app.change_length_units(UnitSystem::InchFahrenheit));
        }
        assert_eq!(app.solve_settings.settings.run_control, Some(SHEDDING));
        assert_eq!(
            app.setup_value()["solve_settings"]["run_control"],
            saved_run_control()
        );
        app.undo();
        assert_eq!(app.solve_settings.settings.run_control, Some(SHEDDING));
        app.redo();
        assert_eq!(app.solve_settings.settings.run_control, Some(SHEDDING));
    }
}

/// A run control this build can't read (a key from a later build) does
/// not stop the document opening; it is saved again as it was.
#[test]
fn a_later_builds_run_control_is_kept_as_saved() {
    let later = json!({"run_control": {"time_step": 0.001, "stop_time": 1, "save_interval": {"seconds": 0.01}, "keep_last": 40}});
    let saved = json!({"ranks": 2, "solve_settings": later});
    let mut app = opened(&saved);
    assert_eq!(app.solve_settings.settings.run_control, None);
    assert_eq!(app.setup_value(), saved);
    app.ranks = 3;
    assert_eq!(app.setup_value()["solve_settings"], later);
}
