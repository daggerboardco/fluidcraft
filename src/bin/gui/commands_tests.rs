//! Named setup commands in the window (#145): Edit → Undo and Redo, their
//! keys and names, the history across Save, Open and recovery, and one
//! command per committed edit, at both window sizes.
use super::super::*;
use super::{Change, EDIT_MATERIAL, EDIT_SOLVE_SETTINGS};
use crate::geometry_import::gui_tests::{click_at, node_centre, step_pipe};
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
    let root = tempfile::tempdir()?;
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

#[test]
fn typed_ranks_are_committed_by_ctrl_s_and_saved() -> anyhow::Result<()> {
    let ctx = context();
    for size in SIZES {
        let root = tempfile::tempdir()?;
        let path = root.path().join("study.flc");
        let mut app = Workspace::default();
        app.save_document(path.clone())?;
        finish(&mut app);
        type_ranks(&mut app, &ctx, size, "8");
        press(&mut app, &ctx, size, egui::Key::S, egui::Modifiers::COMMAND);
        finish(&mut app);
        let mut reopened = Workspace::default();
        reopened.open_document(path.clone(), false)?;
        assert_eq!(reopened.ranks, 8, "{size:?}: the saved document has 8");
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
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _case) = crate::stages::tests::open_case(dir.path());
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(app.solve_needs(), vec![], "{size:?}: {}", app.status);
        type_ranks(&mut app, &ctx, size, "8");
        // F8 and the toolbar's Solve start through here.
        app.toolbar_solve();
        assert!(
            matches!(
                app.capture_dispatch(),
                Some(Command::Solve { parallel: 8, .. })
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
