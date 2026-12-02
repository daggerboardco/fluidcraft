//! The geometry tree under the Geometry stage (#107): its rows per
//! geometry, the eye, picking past hidden faces, Edit material…, and the
//! keyboard routes, at both window sizes.
use super::*;
use crate::geometry_import::gui_tests::{click_at, face_point, node_centre, step_pipe};
use crate::stage_layout_tests::{context, focus_label, frame_at, key, labels, tree_row_to, SIZES};
use fluidcraft::geometry_tree::Key;

fn internal_pipe(name: &str) -> (Workspace, std::path::PathBuf) {
    let (mut app, root) = step_pipe(name);
    app.domain.enabled = true;
    app.domain.set_internal(true);
    app.navigate(Route::Setup(GEOMETRY));
    (app, root)
}

fn row_names(app: &Workspace) -> Vec<String> {
    app.geometry_tree
        .rows
        .iter()
        .map(|(_, _, n)| n.clone())
        .collect()
}

fn row(app: &Workspace, name: &str) -> Rect {
    app.geometry_tree
        .rows
        .iter()
        .find(|(_, _, n)| n == name)
        .unwrap_or_else(|| panic!("row {name}"))
        .0
}

fn description(output: egui::FullOutput, label: &str) -> String {
    let tree = output.platform_output.accesskit_update.unwrap();
    tree.nodes
        .iter()
        .find(|(_, n)| n.label() == Some(label) && n.description().is_some())
        .and_then(|(_, n)| n.description().map(str::to_owned))
        .unwrap_or_else(|| panic!("{label} described"))
}

/// The eye drawn in a row: the one textured icon in it.
fn eye(output: &egui::FullOutput, row: Rect) -> egui::Pos2 {
    output
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => {
                Some(m.calc_bounds())
            }
            _ => None,
        })
        .filter(|b| row.contains(b.center()) && b.width() < 40.)
        // The eye is the rightmost icon (a piece with pieces in it has its
        // fold arrow on the left).
        .max_by(|a, b| a.center().x.total_cmp(&b.center().x))
        .expect("an eye in the row")
        .center()
}

fn click(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2, at: egui::Pos2) {
    click_at(
        app,
        ctx,
        size,
        at,
        egui::PointerButton::Primary,
        egui::Modifiers::NONE,
    );
}

fn tab_to(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2, target: &str) -> bool {
    for _ in 0..200 {
        frame_at(
            app,
            ctx,
            size,
            vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
        );
        if focus_label(frame_at(app, ctx, size, vec![])).as_deref() == Some(target) {
            return true;
        }
    }
    false
}

fn drawn_faces(app: &Workspace) -> std::collections::BTreeSet<u32> {
    let cache = app.face_cache.as_ref().expect("faces drawn");
    cache
        .raster
        .face
        .iter()
        .copied()
        .filter(|&f| f != fluidcraft::face_raster::NONE)
        .collect()
}

#[test]
fn the_tree_lists_the_pieces_of_each_geometry_under_geometry() {
    let ctx = context();
    for size in SIZES {
        let (mut app, root) = internal_pipe("tree-rows");
        frame_at(&mut app, &ctx, size, vec![]);
        let out = frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(
            row_names(&app),
            ["Fluid region", "outlet", "inlet", "wall"],
            "{size:?}"
        );
        // Between the Geometry and Scenario rows of the Design study tree.
        use crate::study_tree::Branch;
        for (rect, _, _) in &app.geometry_tree.rows {
            let geometry = app.branch_rect(Branch::Geometry);
            assert!(rect.top() >= geometry.bottom() - 0.5, "{size:?}");
            assert!(
                rect.bottom() <= app.branch_rect(Branch::Scenario).top() + 0.5,
                "{size:?}"
            );
        }
        // Regions sit one level in from the fluid region.
        assert!(row(&app, "wall").left() >= row(&app, "Fluid region").left() - 0.5);
        assert_eq!(
            description(out, "Fluid region"),
            "Shown. Fluid region. Material: Unassigned. Shift+F10 for Show and Edit material."
        );
        let out = frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(
            description(out, "wall"),
            "Shown. Boundary region. Shift+F10 for Show."
        );
        // External flow: the model is a solid body, without regions.
        app.domain.set_internal(false);
        frame_at(&mut app, &ctx, size, vec![]);
        let out = frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(row_names(&app), ["Body"], "{size:?}");
        assert_eq!(
            description(out, "Body"),
            "Shown. Solid body. Material: Unassigned. Shift+F10 for Show and Edit material."
        );
        // No geometry: no rows.
        app.geometry.clear();
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(row_names(&app).is_empty(), "{size:?}");
        let _ = std::fs::remove_dir_all(root);
    }
}

#[test]
fn the_eye_hides_the_wall_and_the_view_shows_the_caps_only() {
    let ctx = context();
    for size in SIZES {
        let (mut app, root) = internal_pipe("tree-eye");
        frame_at(&mut app, &ctx, size, vec![]);
        let out = frame_at(&mut app, &ctx, size, vec![]);
        assert!(drawn_faces(&app).contains(&2) || drawn_faces(&app).contains(&3));
        let at = eye(&out, row(&app, "wall"));
        click(&mut app, &ctx, size, at);
        assert!(app
            .geometry_tree
            .hidden
            .is_hidden(&Key::Region("wall".into())));
        assert_eq!(app.status, "wall hidden");
        let out = frame_at(&mut app, &ctx, size, vec![]);
        // Only the caps (faces 1 and 2: outlet and inlet) are drawn.
        let faces = drawn_faces(&app);
        assert!(
            !faces.is_empty() && faces.iter().all(|f| *f < 2),
            "{size:?}: {faces:?}"
        );
        assert!(description(out, "wall").starts_with("Hidden. Boundary region"));
        // Shown again.
        click(&mut app, &ctx, size, at);
        assert!(app.geometry_tree.hidden.is_empty(), "{size:?}");
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(drawn_faces(&app).iter().any(|f| *f >= 2));
        // Hiding the fluid region hides every face.
        let at = eye(
            &frame_at(&mut app, &ctx, size, vec![]),
            row(&app, "Fluid region"),
        );
        click(&mut app, &ctx, size, at);
        assert_eq!(app.status, "Fluid region hidden");
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(drawn_faces(&app).is_empty(), "{size:?}");
        let _ = std::fs::remove_dir_all(root);
    }
}

#[test]
fn picking_ignores_hidden_faces_and_hiding_drops_them_from_the_selection() {
    let ctx = context();
    for size in SIZES {
        let (mut app, root) = internal_pipe("tree-pick");
        frame_at(&mut app, &ctx, size, vec![]);
        frame_at(&mut app, &ctx, size, vec![]);
        let outlet = face_point(&app, 0);
        click(&mut app, &ctx, size, outlet);
        assert_eq!(app.face_selection.faces(), [0], "{size:?}");
        app.set_piece_visible(&Key::Region("outlet".into()), false);
        assert!(
            app.face_selection.is_empty(),
            "{size:?}: hidden face deselected"
        );
        frame_at(&mut app, &ctx, size, vec![]);
        // A click where the outlet was picks what is behind it, never it.
        click(&mut app, &ctx, size, outlet);
        assert!(!app.face_selection.contains(0), "{size:?}");
        assert_ne!(app.face_cache.as_ref().unwrap().face_at(outlet), Some(0));
        assert_ne!(app.face_hover, Some(0));
        let _ = std::fs::remove_dir_all(root);
    }
}

/// #133: right-click on a piece lists one Edit material… item, never the
/// materials; it opens the Edit material dialog for that piece, whose Apply
/// shows the piece under its material in the Materials branch.
#[test]
fn right_click_edit_material_on_the_fluid_region_opens_the_dialog() {
    let ctx = context();
    for size in SIZES {
        let (mut app, root) = internal_pipe("tree-material");
        // Every body starts Unassigned: Materials is incomplete.
        assert!(matches!(
            app.stage_state(PHYSICS),
            stages::State::Missing(_)
        ));
        frame_at(&mut app, &ctx, size, vec![]);
        frame_at(&mut app, &ctx, size, vec![]);
        let at = row(&app, "Fluid region").left_center() + vec2(40., 0.);
        click_at(
            &mut app,
            &ctx,
            size,
            at,
            egui::PointerButton::Secondary,
            egui::Modifiers::NONE,
        );
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        for listed in ["Water", "Dry air", "Liquid sodium"] {
            assert!(
                !names.iter().any(|n| n == listed),
                "{size:?}: {listed} in the menu"
            );
        }
        let item = node_centre(
            frame_at(&mut app, &ctx, size, vec![]),
            crate::material_dialogs::EDIT_MATERIAL_ITEM,
        );
        click(&mut app, &ctx, size, item);
        let dialog = app.material_dialog.as_ref().expect("Edit material open");
        assert_eq!(dialog.bodies, [Key::Body.text()], "{size:?}");
        crate::material_dialogs::gui_tests::assign_in_dialog(&mut app, &ctx, size, "Dry air");
        assert_eq!(
            app.scenario_fluid_id(),
            Some("dry_air"),
            "{size:?}: {}",
            app.status
        );
        assert_eq!(app.status, "Fluid region: Dry air.");
        assert_eq!(app.stage_state(PHYSICS), stages::State::Complete);
        let _ = std::fs::remove_dir_all(root);
    }
}

#[test]
fn every_piece_that_takes_a_material_has_edit_material_and_regions_do_not() {
    let (mut app, root) = internal_pipe("tree-solid");
    let pieces = app.geometry_pieces();
    let fluid = &pieces[0];
    let items = geometry_tree::menu_items(fluid, true);
    let ids: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, ["hide", "-", "edit_material"], "{ids:?}");
    let wall = pieces.iter().find(|p| p.label == "wall").unwrap();
    let items = geometry_tree::menu_items(wall, true);
    assert!(!items.iter().any(|i| i.id == "edit_material"));
    // External flow: the model is a solid body; it takes a material too.
    app.domain.set_internal(false);
    let body = app.geometry_pieces().remove(0);
    assert!(geometry_tree::menu_items(&body, true)
        .iter()
        .any(|i| i.id == "edit_material"));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn rows_are_selected_by_keyboard_and_the_task_pane_shows_and_hides() {
    let ctx = context();
    let none = egui::Modifiers::NONE;
    for size in SIZES {
        let (mut app, root) = internal_pipe("tree-keys");
        frame_at(&mut app, &ctx, size, vec![]);
        // Tab to the wall row, Enter selects it.
        assert!(tree_row_to(&mut app, &ctx, size, "wall"), "{size:?}");
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, none)]);
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(
            app.geometry_tree.selected,
            Some(Key::Region("wall".into())),
            "{size:?}"
        );
        assert!(
            app.status.starts_with("wall selected. Shown."),
            "{}",
            app.status
        );
        // Show wall in the task pane is the keyboard eye.
        assert!(tab_to(&mut app, &ctx, size, "Show wall"), "{size:?}");
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Space, none)]);
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(app
            .geometry_tree
            .hidden
            .is_hidden(&Key::Region("wall".into())));
        assert_eq!(app.status, "wall hidden");
        // Shift+F10 on the fluid region row: its Edit material… button.
        assert!(
            tree_row_to(&mut app, &ctx, size, "Fluid region"),
            "{size:?}"
        );
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::F10, egui::Modifiers::SHIFT)],
        );
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(app.geometry_tree.selected, Some(Key::Body));
        assert_eq!(
            focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref(),
            Some(crate::material_dialogs::EDIT_MATERIAL_ITEM),
            "{size:?}"
        );
        // The Menu key on a region row goes to its Show control.
        assert!(tree_row_to(&mut app, &ctx, size, "inlet"), "{size:?}");
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Menu, none)]);
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(
            focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref(),
            Some("Show inlet"),
            "{size:?}"
        );
        let _ = std::fs::remove_dir_all(root);
    }
}

#[test]
fn the_selected_piece_line_does_not_repeat_a_label_that_names_its_kind() {
    let (mut app, root) = internal_pipe("tree-selected-text");
    let pieces = app.geometry_pieces();
    assert_eq!(
        geometry_tree::selected_text(&pieces[0]),
        "Selected piece: Fluid region"
    );
    assert_eq!(
        geometry_tree::selected_text(&pieces[3]),
        "Selected piece: wall (Boundary region)"
    );
    app.domain.set_internal(false);
    let body = app.geometry_pieces().remove(0);
    assert_eq!(
        geometry_tree::selected_text(&body),
        "Selected piece: Body (Solid body)"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// Hiding is per model: another import, New or Close leaves nothing hidden
/// and nothing selected.
#[test]
fn another_model_or_new_or_close_leaves_nothing_hidden_or_selected() {
    let ctx = context();
    let hide_and_select = |app: &mut Workspace| {
        app.set_piece_visible(&Key::Body, false);
        app.select_piece(&Key::Region("wall".into()));
        assert!(app.geometry_tree.hidden.is_hidden(&Key::Body));
        assert!(app.geometry_tree.selected.is_some());
    };
    let (mut app, root) = internal_pipe("tree-reset");
    hide_and_select(&mut app);
    let model = std::path::PathBuf::from(&app.geometry);
    app.finish_geometry_pick(Ok(Some(model)));
    assert!(
        app.geometry_tree.hidden.is_empty(),
        "import: {}",
        app.status
    );
    assert_eq!(app.geometry_tree.selected, None, "import");
    for new in [true, false] {
        let (mut app, root) = internal_pipe("tree-reset-doc");
        hide_and_select(&mut app);
        if new {
            app.file_new(&ctx);
        } else {
            app.file_close(&ctx);
        }
        assert!(app.geometry_tree.hidden.is_empty(), "new={new}");
        assert_eq!(app.geometry_tree.selected, None, "new={new}");
        let _ = std::fs::remove_dir_all(root);
    }
    let _ = std::fs::remove_dir_all(root);
}

/// A model whose names do not match its faces (not pickable) is hidden
/// with the body on Geometry too.
#[test]
fn hiding_the_body_hides_it_on_geometry_with_unmatched_names() {
    let ctx = context();
    let size = SIZES[0];
    let (mut app, root) = internal_pipe("tree-wireframe");
    // One name too many: the faces are not pickable, but still drawn
    // shaded from the face cache (#132).
    app.face_names.push("extra".into());
    assert!(app.pickable_faces().is_none());
    frame_at(&mut app, &ctx, size, vec![]);
    frame_at(&mut app, &ctx, size, vec![]);
    let shown = drawn_faces(&app);
    assert!(!shown.is_empty());
    app.set_piece_visible(&Key::Body, false);
    frame_at(&mut app, &ctx, size, vec![]);
    frame_at(&mut app, &ctx, size, vec![]);
    let hidden = app.face_cache.as_ref().map(|c| {
        c.raster
            .face
            .iter()
            .filter(|&&f| f != fluidcraft::face_raster::NONE)
            .count()
    });
    assert_eq!(hidden.unwrap_or(0), 0, "{shown:?} -> {hidden:?}");
    let _ = std::fs::remove_dir_all(root);
}

/// Stale keys of earlier pieces free the cap once the regions are known,
/// and are kept while they are not.
#[test]
fn stale_hidden_keys_are_pruned_only_once_the_regions_are_known() {
    use fluidcraft::geometry_tree::{Hidden, MAX_HIDDEN};
    let stale: Vec<String> = (0..MAX_HIDDEN).map(|i| format!("region:old{i}")).collect();
    let full = Hidden::from_value(&serde_json::json!({ "hidden": stale }));
    let (mut app, root) = internal_pipe("tree-prune");
    let regions = app.regions.take();
    app.geometry_tree.hidden = full.clone();
    app.set_piece_visible(&Key::Body, false);
    assert_eq!(app.geometry_tree.hidden, full, "unknown regions: kept");
    assert!(app.status.contains("cannot be hidden"), "{}", app.status);
    app.regions = regions;
    app.set_piece_visible(&Key::Region("wall".into()), false);
    assert_eq!(app.geometry_tree.hidden.len(), 1, "{}", app.status);
    assert!(app
        .geometry_tree
        .hidden
        .is_hidden(&Key::Region("wall".into())));
    let _ = std::fs::remove_dir_all(root);
}
