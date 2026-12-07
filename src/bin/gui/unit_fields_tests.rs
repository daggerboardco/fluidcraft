//! Units (#148) by keyboard, screen reader and pointer, at both window
//! sizes: the study's unit system in Preferences → Units (#172), a value
//! field's own unit selector, and the other Preferences → Units settings.
use super::*;
use crate::stage_layout_tests::{
    context, focus_label, frame_at, labels, press, tab_to_at, tree_row_to, SIZES,
};
use crate::{Route, BOUNDARY_CONDITIONS, GEOMETRY};
use fluidcraft::units::{Unit, UnitSystem};

/// The focused control's name once focus has settled.
fn settled(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2) -> Option<String> {
    let mut label = None;
    for _ in 0..4 {
        label = focus_label(frame_at(app, ctx, size, vec![]));
    }
    label
}

/// In an open combo, move down until `target` has focus, then choose it.
fn choose(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2, target: &str) {
    press(app, ctx, size, egui::Key::Enter, egui::Modifiers::NONE);
    let found = (0..10).any(|_| {
        settled(app, ctx, size).as_deref() == Some(target) || {
            press(app, ctx, size, egui::Key::ArrowDown, egui::Modifiers::NONE);
            false
        }
    });
    assert!(found, "{size:?}: {target} in the list");
    press(app, ctx, size, egui::Key::Enter, egui::Modifiers::NONE);
    settled(app, ctx, size);
}

fn geometry_app() -> Workspace {
    Workspace {
        home_page: false,
        stage: GEOMETRY,
        scale: 0.001,
        ..Default::default()
    }
}

/// The labels of the focused Geometry row's menu, opened with Shift+F10.
fn geometry_menu(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2) -> Vec<String> {
    press(app, ctx, size, egui::Key::F10, egui::Modifiers::SHIFT);
    settled(app, ctx, size);
    let names = labels(frame_at(app, ctx, size, vec![]));
    press(app, ctx, size, egui::Key::Escape, egui::Modifiers::NONE);
    settled(app, ctx, size);
    names
}

/// #172: the study's unit system is no longer in the Geometry menu or its
/// row's description; it is the first choice of Preferences → Units, named
/// for the screen reader, and changing it keeps the model's size and is
/// the named command Change length units, which Edit → Undo puts back
/// after the window is cancelled (Cancel puts back only this computer's
/// settings).
#[test]
fn change_length_units_by_keyboard_from_preferences() {
    for size in SIZES {
        let ctx = context();
        let mut app = Workspace {
            case: "case".into(),
            ..geometry_app()
        };
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(tree_row_to(&mut app, &ctx, size, "Geometry"), "{size:?}");
        let tree = frame_at(&mut app, &ctx, size, vec![])
            .platform_output
            .accesskit_update
            .unwrap();
        let description = tree
            .nodes
            .iter()
            .find(|(_, n)| {
                n.label() == Some("Geometry") && n.role() == egui::accesskit::Role::TreeItem
            })
            .and_then(|(_, n)| n.description().map(str::to_owned))
            .unwrap();
        assert!(description.starts_with("mm"), "{size:?}: {description}");
        assert!(
            description.contains("Shift+F10 for Import geometry, Model unit and its other actions"),
            "{size:?}: {description}"
        );
        assert!(!description.contains("length units"), "{description}");
        let menu = geometry_menu(&mut app, &ctx, size);
        assert!(
            menu.iter()
                .any(|n| n == crate::geometry_dialogs::MODEL_UNIT_ITEM),
            "{size:?}: the menu opened: {menu:?}"
        );
        assert!(
            !menu.iter().any(|n| n.contains("length units")),
            "{size:?}: {menu:?}"
        );
        // Preferences → Units: This study comes first.
        app.open_preferences_at(crate::preferences::PAGE_UNITS_FOR_TESTS);
        frame_at(&mut app, &ctx, size, vec![]);
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        for heading in ["This study", "New studies and defaults"] {
            assert!(names.iter().any(|n| n == heading), "{size:?}: {heading}");
        }
        assert!(
            names
                .iter()
                .any(|n| n.starts_with("Saved with the study, not on this computer.")),
            "{size:?}: {names:?}"
        );
        assert!(
            tab_to_at(&mut app, &ctx, size, "This study's unit system: mm"),
            "{size:?}"
        );
        choose(&mut app, &ctx, size, "metre");
        assert_eq!(app.unit_system, UnitSystem::Metre, "{size:?}");
        assert_eq!(app.scale, 0.001, "{size:?}: the model kept its size");
        assert_eq!(
            app.status,
            "Length units: metre. The model keeps its size: 1 m is shown as 1 m."
        );
        assert_eq!(
            settled(&mut app, &ctx, size).as_deref(),
            Some("This study's unit system: metre"),
            "{size:?}: focus stays on the choice"
        );
        assert_eq!(
            crate::commands::undo_label(&app.history),
            "Undo Change length units"
        );
        // Cancel closes the window and keeps the study's change.
        press(
            &mut app,
            &ctx,
            size,
            egui::Key::Escape,
            egui::Modifiers::NONE,
        );
        settled(&mut app, &ctx, size);
        assert!(!app.prefs_dialog.is_open(), "{size:?}");
        assert_eq!(app.unit_system, UnitSystem::Metre, "{size:?}");
        // Edit → Undo (Ctrl+Z) names it and puts mm back.
        press(&mut app, &ctx, size, egui::Key::Z, egui::Modifiers::COMMAND);
        settled(&mut app, &ctx, size);
        assert_eq!(app.unit_system, UnitSystem::Millimetre, "{size:?}");
        assert_eq!(app.status, "Undo Change length units. Length units: mm.");
    }
}

/// #172: with no study open, This study says so and offers no choice;
/// with results the choice still works; while an operation runs it is off
/// and the page says why.
#[test]
fn preferences_this_study_with_no_study_and_with_results() {
    for size in SIZES {
        let ctx = context();
        let mut app = Workspace::default();
        assert!(!app.study_open());
        app.open_preferences_at(crate::preferences::PAGE_UNITS_FOR_TESTS);
        frame_at(&mut app, &ctx, size, vec![]);
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        assert!(
            names
                .iter()
                .any(|n| n
                    == "No study is open. A new study starts in the Startup length units below."),
            "{size:?}: {names:?}"
        );
        assert!(
            !names
                .iter()
                .any(|n| n.starts_with("This study's unit system")),
            "{size:?}: {names:?}"
        );
        // The first control is then the Startup length units.
        assert!(tab_to_at(&mut app, &ctx, size, "Startup length units: mm"));
        // A study with results: the choice still works (#172, display
        // only); while an operation runs it is off and says why.
        let dir = crate::test_dirs::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("100")).unwrap();
        let mut app = Workspace {
            case: dir.path().to_string_lossy().into_owned(),
            ..geometry_app()
        };
        app.open_preferences_at(crate::preferences::PAGE_UNITS_FOR_TESTS);
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(app.disk.results, "{size:?}: the case has results");
        assert!(
            tab_to_at(&mut app, &ctx, size, "This study's unit system: mm"),
            "{size:?}"
        );
        choose(&mut app, &ctx, size, "foot");
        assert_eq!(app.unit_system, UnitSystem::Foot, "{size:?}");
        let (_sender, receiver) = std::sync::mpsc::channel();
        app.geometry_pick = Some(receiver);
        assert!(!app.case_editable());
        frame_at(&mut app, &ctx, size, vec![]);
        let tree = frame_at(&mut app, &ctx, size, vec![])
            .platform_output
            .accesskit_update
            .unwrap();
        let choice = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some("This study's unit system: foot"))
            .map(|(_, n)| n.is_disabled());
        assert_eq!(choice, Some(true), "{size:?}: the choice is off");
        let busy = "Unavailable while an operation runs.";
        assert!(tree
            .nodes
            .iter()
            .any(|(_, n)| n.label() == Some(busy) || n.value() == Some(busy)));
        // Tab passes over it.
        assert!(!tab_to_at(
            &mut app,
            &ctx,
            size,
            "This study's unit system: foot"
        ));
    }
}

#[test]
fn a_value_field_has_its_own_unit_selector_reached_by_tab() {
    for size in SIZES {
        let ctx = context();
        let mut app = Workspace {
            home_page: false,
            ..Default::default()
        };
        app.domain.enabled = true;
        app.domain.setup.internal = Some(Default::default());
        app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
        // The inlet's Boundary condition dialog (#150).
        app.open_boundary_dialog(
            Some(crate::boundary_conditions::Subject::Region {
                original: Some("inlet".into()),
            }),
            None,
        );
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(
            tab_to_at(&mut app, &ctx, size, "Velocity unit: m/s"),
            "{size:?}"
        );
        choose(&mut app, &ctx, size, "mm/s");
        assert_eq!(
            app.field_units.get("inlet_speed:inlet"),
            Some(&Unit::MillimetrePerSecond)
        );
        let tree = frame_at(&mut app, &ctx, size, vec![])
            .platform_output
            .accesskit_update
            .unwrap();
        let shown = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some("Velocity [mm/s]"))
            .and_then(|(_, n)| n.numeric_value());
        assert_eq!(shown, Some(100.0), "{size:?}: 0.1 m/s shown as 100 mm/s");
        assert_eq!(
            settled(&mut app, &ctx, size).as_deref(),
            Some("Velocity unit: mm/s"),
            "{size:?}: focus stays on the selector, its name says the choice"
        );
        assert_eq!(app.history.undo_name(), Some(crate::commands::CHANGE_UNIT));
        // The value is unchanged; Undo puts the unit back.
        app.undo();
        assert_eq!(app.field_units.get("inlet_speed:inlet"), None);
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        assert!(names.iter().any(|n| n == "Velocity [m/s]"), "{size:?}");
    }
}

/// #171: each outlet's gage pressure is a value field with its own unit
/// selector, at both sizes: Pa in a metric study, psi for a liquid in the
/// foot system. Typing a number in psi stores Pa; choosing kPa is Change
/// unit and leaves the value as it is.
#[test]
fn an_outlet_gage_pressure_has_its_own_unit_selector() {
    use fluidcraft::internal_flow::Boundary;
    for size in SIZES {
        for (internal, name) in [(true, "Gage pressure"), (false, "Gage pressure")] {
            let ctx = context();
            let mut app = Workspace {
                home_page: false,
                unit_system: UnitSystem::Foot,
                ..Default::default()
            };
            app.domain.enabled = true;
            if internal {
                app.domain.setup.internal = Some(Default::default());
            }
            let holder = if internal {
                fluidcraft::geometry_tree::Key::Body
            } else {
                fluidcraft::geometry_tree::Key::FlowBox
            };
            assert!(app.apply_material(&[holder.text()], "default/fluid/water"));
            app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
            // The outlet's Boundary condition dialog (#150).
            let subject = if internal {
                crate::boundary_conditions::Subject::Region {
                    original: Some("outlet".into()),
                }
            } else {
                crate::boundary_conditions::Subject::Face(fluidcraft::domain::Face::XMax)
            };
            app.open_boundary_dialog(Some(subject), None);
            frame_at(&mut app, &ctx, size, vec![]);
            // A liquid in the foot system: psi. The name says gage.
            assert!(
                tab_to_at(&mut app, &ctx, size, &format!("{name} [psi]")),
                "{size:?} {name}"
            );
            // Type 2 psi: stored in Pa.
            for event in [
                egui::Event::Key {
                    key: egui::Key::A,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::COMMAND,
                },
                egui::Event::Text("2".into()),
            ] {
                frame_at(&mut app, &ctx, size, vec![event]);
            }
            press(
                &mut app,
                &ctx,
                size,
                egui::Key::Enter,
                egui::Modifiers::NONE,
            );
            frame_at(&mut app, &ctx, size, vec![]);
            // Apply: the value typed in psi is stored in Pa.
            let dialog = app.boundary_dialog.clone().expect("open");
            assert!(
                app.apply_boundary(&dialog),
                "{size:?} {name}: {}",
                app.status
            );
            let pa = if internal {
                match app.domain.setup.internal.as_ref().unwrap().boundaries["outlet"] {
                    Boundary::PressureOutlet { pressure_pa, .. } => pressure_pa,
                    _ => panic!("an outlet"),
                }
            } else {
                match app.domain.setup.faces.get(fluidcraft::domain::Face::XMax) {
                    Boundary::PressureOutlet { pressure_pa, .. } => *pressure_pa,
                    _ => panic!("the x-max outlet"),
                }
            };
            assert!((pa - 2.0 * 6894.757).abs() < 0.01, "{size:?} {name}: {pa}");
            assert!(
                tab_to_at(&mut app, &ctx, size, &format!("{name} unit: psi")),
                "{size:?} {name}"
            );
            choose(&mut app, &ctx, size, "kPa");
            let key = if internal {
                crate::domain_editor::outlet_pressure_key("outlet")
            } else {
                crate::domain_editor::outlet_pressure_key("x-max")
            };
            assert_eq!(app.field_units.get(&key), Some(&Unit::Kilopascal));
            assert_eq!(app.history.undo_name(), Some(crate::commands::CHANGE_UNIT));
            let names = labels(frame_at(&mut app, &ctx, size, vec![]));
            assert!(
                names.iter().any(|n| n == &format!("{name} [kPa]")),
                "{size:?} {name}"
            );
            // Never the kinematic unit in setup.
            assert!(
                !names.iter().any(|n| n.contains("m²/s²")),
                "{size:?} {name}: {names:?}"
            );
        }
    }
}

#[test]
fn preferences_units_are_reached_by_tab_at_both_sizes() {
    for size in SIZES {
        let ctx = context();
        let mut app = Workspace::default();
        app.open_preferences_at(crate::preferences::PAGE_UNITS_FOR_TESTS);
        frame_at(&mut app, &ctx, size, vec![]);
        for target in [
            "Startup length units: mm",
            "Setup velocity: Default",
            "Setup rotational speed: Default",
        ] {
            assert!(
                tab_to_at(&mut app, &ctx, size, target),
                "{size:?}: {target}"
            );
        }
        choose(&mut app, &ctx, size, "rad/s");
        assert_eq!(
            app.prefs
                .setup_units
                .get(&fluidcraft::units::Quantity::RotationalSpeed),
            Some(&Unit::RadianPerSecond),
            "{size:?}"
        );
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        assert!(
            names.iter().any(|n| n == "Scalar results default units"),
            "{size:?}"
        );
        // The setup and result sections list the same quantities: each
        // control's name says which section it is in.
        assert!(names.iter().any(|n| n == "Result velocity: Default"));
        assert!(names.iter().any(|n| n == "Setup temperature: Default"));
        assert!(names.iter().any(|n| n == "Result temperature: Default"));
        let units: Vec<&String> = names.iter().filter(|n| n.contains(": ")).collect();
        let mut distinct = units.clone();
        distinct.sort();
        distinct.dedup();
        assert_eq!(distinct.len(), units.len(), "{size:?}: {units:?}");
    }
}
