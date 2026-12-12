//! Named setup commands in the window (#145): Edit → Undo and Redo, their
//! keys and names, the history across Save, Open and recovery, and one
//! command per committed edit, at both window sizes.
use super::super::*;
use super::{Change, EDIT_MATERIAL, EDIT_SOLVE_SETTINGS};
use crate::documents::{finish_queued, hold_recovery_snapshot};
use crate::geometry_import::gui_tests::{click_at, node_centre, step_model, step_pipe};
use crate::material_dialogs::gui_tests::assign_in_dialog;
use crate::stage_layout_tests::{context, drag, frame_at, key, press, tab_to_at, SIZES};
use fluidcraft::geometry_tree::MaterialClass;

fn internal_pipe(name: &str) -> (Workspace, std::path::PathBuf) {
    let (mut app, root) = step_pipe(name);
    app.domain.enabled = true;
    app.domain.set_internal(true);
    app.navigate(Route::Setup(GEOMETRY));
    (app, root)
}

fn fluid_key(app: &Workspace) -> fluidcraft::geometry_tree::Key {
    app.geometry_pieces()
        .into_iter()
        .find(|p| p.kind.material() == Some(MaterialClass::Fluid))
        .expect("a fluid region")
        .key
}

fn finish(app: &mut Workspace) {
    while app.documents.persisting() {
        app.poll_persistence(&egui::Context::default());
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

/// (label, enabled, keyboard shortcut) of a menu item.
fn item(output: egui::FullOutput, label: &str) -> Option<(bool, Option<String>)> {
    let tree = output.platform_output.accesskit_update.unwrap();
    tree.nodes
        .iter()
        .find(|(_, n)| n.label() == Some(label) && n.role() == egui::accesskit::Role::Button)
        .map(|(_, n)| (!n.is_disabled(), n.keyboard_shortcut().map(str::to_owned)))
}

fn open_edit(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2) -> egui::FullOutput {
    assert!(tab_to_at(app, ctx, size, "Edit"), "{size:?}: Edit");
    frame_at(
        app,
        ctx,
        size,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    assert!(app.commands_open, "{size:?}: Edit opened");
    frame_at(app, ctx, size, vec![])
}

#[test]
fn undo_and_redo_are_plain_and_disabled_with_nothing_to_undo() {
    let ctx = context();
    for size in SIZES {
        let mut app = Workspace::default();
        app.navigate(Route::Setup(PHYSICS));
        frame_at(&mut app, &ctx, size, vec![]);
        let out = open_edit(&mut app, &ctx, size);
        let tree = out.platform_output.accesskit_update.clone().unwrap();
        for name in ["Undo", "Redo"] {
            let node = tree
                .nodes
                .iter()
                .find(|(_, n)| n.label() == Some(name))
                .unwrap_or_else(|| panic!("{size:?}: {name} listed"));
            assert!(node.1.is_disabled(), "{size:?}: {name} disabled");
        }
        // Ctrl+Z with nothing to undo changes nothing.
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
        );
        press(&mut app, &ctx, size, egui::Key::Z, egui::Modifiers::COMMAND);
        assert_eq!(app.scenario_fluid_id(), None);
    }
}

#[test]
fn a_tree_material_is_undone_and_redone_from_the_edit_menu_and_keys() {
    let ctx = context();
    for size in SIZES {
        let (mut app, root) = internal_pipe("command-material");
        frame_at(&mut app, &ctx, size, vec![]);
        frame_at(&mut app, &ctx, size, vec![]);
        let at = app
            .geometry_tree
            .rows
            .iter()
            .find(|(_, _, n)| n == "Fluid region")
            .expect("Fluid region row")
            .0
            .left_center()
            + vec2(40., 0.);
        click_at(
            &mut app,
            &ctx,
            size,
            at,
            egui::PointerButton::Secondary,
            egui::Modifiers::NONE,
        );
        let choice = node_centre(
            frame_at(&mut app, &ctx, size, vec![]),
            material_dialogs::EDIT_MATERIAL_ITEM,
        );
        click_at(
            &mut app,
            &ctx,
            size,
            choice,
            egui::PointerButton::Primary,
            egui::Modifiers::NONE,
        );
        assert!(
            app.material_dialog.is_some(),
            "{size:?}: Edit material open"
        );
        assign_in_dialog(&mut app, &ctx, size, "Dry air");
        assert_eq!(
            app.scenario_fluid_id(),
            Some("dry_air"),
            "{size:?}: {}",
            app.status
        );
        assert_eq!(app.history.undo_names(), [EDIT_MATERIAL]);

        // Keyboard route: Tab to Edit, Enter, Tab to the named Undo, Enter.
        let out = open_edit(&mut app, &ctx, size);
        assert_eq!(
            item(out, "Undo Edit material"),
            Some((true, Some("Ctrl+Z".into()))),
            "{size:?}"
        );
        let out = frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(item(out, "Redo"), Some((false, Some("Ctrl+Y".into()))));
        assert!(tab_to_at(&mut app, &ctx, size, "Undo Edit material"));
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        assert_eq!(app.scenario_fluid_id(), None, "{size:?}");
        assert_eq!(
            app.status,
            "Undo Edit material. Fluid region: Unassigned. Environment: 101325 Pa, 20 °C."
        );
        let out = open_edit(&mut app, &ctx, size);
        assert_eq!(
            item(out, "Redo Edit material"),
            Some((true, Some("Ctrl+Y".into())))
        );
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
        );

        // The shortcuts: Ctrl+Y and Ctrl+Shift+Z redo, Ctrl+Z undoes.
        press(&mut app, &ctx, size, egui::Key::Y, egui::Modifiers::COMMAND);
        assert_eq!(app.scenario_fluid_id(), Some("dry_air"), "{size:?}: Ctrl+Y");
        press(&mut app, &ctx, size, egui::Key::Z, egui::Modifiers::COMMAND);
        assert_eq!(app.scenario_fluid_id(), None, "{size:?}: Ctrl+Z");
        press(
            &mut app,
            &ctx,
            size,
            egui::Key::Z,
            egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
        );
        assert_eq!(
            app.scenario_fluid_id(),
            Some("dry_air"),
            "{size:?}: Ctrl+Shift+Z"
        );
        let _ = std::fs::remove_dir_all(root);
    }
}

#[test]
fn the_materials_panel_opens_edit_material_and_apply_is_one_command() {
    let ctx = context();
    for size in SIZES {
        let mut app = Workspace::default();
        app.navigate(Route::Setup(PHYSICS));
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(
            tab_to_at(&mut app, &ctx, size, material_dialogs::EDIT_MATERIAL_ITEM),
            "{size:?}"
        );
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        assert!(app.material_dialog.is_some(), "{size:?}");
        assign_in_dialog(&mut app, &ctx, size, "Dry air");
        assert_eq!(app.scenario_fluid_id(), Some("dry_air"), "{size:?}");
        assert_eq!(app.history.undo_names(), [EDIT_MATERIAL]);
    }
}

#[test]
fn undo_and_redo_restore_what_save_writes_and_save_keeps_the_history() -> anyhow::Result<()> {
    let (mut app, root) = internal_pipe("command-save");
    let path = root.join("study.flc");
    let before = app.setup_value();
    let fluid = fluid_key(&app);
    assert!(app.apply_material(&[fluid.text()], "default/fluid/dry_air"));
    let after = app.setup_value();
    assert_ne!(before, after);
    let saved = |app: &mut Workspace| -> anyhow::Result<String> {
        app.save_document(path.clone())?;
        finish(app);
        let mut reopened = Workspace::default();
        reopened.open_document(path.clone(), false)?;
        Ok(reopened.scenario_fluid_id().unwrap_or("none").to_owned())
    };
    assert_eq!(saved(&mut app)?, "dry_air");
    // Save is not a command and keeps the history.
    assert_eq!(app.history.undo_name(), Some(EDIT_MATERIAL));
    app.undo();
    assert_eq!(app.setup_value(), before, "Undo restores the setup exactly");
    assert_eq!(saved(&mut app)?, "none");
    assert_eq!(app.history.redo_name(), Some(EDIT_MATERIAL));
    app.redo();
    assert_eq!(app.setup_value(), after, "Redo restores the setup exactly");
    assert_eq!(saved(&mut app)?, "dry_air");
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

#[test]
fn open_recovery_and_new_clear_the_history() -> anyhow::Result<()> {
    let root = crate::test_dirs::tempdir()?;
    let path = root.path().join("study.flc");
    let mut app = Workspace::default();
    app.save_document(path.clone())?;
    finish(&mut app);
    for recovery in [false, true] {
        app.execute(EDIT_SOLVE_SETTINGS, Change::Ranks(3));
        app.undo();
        app.execute(EDIT_SOLVE_SETTINGS, Change::Ranks(5));
        assert!(app.history.undo_name().is_some());
        app.open_document(path.clone(), recovery)?;
        assert_eq!(app.history.undo_name(), None, "recovery={recovery}");
        assert_eq!(app.history.redo_name(), None, "recovery={recovery}");
        assert!(!app.undo_enabled());
    }
    app.apply_material(
        &[fluidcraft::geometry_tree::Key::FlowBox.text()],
        "default/fluid/dry_air",
    );
    app.apply_setup_value(&serde_json::Value::Null, true);
    assert_eq!(app.history.undo_name(), None, "New and Close");
    Ok(())
}

#[test]
fn dragging_ranks_records_one_command_when_released() {
    let ctx = context();
    for size in SIZES {
        let mut app = Workspace::default();
        app.navigate(Route::Setup(SOLVE));
        frame_at(&mut app, &ctx, size, vec![]);
        let from = node_centre(frame_at(&mut app, &ctx, size, vec![]), "Ranks");
        let path: Vec<_> = (1..=10).map(|i| from + vec2(i as f32 * 8., 0.)).collect();
        drag(
            &mut app,
            &ctx,
            size,
            egui::PointerButton::Primary,
            from,
            &path,
            egui::Modifiers::NONE,
        );
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(app.ranks > 1, "{size:?}: dragged to {}", app.ranks);
        assert_eq!(app.history.undo_names(), [EDIT_SOLVE_SETTINGS], "{size:?}");
        app.undo();
        assert_eq!(app.ranks, 1, "{size:?}");
    }
}

#[test]
fn the_edit_menu_names_undo_after_a_ranks_change() {
    for size in SIZES {
        let ctx = context();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(SOLVE));
        frame_at(&mut app, &ctx, size, vec![]);
        app.execute(EDIT_SOLVE_SETTINGS, Change::Ranks(4));
        let out = open_edit(&mut app, &ctx, size);
        assert_eq!(
            item(out, "Undo Edit solve settings"),
            Some((true, Some("Ctrl+Z".into()))),
            "{size:?}"
        );
    }
}

/// Type `text` into the Solve stage's Ranks field at `size`; the value is
/// held as a draft while the field keeps focus.
fn type_ranks(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2, text: &str) {
    app.navigate(Route::Setup(SOLVE));
    frame_at(app, ctx, size, vec![]);
    assert!(tab_to_at(app, ctx, size, "Ranks"), "{size:?}: Ranks");
    frame_at(app, ctx, size, vec![egui::Event::Text(text.into())]);
    frame_at(app, ctx, size, vec![]);
    assert!(ctx.text_edit_focused(), "{size:?}: still typing");
    assert_eq!(app.ranks, 1, "{size:?}: held as a draft");
    assert_eq!(app.history.undo_name(), None, "{size:?}: not yet recorded");
}

/// Also when pressed while a recovery snapshot is being written: the save
/// then runs once it is done (#270).
#[test]
fn typed_ranks_are_committed_by_ctrl_s_and_saved() -> anyhow::Result<()> {
    let ctx = context();
    for (size, during_snapshot) in SIZES.into_iter().flat_map(|s| [(s, false), (s, true)]) {
        let draw = |app: &mut Workspace| {
            frame_at(app, &ctx, size, vec![]);
        };
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join("study.flc");
        let mut app = Workspace::default();
        app.save_document(path.clone())?;
        finish(&mut app);
        app.navigate(Route::Setup(SOLVE));
        let held = hold_recovery_snapshot(&mut app, draw);
        let held = during_snapshot.then_some(held);
        if !during_snapshot {
            finish_queued(&mut app, draw);
        }
        type_ranks(&mut app, &ctx, size, "8");
        press(&mut app, &ctx, size, egui::Key::S, egui::Modifiers::COMMAND);
        drop(held);
        finish_queued(&mut app, draw);
        let mut reopened = Workspace::default();
        reopened.open_document(path.clone(), false)?;
        assert_eq!(
            reopened.ranks, 8,
            "{size:?}, during a snapshot: {during_snapshot}: the saved document has 8"
        );
        // Leaving the field afterwards records nothing more.
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
        );
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(app.ranks, 8, "{size:?}");
        assert_eq!(
            app.history.undo_names(),
            [EDIT_SOLVE_SETTINGS],
            "{size:?}: one command"
        );
    }
    Ok(())
}

#[test]
fn typed_ranks_are_committed_before_a_solve_starts() {
    let ctx = context();
    for size in SIZES {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, case) = crate::stages::tests::open_case(dir.path());
        // No saved results: this test is about the ranks, not the #202
        // stale-results confirmation.
        std::fs::remove_dir_all(case.join("0.5")).unwrap();
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(app.solve_needs(), vec![], "{size:?}: {}", app.status);
        type_ranks(&mut app, &ctx, size, "8");
        // The Solve dialog's Solve starts through here.
        app.start_solve();
        assert!(
            matches!(
                app.capture_dispatch(),
                Some(Command::Solve {
                    parallel: fluidcraft::cli::ParallelSpec::Count(8),
                    ..
                })
            ),
            "{size:?}: the run uses 8: {}",
            app.status
        );
        assert_eq!(app.ranks, 8, "{size:?}");
        assert_eq!(app.history.undo_names(), [EDIT_SOLVE_SETTINGS], "{size:?}");
    }
}

#[test]
fn typed_ranks_are_committed_once_when_navigating_away() {
    let ctx = context();
    for size in SIZES {
        let mut app = Workspace::default();
        type_ranks(&mut app, &ctx, size, "8");
        app.navigate(Route::Setup(PHYSICS));
        assert_eq!(app.ranks, 8, "{size:?}: applied on navigation");
        for _ in 0..3 {
            frame_at(&mut app, &ctx, size, vec![]);
        }
        app.navigate(Route::Setup(SOLVE));
        for _ in 0..3 {
            frame_at(&mut app, &ctx, size, vec![]);
        }
        assert_eq!(app.ranks, 8, "{size:?}");
        assert_eq!(
            app.history.undo_names(),
            [EDIT_SOLVE_SETTINGS],
            "{size:?}: recorded once"
        );
    }
}

#[test]
fn undo_while_typing_ranks_commits_the_typed_edit_then_undoes_it() {
    let ctx = context();
    for size in SIZES {
        let mut app = Workspace::default();
        type_ranks(&mut app, &ctx, size, "8");
        app.undo();
        assert_eq!(app.ranks, 1, "{size:?}: back to the original");
        assert_eq!(app.history.undo_name(), None, "{size:?}");
        assert_eq!(
            app.history.redo_name(),
            Some(EDIT_SOLVE_SETTINGS),
            "{size:?}"
        );
        // The field's stale text is not written back when focus leaves.
        frame_at(&mut app, &ctx, size, vec![]);
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
        );
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(app.ranks, 1, "{size:?}");
        assert_eq!(app.history.undo_name(), None, "{size:?}");
        app.redo();
        assert_eq!(app.ranks, 8, "{size:?}: Redo applies the typed edit");
    }
}

#[test]
fn switching_scenario_from_simulation_history_clears_the_history() -> anyhow::Result<()> {
    let mut app = Workspace::default();
    app.sync_document(true)?;
    app.history_start()?;
    app.history_finish(fluidcraft::history::Status::Completed)?;
    finish(&mut app);
    let history =
        fluidcraft::history::History::load_from(app.documents.document.as_ref().unwrap())?;
    let simulation = *history.simulations().keys().next().unwrap();
    let original = *history.scenarios().keys().next().unwrap();
    app.create_variation(simulation, "Variation")?;
    finish(&mut app);
    app.execute(EDIT_SOLVE_SETTINGS, Change::Ranks(3));
    app.undo();
    app.apply_material(
        &[fluidcraft::geometry_tree::Key::FlowBox.text()],
        "default/fluid/dry_air",
    );
    assert!(app.history.undo_name().is_some());
    app.activate_scenario(original)?;
    finish(&mut app);
    assert_eq!(app.simulations.scenario, Some(original), "{}", app.status);
    assert_eq!(app.history.undo_name(), None);
    assert_eq!(app.history.redo_name(), None);
    Ok(())
}

/// Review of #147, finding 2 (docs/adr/0015): Model unit… is the named
/// command Change model unit. Apply, Undo and Redo each put the model at
/// its size from the kept face-tagged preview, with no tool run; an
/// earlier, unrelated command stays under it in the history.
#[test]
fn the_model_unit_is_a_named_command_undone_in_order() {
    let (mut app, root) = step_model("model-unit-command");
    let size = |app: &Workspace| {
        let (lo, hi) = app.preview_mesh.as_ref().unwrap().bounding_box();
        hi[2] - lo[2]
    };
    assert!((size(&app) - 0.03).abs() < 1e-6);
    assert!(app.execute(EDIT_SOLVE_SETTINGS, Change::Ranks(3)));
    app.open_model_unit(None);
    app.unit_dialog.as_mut().unwrap().scale = 0.01;
    app.accept_unit_dialog();
    assert!(app.job.is_none(), "no converter: {}", app.status);
    crate::home::tests::drain(&mut app);
    assert_eq!(app.scale, 0.01);
    assert!((size(&app) - 0.3).abs() < 1e-5);
    assert_eq!(
        app.history.undo_names(),
        [EDIT_SOLVE_SETTINGS, super::CHANGE_MODEL_UNIT]
    );
    assert_eq!(super::undo_label(&app.history), "Undo Change model unit");
    app.undo();
    assert!(app.job.is_none(), "no converter: {}", app.status);
    assert_eq!(app.status, "Undo Change model unit. Model unit: mm.");
    crate::home::tests::drain(&mut app);
    assert_eq!(app.scale, 0.001);
    assert!(app.preview_ready(), "{}", app.status);
    assert!((size(&app) - 0.03).abs() < 1e-6);
    assert_eq!(app.ranks, 3, "the earlier command is not undone");
    assert_eq!(super::redo_label(&app.history), "Redo Change model unit");
    app.redo();
    assert!(app.job.is_none());
    crate::home::tests::drain(&mut app);
    assert_eq!(app.scale, 0.01);
    assert!((size(&app) - 0.3).abs() < 1e-5);
    app.undo();
    crate::home::tests::drain(&mut app);
    app.undo();
    assert_eq!((app.ranks, app.scale), (1, 0.001));
    let _ = std::fs::remove_dir_all(root);
}

/// Giving faces a boundary condition is the named command Boundary
/// condition (#150). Undo puts back the faces' names and the boundary
/// regions they make, and leaves an earlier command alone; Redo applies
/// them again.
#[test]
fn a_boundary_condition_on_faces_is_a_named_command_undone_in_order() {
    let (mut app, root) = internal_pipe("name-faces-command");
    let names = app.face_names.clone();
    let regions = app.regions.clone();
    assert!(app.execute(EDIT_SOLVE_SETTINGS, Change::Ranks(3)));
    app.face_selection.toggle(2);
    assert!(app.assign_selected_faces("bore"));
    assert_eq!(app.face_names[2], "bore");
    assert!(app.regions.as_ref().unwrap().contains(&"bore".to_owned()));
    assert_eq!(super::undo_label(&app.history), "Undo Boundary condition");
    app.face_selection.toggle(3);
    assert!(app.assign_selected_faces("bend"));
    assert_eq!(
        app.history.undo_names(),
        [
            EDIT_SOLVE_SETTINGS,
            super::BOUNDARY_CONDITION,
            super::BOUNDARY_CONDITION
        ]
    );
    app.undo();
    assert_eq!(app.face_names[3], names[3]);
    assert_eq!(app.face_names[2], "bore");
    app.undo();
    assert_eq!(app.face_names, names);
    assert_eq!(app.regions, regions, "the regions follow the names");
    assert!(!app.face_name_choices.contains(&"bore".to_owned()));
    assert_eq!(app.ranks, 3, "the earlier command is not undone");
    app.redo();
    assert_eq!(app.face_names[2], "bore");
    assert!(app.regions.as_ref().unwrap().contains(&"bore".to_owned()));
    app.redo();
    assert_eq!(app.face_names[3], "bend");
    let _ = std::fs::remove_dir_all(root);
}

/// Import geometry is the named command of that name. Undo puts back the
/// model it replaced exactly (file, unit, faces and their names, pieces and
/// the hidden set) from the kept preview with no tool run, even when the
/// replaced file has since changed on disk; Redo imports again.
#[test]
fn import_geometry_is_a_named_command_that_undo_puts_back_exactly() {
    use fluidcraft::geometry_tree::Key;
    let (mut app, dir) = step_model("import-command");
    app.domain.enabled = true;
    app.domain.set_internal(true);
    let root = dir.path().to_owned();
    app.face_selection.toggle(2);
    assert!(app.assign_selected_faces("bore"));
    app.set_piece_visible(&Key::Region("bore".into()), false);
    let before = (
        app.geometry.clone(),
        app.scale,
        app.face_names.clone(),
        app.face_fingerprints.clone(),
        app.geometry_tree.hidden.clone(),
        app.regions.clone(),
        app.geometry_pieces().len(),
    );
    // The model's material (#149), as the document would have it.
    let water = fluidcraft::material_library::lookup("default/fluid/water").unwrap();
    app.materials.assign(&[Key::Body.text()], &water);
    let materials = app.materials.clone();
    assert!(app.execute(EDIT_SOLVE_SETTINGS, Change::Ranks(3)));
    let stl = root.join("pipe.stl");
    std::fs::write(
        &stl,
        fluidcraft::internal_flow::fixtures::cylinder(5., 30., 32).to_ascii(),
    )
    .unwrap();
    app.finish_geometry_pick(Ok(Some(stl.clone())));
    app.unit_dialog.as_mut().unwrap().scale = 0.01;
    app.accept_import();
    crate::home::tests::drain(&mut app);
    assert_eq!(app.geometry, stl.to_string_lossy());
    assert!(app.preview_ready() && app.step_faces.is_none());
    assert_eq!(app.scale, 0.01);
    assert_eq!(
        app.history.undo_names(),
        [
            super::BOUNDARY_CONDITION,
            EDIT_SOLVE_SETTINGS,
            super::IMPORT_GEOMETRY
        ]
    );
    assert_eq!(super::undo_label(&app.history), "Undo Import geometry");
    // The new model reads as two bodies: the whole model's material moves
    // to them, as loading its preview does.
    let parts = [Key::Part(1).text(), Key::Part(2).text()];
    assert!(app.materials.migrate_key(&Key::Body.text(), &parts));
    // The replaced file changes on disk: Undo still puts back the model
    // that was imported.
    std::fs::write(&before.0, b"changed since").unwrap();
    app.undo();
    assert!(app.job.is_none(), "no converter: {}", app.status);
    // It is put back from the copy kept when it was replaced, and the
    // status and the Geometry row say so.
    assert_eq!(
        app.status,
        format!(
            "Undo Import geometry. Model: original.step. {}",
            super::KEPT_COPY_USED
        )
    );
    crate::home::tests::drain(&mut app);
    assert!(app.preview_ready(), "{} {}", app.status, app.detail);
    assert!(
        app.status.ends_with(super::KEPT_COPY_USED),
        "{}",
        app.status
    );
    assert!(app
        .branch_about(crate::study_tree::Branch::Geometry)
        .contains(&super::KEPT_COPY_USED.to_owned()));
    assert_ne!(app.geometry, before.0.as_str(), "a private copy");
    assert_eq!(std::fs::read(&app.geometry).unwrap(), b"original");
    let now = (
        before.0.clone(),
        app.scale,
        app.face_names.clone(),
        app.face_fingerprints.clone(),
        app.geometry_tree.hidden.clone(),
        app.regions.clone(),
        app.geometry_pieces().len(),
    );
    assert_eq!(now, before);
    assert_eq!(app.step_faces.as_ref().map(|f| f.faces.len()), Some(4));
    assert!(!app.piece_visible(&Key::Region("bore".into())));
    assert_eq!(app.materials, materials, "each body's material is back");
    assert_eq!(app.ranks, 3, "the earlier command is not undone");
    assert_eq!(super::redo_label(&app.history), "Redo Import geometry");
    app.redo();
    crate::home::tests::drain(&mut app);
    assert_eq!(app.geometry, stl.to_string_lossy());
    assert_eq!(app.scale, 0.01);
    assert!(
        app.preview_ready() && app.step_faces.is_none(),
        "{}",
        app.status
    );
    assert!(app.piece_visible(&Key::Region("bore".into())));
    app.undo();
    crate::home::tests::drain(&mut app);
    app.undo();
    assert_eq!(app.ranks, 1);
    assert_eq!(super::undo_label(&app.history), "Undo Boundary condition");
}

/// Review of #147, finding 8: Undo and Redo of a Change model unit that
/// resizes the setup (formerly a resizing Change length units) read a STEP
/// model again from its kept preview: no tool runs.
#[test]
fn undoing_a_resize_of_a_step_model_runs_no_tool() {
    let (mut app, root) = step_model("resize-step");
    assert!(app.resize_model_with_setup(0.0254));
    assert!(app.job.is_none(), "{}", app.status);
    crate::home::tests::drain(&mut app);
    assert!(app.preview_ready(), "{} {}", app.status, app.detail);
    for step in ["undo", "redo"] {
        if step == "undo" {
            app.undo();
        } else {
            app.redo();
        }
        assert!(app.job.is_none(), "{step}: {}", app.status);
        crate::home::tests::drain(&mut app);
        assert!(app.preview_ready(), "{step}: {} {}", app.status, app.detail);
        assert_eq!(app.step_faces.as_ref().map(|f| f.faces.len()), Some(4));
    }
    let _ = std::fs::remove_dir_all(root);
}

/// Only the newest Import geometry commands keep the bytes of the model
/// they replaced, so the history holds a bounded number of models; an
/// older one still puts back its file, unit and names.
#[test]
fn only_the_newest_imports_keep_the_replaced_model_in_memory() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let mut app = Workspace {
        case: dir.path().join("case").to_string_lossy().into_owned(),
        ..Default::default()
    };
    let mut files = Vec::new();
    for n in 0..7 {
        let stl = dir.path().join(format!("pipe-{n}.stl"));
        std::fs::write(
            &stl,
            fluidcraft::internal_flow::fixtures::cylinder(5., 30. + f64::from(n), 8).to_ascii(),
        )
        .unwrap();
        app.finish_geometry_pick(Ok(Some(stl.clone())));
        app.accept_import();
        crate::home::tests::drain(&mut app);
        files.push(stl);
    }
    assert_eq!(app.history.undo_names().len(), 7);
    assert_eq!(app.history.kept_models(), 4);
    for n in (0..6).rev() {
        app.undo();
        crate::home::tests::drain(&mut app);
        assert_eq!(app.geometry, files[n].to_string_lossy(), "{n}");
        assert!(app.preview_ready(), "{n}: {}", app.status);
    }
    app.undo();
    assert!(app.geometry.is_empty());
    assert_eq!(
        app.history.kept_models(),
        4,
        "the redo stack is bounded too"
    );
}

/// Wait for the preview reader without running a started tool.
fn read_preview(app: &mut Workspace) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while app.preview_read.is_some() {
        app.poll_preview();
        assert!(std::time::Instant::now() < deadline, "reader timeout");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Whether a saved document keeps a preview asset, and a preview record.
fn saved_preview(path: &std::path::Path) -> (bool, bool) {
    use fluidcraft::geometry_preview::{ASSET, VIEW_KEY};
    let saved = fluidcraft::document::Document::open(path, Default::default()).unwrap();
    (
        saved.manifest().assets.contains_key(ASSET),
        !saved.manifest().view[VIEW_KEY].is_null(),
    )
}

/// Review of #147 (round 2), finding 1: the STEP file is overwritten in
/// place after its preview. Model unit… → Apply, and Undo of a Change
/// model unit that resized the setup, must not show the kept preview of the old file as
/// the new one's: the model is previewed again (the converter starts),
/// and a Save keeps no preview or record for the new file.
#[test]
fn a_kept_preview_is_not_used_for_a_model_file_changed_in_place() {
    for how in ["Model unit", "Undo resize"] {
        let (mut app, dir) = step_model("changed-in-place");
        if how == "Undo resize" {
            assert!(app.resize_model_with_setup(0.0254));
            crate::home::tests::drain(&mut app);
            assert!(app.preview_ready(), "{how}: {}", app.status);
        }
        std::fs::write(&app.geometry, b"another model, same path").unwrap();
        if how == "Model unit" {
            app.open_model_unit(None);
            app.unit_dialog.as_mut().unwrap().scale = 0.01;
            app.accept_unit_dialog();
        } else {
            app.undo();
        }
        read_preview(&mut app);
        assert!(
            app.step_faces.is_none(),
            "{how}: the old faces are shown: {}",
            app.status
        );
        assert!(app.kept_store().is_none(), "{how}");
        // The converter is asked for (it runs once the document capture
        // it waits for is written).
        assert!(
            app.preview_file.is_some(),
            "{how}: previewed again: {}",
            app.status
        );
        assert!(app.status.starts_with(crate::home::MODEL_FILE_CHANGED));
        crate::home::tests::drain(&mut app);
        assert!(app.step_faces.is_none(), "{how}: {}", app.status);
        let path = dir.path().join("changed.flc");
        app.save_document(path.clone()).unwrap();
        crate::home::tests::drain(&mut app);
        assert_eq!(saved_preview(&path), (false, false), "{how}");
    }
}

/// Review of #147 (round 2), finding 3: Undo and Redo of an Import
/// geometry whose replaced file has changed since, again and again, make
/// one private copy of the kept bytes, not one per Undo; with the file
/// back as it was, Undo puts back the file itself and says nothing more.
#[test]
fn repeated_undo_of_an_import_keeps_one_private_copy() {
    let (mut app, dir) = step_model("one-copy");
    let original = app.geometry.clone();
    let stl = dir.path().join("pipe.stl");
    std::fs::write(
        &stl,
        fluidcraft::internal_flow::fixtures::cylinder(5., 30., 32).to_ascii(),
    )
    .unwrap();
    app.import_model_command(stl.to_string_lossy().into_owned(), Some(0.001));
    crate::home::tests::drain(&mut app);
    std::fs::write(&original, b"changed since").unwrap();
    let mut copies = Vec::new();
    for _ in 0..5 {
        app.undo();
        crate::home::tests::drain(&mut app);
        assert!(app.preview_ready(), "{}", app.status);
        copies.push(app.geometry.clone());
        app.redo();
        crate::home::tests::drain(&mut app);
        assert_eq!(app.geometry, stl.to_string_lossy());
    }
    assert_ne!(copies[0], original);
    assert!(copies.iter().all(|c| *c == copies[0]), "{copies:?}");
    let folder = app.documents.private_folder().unwrap();
    let restored = std::fs::read_dir(&folder)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with("restored-"))
        .count();
    assert_eq!(restored, 1);
    // The file as it was: the file itself, and no word of a copy.
    std::fs::write(&original, b"original").unwrap();
    app.undo();
    assert_eq!(app.geometry, original);
    assert_eq!(app.status, "Undo Import geometry. Model: original.step.");
    crate::home::tests::drain(&mut app);
    assert!(
        !app.status.contains(super::KEPT_COPY_USED),
        "{}",
        app.status
    );
}

/// Model unit… with Resize the setup with the model scales the External
/// volume's lengths and leaves its faces' conditions alone (#182, #172);
/// Undo puts the lengths back and keeps the conditions.
#[test]
fn a_resize_leaves_the_faces_alone() {
    use fluidcraft::domain::Face;
    use fluidcraft::internal_flow::Boundary;
    let mut app = Workspace::default();
    app.domain.enabled = true;
    let mut faces = app.domain.setup.faces.clone();
    faces.set(Face::ZMin, Boundary::Wall {});
    faces.set(Face::YMax, Boundary::velocity(3.));
    app.domain.setup.faces = faces.clone();
    let before = app.domain.setup.envelope_max;
    // From the model's unit to one ten times larger.
    assert!(app.resize_model_with_setup(app.scale * 10.0));
    assert_ne!(app.domain.setup.envelope_max, before, "the lengths resize");
    assert_eq!(app.domain.setup.faces, faces);
    app.undo();
    assert_eq!(app.domain.setup.envelope_max, before);
    assert_eq!(app.domain.setup.faces, faces);
}
