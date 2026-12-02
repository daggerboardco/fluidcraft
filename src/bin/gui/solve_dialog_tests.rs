//! The Solve dialog (#153): its keyboard and screen-reader route at
//! 900×600 and 1280×800, the Reynolds number hint, the inlet turbulence
//! controls, and Materials and Solve without a task pane.
use super::super::study_tree::Branch;
use super::*;
use crate::geometry_import::gui_tests::step_pipe;
use crate::stage_layout_tests::{context, focus_label, frame_at, key, labels, tree_row_to, SIZES};
use egui::accesskit::Role;
use fluidcraft::internal_flow::{Boundary, Momentum};

const NONE: egui::Modifiers = egui::Modifiers::NONE;

/// The STEP pipe (10 mm across) with Internal flow and water, on Solve.
fn pipe(name: &str) -> (Workspace, std::path::PathBuf) {
    let (mut app, root) = step_pipe(name);
    app.domain.set_internal(true);
    app.apply_material(&["body".into()], "default/fluid/water");
    app.navigate(Route::Setup(SOLVE));
    app.history.clear();
    (app, root)
}

/// Shift+F10 (or the Menu key) on the Solve row opens its menu; Solve
/// settings… opens the dialog, named "Solve", focus on its Physics tab;
/// the Physics and Control tabs hold their named controls; Escape closes
/// it and focus returns to the row.
#[test]
fn the_solve_row_is_a_keyboard_and_screen_reader_route() {
    let ctx = context();
    for size in SIZES {
        for menu_key in [
            key(egui::Key::F10, egui::Modifiers::SHIFT),
            key(egui::Key::Menu, NONE),
        ] {
            let (mut app, root) = pipe("solve-keys");
            frame_at(&mut app, &ctx, size, vec![]);
            assert!(tree_row_to(&mut app, &ctx, size, "Solve"), "{size:?}");
            frame_at(&mut app, &ctx, size, vec![menu_key.clone()]);
            let mut opened = false;
            for _ in 0..8 {
                let f = focus_label(frame_at(&mut app, &ctx, size, vec![]));
                if f.as_deref() == Some(SOLVE_SETTINGS_ITEM) {
                    frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
                    opened = true;
                    break;
                }
            }
            assert!(opened, "{size:?}: the menu's item has focus");
            frame_at(&mut app, &ctx, size, vec![]);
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
                    && n.label() == Some("Physics")
                    && n.is_selected() == Some(true)),
                "{size:?}: the Physics tab, selected"
            );
            let mut focus = None;
            for _ in 0..4 {
                focus = focus_label(frame_at(&mut app, &ctx, size, vec![]));
            }
            assert_eq!(focus.as_deref(), Some("Physics"), "{size:?}");
            let names = labels(frame_at(&mut app, &ctx, size, vec![]));
            for name in [
                "Flow type: Internal flow",
                "Momentum model: Laminar",
                "Close",
            ] {
                assert!(
                    names.iter().any(|n| n == name),
                    "{size:?}: {name} in {names:?}"
                );
            }
            // Enter on the Control tab: Ranks and the OpenFOAM in use.
            let mut on_control = false;
            for _ in 0..4 {
                frame_at(&mut app, &ctx, size, vec![key(egui::Key::Tab, NONE)]);
                if focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref() == Some("Control")
                {
                    frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
                    on_control = true;
                    break;
                }
            }
            assert!(on_control, "{size:?}: Tab reaches the Control tab");
            frame_at(&mut app, &ctx, size, vec![]);
            let names = labels(frame_at(&mut app, &ctx, size, vec![]));
            assert!(names.iter().any(|n| n == "Ranks"), "{size:?}: {names:?}");
            assert!(
                names.iter().any(|n| n.starts_with("OpenFOAM: ")),
                "{size:?}: {names:?}"
            );
            frame_at(&mut app, &ctx, size, vec![key(egui::Key::Escape, NONE)]);
            frame_at(&mut app, &ctx, size, vec![]);
            assert!(app.solve_dialog.is_none(), "{size:?}: closed");
            let mut focus = None;
            for _ in 0..4 {
                focus = focus_label(frame_at(&mut app, &ctx, size, vec![]));
            }
            assert_eq!(
                focus.as_deref(),
                Some("Solve"),
                "{size:?}: focus returns to the row"
            );
            let _ = std::fs::remove_dir_all(root);
        }
    }
}

/// The estimated Reynolds number U D / ν at the fastest inlet: laminar at
/// the pipe example's 0.1 m/s in water (about 1,000), a hint to choose
/// k-omega SST at 1 m/s.
#[test]
fn the_physics_tab_estimates_the_reynolds_number() {
    let (mut app, root) = pipe("solve-reynolds");
    app.open_solve_dialog(SolveTab::Physics, None);
    let dialog = app.solve_dialog.clone().unwrap();
    let line = app.reynolds_line(&dialog);
    assert!(line.starts_with("Estimated Reynolds number: "), "{line}");
    let re: f64 = line
        .trim_start_matches("Estimated Reynolds number: ")
        .split(' ')
        .next()
        .unwrap()
        .replace(',', "")
        .parse()
        .unwrap();
    assert!((900.0..1100.0).contains(&re), "{line}");
    assert!(line.contains("laminar below about 2,300"), "{line}");
    if let Some(flow) = app.domain.setup.internal.as_mut() {
        flow.boundaries
            .insert("inlet".into(), Boundary::velocity(1.0));
    }
    let line = app.reynolds_line(&dialog);
    assert!(line.contains("consider k-omega SST"), "{line}");
    // No fluid: said, not guessed.
    app.materials = Default::default();
    assert_eq!(
        app.reynolds_line(&dialog),
        "Estimated Reynolds number: assign a fluid in Materials first."
    );
    let _ = std::fs::remove_dir_all(root);
}

/// With k-omega SST the Physics tab holds the inlet turbulence: intensity
/// and the length scale (automatic from the inlet, or typed).
#[test]
fn the_physics_tab_holds_the_inlet_turbulence_for_sst() {
    let ctx = context();
    for size in SIZES {
        let (mut app, root) = pipe("solve-sst");
        if let Some(flow) = app.domain.setup.internal.as_mut() {
            flow.momentum = Momentum::SST_DEFAULT;
        }
        app.open_solve_dialog(SolveTab::Physics, None);
        frame_at(&mut app, &ctx, size, vec![]);
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        for name in [
            "Momentum model: k-omega SST (RAS)",
            "Inlet turbulence intensity [%]",
            "Mixing length from the inlet (0.07 × hydraulic diameter)",
        ] {
            assert!(
                names.iter().any(|n| n == name),
                "{size:?}: {name} in {names:?}"
            );
        }
        let _ = std::fs::remove_dir_all(root);
    }
}

/// Materials and Solve have no task pane: their controls are in Edit
/// material… and the Solve dialog.
#[test]
fn materials_and_solve_have_no_task_pane() {
    let ctx = context();
    for size in SIZES {
        let (mut app, root) = pipe("solve-no-pane");
        app.menu_bar.task_pane = true;
        for branch in [Branch::Materials, Branch::Solve] {
            app.select_branch(branch);
            frame_at(&mut app, &ctx, size, vec![]);
            let names = labels(frame_at(&mut app, &ctx, size, vec![]));
            for gone in ["Flow type: Internal flow", "Start simulation", "Ranks"] {
                assert!(
                    !names.iter().any(|n| n == gone),
                    "{size:?} {branch:?}: {gone}"
                );
            }
        }
        let _ = std::fs::remove_dir_all(root);
    }
}

/// Review of #203 (ADR 0015): the Physics tab's Flow type, Momentum model,
/// inlet turbulence intensity and length scale are named commands, each
/// undone and redone exactly; setting a value it has records nothing.
#[test]
fn the_physics_settings_are_named_undoable_commands() {
    let (mut app, root) = pipe("solve-commands");
    let sst = |intensity: f64, length: Option<f64>| Momentum::KOmegaSst {
        turbulence_intensity: intensity,
        mixing_length: length,
    };
    let momentum = |app: &Workspace| app.domain.setup.internal.as_ref().unwrap().momentum.clone();
    assert!(app.set_momentum(Momentum::SST_DEFAULT));
    assert!(app.set_momentum(sst(0.1, None)));
    assert!(app.set_momentum(sst(0.1, Some(0.002))));
    assert!(!app.set_momentum(sst(0.1, Some(0.002))), "unchanged");
    assert!(app.set_flow_type(false));
    assert!(!app.set_flow_type(false), "unchanged");
    assert!(!app.domain.internal());
    assert_eq!(
        app.history.undo_names(),
        vec![
            commands::MOMENTUM_MODEL,
            commands::INLET_TURBULENCE_INTENSITY,
            commands::INLET_LENGTH_SCALE,
            commands::FLOW_TYPE,
        ]
    );
    app.undo();
    assert!(app.domain.internal());
    assert_eq!(app.status, "Undo Flow type. Flow type: Internal flow.");
    // Internal flow comes back with what it had.
    assert_eq!(momentum(&app), sst(0.1, Some(0.002)));
    app.undo();
    assert_eq!(momentum(&app), sst(0.1, None));
    assert!(
        app.status.starts_with("Undo Inlet length scale. "),
        "{}",
        app.status
    );
    app.undo();
    assert_eq!(momentum(&app), Momentum::SST_DEFAULT);
    app.undo();
    assert_eq!(momentum(&app), Momentum::default());
    assert_eq!(app.status, "Undo Momentum model. Momentum model: Laminar.");
    for _ in 0..4 {
        app.redo();
    }
    assert!(!app.domain.internal());
    app.undo();
    assert_eq!(momentum(&app), sst(0.1, Some(0.002)));
    let _ = std::fs::remove_dir_all(root);
}

/// The dialog's own fields go through those commands: typing an intensity
/// is one command when the field is left, not one per keystroke.
#[test]
fn the_physics_tab_records_its_changes_as_commands() {
    let ctx = context();
    let size = SIZES[1];
    let (mut app, root) = pipe("solve-tab-commands");
    assert!(app.set_momentum(Momentum::SST_DEFAULT));
    app.open_solve_dialog(SolveTab::Physics, None);
    frame_at(&mut app, &ctx, size, vec![]);
    // Type 12 into the intensity, then leave the field.
    let mut typed = false;
    for _ in 0..12 {
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Tab, NONE)]);
        let f = focus_label(frame_at(&mut app, &ctx, size, vec![]));
        if f.as_deref() == Some("Inlet turbulence intensity [%]") {
            frame_at(
                &mut app,
                &ctx,
                size,
                vec![key(egui::Key::A, egui::Modifiers::COMMAND)],
            );
            for c in ["1", "2"] {
                frame_at(&mut app, &ctx, size, vec![egui::Event::Text(c.into())]);
                assert_eq!(
                    app.history.undo_names(),
                    vec![commands::MOMENTUM_MODEL],
                    "nothing recorded while typing"
                );
            }
            // Enter ends the edit: one command.
            frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
            frame_at(&mut app, &ctx, size, vec![]);
            typed = true;
            break;
        }
    }
    assert!(typed, "Tab reaches the intensity");
    assert_eq!(
        app.history.undo_names(),
        vec![
            commands::MOMENTUM_MODEL,
            commands::INLET_TURBULENCE_INTENSITY
        ]
    );
    let flow = app.domain.setup.internal.as_ref().unwrap();
    assert!(
        matches!(flow.momentum, Momentum::KOmegaSst { turbulence_intensity, .. } if (turbulence_intensity - 0.12).abs() < 1e-9),
        "{:?}",
        flow.momentum
    );
    let _ = std::fs::remove_dir_all(root);
}
/// Gravity (#154, docs/adr/0017) in the Physics tab: off by default; the
/// Gravity check box turns it on at −Z, 9.80665 m/s², with its direction
/// and size as named controls; liquid openings into air at different
/// heights are warned about, in the dialog and when Solve starts.
#[test]
fn gravity_is_set_in_the_physics_tab_and_warns_for_openings_at_heights() {
    let ctx = context();
    for size in SIZES {
        let (mut app, root) = pipe("solve-gravity");
        assert_eq!(app.domain.setup.internal.as_ref().unwrap().gravity, None);
        app.open_solve_dialog(SolveTab::Physics, None);
        frame_at(&mut app, &ctx, size, vec![]);
        let t = frame_at(&mut app, &ctx, size, vec![])
            .platform_output
            .accesskit_update
            .unwrap();
        let (id, _) = t
            .nodes
            .iter()
            .find(|(_, n)| n.role() == Role::CheckBox && n.label() == Some("Gravity"))
            .expect("the Gravity check box");
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![egui::Event::AccessKitActionRequest(
                egui::accesskit::ActionRequest {
                    action: egui::accesskit::Action::Click,
                    target_tree: egui::accesskit::TreeId::ROOT,
                    target_node: *id,
                    data: None,
                },
            )],
        );
        assert_eq!(
            app.domain.setup.internal.as_ref().unwrap().gravity,
            Some([0.0, 0.0, -9.80665]),
            "{size:?}"
        );
        frame_at(&mut app, &ctx, size, vec![]);
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        for name in ["Gravity direction: −Z", "Gravity [m/s²]"] {
            assert!(
                names.iter().any(|n| n == name),
                "{size:?}: {name} in {names:?}"
            );
        }
        assert!(
            !names
                .iter()
                .any(|n| n == fluidcraft::internal_flow::OPENINGS_AT_HEIGHTS),
            "{size:?}: no warning while the same fluid is outside"
        );
        // Both ends open into air (another fluid): the warning.
        if let Some(flow) = app.domain.setup.internal.as_mut() {
            for end in ["inlet", "outlet"] {
                flow.boundaries.insert(
                    end.into(),
                    Boundary::PressureOutlet {
                        pressure_pa: 0.0,
                        absolute: false,
                        total: true,
                        other_fluid: true,
                    },
                );
            }
        }
        frame_at(&mut app, &ctx, size, vec![]);
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        assert!(
            names
                .iter()
                .any(|n| n == fluidcraft::internal_flow::OPENINGS_AT_HEIGHTS),
            "{size:?}: {names:?}"
        );
        app.status = "Running…".into();
        app.say_solve_warnings();
        assert!(
            app.status
                .ends_with(fluidcraft::internal_flow::OPENINGS_AT_HEIGHTS),
            "{}",
            app.status
        );
        let _ = std::fs::remove_dir_all(root);
    }
}

/// Each Pressure condition says what is outside it (#154): its Outside
/// combo, and the condition's text when another fluid is.
#[test]
fn a_pressure_condition_says_what_is_outside() {
    let ctx = context();
    let (mut app, root) = pipe("solve-outside");
    app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
    app.open_boundary_dialog(
        Some(crate::boundary_conditions::Subject::Region {
            original: Some("outlet".into()),
        }),
        None,
    );
    frame_at(&mut app, &ctx, SIZES[0], vec![]);
    let names = labels(frame_at(&mut app, &ctx, SIZES[0], vec![]));
    assert!(
        names.iter().any(|n| n == "Outside: The same fluid"),
        "{names:?}"
    );
    let other = Boundary::PressureOutlet {
        pressure_pa: 0.0,
        absolute: false,
        total: false,
        other_fluid: true,
    };
    assert_eq!(
        app.condition_text("outlet", &other),
        "Pressure 0 Pa (gage, static, another fluid outside)"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// Results say when the pressure includes the height (#154).
#[test]
fn the_pressure_note_says_it_includes_the_height() {
    let field = fluidcraft::fields::Field {
        source: Default::default(),
        time: "1".into(),
        name: "p".into(),
        vector: false,
        dimensions: [1., -1., -2., 0., 0., 0., 0.],
        values: vec![0.0],
        range: [0.0, 0.0],
        density_kg_m3: Some(1000.0),
        density_error: None,
        gravity: Some([0.0, 0.0, -9.80665]),
    };
    let note = crate::fields::pressure_note(&field, &Default::default()).unwrap();
    assert!(note.ends_with("is added back."), "{note}");
    assert!(note.contains("It includes the height"), "{note}");
}

/// Review of #205 (ADR 0015): gravity changes are the named command
/// Gravity: the check box, Undo and Redo, with what they say.
#[test]
fn gravity_is_a_named_undoable_command() {
    let ctx = context();
    let size = SIZES[1];
    let (mut app, root) = pipe("solve-gravity-command");
    app.open_solve_dialog(SolveTab::Physics, None);
    frame_at(&mut app, &ctx, size, vec![]);
    let t = frame_at(&mut app, &ctx, size, vec![])
        .platform_output
        .accesskit_update
        .unwrap();
    let (id, _) = (t.nodes.iter())
        .find(|(_, n)| n.role() == Role::CheckBox && n.label() == Some("Gravity"))
        .expect("the Gravity check box");
    frame_at(
        &mut app,
        &ctx,
        size,
        vec![egui::Event::AccessKitActionRequest(
            egui::accesskit::ActionRequest {
                action: egui::accesskit::Action::Click,
                target_tree: egui::accesskit::TreeId::ROOT,
                target_node: *id,
                data: None,
            },
        )],
    );
    frame_at(&mut app, &ctx, size, vec![]);
    assert_eq!(app.history.undo_names(), vec![commands::GRAVITY]);
    let gravity = |app: &Workspace| app.domain.setup.internal.as_ref().unwrap().gravity;
    assert_eq!(gravity(&app), Some([0.0, 0.0, -9.80665]));
    app.undo();
    assert_eq!(gravity(&app), None);
    assert_eq!(app.status, "Undo Gravity. Gravity: off.");
    app.redo();
    assert_eq!(gravity(&app), Some([0.0, 0.0, -9.80665]));
    assert_eq!(app.status, "Redo Gravity. Gravity: 9.80665 m/s² toward −Z.");
    assert!(app.set_gravity(Some([3.0, 0.0, -4.0])));
    assert!(!app.set_gravity(Some([3.0, 0.0, -4.0])), "unchanged");
    app.undo();
    app.redo();
    assert_eq!(
        app.status,
        "Redo Gravity. Gravity: 5 m/s² toward (0.6, 0, −0.8)."
    );
    let _ = std::fs::remove_dir_all(root);
}

/// Review of #205: a magnitude typed while the direction is not along an
/// axis scales gravity along that direction (it was ignored), as one
/// Gravity command when the field is left.
#[test]
fn a_magnitude_typed_with_another_direction_keeps_the_direction() {
    let ctx = context();
    let size = SIZES[1];
    let (mut app, root) = pipe("solve-gravity-other");
    assert!(app.set_gravity(Some([3.0, 0.0, -4.0])));
    app.history.clear();
    app.open_solve_dialog(SolveTab::Physics, None);
    frame_at(&mut app, &ctx, size, vec![]);
    let names = labels(frame_at(&mut app, &ctx, size, vec![]));
    assert!(
        names.iter().any(|n| n == "Gravity direction: Other"),
        "{names:?}"
    );
    let mut typed = false;
    for _ in 0..20 {
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Tab, NONE)]);
        let f = focus_label(frame_at(&mut app, &ctx, size, vec![]));
        if f.as_deref() == Some("Gravity [m/s²]") {
            frame_at(
                &mut app,
                &ctx,
                size,
                vec![key(egui::Key::A, egui::Modifiers::COMMAND)],
            );
            frame_at(&mut app, &ctx, size, vec![egui::Event::Text("10".into())]);
            assert!(app.history.undo_names().is_empty(), "nothing while typing");
            frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
            frame_at(&mut app, &ctx, size, vec![]);
            typed = true;
            break;
        }
    }
    assert!(typed, "Tab reaches the magnitude");
    let g = app.domain.setup.internal.as_ref().unwrap().gravity.unwrap();
    for (got, want) in g.iter().zip([6.0, 0.0, -8.0]) {
        assert!((got - want).abs() < 1e-9, "{g:?}");
    }
    assert_eq!(app.history.undo_names(), vec![commands::GRAVITY]);
    let _ = std::fs::remove_dir_all(root);
}

/// Review of #205 (ADR 0017): the openings warning is a liquid's: a gas
/// with openings into another fluid at different heights is not warned.
#[test]
fn a_gas_is_not_warned_about_openings_at_heights() {
    let (mut app, root) = pipe("solve-gravity-gas");
    assert!(app.set_gravity(Some([0.0, 0.0, -9.80665])));
    if let Some(flow) = app.domain.setup.internal.as_mut() {
        for end in ["inlet", "outlet"] {
            flow.boundaries.insert(
                end.into(),
                Boundary::PressureOutlet {
                    pressure_pa: 0.0,
                    absolute: false,
                    total: true,
                    other_fluid: true,
                },
            );
        }
    }
    let surface = app.fluid_surface().unwrap();
    assert_eq!(
        app.gravity_warnings(&surface),
        vec![fluidcraft::internal_flow::OPENINGS_AT_HEIGHTS]
    );
    app.apply_material(&["body".into()], "default/fluid/dry_air");
    assert!(app.gravity_warnings(&surface).is_empty());
    let _ = std::fs::remove_dir_all(root);
}
