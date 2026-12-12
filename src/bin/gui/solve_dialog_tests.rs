//! The Solve dialog in the window (#183): Edit solve settings as a named
//! command, saved only off the default, what it writes into the case, and
//! the dialog's routes, refusals, warning and estimate.
use super::*;
use crate::{Command, Route, MESH};
use fluidcraft::run_control::{RunControl, SaveInterval};
use fluidcraft::solve_settings::{Advection, RunMode, SolveSettings};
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
        ..Default::default()
    };
    assert!(app.apply_solve_settings(first));
    assert!(!app.apply_solve_settings(first), "nothing changes");
    assert_eq!(
        app.history.undo_names(),
        vec![commands::EDIT_SOLVE_SETTINGS]
    );
    assert_eq!(
        app.status,
        "Solve settings: First order advection; transient run; time step 0.0005 s, stop time 2.5 s, at most 4000 time steps, saved every 0.005 s."
    );
    assert_eq!(
        app.setup_value()["solve_settings"],
        json!({"advection": "first_order", "run_control": {"time_step": 0.0005, "stop_time": 2.5, "time_steps": 4000, "save_interval": {"seconds": 0.005}}})
    );
    app.undo();
    assert_eq!(app.solve_settings.settings, SolveSettings::default());
    assert_eq!(
        app.status,
        "Undo Edit solve settings. Solve settings: Second order advection; transient run; the time step follows the flow, for the default run length."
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
        "Solve settings: Second order advection; transient run; time step 0.0005 s, stop time 2.5 s, saved every 10 time steps."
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
        ..Default::default()
    }));
    assert_eq!(
        app.setup_value()["solve_settings"],
        json!({"turbulence_advection": "third_order", "advection": "first_order"})
    );
    app.undo();
    assert_eq!(app.setup_value(), saved);
}

use crate::stage_layout_tests::{context, focus_label, frame_at, key, tree_row_to, SIZES};
use egui::accesskit::Role;

const NONE: egui::Modifiers = egui::Modifiers::NONE;

/// A ready case (Internal flow, meshed) open on Solve, and its folder.
fn ready(dir: &std::path::Path) -> (Workspace, std::path::PathBuf, egui::Context) {
    let (mut app, case) = super::super::stages::tests::open_case(dir);
    let ctx = context();
    frame_at(&mut app, &ctx, SIZES[0], vec![]);
    assert_eq!(app.solve_needs(), vec![], "{}", app.status);
    (app, case, ctx)
}

/// Wait a few frames, then the label of the focused control.
fn focus_after(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2) -> Option<String> {
    for _ in 0..3 {
        frame_at(app, ctx, size, vec![]);
    }
    focus_label(frame_at(app, ctx, size, vec![]))
}

/// Tab until `name` has focus; false if it is not reached.
fn tab_to(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2, name: &str) -> bool {
    (0..24).any(|_| {
        let f = focus_label(frame_at(app, ctx, size, vec![]));
        f.as_deref() == Some(name) || {
            frame_at(app, ctx, size, vec![key(egui::Key::Tab, NONE)]);
            false
        }
    })
}

/// Select what the focused field holds and type `text` over it.
fn type_over(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2, text: &str) {
    frame_at(
        app,
        ctx,
        size,
        vec![key(egui::Key::A, egui::Modifiers::COMMAND)],
    );
    frame_at(app, ctx, size, vec![egui::Event::Text(text.into())]);
    frame_at(app, ctx, size, vec![]);
}

/// The centre, in points, of the first node `is` picks.
fn centre_of(
    output: &egui::FullOutput,
    is: impl Fn(&egui::accesskit::Node) -> bool,
) -> Option<egui::Pos2> {
    let p = output.pixels_per_point as f64;
    let t = output.platform_output.accesskit_update.clone().unwrap();
    let bounds = t
        .nodes
        .iter()
        .find(|(_, n)| is(n))
        .and_then(|(_, n)| n.bounds())?;
    Some(egui::pos2(
        ((bounds.x0 + bounds.x1) / 2.0 / p) as f32,
        ((bounds.y0 + bounds.y1) / 2.0 / p) as f32,
    ))
}

/// The centre of the node named `name`.
fn named_centre(output: &egui::FullOutput, name: &str) -> egui::Pos2 {
    centre_of(output, |n| n.label() == Some(name)).unwrap_or_else(|| panic!("{name} drawn"))
}

/// The live status nodes the dialog shows.
fn statuses(output: &egui::FullOutput) -> Vec<String> {
    let t = output.platform_output.accesskit_update.clone().unwrap();
    t.nodes
        .iter()
        .filter(|(_, n)| n.role() == Role::Status)
        .filter_map(|(_, n)| n.label().map(str::to_owned))
        .collect()
}

fn on_screen(output: &egui::FullOutput, name: &str, size: egui::Vec2) {
    let t = output.platform_output.accesskit_update.clone().unwrap();
    let p = output.pixels_per_point as f64;
    let bounds = t
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some(name))
        .and_then(|(_, n)| n.bounds())
        .unwrap_or_else(|| panic!("{size:?}: {name} drawn"));
    assert!(
        bounds.x0 >= 0.0
            && bounds.y0 >= 0.0
            && bounds.x1 / p <= f64::from(size.x) + 0.5
            && bounds.y1 / p <= f64::from(size.y) + 0.5,
        "{size:?}: {name} at {bounds:?}"
    );
}

/// Shift+F10 on the Solve row opens the Solve dialog, named for the
/// screen reader, with focus on Fixed time step. Typing updates the
/// save-interval warning and the estimate at once; a stop time of 0 is
/// refused with the reason and Apply is unavailable; Apply records one
/// Edit solve settings; Escape closes it and focus returns to the row. At
/// 1280×800 and 900×600, every control on screen.
#[test]
fn the_solve_dialog_is_a_keyboard_and_screen_reader_route() {
    for size in SIZES {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, _case, ctx) = ready(dir.path());
        app.history.clear();
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(tree_row_to(&mut app, &ctx, size, "Solve"), "{size:?}");
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::F10, egui::Modifiers::SHIFT)],
        );
        assert!(app.solve_dialog.is_some(), "{size:?}: opened");
        frame_at(&mut app, &ctx, size, vec![]);
        let out = frame_at(&mut app, &ctx, size, vec![]);
        let t = out.platform_output.accesskit_update.clone().unwrap();
        assert!(
            t.nodes
                .iter()
                .any(|(_, n)| n.role() == Role::Dialog && n.label() == Some(TITLE)),
            "{size:?}: the dialog is named"
        );
        assert!(
            t.nodes.iter().any(|(_, n)| n.role() == Role::Tab
                && n.label() == Some("Control")
                && n.is_selected() == Some(true)),
            "{size:?}: the Control tab"
        );
        assert_eq!(
            focus_after(&mut app, &ctx, size).as_deref(),
            Some(FIXED_TIME_STEP),
            "{size:?}: focus starts on Fixed time step"
        );
        // Space checks it: the fields take the starting values.
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Space, NONE)]);
        let out = frame_at(&mut app, &ctx, size, vec![]);
        for name in [
            "Time step size [s]",
            "Stop time [s]",
            "Time steps to run",
            "Save interval [s]",
            "Save interval in time steps",
            "Advection: First order",
            "Advection: Second order",
            "Apply",
            SOLVE_BUTTON_NAME,
            "Close",
        ] {
            on_screen(&out, name, size);
        }
        // A save interval that is not a whole number of time steps: the
        // warning names the saved times as it is typed.
        assert!(
            tab_to(&mut app, &ctx, size, "Save interval [s]"),
            "{size:?}"
        );
        type_over(&mut app, &ctx, size, "0.0025");
        let out = frame_at(&mut app, &ctx, size, vec![]);
        let said = statuses(&out);
        assert!(
            said.iter().any(|s| s.starts_with(
                "Warning: the save interval (0.0025 s) is not a whole number of time steps (0.001 s)"
            )),
            "{size:?}: {said:?}"
        );
        assert!(
            said.iter().any(|s| s
                .starts_with("Run control: 1000 time steps of 0.001 s to 1 s; 400 saved times")
                && s.contains("on disk")),
            "{size:?}: the estimate, with the case's background mesh: {said:?}"
        );
        // A stop time of 0 is refused with the reason; Apply is unavailable.
        assert!(tab_to(&mut app, &ctx, size, "Stop time [s]"), "{size:?}");
        type_over(&mut app, &ctx, size, "0");
        let out = frame_at(&mut app, &ctx, size, vec![]);
        assert!(
            statuses(&out)
                .iter()
                .any(|s| s == "Run control: the stop time must be after the start (0 s)"),
            "{size:?}"
        );
        assert!(
            !tab_to(&mut app, &ctx, size, "Apply"),
            "{size:?}: no Apply while refused"
        );
        assert_eq!(app.solve_settings.settings, SolveSettings::default());
        // A valid stop time, then Apply: one command.
        assert!(tab_to(&mut app, &ctx, size, "Stop time [s]"), "{size:?}");
        type_over(&mut app, &ctx, size, "0.01");
        let out = frame_at(&mut app, &ctx, size, vec![]);
        assert!(
            statuses(&out)
                .iter()
                .any(|s| s.contains("the flow is saved at 0.002, 0.005, 0.007, 0.01 s")),
            "{size:?}: {:?}",
            statuses(&out)
        );
        assert!(tab_to(&mut app, &ctx, size, "Apply"), "{size:?}");
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(
            app.solve_settings.settings.run_control,
            Some(RunControl {
                time_step: 0.001,
                stop_time: 0.01,
                time_steps: None,
                save_interval: SaveInterval::Seconds(0.0025),
            }),
            "{size:?}"
        );
        assert_eq!(
            app.history.undo_names(),
            vec![commands::EDIT_SOLVE_SETTINGS]
        );
        assert!(app.solve_dialog.is_some(), "{size:?}: Apply keeps it open");
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Escape, NONE)]);
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(app.solve_dialog.is_none(), "{size:?}: Escape closes it");
        assert_eq!(
            focus_after(&mut app, &ctx, size).as_deref(),
            Some("Solve"),
            "{size:?}: focus returns to the row"
        );
    }
}

/// Enter on the Solve row, its right-click menu's Solve… and the Ribbon's
/// Solve each open the dialog with the Scenario's settings.
#[test]
fn the_solve_row_its_menu_and_the_ribbon_open_the_dialog() {
    let size = SIZES[0];
    let dir = crate::test_dirs::tempdir().unwrap();
    let (mut app, _case, ctx) = ready(dir.path());
    assert!(app.apply_solve_settings(SolveSettings {
        advection: Advection::FirstOrder,
        run_control: Some(SHEDDING),
        ..Default::default()
    }));
    // Enter on the row.
    assert!(tree_row_to(&mut app, &ctx, size, "Solve"));
    frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
    let dialog = app.solve_dialog.take().expect("Enter opens it");
    assert_eq!(dialog.advection, Advection::FirstOrder);
    assert_eq!(dialog.fields.parse(), Ok(Some(SHEDDING)));
    // The menu.
    let items = app.solve_menu_items();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].label, SOLVE_ITEM);
    // The Ribbon.
    app.navigate(Route::Setup(MESH));
    // The case has results, so the Ribbon is on Results: back to Setup.
    frame_at(&mut app, &ctx, size, vec![]);
    app.ribbon.tab = crate::ribbon::Tab::Setup;
    // The Ribbon's Solve: the button described as the tree's Solve.
    let out = frame_at(&mut app, &ctx, size, vec![]);
    let at = centre_of(&out, |n| {
        n.role() == Role::Button
            && n.label() == Some("Solve")
            && n.description()
                .is_some_and(|d| d.contains("Design study tree"))
    })
    .expect("the Ribbon's Solve");
    frame_at(&mut app, &ctx, size, vec![egui::Event::PointerMoved(at)]);
    for pressed in [true, false] {
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: NONE,
            }],
        );
    }
    assert_eq!(app.selected_branch(), crate::study_tree::Branch::Solve);
    assert!(app.solve_dialog.is_some(), "the Ribbon's Solve opens it");
    app.solve_dialog = None;
    // While an operation runs: said, not opened.
    let (_keep, pick) = std::sync::mpsc::channel();
    app.folder_pick = Some(pick);
    app.open_solve_dialog(None);
    assert!(app.solve_dialog.is_none());
    assert_eq!(
        app.status,
        "Solve dialog unavailable while an operation runs"
    );
}

/// The dialog's Solve applies what it holds and starts the run with it
/// (#221: the only control that does): the case is written with the run
/// control first.
#[test]
fn solve_in_the_dialog_runs_with_its_settings() {
    let size = SIZES[0];
    let dir = crate::test_dirs::tempdir().unwrap();
    let (mut app, case, ctx) = ready(dir.path());
    // No saved results: this test is about the dialog's settings, not the
    // #202 stale-results confirmation.
    std::fs::remove_dir_all(case.join("0.5")).unwrap();
    app.open_solve_dialog(None);
    {
        let dialog = app.solve_dialog.as_mut().unwrap();
        dialog.fields = ControlFields::of(Some(SHEDDING));
        dialog.advection = Advection::FirstOrder;
    }
    // A modal's first frame lays it out unseen.
    frame_at(&mut app, &ctx, size, vec![]);
    // Clicked, and checked on the frame of the click: the document capture
    // that the run waits for finishes on a later frame.
    let at = named_centre(&frame_at(&mut app, &ctx, size, vec![]), SOLVE_BUTTON_NAME);
    frame_at(&mut app, &ctx, size, vec![egui::Event::PointerMoved(at)]);
    for pressed in [true, false] {
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: NONE,
            }],
        );
    }
    assert!(app.solve_dialog.is_none(), "{}", app.status);
    assert_eq!(
        app.solve_settings.settings,
        SolveSettings {
            advection: Advection::FirstOrder,
            run_control: Some(SHEDDING),
            ..Default::default()
        }
    );
    assert!(
        matches!(app.capture_dispatch(), Some(Command::Solve { path, .. }) if *path == case),
        "{}",
        app.status
    );
    let dict = std::fs::read_to_string(case.join("system/controlDict")).unwrap();
    assert!(dict.contains("deltaT          0.0005;"), "{dict}");
    let schemes = std::fs::read_to_string(case.join("system/fvSchemes")).unwrap();
    assert!(
        schemes.contains("div(phi,U)      Gauss upwind;"),
        "{schemes}"
    );
}

/// Run control and advection set in the dialog give the same controlDict
/// and fvSchemes as the same JSON given to `fluidcraft new
/// --solve-settings`.
#[test]
fn the_dialog_writes_what_the_command_line_writes() {
    use clap::Parser;
    let dir = crate::test_dirs::tempdir().unwrap();
    let json = r#"{"advection":"first_order","run_control":{"time_step":0.0005,"stop_time":2.5,"time_steps":4000,"save_interval":{"seconds":0.005}}}"#;
    let cli = dir.path().join("cli");
    let args = fluidcraft::cli::Args::try_parse_from([
        "fluidcraft",
        "new",
        cli.to_str().unwrap(),
        "--solve-settings",
        json,
    ])
    .unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(fluidcraft::cli::run(args)).unwrap();
    let mut app = Workspace::default();
    app.open_solve_dialog(None);
    let mut dialog = app.solve_dialog.clone().unwrap();
    dialog.fields = ControlFields {
        fixed: true,
        time_step: "0.0005".into(),
        stop_time: "2.5".into(),
        time_steps: "4000".into(),
        save_interval: "0.005".into(),
        save_in_steps: false,
    };
    dialog.advection = Advection::FirstOrder;
    let settings = SolveSettings {
        advection: dialog.advection,
        run_control: dialog.fields.parse().unwrap(),
        ..Default::default()
    };
    assert!(app.apply_solve_settings(settings));
    let window = dir.path().join("window");
    app.case = window.to_string_lossy().into_owned();
    runtime
        .block_on(fluidcraft::cli::run(fluidcraft::cli::Args {
            command: app.create_command(),
        }))
        .unwrap();
    for file in ["system/controlDict", "system/fvSchemes"] {
        let read = |case: &std::path::Path| std::fs::read_to_string(case.join(file)).unwrap();
        assert_eq!(read(&window), read(&cli), "{file}");
    }
}

/// Second order is what a new study and a study saved before the dialog
/// open with, and the dialog shows it.
#[test]
fn second_order_is_selected_for_a_new_and_an_older_study() {
    let mut new = Workspace::default();
    let mut older = Workspace::default();
    older.apply_setup_value(&json!({"ranks": 2, "domain_enabled": false}), false);
    for app in [&mut new, &mut older] {
        app.open_solve_dialog(None);
        let dialog = app.solve_dialog.as_ref().unwrap();
        assert_eq!(dialog.advection, Advection::SecondOrder);
        assert_eq!(dialog.fields.parse(), Ok(None), "run control generated");
    }
}

/// The three ways to ask for a solve (#221): right-click on the Solve row →
/// Solve…, the toolbar's Solve and F8.
#[derive(Clone, Copy, Debug)]
enum AskForSolve {
    TreeMenu,
    Toolbar,
    F8,
}

/// Ask for a solve the way `ask` does, from a frame where focus is on the
/// Solve row (F8) or where the pointer is used (the menu, the toolbar).
fn ask_for_solve(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2, ask: AskForSolve) {
    use crate::geometry_import::gui_tests::{click_at, node_centre};
    match ask {
        AskForSolve::TreeMenu => {
            let row = app
                .study_tree
                .rows
                .iter()
                .find(|r| r.id == crate::study_tree::Branch::Solve.id())
                .expect("the Solve row")
                .rect
                .center();
            click_at(app, ctx, size, row, egui::PointerButton::Secondary, NONE);
            let item = node_centre(frame_at(app, ctx, size, vec![]), SOLVE_ITEM);
            click_at(app, ctx, size, item, egui::PointerButton::Primary, NONE);
        }
        AskForSolve::Toolbar => {
            let solve = node_centre(frame_at(app, ctx, size, vec![]), crate::toolbar::SOLVE_NAME);
            click_at(app, ctx, size, solve, egui::PointerButton::Primary, NONE);
        }
        AskForSolve::F8 => {
            frame_at(app, ctx, size, vec![key(egui::Key::F8, NONE)]);
        }
    }
}

/// Right-click → Solve…, the toolbar's Solve and F8 all open the Solve
/// dialog with the Scenario's settings, on the Control tab with focus on
/// Fixed time step; none of them starts a run or lists what Solve needs,
/// and Escape returns focus to where the request came from. At 1280×800
/// and 900×600.
#[test]
fn every_way_to_ask_for_a_solve_opens_the_solve_dialog() {
    for size in SIZES {
        for ask in [AskForSolve::TreeMenu, AskForSolve::Toolbar, AskForSolve::F8] {
            let dir = crate::test_dirs::tempdir().unwrap();
            let (mut app, _case, ctx) = ready(dir.path());
            // Ready but with kept results: a run would start or ask first.
            assert!(app.apply_solve_settings(SolveSettings {
                advection: Advection::FirstOrder,
                run_control: Some(SHEDDING),
                ..Default::default()
            }));
            for _ in 0..2 {
                frame_at(&mut app, &ctx, size, vec![]);
            }
            // F8 from the Solve row: focus goes back there.
            if matches!(ask, AskForSolve::F8) {
                assert!(tree_row_to(&mut app, &ctx, size, "Solve"), "{size:?}");
            }
            ask_for_solve(&mut app, &ctx, size, ask);
            assert!(
                app.capture_dispatch().is_none() && app.job.is_none(),
                "{size:?} {ask:?}: no run starts"
            );
            assert!(app.toolbar.stale_prompt.is_none(), "{size:?} {ask:?}");
            assert!(!app.toolbar.readiness_open, "{size:?} {ask:?}");
            let dialog = app
                .solve_dialog
                .as_ref()
                .unwrap_or_else(|| panic!("{size:?} {ask:?}: the dialog opens: {}", app.status));
            assert_eq!(dialog.tab, Tab::Control, "{size:?} {ask:?}");
            assert_eq!(dialog.advection, Advection::FirstOrder, "{size:?} {ask:?}");
            assert_eq!(
                dialog.fields.parse(),
                Ok(Some(SHEDDING)),
                "{size:?} {ask:?}"
            );
            let out = frame_at(&mut app, &ctx, size, vec![]);
            let t = out.platform_output.accesskit_update.clone().unwrap();
            assert!(
                t.nodes
                    .iter()
                    .any(|(_, n)| n.role() == Role::Dialog && n.label() == Some(TITLE)),
                "{size:?} {ask:?}: the dialog is named"
            );
            assert_eq!(
                focus_after(&mut app, &ctx, size).as_deref(),
                Some(FIXED_TIME_STEP),
                "{size:?} {ask:?}: focus starts on Fixed time step"
            );
            frame_at(&mut app, &ctx, size, vec![key(egui::Key::Escape, NONE)]);
            frame_at(&mut app, &ctx, size, vec![]);
            assert!(app.solve_dialog.is_none(), "{size:?} {ask:?}");
            let back = match ask {
                AskForSolve::TreeMenu | AskForSolve::F8 => "Solve",
                AskForSolve::Toolbar => crate::toolbar::SOLVE_NAME,
            };
            assert_eq!(
                focus_after(&mut app, &ctx, size).as_deref(),
                Some(back),
                "{size:?} {ask:?}: focus returns"
            );
            assert!(app.capture_dispatch().is_none(), "{size:?} {ask:?}");
        }
    }
}

/// #241: the Solve dialog warns of a Courant number above the limit as the
/// time step is typed: the owner's diverged case's settings (0.01 s steps,
/// 2 mm cells, 1 m/s inflow) say the number, the limit and a safe time
/// step, before the run starts.
#[test]
fn the_dialog_warns_of_a_courant_number_above_the_limit() {
    let mut app = Workspace::default();
    app.domain.setup = fluidcraft::domain::Setup {
        cell_size: 0.002,
        ..Default::default()
    };
    app.domain.setup.faces.set(
        fluidcraft::domain::Face::XMin,
        fluidcraft::internal_flow::Boundary::velocity(1.0),
    );
    let run = RunControl {
        time_step: 0.01,
        stop_time: 1.0,
        time_steps: None,
        save_interval: SaveInterval::Seconds(0.1),
    };
    let mut dialog = SolveDialog {
        tab: Tab::Control,
        fields: ControlFields::of(Some(run)),
        advection: Advection::default(),
        mode: RunMode::default(),
        iterations: String::new(),
        convergence: 0.0,
        report: None,
        first: false,
        back: None,
    };
    let lines = app.control_report(&mut dialog, run);
    assert!(
        lines.iter().any(|line| line.starts_with(
            "Warning: the time step of 0.01 s gives a Courant number of 5 (1 m/s inflow over \
             2 mm cells; the limit is 1)."
        )),
        "{lines:?}"
    );
    // The suggested step is an estimate with the documented margin (#241's
    // review): 0.002 / 4, and the text says local speeds can be higher.
    assert!(
        lines.iter().any(|line| line.contains(
            "a time step of 0.0005 s or smaller is estimated to keep the Courant number at or \
             below 1 at the inflow speed"
        )),
        "{lines:?}"
    );
    // At a time step within the limit: no warning.
    let safe = RunControl {
        time_step: 0.002,
        ..run
    };
    let lines = app.control_report(&mut dialog, safe);
    assert!(
        !lines.iter().any(|line| line.contains("Courant")),
        "{lines:?}"
    );
}
