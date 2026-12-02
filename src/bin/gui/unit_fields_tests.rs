//! Units (#148) by keyboard, screen reader and pointer, at both window
//! sizes: Change length units from the Geometry branch, a value field's own
//! unit selector, and Preferences → Units.
use super::*;
use crate::geometry_import::gui_tests::{click_at, node_centre};
use crate::stage_layout_tests::{
    context, focus_label, frame_at, labels, press, tab_to_at, tree_row_to, SIZES,
};
use crate::{Route, BOUNDARY_CONDITIONS, GEOMETRY};
use fluidcraft::units::{Resize, Unit, UnitSystem};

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

/// Open the focused Geometry row's menu with `key` (Shift+F10 or the Menu
/// key), walk down to `item` and choose it (#147).
fn menu_item(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    key: (egui::Key, egui::Modifiers),
    item: &str,
) {
    press(app, ctx, size, key.0, key.1);
    let found = (0..20).any(|_| {
        settled(app, ctx, size).as_deref() == Some(item) || {
            press(app, ctx, size, egui::Key::ArrowDown, egui::Modifiers::NONE);
            false
        }
    });
    assert!(found, "{size:?}: {item} in the Geometry menu");
    press(app, ctx, size, egui::Key::Enter, egui::Modifiers::NONE);
}

fn geometry_app() -> Workspace {
    Workspace {
        home_page: false,
        stage: GEOMETRY,
        scale: 0.001,
        ..Default::default()
    }
}

#[test]
fn change_length_units_by_keyboard_from_the_geometry_branch() {
    for size in SIZES {
        let ctx = context();
        let mut app = geometry_app();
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
            description.contains("Shift+F10 for Import geometry, Name faces, Change length units"),
            "{size:?}: {description}"
        );
        // Shift+F10 opens the Geometry menu (#147); its Change length
        // units to cm opens the dialog with focus on its unit choice.
        menu_item(
            &mut app,
            &ctx,
            size,
            (egui::Key::F10, egui::Modifiers::SHIFT),
            "Change length units to cm",
        );
        assert!(app.length_units.is_some(), "{size:?}");
        assert_eq!(
            settled(&mut app, &ctx, size).as_deref(),
            Some("Change length units to: cm"),
            "{size:?}"
        );
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        assert!(
            names.iter().any(|n| n == "Change length units"),
            "{size:?}: titled"
        );
        choose(&mut app, &ctx, size, "metre");
        assert_eq!(app.length_units.as_ref().unwrap().to, UnitSystem::Metre);
        // Tab walks the choices and the buttons and stays in the dialog.
        let mut stops = Vec::new();
        for _ in 0..5 {
            press(&mut app, &ctx, size, egui::Key::Tab, egui::Modifiers::NONE);
            stops.push(settled(&mut app, &ctx, size).unwrap_or_default());
        }
        assert_eq!(
            stops,
            [
                "Keep the size: the numbers are converted (1 mm becomes 0.001 m)",
                "Resize the model: the numbers stay (1 mm becomes 1 m)",
                "Cancel",
                "Apply",
                "Change length units to: metre",
            ],
            "{size:?}"
        );
        // Shift+Tab back to Resize, Space chooses it, then Apply.
        for _ in 0..3 {
            press(&mut app, &ctx, size, egui::Key::Tab, egui::Modifiers::SHIFT);
        }
        assert_eq!(
            settled(&mut app, &ctx, size).as_deref(),
            Some("Resize the model: the numbers stay (1 mm becomes 1 m)")
        );
        press(
            &mut app,
            &ctx,
            size,
            egui::Key::Space,
            egui::Modifiers::NONE,
        );
        assert_eq!(
            app.length_units.as_ref().unwrap().resize,
            Resize::KeepNumbers
        );
        press(&mut app, &ctx, size, egui::Key::Tab, egui::Modifiers::NONE);
        press(&mut app, &ctx, size, egui::Key::Tab, egui::Modifiers::NONE);
        assert_eq!(settled(&mut app, &ctx, size).as_deref(), Some("Apply"));
        press(
            &mut app,
            &ctx,
            size,
            egui::Key::Enter,
            egui::Modifiers::NONE,
        );
        assert!(app.length_units.is_none(), "{size:?}: closed");
        assert_eq!(app.unit_system, UnitSystem::Metre);
        assert_eq!(app.scale, 1.0, "{size:?}: resized, 1 mm became 1 m");
        assert_eq!(
            settled(&mut app, &ctx, size).as_deref(),
            Some("Geometry"),
            "{size:?}: focus back on the branch"
        );
        assert_eq!(
            crate::commands::undo_label(&app.history),
            "Undo Change length units"
        );
        // Escape closes it without a change, focus back on the branch.
        menu_item(
            &mut app,
            &ctx,
            size,
            (egui::Key::Menu, egui::Modifiers::NONE),
            "Change length units to cm",
        );
        assert!(
            app.length_units.is_some(),
            "{size:?}: the Menu key's menu opens it"
        );
        settled(&mut app, &ctx, size);
        press(
            &mut app,
            &ctx,
            size,
            egui::Key::Escape,
            egui::Modifiers::NONE,
        );
        assert!(app.length_units.is_none());
        assert_eq!(app.unit_system, UnitSystem::Metre);
        assert_eq!(settled(&mut app, &ctx, size).as_deref(), Some("Geometry"));
    }
}

#[test]
fn right_click_on_geometry_changes_length_units_and_results_lock_them() {
    for size in SIZES {
        let ctx = context();
        let mut app = geometry_app();
        frame_at(&mut app, &ctx, size, vec![]);
        frame_at(&mut app, &ctx, size, vec![]);
        let at = app
            .branch_rect(crate::study_tree::Branch::Geometry)
            .left_center()
            + egui::vec2(40., 0.);
        click_at(
            &mut app,
            &ctx,
            size,
            at,
            egui::PointerButton::Secondary,
            egui::Modifiers::NONE,
        );
        // The menu lists every system, the current one marked; each item's
        // accessible name says what it does, not only the unit.
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        for system in [
            "mm (current)",
            "cm",
            "metre",
            "foot",
            "inch, °F",
            "inch, °C",
        ] {
            let name = format!("Change length units to {system}");
            assert!(names.contains(&name), "{size:?}: {name} in {names:?}");
            assert!(
                !names.iter().any(|n| n == system),
                "{size:?}: bare {system}"
            );
        }
        let item = node_centre(
            frame_at(&mut app, &ctx, size, vec![]),
            "Change length units to inch, °C",
        );
        click_at(
            &mut app,
            &ctx,
            size,
            item,
            egui::PointerButton::Primary,
            egui::Modifiers::NONE,
        );
        frame_at(&mut app, &ctx, size, vec![]);
        let dialog = app.length_units.as_ref().expect("the dialog opens");
        assert_eq!(dialog.to, UnitSystem::InchCelsius, "{size:?}");
        assert_eq!(
            dialog.resize,
            Resize::KeepSize,
            "keeping the size is the default"
        );
        let apply = node_centre(frame_at(&mut app, &ctx, size, vec![]), "Apply");
        click_at(
            &mut app,
            &ctx,
            size,
            apply,
            egui::PointerButton::Primary,
            egui::Modifiers::NONE,
        );
        assert_eq!(app.unit_system, UnitSystem::InchCelsius);
        assert_eq!(app.scale, 0.001, "{size:?}: the model kept its size");
        // Once a Scenario has results the dialog says so and Apply is off.
        app.disk.study_results = true;
        app.open_length_units(UnitSystem::Foot, None);
        frame_at(&mut app, &ctx, size, vec![]);
        let tree = frame_at(&mut app, &ctx, size, vec![])
            .platform_output
            .accesskit_update
            .unwrap();
        assert!(tree.nodes.iter().any(|(_, n)| n.label()
            == Some(crate::commands::LENGTH_UNITS_LOCKED)
            || n.value() == Some(crate::commands::LENGTH_UNITS_LOCKED)));
        let apply = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some("Apply"))
            .map(|(_, n)| n.is_disabled());
        assert_eq!(apply, Some(true), "{size:?}: Apply is off");
        press(
            &mut app,
            &ctx,
            size,
            egui::Key::Escape,
            egui::Modifiers::NONE,
        );
        assert_eq!(app.unit_system, UnitSystem::InchCelsius);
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
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(
            tab_to_at(&mut app, &ctx, size, "Inlet speed for inlet unit: m/s"),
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
            .find(|(_, n)| n.label() == Some("Inlet speed for inlet [mm/s]"))
            .and_then(|(_, n)| n.numeric_value());
        assert_eq!(shown, Some(100.0), "{size:?}: 0.1 m/s shown as 100 mm/s");
        assert_eq!(
            settled(&mut app, &ctx, size).as_deref(),
            Some("Inlet speed for inlet unit: mm/s"),
            "{size:?}: focus stays on the selector, its name says the choice"
        );
        assert_eq!(app.history.undo_name(), Some(crate::commands::CHANGE_UNIT));
        // The value is unchanged; Undo puts the unit back.
        app.undo();
        assert_eq!(app.field_units.get("inlet_speed:inlet"), None);
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        assert!(
            names.iter().any(|n| n == "Inlet speed for inlet [m/s]"),
            "{size:?}"
        );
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
        for (internal, name) in [
            (true, "Outlet gage pressure for outlet"),
            (false, "Outlet gage pressure"),
        ] {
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
            let pa = if internal {
                match app.domain.setup.internal.as_ref().unwrap().boundaries["outlet"] {
                    Boundary::PressureOutlet { pressure_pa } => pressure_pa,
                    _ => panic!("an outlet"),
                }
            } else {
                app.domain.setup.outlet_pressure_pa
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
                crate::domain_editor::OUTLET_PRESSURE_KEY.to_owned()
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

#[test]
fn the_plane_offset_unit_is_a_named_command_saved_with_the_study() {
    use fluidcraft::units::Quantity;
    let mut app = Workspace::default();
    let before = app.field_unit(PLANE_OFFSET, Quantity::Length);
    assert_eq!(before, Unit::Millimetre, "follows the study's length unit");
    app.fields.chosen_offset_unit = Some(Unit::Inch);
    app.sync_field_units();
    assert_eq!(app.field_unit(PLANE_OFFSET, Quantity::Length), Unit::Inch);
    assert_eq!(app.field_units.get(PLANE_OFFSET), Some(&Unit::Inch));
    assert!(app.fields.chosen_offset_unit.is_none(), "taken once");
    assert_eq!(app.history.undo_name(), Some("Change unit"));
    // Edit → Undo takes it back.
    app.undo();
    assert_eq!(
        app.field_unit(PLANE_OFFSET, Quantity::Length),
        Unit::Millimetre
    );
}
