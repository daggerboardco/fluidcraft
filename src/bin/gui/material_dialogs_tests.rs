//! Materials in the window (#149, #133): the Edit material and Edit scenario
//! environment dialogs, the Materials branch's rows, Solve's Unassigned
//! links, the out-of-range warning, Local copies across a library change,
//! the body colours, and the keyboard and screen-reader routes, at 900×600
//! and 1280×800.
use super::super::study_tree::Branch;
use super::*;
use crate::geometry_import::gui_tests::step_pipe;
use crate::stage_layout_tests::{
    click_named, context, focus_label, frame_at, key, labels, tab_to_at, tree_row_to, SIZES,
};
use egui::accesskit::Role;

const NONE: egui::Modifiers = egui::Modifiers::NONE;

fn tree(output: egui::FullOutput) -> egui::accesskit::TreeUpdate {
    output.platform_output.accesskit_update.unwrap()
}

/// Tab inside the open dialog until the control whose name starts with
/// `prefix` has focus.
fn tab_in_dialog(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2, prefix: &str) -> bool {
    for _ in 0..20 {
        let focused = focus_label(frame_at(app, ctx, size, vec![]));
        if focused.as_deref().is_some_and(|l| l.starts_with(prefix)) {
            return true;
        }
        frame_at(app, ctx, size, vec![key(egui::Key::Tab, NONE)]);
    }
    false
}

/// In the open Edit material dialog, choose `item` in the combo named
/// `combo` ("Name", "Type", "Material DB Name") by keyboard: Tab to it,
/// Enter, the arrow keys to the item, Enter.
pub(in super::super) fn choose_in_dialog(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    combo: &str,
    item: &str,
) {
    assert!(
        tab_in_dialog(app, ctx, size, &format!("{combo}: ")),
        "{size:?}: {combo} in the dialog"
    );
    frame_at(app, ctx, size, vec![key(egui::Key::Enter, NONE)]);
    for arrow in [egui::Key::ArrowDown, egui::Key::ArrowUp] {
        for _ in 0..50 {
            if focus_label(frame_at(app, ctx, size, vec![])).as_deref() == Some(item) {
                frame_at(app, ctx, size, vec![key(egui::Key::Enter, NONE)]);
                frame_at(app, ctx, size, vec![]);
                return;
            }
            frame_at(app, ctx, size, vec![key(arrow, NONE)]);
        }
    }
    panic!("{size:?}: {item} in {combo}");
}

/// In the open Edit material dialog: choose `name`, Apply, then Close.
pub(in super::super) fn assign_in_dialog(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    name: &str,
) {
    choose_in_dialog(app, ctx, size, "Name", name);
    press_in_dialog(app, ctx, size, "Apply");
    press_in_dialog(app, ctx, size, "Close");
    frame_at(app, ctx, size, vec![]);
    assert!(app.material_dialog.is_none(), "{size:?}: closed");
}

/// Tab to the dialog's button `name` and press Enter.
fn press_in_dialog(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2, name: &str) {
    for _ in 0..20 {
        if focus_label(frame_at(app, ctx, size, vec![])).as_deref() == Some(name) {
            frame_at(app, ctx, size, vec![key(egui::Key::Enter, NONE)]);
            frame_at(app, ctx, size, vec![]);
            return;
        }
        frame_at(app, ctx, size, vec![key(egui::Key::Tab, NONE)]);
    }
    panic!("{size:?}: {name} in the dialog");
}

/// The STEP pipe in External flow: a solid Body and the flow box.
fn external_pipe(name: &str) -> (Workspace, std::path::PathBuf) {
    let (mut app, root) = step_pipe(name);
    app.domain.enabled = true;
    app.domain.set_internal(false);
    app.documents.last_recovery = Some(std::time::Instant::now());
    (app, root)
}

/// Each row under the Materials branch as the screen reader has it:
/// (name, level).
fn material_tree(output: egui::FullOutput) -> Vec<(String, usize)> {
    let tree = tree(output);
    let mut rows: Vec<(f64, String, usize)> = tree
        .nodes
        .iter()
        .filter(|(_, n)| n.role() == Role::TreeItem)
        .filter_map(|(_, n)| {
            Some((
                n.bounds()?.y0,
                n.label()?.to_owned(),
                n.level().unwrap_or(0),
            ))
        })
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    let start = rows
        .iter()
        .position(|r| r.1 == "Materials")
        .expect("Materials row");
    rows[start + 1..]
        .iter()
        .take_while(|r| r.1 != "Boundary conditions")
        .map(|r| (r.1.clone(), r.2))
        .collect()
}

#[test]
fn a_new_study_has_every_body_unassigned_and_the_default_environment() {
    let (app, root) = external_pipe("materials-new");
    assert_eq!(
        app.material_pieces()
            .iter()
            .map(|p| p.label.as_str())
            .collect::<Vec<_>>(),
        ["Body", "External volume"]
    );
    assert_eq!(app.material_needs().len(), 2);
    assert_eq!(app.materials_settings(), "2 bodies unassigned");
    assert_eq!(app.materials.environment.pressure_pa, 101_325.0);
    assert_eq!(app.materials.environment.temperature_k, 293.15);
    let _ = std::fs::remove_dir_all(root);
}

/// Acceptance: assigning a fluid or a solid shows the body under that
/// material in the Design study tree, and the 3D view colours each body
/// by its material.
#[test]
fn assigning_a_fluid_or_a_solid_shows_the_body_under_it_in_the_tree() {
    let ctx = context();
    for size in SIZES {
        let (mut app, root) = external_pipe("materials-tree");
        app.navigate(Route::Setup(PHYSICS));
        frame_at(&mut app, &ctx, size, vec![]);
        let rows = material_tree(frame_at(&mut app, &ctx, size, vec![]));
        assert_eq!(
            rows,
            [
                ("Unassigned".into(), 4),
                ("Body".into(), 5),
                ("External volume".into(), 5)
            ],
            "{size:?}"
        );
        // Water on the External volume, from the Unassigned row's Shift+F10 (the
        // tree's first "External volume" is the Geometry piece, #169).
        assert!(tree_row_to(&mut app, &ctx, size, "Unassigned"), "{size:?}");
        assert!(
            (0..3).any(|_| crate::stage_layout_tests::key_focus(
                &mut app,
                &ctx,
                size,
                egui::Key::ArrowDown
            )
            .as_deref()
                == Some("External volume")),
            "{size:?}"
        );
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::F10, egui::Modifiers::SHIFT)],
        );

        let dialog = app.material_dialog.as_ref().expect("Edit material open");
        assert_eq!(dialog.bodies, ["flow_box"]);
        assign_in_dialog(&mut app, &ctx, size, "Water");
        // A solid on the body, from the Unassigned row (the tree's first
        // "Body" is the geometry piece): Type Solid, then the solid's name.
        assert!(tree_row_to(&mut app, &ctx, size, "Unassigned"), "{size:?}");
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::F10, egui::Modifiers::SHIFT)],
        );
        assert_eq!(app.material_dialog.as_ref().unwrap().bodies, ["body"]);
        assert_eq!(
            app.material_dialog.as_ref().unwrap().kind,
            MaterialType::Solid
        );
        choose_in_dialog(&mut app, &ctx, size, "Name", "Stainless steel 304");
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        assert!(
            names.iter().any(|n| n == "Density: 7916 kg/m³ (source M)"),
            "{size:?}: {names:?}"
        );
        press_in_dialog(&mut app, &ctx, size, "Apply");
        press_in_dialog(&mut app, &ctx, size, "Close");
        frame_at(&mut app, &ctx, size, vec![]);
        let rows = material_tree(frame_at(&mut app, &ctx, size, vec![]));
        assert_eq!(
            rows,
            [
                ("Stainless steel 304".into(), 4),
                ("Body".into(), 5),
                ("Water".into(), 4),
                ("External volume".into(), 5),
            ],
            "{size:?}"
        );
        assert_eq!(app.branch_settings(Branch::Materials), "Water · 20 °C");
        assert_eq!(app.history.undo_names(), [commands::EDIT_MATERIAL; 2]);
        // Each body in its material's colour; the legend names them.
        let steel = app.body_colour(&fluidcraft::geometry_tree::Key::Body);
        assert_ne!(steel, UNASSIGNED_COLOUR);
        assert_ne!(
            steel,
            app.body_colour(&fluidcraft::geometry_tree::Key::FlowBox)
        );
        assert_eq!(
            app.material_legend()
                .into_iter()
                .map(|(_, t)| t)
                .collect::<Vec<_>>(),
            ["Stainless steel 304 · Body", "Water · External volume"]
        );
        for branch in [Branch::Materials, Branch::Mesh, Branch::Solve] {
            app.select_branch(branch);
            frame_at(&mut app, &ctx, size, vec![]);
            frame_at(&mut app, &ctx, size, vec![]);
            let cache = app.face_cache.as_ref().expect("the model is drawn");
            assert!(
                cache.painted_colours().iter().all(|c| *c == steel),
                "{size:?} {branch:?}: the body in its material's colour"
            );
        }
        let _ = std::fs::remove_dir_all(root);
    }
}

/// Acceptance: Solve is blocked while a body is Unassigned, with a link
/// that opens Edit material for that body.
#[test]
fn solve_is_blocked_while_a_body_is_unassigned_with_a_link_to_fix_it() {
    let ctx = context();
    for size in SIZES {
        let (mut app, root) = external_pipe("materials-solve");
        app.navigate(Route::Setup(SOLVE));
        let needs = app.solve_needs();
        let texts: Vec<&str> = needs.iter().map(|n| n.text.as_str()).collect();
        assert!(
            texts.contains(&"Materials: assign a material to Body."),
            "{texts:?}"
        );
        assert!(
            texts.contains(&"Materials: assign a material to External volume."),
            "{texts:?}"
        );
        frame_at(&mut app, &ctx, size, vec![]);
        let out = frame_at(&mut app, &ctx, size, vec![]);
        let link = tree(out.clone())
            .nodes
            .iter()
            .find(|(_, n)| {
                n.role() == Role::Link && n.label() == Some("Materials: assign a material to Body.")
            })
            .is_some();
        assert!(link, "{size:?}: the need is a link on the Solve panel");
        // The keyboard route to the link: Tab to it, Enter.
        assert!(
            tab_to_at(
                &mut app,
                &ctx,
                size,
                "Materials: assign a material to Body."
            ),
            "{size:?}"
        );
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
        assert_eq!(app.stage, PHYSICS, "{size:?}");
        assert_eq!(
            app.material_dialog.as_ref().map(|d| d.bodies.clone()),
            Some(vec!["body".to_owned()])
        );
        // A solid on every body: no fluid, still blocked, said plainly.
        choose_in_dialog(&mut app, &ctx, size, "Name", "Lead");
        press_in_dialog(&mut app, &ctx, size, "Apply");
        press_in_dialog(&mut app, &ctx, size, "Close");
        app.apply_material(&["flow_box".into()], "default/solid/lead");
        assert!(
            app.solve_needs()
                .iter()
                .any(|n| n.text == "Materials: assign a fluid to at least one body."),
            "{:?}",
            app.solve_needs()
        );
        // A fluid on the flow box: Materials no longer holds Solve back.
        app.apply_material(&["flow_box".into()], "default/fluid/water");
        assert!(
            !app.solve_needs().iter().any(|n| n.stage == Some(PHYSICS)),
            "{:?}",
            app.solve_needs()
        );
        let _ = std::fs::remove_dir_all(root);
    }
}

/// Acceptance: an Environment outside the fluid's data solves (is not
/// blocked) with a warning naming the material and its range, on the
/// Solve and Materials panels; the case files take the properties at the
/// nearest end of the data and record both temperatures.
#[test]
fn an_environment_outside_the_fluid_data_warns_without_blocking() {
    let ctx = context();
    for size in SIZES {
        let mut app = Workspace {
            case: "case".into(),
            ..Default::default()
        };
        app.documents.last_recovery = Some(std::time::Instant::now());
        app.give_water();
        app.navigate(Route::Setup(PHYSICS));
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(
            tab_to_at(&mut app, &ctx, size, EDIT_ENVIRONMENT_ITEM),
            "{size:?}"
        );
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
        frame_at(&mut app, &ctx, size, vec![]);
        let out = frame_at(&mut app, &ctx, size, vec![]);
        let names = labels(out);
        for field in [
            "Pressure (absolute) [Pa]",
            "Pressure (absolute) unit: Pa",
            "Temperature [°C]",
            "Temperature unit: °C",
        ] {
            assert!(
                names.iter().any(|n| n == field),
                "{size:?}: {field} in {names:?}"
            );
        }
        app.environment_dialog
            .as_mut()
            .unwrap()
            .environment
            .temperature_k = 373.15;
        frame_at(&mut app, &ctx, size, vec![]);
        let warning =
            "Water: the Environment (100 °C) is outside its data (5 °C to 95 °C); properties at 95 °C are used.";
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        assert!(
            names.iter().any(|n| n == warning),
            "{size:?}: in the dialog {names:?}"
        );
        press_in_dialog(&mut app, &ctx, size, "Apply");
        assert_eq!(app.history.undo_name(), Some(commands::EDIT_ENVIRONMENT));
        press_in_dialog(&mut app, &ctx, size, "Close");
        assert!(app.environment_dialog.is_none());
        assert_eq!(app.material_warning().as_deref(), Some(warning));
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        assert!(names.iter().any(|n| n == warning), "{size:?}: on Materials");
        assert!(!app.solve_needs().iter().any(|n| n.stage == Some(PHYSICS)));
        assert_eq!(
            app.branch_settings(Branch::Materials),
            "Water · 100 °C · outside its data"
        );
        app.navigate(Route::Setup(SOLVE));
        frame_at(&mut app, &ctx, size, vec![]);
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        assert!(names.iter().any(|n| n == warning), "{size:?}: on Solve");
        // Case creation is not blocked, and writes the nearest end.
        assert_eq!(app.creation_blocker(), None);
        let Command::New { material, .. } = app.create_command() else {
            panic!("New");
        };
        let material = material.expect("the fluid");
        assert_eq!(material.temperature_k, 368.15);
        assert_eq!(material.environment_temperature_k, Some(373.15));
        // In kelvin, the warning says kelvin.
        app.choose_field_unit(
            TEMPERATURE.key,
            Quantity::Temperature,
            TemperatureUnit::Kelvin.into(),
        );
        assert!(app
            .material_warning()
            .unwrap()
            .contains("(373.15 K) is outside its data (278.15 K to 368.15 K)"));
    }
}

/// Acceptance: a study opens with the same material values after the
/// library changes: values come only from its Local copy.
#[test]
fn a_study_opens_with_its_local_copy_after_the_library_changes() -> anyhow::Result<()> {
    let root = crate::test_dirs::tempdir()?;
    let path = root.path().join("study.flc");
    let mut app = Workspace::default();
    assert!(app.apply_material(&["flow_box".into()], "default/fluid/water"));
    let before = app.scenario_snapshot().unwrap();
    app.save_document(path.clone())?;
    while app.documents.persisting() {
        app.poll_persistence(&egui::Context::default());
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    fluidcraft::material_library::edit_library_for_tests(Some(Box::new(|m| {
        if let fluidcraft::material_library::MaterialData::Fluid(d) = &mut m.data {
            for s in &mut d.samples {
                s.density_kg_m3 += 100.0;
            }
        }
    })));
    let library = fluidcraft::material_library::lookup("default/fluid/water").unwrap();
    let changed = library.fluid_at(293.15).unwrap()?.density_kg_m3;
    assert_ne!(changed, before.density_kg_m3, "the library changed");
    let mut reopened = Workspace::default();
    reopened.open_document(path, false)?;
    let after = reopened.scenario_snapshot().unwrap();
    assert_eq!(after.density_kg_m3, before.density_kg_m3);
    assert_eq!(after.dynamic_viscosity_pa_s, before.dynamic_viscosity_pa_s);
    // Assigning the same material again keeps the study's copy.
    assert!(reopened.apply_material(&["body".into()], "default/fluid/water"));
    let again = reopened.materials.material_of("body").unwrap();
    assert_eq!(
        again.fluid_at(293.15).unwrap()?.density_kg_m3,
        before.density_kg_m3
    );
    fluidcraft::material_library::edit_library_for_tests(None);
    Ok(())
}

/// The keyboard and screen-reader route (#65, #74): Shift+F10 on the
/// Materials branch opens its menu, whose Edit material… opens a dialog
/// named so; its controls
/// are named with their values; Tab stays inside; My Materials says it is
/// empty; a fluid on one body says the other fluid body changes too;
/// Escape closes it and focus returns to the row.
#[test]
fn the_dialogs_are_keyboard_and_screen_reader_routes() {
    let ctx = context();
    for size in SIZES {
        let (mut app, root) = external_pipe("materials-keys");
        app.give_water();
        app.navigate(Route::Setup(PHYSICS));
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(tree_row_to(&mut app, &ctx, size, "Materials"), "{size:?}");
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::F10, egui::Modifiers::SHIFT)],
        );
        assert!(
            menu_focus_to(&mut app, &ctx, size, EDIT_MATERIAL_ITEM),
            "{size:?}: the menu opens on its first item"
        );
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
        let out = frame_at(&mut app, &ctx, size, vec![]);
        let t = tree(out);
        assert!(
            t.nodes
                .iter()
                .any(|(_, n)| n.role() == Role::Dialog && n.label() == Some("Edit material")),
            "{size:?}: a dialog named Edit material"
        );
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        for name in [
            "Bodies: Body, External volume",
            "Material DB Name: Default",
            "Type: Fluid",
            "Name: Water",
        ] {
            assert!(
                names.iter().any(|n| n == name),
                "{size:?}: {name} in {names:?}"
            );
        }
        assert_eq!(
            focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref(),
            Some("Material DB Name: Default"),
            "{size:?}: focus starts in the dialog"
        );
        // Tab cycles inside: Material DB Name, Type, Name, its Source
        // button (#66), Copy to Material Editor… (#114), Close (Apply is
        // off: water is already on both), then back to the start.
        let mut seen = Vec::new();
        for _ in 0..7 {
            frame_at(&mut app, &ctx, size, vec![key(egui::Key::Tab, NONE)]);
            seen.push(focus_label(frame_at(&mut app, &ctx, size, vec![])).unwrap_or_default());
        }
        assert_eq!(
            seen,
            [
                "Type: Fluid",
                "Name: Water",
                "Source of Water",
                super::material_editor::COPY_ITEM,
                "Close",
                "Material DB Name: Default",
                "Type: Fluid"
            ],
            "{size:?}"
        );
        // My Materials is empty until a material is copied to it.
        choose_in_dialog(&mut app, &ctx, size, "Material DB Name", "My Materials");
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        assert!(
            names.iter().any(|n| n == MY_MATERIALS_EMPTY),
            "{size:?}: {names:?}"
        );
        choose_in_dialog(&mut app, &ctx, size, "Material DB Name", "Default");
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Escape, NONE)]);
        for _ in 0..4 {
            frame_at(&mut app, &ctx, size, vec![]);
        }
        assert!(app.material_dialog.is_none(), "{size:?}: Escape closes");
        assert_eq!(
            focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref(),
            Some("Materials"),
            "{size:?}: focus returns to the row"
        );
        // One fluid per Scenario: air on the body says the flow box follows.
        app.open_material_dialog(vec!["body".into()], None);
        choose_in_dialog(&mut app, &ctx, size, "Name", "Dry air");
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        assert!(
            names
                .iter()
                .any(|n| n
                    == "External volume will also change to Dry air: a Scenario has one fluid."),
            "{size:?}: {names:?}"
        );
        press_in_dialog(&mut app, &ctx, size, "Apply");
        assert_eq!(
            app.materials.reference_of("flow_box"),
            Some("default/fluid/dry_air")
        );
        assert_eq!(
            app.history.undo_names(),
            [commands::EDIT_MATERIAL],
            "one command"
        );
        press_in_dialog(&mut app, &ctx, size, "Close");
        // Edit scenario environment from the panel's button: Escape
        // returns focus to it.
        assert!(
            tab_to_at(&mut app, &ctx, size, EDIT_ENVIRONMENT_ITEM),
            "{size:?}"
        );
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
        let t = tree(frame_at(&mut app, &ctx, size, vec![]));
        assert!(t.nodes.iter().any(|(_, n)| {
            n.role() == Role::Dialog && n.label() == Some("Edit scenario environment")
        }));
        assert_eq!(
            focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref(),
            Some("Pressure (absolute) [Pa]")
        );
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Escape, NONE)]);
        for _ in 0..4 {
            frame_at(&mut app, &ctx, size, vec![]);
        }
        assert!(app.environment_dialog.is_none());
        assert_eq!(
            focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref(),
            Some(EDIT_ENVIRONMENT_ITEM),
            "{size:?}"
        );
        let _ = std::fs::remove_dir_all(root);
    }
}

/// A few frames, then whether `label` has focus.
fn menu_focus_to(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2, label: &str) -> bool {
    (0..4).any(|_| focus_label(frame_at(app, ctx, size, vec![])).as_deref() == Some(label))
}

/// Shift+F10 or the Menu key on the
/// Materials branch opens the same menu as a right-click (Edit material…
/// and Edit scenario environment…), focus on its first item; Down moves to
/// the second; Enter opens its dialog, whose Escape returns focus to the
/// row; Escape in the menu closes it and returns focus to the row.
#[test]
fn the_materials_branch_menu_opens_with_the_keyboard() {
    let ctx = context();
    for size in SIZES {
        for menu_key in [
            key(egui::Key::F10, egui::Modifiers::SHIFT),
            key(egui::Key::Menu, NONE),
        ] {
            let (mut app, root) = external_pipe("materials-menu-keys");
            app.give_water();
            app.navigate(Route::Setup(PHYSICS));
            frame_at(&mut app, &ctx, size, vec![]);
            assert!(tree_row_to(&mut app, &ctx, size, "Materials"), "{size:?}");
            frame_at(&mut app, &ctx, size, vec![menu_key.clone()]);
            assert!(
                menu_focus_to(&mut app, &ctx, size, EDIT_MATERIAL_ITEM),
                "{size:?}: focus on the first item"
            );
            assert!(app.material_dialog.is_none(), "{size:?}: no dialog yet");
            // The Materials panel has a button of each name too: the menu
            // adds one more of each.
            let count = |names: &[String], item: &str| names.iter().filter(|n| *n == item).count();
            let names = labels(frame_at(&mut app, &ctx, size, vec![]));
            for item in [EDIT_MATERIAL_ITEM, EDIT_ENVIRONMENT_ITEM] {
                assert_eq!(count(&names, item), 2, "{size:?}: {item} in {names:?}");
            }
            // Escape closes the menu; focus returns to the row.
            frame_at(&mut app, &ctx, size, vec![key(egui::Key::Escape, NONE)]);
            assert!(
                menu_focus_to(&mut app, &ctx, size, "Materials"),
                "{size:?}: Escape returns focus to the row"
            );
            let names = labels(frame_at(&mut app, &ctx, size, vec![]));
            for item in [EDIT_MATERIAL_ITEM, EDIT_ENVIRONMENT_ITEM] {
                assert_eq!(
                    count(&names, item),
                    1,
                    "{size:?}: the menu is gone: {names:?}"
                );
            }
            // Again: Down to Edit scenario environment…, Enter.
            frame_at(&mut app, &ctx, size, vec![menu_key.clone()]);
            assert!(menu_focus_to(&mut app, &ctx, size, EDIT_MATERIAL_ITEM));
            frame_at(&mut app, &ctx, size, vec![key(egui::Key::ArrowDown, NONE)]);
            assert!(
                menu_focus_to(&mut app, &ctx, size, EDIT_ENVIRONMENT_ITEM),
                "{size:?}: Down moves to the second item"
            );
            frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
            let t = tree(frame_at(&mut app, &ctx, size, vec![]));
            assert!(
                t.nodes.iter().any(|(_, n)| {
                    n.role() == Role::Dialog && n.label() == Some("Edit scenario environment")
                }),
                "{size:?}: Enter opens Edit scenario environment"
            );
            assert!(
                menu_focus_to(&mut app, &ctx, size, "Pressure (absolute) [Pa]"),
                "{size:?}: focus starts in the dialog"
            );
            frame_at(&mut app, &ctx, size, vec![key(egui::Key::Escape, NONE)]);
            for _ in 0..4 {
                frame_at(&mut app, &ctx, size, vec![]);
            }
            assert!(app.environment_dialog.is_none(), "{size:?}");
            assert_eq!(
                focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref(),
                Some("Materials"),
                "{size:?}: focus returns to the row"
            );
            let _ = std::fs::remove_dir_all(root);
        }
    }
}

/// The Environment temperature field stops at absolute zero in every unit.
#[test]
fn the_environment_temperature_stops_at_absolute_zero_in_every_unit() {
    let ctx = context();
    let mut app = Workspace::default();
    app.navigate(Route::Setup(PHYSICS));
    app.open_environment_dialog(None);
    frame_at(&mut app, &ctx, SIZES[0], vec![]);
    for unit in TemperatureUnit::ALL {
        app.choose_field_unit(TEMPERATURE.key, Quantity::Temperature, unit.into());
        let t = tree(frame_at(&mut app, &ctx, SIZES[0], vec![]));
        let min = t
            .nodes
            .iter()
            .find(|(_, n)| {
                n.label().is_some_and(|l| l.starts_with("Temperature [")) && n.role() != Role::Label
            })
            .and_then(|(_, n)| n.min_numeric_value());
        assert_eq!(min, Some(unit.absolute_zero()), "{unit:?}");
    }
}

/// Offscreen regressions: each dialog, with its longest content, fits the
/// window at 900×600 and 1280×800, every control on screen.
#[test]
fn the_dialogs_fit_the_window_at_both_sizes() {
    let ctx = context();
    for size in SIZES {
        let (mut app, root) = external_pipe("materials-fit");
        app.give_water();
        app.navigate(Route::Setup(PHYSICS));
        app.materials_tree_checked(&ctx, size);
        app.open_material_dialog(vec!["body".into()], None);
        let dialog = app.material_dialog.as_mut().unwrap();
        dialog.kind = MaterialType::Solid;
        dialog.chosen = Some("default/solid/fr-4-laminate-bare-no-copper".into());
        let out = frame_at(&mut app, &ctx, size, vec![]);
        let out2 = frame_at(&mut app, &ctx, size, vec![]);
        drop(out);
        for name in ["Material DB Name: Default", "Type: Solid", "Apply", "Close"] {
            on_screen(&out2, name, size);
        }
        app.material_dialog = None;
        app.open_environment_dialog(None);
        frame_at(&mut app, &ctx, size, vec![]);
        let out = frame_at(&mut app, &ctx, size, vec![]);
        for name in [
            "Pressure (absolute) [Pa]",
            "Temperature [°C]",
            "Apply",
            "Close",
        ] {
            on_screen(&out, name, size);
        }
        let _ = std::fs::remove_dir_all(root);
    }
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

impl Workspace {
    /// Two frames on the Materials branch: its rows are drawn.
    fn materials_tree_checked(&mut self, ctx: &egui::Context, size: egui::Vec2) {
        frame_at(self, ctx, size, vec![]);
        frame_at(self, ctx, size, vec![]);
        assert!(!self.study_tree.material_rows.is_empty(), "{size:?}");
    }
}

/// Open the Edit material dialog's Name list by keyboard and let it scroll
/// to the current choice; the screen reader's tree of the last frame.
fn open_name_list(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    name: &str,
) -> egui::FullOutput {
    assert!(
        tab_in_dialog(app, ctx, size, &format!("Name: {name}")),
        "{size:?}: Name: {name} in the dialog"
    );
    frame_at(app, ctx, size, vec![key(egui::Key::Enter, NONE)]);
    for _ in 0..30 {
        frame_at(app, ctx, size, vec![]);
    }
    frame_at(app, ctx, size, vec![])
}

/// The open list's item `name` shows inside the window in `output` (not
/// the Design study tree's row of that name).
fn shown_inside(output: &egui::FullOutput, size: egui::Vec2, name: &str) -> bool {
    let ppp = f64::from(output.pixels_per_point);
    let tree = output.platform_output.accesskit_update.as_ref().unwrap();
    tree.nodes
        .iter()
        .filter(|(_, n)| n.label() == Some(name) && n.role() != Role::TreeItem)
        .filter_map(|(_, n)| n.bounds())
        .any(|b| b.y0 >= 0. && b.y1 / ppp <= f64::from(size.y))
}

/// The Default fluids in Edit material's open Name list: every one under
/// its group's name (Gas, Water and solutions, Molten salt, Liquid metal,
/// Fuel and solvent), the current one inside the window, and the keyboard
/// picks one from another group as the named command Edit material (#66).
#[test]
fn the_name_list_shows_the_default_fluids_under_their_groups() {
    let ctx = context();
    for size in SIZES {
        let (mut app, root) = external_pipe("materials-fluid-groups");
        app.give_water();
        app.navigate(Route::Setup(PHYSICS));
        frame_at(&mut app, &ctx, size, vec![]);
        app.open_material_dialog(vec!["flow_box".into()], None);
        let output = open_name_list(&mut app, &ctx, size, "Water");
        // The headings and fluids, top to bottom.
        let expected: Vec<String> = fluidcraft::default_fluids::GROUPS
            .iter()
            .flat_map(|group| {
                std::iter::once(group.to_string()).chain(
                    fluidcraft::default_fluids::fluids()
                        .iter()
                        .filter(move |f| f.group == *group)
                        .map(|f| f.name.clone()),
                )
            })
            .collect();
        assert_eq!(expected.len(), 5 + 25);
        let tree = output.platform_output.accesskit_update.as_ref().unwrap();
        let mut shown: Vec<(f64, String)> = tree
            .nodes
            .iter()
            // Not the Design study tree's "Water" row behind the dialog.
            .filter(|(_, n)| !matches!(n.role(), Role::TextRun | Role::TreeItem))
            .filter_map(|(_, n)| {
                let text = n.label().or(n.value())?;
                expected.iter().find(|e| **e == text)?;
                Some((n.bounds()?.y0, text.to_owned()))
            })
            .collect();
        shown.sort_by(|a, b| a.0.total_cmp(&b.0));
        let shown: Vec<String> = shown.into_iter().map(|(_, t)| t).collect();
        assert_eq!(shown, expected, "{size:?}");
        assert!(shown_inside(&output, size, "Water"), "{size:?}: Water");
        // Arrow keys pass over the headings, so each fluid carries its group
        // as its description for a screen reader; the headings carry none.
        for fluid in fluidcraft::default_fluids::fluids() {
            let node = tree
                .nodes
                .iter()
                .map(|(_, n)| n)
                .find(|n| {
                    !matches!(n.role(), Role::TextRun | Role::TreeItem)
                        && n.label() == Some(fluid.name.as_str())
                })
                .unwrap_or_else(|| panic!("{size:?}: {}", fluid.name));
            assert_eq!(
                node.description(),
                Some(fluid.group.as_str()),
                "{size:?}: {}",
                fluid.name
            );
        }
        for group in fluidcraft::default_fluids::GROUPS {
            assert!(
                tree.nodes
                    .iter()
                    .filter(|(_, n)| n.label() == Some(group))
                    .all(|(_, n)| n.description().is_none()),
                "{size:?}: heading {group}"
            );
        }
        // Down from Water to ethylene glycol 50 %, which is heard with its
        // group.
        let target = "Ethylene glycol–water 50 %";
        let found = (0..30).any(|_| {
            frame_at(&mut app, &ctx, size, vec![key(egui::Key::ArrowDown, NONE)]);
            let output = frame_at(&mut app, &ctx, size, vec![]);
            let tree = output.platform_output.accesskit_update.as_ref().unwrap();
            let focused = tree.nodes.iter().find(|(id, _)| *id == tree.focus);
            focused.is_some_and(|(_, n)| {
                n.label() == Some(target) && n.description() == Some("Water and solutions")
            })
        });
        assert!(found, "{size:?}: {target} by keyboard, with its group");
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
        frame_at(&mut app, &ctx, size, vec![]);
        press_in_dialog(&mut app, &ctx, size, "Apply");
        assert_eq!(
            app.materials.reference_of("flow_box"),
            Some("default/fluid/ethylene_glycol_50"),
            "{size:?}"
        );
        assert_eq!(app.history.undo_name(), Some(commands::EDIT_MATERIAL));
        let _ = std::fs::remove_dir_all(root);
    }
}

/// The Name list opened by pointer scrolls to the current fluid, even the
/// last one, so it shows inside the window (#66).
#[test]
fn the_open_name_list_shows_the_current_fluid() {
    let last = "n-Dodecane (diesel and jet fuel stand-in)";
    for size in SIZES {
        // A fresh context: the list is left open at the end.
        let ctx = context();
        let (mut app, root) = external_pipe("materials-fluid-scroll");
        app.navigate(Route::Setup(PHYSICS));
        frame_at(&mut app, &ctx, size, vec![]);
        app.apply_material(&["flow_box".into()], "default/fluid/n_dodecane");
        app.open_material_dialog(vec!["flow_box".into()], None);
        frame_at(&mut app, &ctx, size, vec![]);
        // By pointer: the keyboard route scrolls to the focused item anyway.
        let combo = format!("Name: {last}");
        assert!(
            click_named(&mut app, &ctx, size, &combo),
            "{size:?}: {combo}"
        );
        for _ in 0..30 {
            frame_at(&mut app, &ctx, size, vec![]);
        }
        let output = frame_at(&mut app, &ctx, size, vec![]);
        assert!(shown_inside(&output, size, last), "{size:?}: {last}");
        let _ = std::fs::remove_dir_all(root);
    }
}

/// The node named `name` in `output`'s screen-reader tree.
fn node_named(output: &egui::FullOutput, name: &str) -> Option<(Role, Option<bool>)> {
    let t = output.platform_output.accesskit_update.as_ref()?;
    t.nodes
        .iter()
        .find(|(_, n)| n.label() == Some(name))
        .map(|(_, n)| (n.role(), n.is_expanded()))
}

/// The first link whose name starts with `prefix`.
fn link_starting(output: &egui::FullOutput, prefix: &str) -> Option<String> {
    let t = output.platform_output.accesskit_update.as_ref()?;
    t.nodes
        .iter()
        .filter(|(_, n)| n.role() == Role::Link)
        .filter_map(|(_, n)| n.label())
        .find(|l| l.starts_with(prefix))
        .map(str::to_owned)
}

fn opened_urls(output: &egui::FullOutput) -> Vec<String> {
    output
        .platform_output
        .commands
        .iter()
        .filter_map(|c| match c {
            egui::OutputCommand::OpenUrl(open) => Some(open.url.clone()),
            _ => None,
        })
        .collect()
}

/// Edit material's Source button opens a bubble with the chosen material's
/// source for each property, linked where it has a link; the keyboard reaches the button
/// and the links, Enter opens a link, and the button closes the bubble.
/// At 900×600 and 1280×800, for a fluid and a solid (#66).
#[test]
fn the_source_button_shows_each_property_source_as_a_link() {
    let ctx = context();
    for size in SIZES {
        let (mut app, root) = external_pipe("materials-source");
        app.give_water();
        app.navigate(Route::Setup(PHYSICS));
        app.materials_tree_checked(&ctx, size);
        app.open_material_dialog(vec!["flow_box".into()], None);
        frame_at(&mut app, &ctx, size, vec![]);
        let out = frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(
            node_named(&out, "Source of Water"),
            Some((Role::Button, Some(false))),
            "{size:?}: a closed Source button named for the material"
        );
        assert!(
            link_starting(&out, "W. Wagner").is_none(),
            "{size:?}: closed"
        );
        assert!(
            tab_in_dialog(&mut app, &ctx, size, "Source of Water"),
            "{size:?}"
        );
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
        frame_at(&mut app, &ctx, size, vec![]);
        let out = frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(
            node_named(&out, "Source of Water").map(|n| n.1),
            Some(Some(true)),
            "{size:?}: expanded"
        );
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        for name in ["Density:", "Dynamic viscosity:", "Computed with:"] {
            assert!(
                names.iter().any(|n| n == name),
                "{size:?}: {name} in {names:?}"
            );
        }
        let out = frame_at(&mut app, &ctx, size, vec![]);
        let density = link_starting(&out, "W. Wagner and A. Pruß (2002)")
            .unwrap_or_else(|| panic!("{size:?}: the density source as a link"));
        on_screen(&out, &density, size);
        for name in ["Apply", "Close"] {
            on_screen(&out, name, size);
        }
        // Tab reaches the link; Enter opens its DOI.
        assert!(
            tab_in_dialog(&mut app, &ctx, size, "W. Wagner"),
            "{size:?}: Tab to the link"
        );
        let out = frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
        let out2 = frame_at(&mut app, &ctx, size, vec![]);
        let urls: Vec<String> = opened_urls(&out)
            .into_iter()
            .chain(opened_urls(&out2))
            .collect();
        assert_eq!(urls, ["https://doi.org/10.1063/1.1461829"], "{size:?}");
        // The button closes it again.
        assert!(
            tab_in_dialog(&mut app, &ctx, size, "Source of Water"),
            "{size:?}"
        );
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
        let out = frame_at(&mut app, &ctx, size, vec![]);
        assert!(
            link_starting(&out, "W. Wagner").is_none(),
            "{size:?}: closed again"
        );
        // A solid: each value's source, a Wikidata value to its item.
        let dialog = app.material_dialog.as_mut().unwrap();
        dialog.kind = MaterialType::Solid;
        dialog.chosen = Some("default/solid/zinc".into());
        dialog.source_open = true;
        frame_at(&mut app, &ctx, size, vec![]);
        let out = frame_at(&mut app, &ctx, size, vec![]);
        assert!(node_named(&out, "Source of Zinc").is_some(), "{size:?}");
        let wikidata = link_starting(&out, "Wikidata").expect("a Wikidata link");
        on_screen(&out, &wikidata, size);
        on_screen(&out, "Close", size);
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        for name in ["Density:", "Thermal conductivity:", "Specific heat:"] {
            assert!(names.iter().any(|n| n == name), "{size:?}: {name}");
        }
        let _ = std::fs::remove_dir_all(root);
    }
}

/// The focused node of `output`: its role, name and bounds.
fn focused_node(output: &egui::FullOutput) -> Option<(Role, String, egui::accesskit::Rect)> {
    let t = output.platform_output.accesskit_update.as_ref()?;
    t.nodes
        .iter()
        .find(|(id, _)| *id == t.focus)
        .and_then(|(_, n)| Some((n.role(), n.label()?.to_owned(), n.bounds()?)))
}

/// A long Source list scrolls: Tab through natural gas's links (more than
/// twenty) brings each one into the bubble's visible part, between its
/// heading and the bottom of the list, at both sizes (#66).
#[test]
fn tabbing_through_a_long_source_list_scrolls_each_link_into_view() {
    let ctx = context();
    for size in SIZES {
        let (mut app, root) = external_pipe("materials-source-scroll");
        app.give_water();
        app.navigate(Route::Setup(PHYSICS));
        app.materials_tree_checked(&ctx, size);
        app.open_material_dialog(vec!["flow_box".into()], None);
        frame_at(&mut app, &ctx, size, vec![]);
        let dialog = app.material_dialog.as_mut().unwrap();
        dialog.chosen = Some("default/fluid/natural_gas".into());
        dialog.source_open = true;
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(
            tab_in_dialog(&mut app, &ctx, size, "Source of Natural gas"),
            "{size:?}"
        );
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..80 {
            frame_at(&mut app, &ctx, size, vec![key(egui::Key::Tab, NONE)]);
            // The focus moves, the list is asked to scroll, it scrolls.
            for _ in 0..3 {
                frame_at(&mut app, &ctx, size, vec![]);
            }
            let out = frame_at(&mut app, &ctx, size, vec![]);
            let Some((role, name, link)) = focused_node(&out) else {
                break;
            };
            if role != Role::Link {
                break;
            }
            let t = out.platform_output.accesskit_update.as_ref().unwrap();
            let heading = t
                .nodes
                .iter()
                .find(|(_, n)| {
                    n.role() != Role::TextRun
                        && n.label().or(n.value()) == Some("Where the values come from")
                })
                .and_then(|(_, n)| n.bounds())
                .expect("the bubble's heading");
            let ppp = f64::from(out.pixels_per_point);
            let bottom = heading.y1 + (f64::from(super::SOURCE_HEIGHT) + 12.) * ppp;
            assert!(
                link.y0 >= heading.y1 - 0.5 && link.y1 <= bottom,
                "{size:?}: link {} ({name}) at {link:?} outside the list ({} to {bottom})",
                seen.len() + 1,
                heading.y1
            );
            seen.insert(name);
        }
        assert!(seen.len() > 20, "{size:?}: {} links reached", seen.len());
        let _ = std::fs::remove_dir_all(root);
    }
}

/// Type `text` into the focused field, then Tab on so it is committed.
fn type_then_tab(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2, text: &str) {
    frame_at(app, ctx, size, vec![egui::Event::Text(text.into())]);
    frame_at(app, ctx, size, vec![]);
    frame_at(app, ctx, size, vec![key(egui::Key::Tab, NONE)]);
    frame_at(app, ctx, size, vec![]);
}

/// A field reached by Tab in a setup dialog holds what is typed, not the
/// old value with it appended (#47), as in desktop dialogs: Tab selects the
/// field's whole text. A number field (spin button) in the Edit scenario
/// environment dialog and in Mesh sizes…, and a text field in the Solve
/// dialog, at 1280×800 and 900×600; Up and Down still step the number
/// field reached again by Shift+Tab (#77).
#[test]
fn a_field_reached_by_tab_takes_the_typed_value_in_place_of_the_old_one() {
    for size in SIZES {
        // A spin button: Temperature, 20 °C.
        let ctx = context();
        let mut app = Workspace {
            home_page: false,
            ..Default::default()
        };
        app.navigate(Route::Setup(PHYSICS));
        app.open_environment_dialog(None);
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(
            tab_to_at(&mut app, &ctx, size, "Temperature [°C]"),
            "{size:?}"
        );
        type_then_tab(&mut app, &ctx, size, "25");
        let draft = |app: &Workspace| {
            app.environment_dialog
                .as_ref()
                .unwrap()
                .environment
                .temperature_k
        };
        assert!(
            (draft(&app) - 298.15).abs() < 1e-9,
            "{size:?}: typed 25 over 20 °C, got {} K",
            draft(&app)
        );
        // Back by Shift+Tab: Up still steps it by 0.1 °C.
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::Tab, egui::Modifiers::SHIFT)],
        );
        assert_eq!(
            focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref(),
            Some("Temperature [°C]"),
            "{size:?}"
        );
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::ArrowUp, NONE)]);
        assert!(
            (draft(&app) - 298.25).abs() < 1e-9,
            "{size:?}: Up after typing, got {} K",
            draft(&app)
        );

        // A spin button in Mesh sizes…: Number of layers, 3.
        let ctx = context();
        let mut app = Workspace {
            home_page: false,
            ..Default::default()
        };
        app.domain.enabled = true;
        app.domain.set_internal(true);
        app.domain.setup.internal = Some(Default::default());
        app.navigate(Route::Setup(MESH));
        app.open_mesh_dialog(None);
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(
            tab_to_at(&mut app, &ctx, size, "Number of layers"),
            "{size:?}"
        );
        type_then_tab(&mut app, &ctx, size, "8");
        let layers = (app.mesh_dialog.as_ref().unwrap().draft.internal.as_ref())
            .unwrap()
            .wall_layers;
        assert_eq!(layers, 8, "{size:?}: typed 8 over 3");

        // A text field in the Solve dialog: Stop time, 1 s.
        let ctx = context();
        let mut app = Workspace {
            home_page: false,
            ..Default::default()
        };
        app.navigate(Route::Setup(SOLVE));
        app.open_solve_dialog(None);
        frame_at(&mut app, &ctx, size, vec![]);
        // Focus starts on Fixed time step: check it so the fields edit.
        frame_at(&mut app, &ctx, size, vec![]);
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Space, NONE)]);
        assert!(app.solve_dialog.as_ref().unwrap().fields.fixed, "{size:?}");
        assert!(tab_to_at(&mut app, &ctx, size, "Stop time [s]"), "{size:?}");
        type_then_tab(&mut app, &ctx, size, "2");
        assert_eq!(
            app.solve_dialog.as_ref().unwrap().fields.stop_time,
            "2",
            "{size:?}: typed 2 over 1"
        );
    }
}
