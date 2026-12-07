//! Initial conditions in the window (#151): the defaults, the named
//! command and what it writes, saving and opening, fluid bodies that
//! disagree, and the keyboard and screen-reader routes at 900×600 and
//! 1280×800.
use super::super::study_tree::Branch;
use super::*;
use crate::geometry_import::gui_tests::step_pipe;
use crate::stage_layout_tests::{context, focus_label, frame_at, key, tree_row_to, SIZES};
use egui::accesskit::Role;
use fluidcraft::geometry_tree::Key;
use fluidcraft::units::{Quantity, Unit};

const NONE: egui::Modifiers = egui::Modifiers::NONE;
const SOLID: &str = "default/solid/fr-4-laminate-bare-no-copper";

/// The STEP pipe in External flow with water in the flow box and a solid
/// body: one fluid body, the flow box.
fn external_pipe(name: &str) -> (Workspace, std::path::PathBuf) {
    let (mut app, root) = step_pipe(name);
    app.domain.enabled = true;
    app.domain.set_internal(false);
    app.documents.last_recovery = Some(std::time::Instant::now());
    app.give_water();
    assert!(app.apply_material(&[Key::Body.text()], SOLID));
    app.history.clear();
    (app, root)
}

fn flow_box() -> String {
    Key::FlowBox.text()
}

/// Wait a few frames, then the label of the focused control.
fn focus_after(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2) -> Option<String> {
    for _ in 0..3 {
        frame_at(app, ctx, size, vec![]);
    }
    focus_label(frame_at(app, ctx, size, vec![]))
}

/// A new study solves with the defaults without opening anything: the
/// branch says Defaults with a tick and the case starts at rest.
#[test]
fn a_new_study_starts_at_rest_without_opening_initial_conditions() {
    let (app, root) = external_pipe("initial-defaults");
    assert_eq!(app.fluid_body_keys(), vec![flow_box()]);
    assert_eq!(app.branch_settings(Branch::InitialConditions), DEFAULTS);
    assert_eq!(
        app.branch_mark(Branch::InitialConditions),
        study_tree::Mark::Done
    );
    assert_eq!(
        app.case_initial(),
        Ok(fluidcraft::initial::Initial::AT_REST)
    );
    assert_eq!(app.initial_needs(), None);
    let fluidcraft::cli::Command::New { initial, .. } = app.create_command() else {
        panic!("a New command");
    };
    assert_eq!(
        initial.as_deref(),
        Some(&fluidcraft::initial::Initial::AT_REST)
    );
    let _ = std::fs::remove_dir_all(root);
}

/// Setting a velocity is the named command "Edit initial condition": the
/// branch counts it, the case is created with it, Undo puts the defaults
/// back.
#[test]
fn a_set_initial_velocity_is_a_named_command_that_reaches_the_case() {
    let (mut app, root) = external_pipe("initial-command");
    let initial = fluidcraft::initial::Initial {
        velocity: [0.2, 0.0, 0.0],
        pressure_pa: 0.0,
    };
    assert!(app.apply_initial(initial));
    assert!(!app.apply_initial(initial), "nothing changes");
    assert_eq!(app.history.undo_names(), vec![commands::EDIT_INITIAL]);
    assert_eq!(
        app.branch_settings(Branch::InitialConditions),
        "1 condition"
    );
    assert!(
        app.status
            .contains("External volume: velocity x 0.2 m/s, y 0 m/s, z 0 m/s; 0 Pa gage."),
        "{}",
        app.status
    );
    assert_eq!(app.case_initial(), Ok(initial));
    let fluidcraft::cli::Command::New { initial: sent, .. } = app.create_command() else {
        panic!("a New command");
    };
    assert_eq!(sent.as_deref(), Some(&initial));
    // A pressure as well: two set values.
    let both = fluidcraft::initial::Initial {
        pressure_pa: 150.0,
        ..initial
    };
    assert!(app.apply_initial(both));
    assert_eq!(
        app.branch_settings(Branch::InitialConditions),
        "2 conditions"
    );
    app.undo();
    assert_eq!(app.case_initial(), Ok(initial));
    app.undo();
    assert_eq!(app.branch_settings(Branch::InitialConditions), DEFAULTS);
    assert!(
        app.initial_conditions.is_empty(),
        "the defaults keep no entry"
    );
    app.redo();
    assert_eq!(app.case_initial(), Ok(initial));
    // A value that is not a number is refused and records nothing.
    let bad = fluidcraft::initial::Initial {
        velocity: [f64::NAN, 0.0, 0.0],
        pressure_pa: 0.0,
    };
    assert!(!app.apply_initial(bad));
    let _ = std::fs::remove_dir_all(root);
}

/// The created case's 0/U and 0/p start from the set values: the window's
/// New command, run as the window runs it.
#[test]
fn the_case_is_written_with_the_set_initial_condition() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let mut app = Workspace {
        case: dir.path().join("case").to_string_lossy().into_owned(),
        ..Default::default()
    };
    app.domain.enabled = true;
    app.give_water();
    let rho = app.scenario_snapshot().unwrap().density_kg_m3;
    assert!(app.apply_initial(fluidcraft::initial::Initial {
        velocity: [0.05, 0.0, 0.0],
        pressure_pa: 2.0 * rho,
    }));
    assert_eq!(app.creation_blocker(), None);
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(fluidcraft::cli::run(fluidcraft::cli::Args {
            command: app.create_command(),
        }))
        .unwrap();
    let read = |f: &str| std::fs::read_to_string(dir.path().join("case").join(f)).unwrap();
    assert!(
        read("0/U").contains("internalField uniform (0.05 0 0);"),
        "{}",
        read("0/U")
    );
    let p = read("0/p");
    let value: f64 = p
        .lines()
        .find_map(|l| l.strip_prefix("internalField uniform "))
        .and_then(|v| v.trim_end_matches(';').parse().ok())
        .unwrap();
    assert!((value - 2.0).abs() < 1e-9, "{p}");
}

/// An initial pressure needs the fluid's density, and fluid bodies that
/// start differently (only from a document saved before the condition was
/// shared) are refused: both stop the case being created and show on the
/// branch.
#[test]
fn a_pressure_without_a_fluid_or_bodies_that_disagree_are_reported() {
    let (mut app, root) = external_pipe("initial-needs");
    // Both bodies fluid: the flow box set, the body left at rest.
    app.give_water();
    assert_eq!(app.fluid_body_keys().len(), 2);
    let moving = fluidcraft::initial::Initial {
        velocity: [0.1, 0.0, 0.0],
        pressure_pa: 0.0,
    };
    app.initial_conditions.set.insert(flow_box(), moving);
    let why = app.initial_needs().unwrap();
    assert!(why.contains("start differently"), "{why}");
    // The pipe's flow box is not set in this fixture, which Geometry
    // reports first; the needs line still blocks the case.
    assert!(app.creation_blocker().is_some());
    assert!(matches!(
        app.branch_mark(Branch::InitialConditions),
        study_tree::Mark::Needs(_)
    ));
    // Apply sets every fluid body: they agree again.
    assert!(app.apply_initial(moving));
    assert_eq!(app.initial_of(&Key::Body.text()), moving);
    assert_eq!(app.initial_needs(), None);
    // No fluid at all: a pressure cannot be written.
    let mut app = Workspace {
        case: "case".into(),
        ..Default::default()
    };
    app.domain.enabled = true;
    app.initial_conditions.set.insert(
        Key::FlowBox.text(),
        fluidcraft::initial::Initial {
            velocity: [0.0; 3],
            pressure_pa: 10.0,
        },
    );
    // Without a fluid body no condition applies: the defaults.
    assert_eq!(app.initial_needs(), None);
    app.open_initial_dialog(None, None);
    assert!(app.initial_dialog.is_none());
    assert_eq!(app.status, NEEDS_FLUID_BODY);
    let _ = std::fs::remove_dir_all(root);
}

/// #151 review: one initial condition for every fluid body, until the case
/// can be written per body. Apply sets them all as one command, and the
/// dialog names every fluid body and says so.
#[test]
fn the_initial_condition_applies_to_every_fluid_body() {
    let (mut app, root) = external_pipe("initial-shared");
    app.give_water();
    let bodies = app.fluid_body_keys();
    assert_eq!(bodies.len(), 2);
    let moving = fluidcraft::initial::Initial {
        velocity: [0.0, 0.2, 0.0],
        pressure_pa: 0.0,
    };
    assert!(app.apply_initial(moving));
    for body in &bodies {
        assert_eq!(app.initial_of(body), moving, "{body}");
    }
    assert_eq!(app.history.undo_names(), vec![commands::EDIT_INITIAL]);
    assert_eq!(app.case_initial(), Ok(moving));
    assert_eq!(app.initial_needs(), None);
    // The branch counts the shared condition once.
    assert_eq!(
        app.branch_settings(Branch::InitialConditions),
        "1 condition"
    );
    app.undo();
    for body in &bodies {
        assert_eq!(app.initial_of(body), fluidcraft::initial::Initial::AT_REST);
    }
    // Opened from either body, the dialog is for both.
    app.open_initial_dialog(Some(Key::Body.text()), None);
    let ctx = context();
    let size = SIZES[1];
    frame_at(&mut app, &ctx, size, vec![]);
    let out = frame_at(&mut app, &ctx, size, vec![]);
    let t = out.platform_output.accesskit_update.clone().unwrap();
    let title = "Initial condition: Body, External volume";
    assert!(
        t.nodes
            .iter()
            .any(|(_, n)| n.role() == Role::Dialog && n.label() == Some(title)),
        "the dialog names every fluid body"
    );
    assert!(
        t.nodes.iter().any(|(_, n)| [n.label(), n.value()]
            .into_iter()
            .flatten()
            .any(|l| l.contains(SHARED_TEXT))),
        "the dialog says it applies to every fluid body"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// Saved with the document and read back. An entry that cannot be read
/// (unknown fields, a value that is not a number) is kept as it was saved
/// and written back, so another edit does not delete it (#151 review).
#[test]
fn initial_conditions_are_saved_and_opened_with_the_study() {
    let (mut app, root) = external_pipe("initial-save");
    let initial = fluidcraft::initial::Initial {
        velocity: [0.0, -0.3, 0.0],
        pressure_pa: 75.0,
    };
    assert!(app.apply_initial(initial));
    let mut saved = app.setup_value();
    assert_eq!(
        saved["initial_conditions"][flow_box()]["pressure_pa"],
        serde_json::json!(75.0)
    );
    saved["initial_conditions"]["body"] = serde_json::json!({"temperature": 300});
    saved["initial_conditions"]["other"] = serde_json::json!({"velocity": "fast"});
    app.apply_setup_value(&serde_json::Value::Null, true);
    assert!(app.initial_conditions.is_empty());
    app.apply_setup_value(&saved, false);
    assert_eq!(app.initial_conditions.set.len(), 1);
    assert_eq!(app.initial_of(&flow_box()), initial);
    assert_eq!(app.initial_conditions.unreadable.len(), 2);
    // Written back as saved.
    assert_eq!(
        app.setup_value()["initial_conditions"],
        saved["initial_conditions"]
    );
    // Opening is not a command.
    assert!(app.history.undo_names().is_empty());
    // The study says what could not be read, and that it is kept.
    let notice = app.initial_unreadable_notice().expect("a notice");
    assert!(
        notice.contains("could not be read") && notice.contains("kept as saved"),
        "{notice}"
    );
    assert!(
        notice.ends_with(
            "it is kept as saved. While a fluid body's initial condition cannot be read, the case is not written until it is set again (Initial condition…)."
        ),
        "{notice}"
    );
    // Another edit keeps them: the solid body and an unknown key are not
    // fluid bodies, so Apply does not replace them.
    assert!(app.apply_initial(fluidcraft::initial::Initial {
        pressure_pa: 80.0,
        ..initial
    }));
    let after = app.setup_value();
    for key in ["body", "other"] {
        assert_eq!(
            after["initial_conditions"][key], saved["initial_conditions"][key],
            "{key}"
        );
    }
    // They block nothing: neither is a fluid body.
    assert_eq!(app.initial_needs(), None);
    let _ = std::fs::remove_dir_all(root);
}

/// A fluid body whose saved entry cannot be read blocks writing the case:
/// it would start at rest without saying so. Apply sets it again (undoable),
/// and the document's open status says what could not be read.
#[test]
fn an_unreadable_entry_of_a_fluid_body_blocks_the_case_until_it_is_set() {
    let (mut app, root) = external_pipe("initial-unreadable");
    let raw = serde_json::json!({"velocity": [0.1, 0.0, 0.0], "temperature": 300});
    app.initial_conditions
        .unreadable
        .insert(flow_box(), raw.clone());
    let why = app.case_initial().unwrap_err();
    assert!(
        why.contains("External volume") && why.contains("could not be read"),
        "{why}"
    );
    assert!(app.initial_needs().is_some());
    assert!(app.creation_blocker().is_some());
    assert!(matches!(
        app.branch_mark(Branch::InitialConditions),
        study_tree::Mark::Needs(_)
    ));
    // Saved and opened again: kept, and the open status says so.
    let dir = crate::test_dirs::tempdir().unwrap();
    let path = dir.path().join("unreadable.flc");
    app.save_document(path.clone()).unwrap();
    crate::home::tests::drain(&mut app);
    let mut reopened = Workspace::default();
    reopened.open_document(path, false).unwrap();
    crate::home::tests::drain(&mut reopened);
    assert_eq!(
        reopened.initial_conditions.unreadable.get(&flow_box()),
        Some(&raw)
    );
    assert!(
        reopened.status.contains("could not be read"),
        "{}",
        reopened.status
    );
    // Apply replaces it; Undo puts the saved entry back.
    let moving = fluidcraft::initial::Initial {
        velocity: [0.1, 0.0, 0.0],
        pressure_pa: 0.0,
    };
    assert!(app.apply_initial(moving));
    assert!(app.initial_conditions.unreadable.is_empty());
    assert_eq!(app.case_initial(), Ok(moving));
    app.undo();
    assert_eq!(
        app.initial_conditions.unreadable.get(&flow_box()),
        Some(&raw)
    );
    assert!(app.case_initial().is_err());
    let _ = std::fs::remove_dir_all(root);
}

/// A unit chosen in the dialog is the dialog's until Apply: closing it
/// changes no unit and records nothing (#151 review).
#[test]
fn a_unit_chosen_in_the_dialog_applies_only_with_apply() {
    let ctx = context();
    let size = SIZES[1];
    let (mut app, root) = external_pipe("initial-unit");
    let key = velocity_key(&flow_box());
    let before = app.field_unit(&key, Quantity::Velocity);
    assert_eq!(before, Unit::MetrePerSecond);
    let choose_mm_s = |app: &mut Workspace| {
        app.open_initial_dialog(None, None);
        frame_at(app, &ctx, size, vec![]);
        let reached = (0..16).any(|_| {
            let f = focus_label(frame_at(app, &ctx, size, vec![]));
            f.as_deref() == Some("Velocity unit: m/s") || {
                frame_at(app, &ctx, size, vec![key_event(egui::Key::Tab)]);
                false
            }
        });
        assert!(reached, "Tab reaches the velocity unit");
        frame_at(app, &ctx, size, vec![key_event(egui::Key::Enter)]);
        let found = (0..10).any(|_| {
            let f = focus_label(frame_at(app, &ctx, size, vec![]));
            f.as_deref() == Some("mm/s") || {
                frame_at(app, &ctx, size, vec![key_event(egui::Key::ArrowDown)]);
                false
            }
        });
        assert!(found, "mm/s in the list");
        frame_at(app, &ctx, size, vec![key_event(egui::Key::Enter)]);
        for _ in 0..3 {
            frame_at(app, &ctx, size, vec![]);
        }
    };
    choose_mm_s(&mut app);
    assert_eq!(app.field_unit(&key, Quantity::Velocity), before, "not yet");
    assert!(app.history.undo_names().is_empty(), "nothing recorded");
    // The dialog shows its own choice.
    let out = frame_at(&mut app, &ctx, size, vec![]);
    on_screen(&out, "Velocity [mm/s] x: ", size);
    // Closed: still nothing.
    app.initial_dialog = None;
    assert_eq!(app.field_unit(&key, Quantity::Velocity), before);
    assert!(app.history.undo_names().is_empty());
    // Chosen again and applied: the unit is the study's.
    choose_mm_s(&mut app);
    let dialog = app.initial_dialog.clone().unwrap();
    app.finish_initial_dialog(dialog, true);
    assert_eq!(
        app.field_unit(&key, Quantity::Velocity),
        Unit::MillimetrePerSecond
    );
    assert!(!app.history.undo_names().is_empty());
    let _ = std::fs::remove_dir_all(root);
}

fn key_event(k: egui::Key) -> egui::Event {
    key(k, NONE)
}

/// Shift+F10 (or the Menu key) on the Initial conditions branch opens
/// Initial condition… for the fluid body as a dialog the screen reader
/// names; Tab stays inside, Apply is the command, Escape closes it and
/// focus returns to the row. The dialog fits both window sizes.
#[test]
fn the_dialog_is_a_keyboard_and_screen_reader_route() {
    let ctx = context();
    for size in SIZES {
        for menu_key in [
            key(egui::Key::F10, egui::Modifiers::SHIFT),
            key(egui::Key::Menu, NONE),
        ] {
            let (mut app, root) = external_pipe("initial-keys");
            app.navigate(Route::Setup(PHYSICS));
            frame_at(&mut app, &ctx, size, vec![]);
            assert!(
                tree_row_to(&mut app, &ctx, size, "Initial conditions"),
                "{size:?}"
            );
            frame_at(&mut app, &ctx, size, vec![menu_key.clone()]);
            assert!(app.initial_dialog.is_some(), "{size:?}: opened");
            // A modal's first frame lays it out unseen.
            frame_at(&mut app, &ctx, size, vec![]);
            let out = frame_at(&mut app, &ctx, size, vec![]);
            let t = out.platform_output.accesskit_update.clone().unwrap();
            assert!(
                t.nodes.iter().any(|(_, n)| {
                    n.role() == Role::Dialog
                        && n.label() == Some("Initial condition: External volume")
                }),
                "{size:?}: the dialog is named"
            );
            assert_eq!(
                focus_after(&mut app, &ctx, size).as_deref(),
                Some("Velocity [m/s] x: "),
                "{size:?}: focus starts on the velocity"
            );
            for name in [
                "Velocity [m/s] x: ",
                "Velocity [m/s] z: ",
                "Gage pressure [Pa]",
                "Close",
            ] {
                on_screen(&out, name, size);
            }
            // Type 0.25 into x, Tab around to Apply: one command.
            // Select what the field holds, then type over it.
            frame_at(
                &mut app,
                &ctx,
                size,
                vec![key(egui::Key::A, egui::Modifiers::COMMAND)],
            );
            frame_at(&mut app, &ctx, size, vec![egui::Event::Text("0.25".into())]);
            frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
            frame_at(&mut app, &ctx, size, vec![]);
            let mut applied = false;
            for _ in 0..12 {
                let f = focus_label(frame_at(&mut app, &ctx, size, vec![]));
                if f.as_deref() == Some("Apply") {
                    frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
                    applied = true;
                    break;
                }
                frame_at(&mut app, &ctx, size, vec![key(egui::Key::Tab, NONE)]);
            }
            assert!(applied, "{size:?}: Apply reached by Tab");
            frame_at(&mut app, &ctx, size, vec![]);
            assert_eq!(
                app.initial_of(&flow_box()).velocity,
                [0.25, 0.0, 0.0],
                "{size:?}"
            );
            assert_eq!(app.history.undo_names(), vec![commands::EDIT_INITIAL]);
            assert!(
                app.initial_dialog.is_some(),
                "{size:?}: Apply keeps it open"
            );
            frame_at(&mut app, &ctx, size, vec![key(egui::Key::Escape, NONE)]);
            assert!(
                app.initial_dialog.is_none() || {
                    frame_at(&mut app, &ctx, size, vec![]);
                    app.initial_dialog.is_none()
                }
            );
            assert_eq!(
                focus_after(&mut app, &ctx, size).as_deref(),
                Some("Initial conditions"),
                "{size:?}: focus returns to the row"
            );
            let _ = std::fs::remove_dir_all(root);
        }
    }
}

/// The branch's right-click menu, a body's right-click menu and the
/// Ribbon's Initial Conditions each open the dialog; a solid body says why
/// it has none.
#[test]
fn right_click_and_the_ribbon_open_initial_condition() {
    let (mut app, root) = external_pipe("initial-routes");
    let items = app.initial_menu_items();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].label, INITIAL_CONDITION_ITEM);
    let pieces = app.geometry_pieces();
    let body = pieces.iter().position(|p| p.key == Key::Body).unwrap();
    let menu = geometry_tree::menu_items(&pieces[body], true);
    assert!(menu.iter().any(|i| i.id == "initial_condition"), "{menu:?}");
    app.geometry_row_event(
        body as u32,
        geometry_tree::GeometryEvent::Menu {
            action: "initial_condition".into(),
        },
    );
    assert!(app.initial_dialog.is_none());
    assert!(app.status.contains("is not a fluid body"), "{}", app.status);
    app.open_initial_dialog(None, None);
    assert_eq!(app.initial_dialog.as_ref().unwrap().body, flow_box());
    app.initial_dialog = None;
    assert!(ribbon::SETUP
        .iter()
        .any(|t| t.label == "Initial Conditions" && t.opens == Some(Branch::InitialConditions)));
    let _ = std::fs::remove_dir_all(root);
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
