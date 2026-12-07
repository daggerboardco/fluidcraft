//! The Solve dialog in the window (#183): Edit solve settings as a named
//! command, saved only off the default, what it writes into the case, and
//! the dialog's routes, refusals, warning and estimate.
use super::*;
use fluidcraft::run_control::{RunControl, SaveInterval};
use fluidcraft::solve_settings::{Advection, SolveSettings};
use serde_json::json;

const SHEDDING: RunControl = RunControl {
    time_step: 0.0005,
    stop_time: 2.5,
    time_steps: Some(4000),
    save_interval: SaveInterval::Seconds(0.005),
};

/// Advection and run control are changed by the named command Edit solve
/// settings: Undo and Redo, saved in the document only off the default,
/// and a value a run cannot use is refused without a command.
#[test]
fn edit_solve_settings_is_a_named_command_saved_only_off_the_default() {
    let mut app = Workspace::default();
    let older = app.setup_value();
    assert_eq!(older["solve_settings"], json!({}), "no setting saved");
    let first = SolveSettings {
        advection: Advection::FirstOrder,
        run_control: Some(SHEDDING),
    };
    assert!(app.apply_solve_settings(first));
    assert!(!app.apply_solve_settings(first), "nothing changes");
    assert_eq!(
        app.history.undo_names(),
        vec![commands::EDIT_SOLVE_SETTINGS]
    );
    assert_eq!(
        app.status,
        "Solve settings: First order advection; time step 0.0005 s, stop time 2.5 s, at most 4000 time steps, saved every 0.005 s."
    );
    assert_eq!(
        app.setup_value()["solve_settings"],
        json!({"advection": "first_order", "run_control": {"time_step": 0.0005, "stop_time": 2.5, "time_steps": 4000, "save_interval": {"seconds": 0.005}}})
    );
    app.undo();
    assert_eq!(app.solve_settings.settings, SolveSettings::default());
    assert_eq!(
        app.status,
        "Undo Edit solve settings. Solve settings: Second order advection; run control generated."
    );
    assert_eq!(app.setup_value(), older, "the defaults save nothing");
    app.redo();
    assert_eq!(app.solve_settings.settings, first);
    // Back to the defaults: nothing saved again.
    assert!(app.apply_solve_settings(SolveSettings::default()));
    assert_eq!(app.setup_value(), older);
    // Refused: nothing recorded, nothing changed.
    let names = app.history.undo_names().len();
    let bad = SolveSettings {
        run_control: Some(RunControl {
            stop_time: 0.0,
            ..SHEDDING
        }),
        ..Default::default()
    };
    assert!(!app.apply_solve_settings(bad));
    assert_eq!(app.history.undo_names().len(), names);
    assert_eq!(app.solve_settings.settings, SolveSettings::default());
    assert_eq!(
        app.status,
        "Run control: the stop time must be after the start (0 s)"
    );
    // A save interval in time steps is said as such.
    let steps = SolveSettings {
        run_control: Some(RunControl {
            time_steps: None,
            save_interval: SaveInterval::TimeSteps(10),
            ..SHEDDING
        }),
        ..Default::default()
    };
    assert!(app.apply_solve_settings(steps));
    assert_eq!(
        app.status,
        "Solve settings: Second order advection; time step 0.0005 s, stop time 2.5 s, saved every 10 time steps."
    );
}

/// A setting this build could not read stays as saved through Edit solve
/// settings of another setting.
#[test]
fn an_unread_setting_stays_through_edit_solve_settings() {
    let saved = json!({"ranks": 2, "solve_settings": {"turbulence_advection": "third_order"}});
    let mut app = Workspace::default();
    app.apply_setup_value(&saved, false);
    assert!(app.apply_solve_settings(SolveSettings {
        advection: Advection::FirstOrder,
        run_control: None,
    }));
    assert_eq!(
        app.setup_value()["solve_settings"],
        json!({"turbulence_advection": "third_order", "advection": "first_order"})
    );
    app.undo();
    assert_eq!(app.setup_value(), saved);
}
