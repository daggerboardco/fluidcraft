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
            "Shown. Fluid region. Material: Unassigned. Shift+F10 for Rename, Show, Edit material and Initial condition."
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
        // The External volume is a piece too (#169).
        assert_eq!(row_names(&app), ["Body", "External volume"], "{size:?}");
        assert_eq!(
            description(out, "Body"),
            "Shown. Solid body. Material: Unassigned. Shift+F10 for Rename, Show, Edit material and Initial condition."
        );
        // No geometry: the External volume alone (#169).
        app.geometry.clear();
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(row_names(&app), ["External volume"], "{size:?}");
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
        // Geometry draws nothing then, as every branch but Boundary
        // conditions (#150), whose picking keeps the faces.
        assert!(
            app.face_cache.is_none() || drawn_faces(&app).is_empty(),
            "{size:?}"
        );
        let _ = std::fs::remove_dir_all(root);
    }
}

#[test]
fn picking_ignores_hidden_faces_and_hiding_drops_them_from_the_selection() {
    let ctx = context();
    for size in SIZES {
        let (mut app, root) = internal_pipe("tree-pick");
        app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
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
    assert_eq!(
        ids,
        [
            "rename",
            "-",
            "hide",
            "-",
            "edit_material",
            "initial_condition"
        ],
        "{ids:?}"
    );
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

/// #147, #65/#74: Enter selects a piece; Shift+F10 or the Menu key on its
/// row opens its right-click menu from the keyboard (Show or Hide, and
/// Material), walked with the arrow keys; Escape closes it back to the row.
#[test]
fn rows_are_selected_by_keyboard_and_their_menu_shows_hides_and_sets_material() {
    let ctx = context();
    let none = egui::Modifiers::NONE;
    for size in SIZES {
        let (mut app, root) = internal_pipe("tree-keys");
        frame_at(&mut app, &ctx, size, vec![]);
        let focus = |app: &mut Workspace| {
            let mut label = None;
            for _ in 0..3 {
                label = focus_label(frame_at(app, &ctx, size, vec![]));
            }
            label
        };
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
        // Shift+F10: its menu, on Hide wall; Enter hides it and focus goes
        // back to the row.
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::F10, egui::Modifiers::SHIFT)],
        );
        assert_eq!(focus(&mut app).as_deref(), Some("Hide wall"), "{size:?}");
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, none)]);
        assert!(app
            .geometry_tree
            .hidden
            .is_hidden(&Key::Region("wall".into())));
        assert_eq!(app.status, "wall hidden");
        assert_eq!(focus(&mut app).as_deref(), Some("wall"), "{size:?}");
        // Shift+F10 on the fluid region row: Hide, then Edit material….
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
        assert_eq!(app.geometry_tree.selected, Some(Key::Body));
        // The body's menu starts with Rename (#165), then Show/Hide.
        assert_eq!(focus(&mut app).as_deref(), Some("Rename"), "{size:?}");
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::ArrowDown, none)]);
        assert_eq!(
            focus(&mut app).as_deref(),
            Some("Hide Fluid region"),
            "{size:?}"
        );
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::ArrowDown, none)]);
        assert_eq!(
            focus(&mut app).as_deref(),
            Some(crate::material_dialogs::EDIT_MATERIAL_ITEM),
            "{size:?}"
        );
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, none)]);
        frame_at(&mut app, &ctx, size, vec![]);
        let dialog = app.material_dialog.as_ref().expect("Edit material open");
        assert_eq!(dialog.bodies, ["body"], "{size:?}");
        app.material_dialog = None;
        // The Menu key on a region row; Escape closes it back to the row.
        assert!(tree_row_to(&mut app, &ctx, size, "inlet"), "{size:?}");
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Menu, none)]);
        assert_eq!(focus(&mut app).as_deref(), Some("Hide inlet"), "{size:?}");
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Escape, none)]);
        assert_eq!(focus(&mut app).as_deref(), Some("inlet"), "{size:?}");
        assert!(app.study_tree.key_menu.is_none());
        assert!(app.piece_visible(&Key::Region("inlet".into())));
        let _ = std::fs::remove_dir_all(root);
    }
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

/// A geometry piece with pieces in it (the fluid region and its boundary
/// regions) opens and closes: Left on a region goes to the fluid region,
/// Left there closes it and Left again goes to Geometry; Right opens it.
#[test]
fn nested_geometry_pieces_fold_and_left_goes_to_the_parent_piece() {
    use crate::study_tree::{child_id, Branch};
    let ctx = context();
    for size in SIZES {
        let (mut app, _root) = internal_pipe("tree-fold");
        frame_at(&mut app, &ctx, size, vec![]);
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(row_names(&app), ["Fluid region", "outlet", "inlet", "wall"]);
        let index = |app: &Workspace, name: &str| {
            app.geometry_tree
                .rows
                .iter()
                .find(|(_, _, n)| n == name)
                .map(|(_, id, _)| *id)
                .unwrap_or_else(|| panic!("row {name}"))
        };
        let fluid = child_id(GEOMETRY, index(&app, "Fluid region"));
        let wall = child_id(GEOMETRY, index(&app, "wall"));
        let focused = |app: &Workspace| {
            let widget = ctx.memory(|m| m.focused());
            app.study_tree
                .rows
                .iter()
                .find(|r| Some(r.widget) == widget)
                .map(|r| r.id)
        };
        let press = |app: &mut Workspace, pressed: egui::Key| {
            frame_at(app, &ctx, size, vec![key(pressed, egui::Modifiers::NONE)]);
            frame_at(app, &ctx, size, vec![]);
            frame_at(app, &ctx, size, vec![]);
        };
        let wall_row = app.study_tree.rows.iter().find(|r| r.id == wall).unwrap();
        assert_eq!(wall_row.parent, Some(fluid), "{size:?}");
        let widget = wall_row.widget;
        ctx.memory_mut(|m| m.request_focus(widget));
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(focused(&app), Some(wall), "{size:?}");
        press(&mut app, egui::Key::ArrowLeft);
        assert_eq!(
            focused(&app),
            Some(fluid),
            "{size:?}: Left goes to the parent piece"
        );
        let fluid_row = app.study_tree.rows.iter().find(|r| r.id == fluid).unwrap();
        assert_eq!(fluid_row.fold, Some(true), "{size:?}");
        press(&mut app, egui::Key::ArrowLeft);
        assert_eq!(row_names(&app), ["Fluid region"], "{size:?}: closed");
        assert_eq!(focused(&app), Some(fluid), "{size:?}");
        let out = frame_at(&mut app, &ctx, size, vec![]);
        let tree = out.platform_output.accesskit_update.unwrap();
        let node = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some("Fluid region"))
            .unwrap();
        assert_eq!(node.1.is_expanded(), Some(false), "{size:?}");
        press(&mut app, egui::Key::ArrowLeft);
        assert_eq!(focused(&app), Some(Branch::Geometry.id()), "{size:?}");
        press(&mut app, egui::Key::ArrowRight);
        assert_eq!(focused(&app), Some(fluid), "{size:?}");
        press(&mut app, egui::Key::ArrowRight);
        assert_eq!(
            row_names(&app),
            ["Fluid region", "outlet", "inlet", "wall"],
            "{size:?}: open again"
        );
    }
}

/// #147: a STEP model of two bodies (two pipes side by side) lists each as
/// a Geometry piece with its eye; hiding one leaves its faces out of the 3D
/// view and picking, and the hidden set is saved with the document.
#[test]
fn each_body_of_a_step_model_is_a_piece_that_hides_its_own_faces() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let mut app = two_bodies(dir.path());
    let labels: Vec<String> = app
        .geometry_pieces()
        .iter()
        .map(|p| p.label.clone())
        .collect();
    assert_eq!(labels, ["Body 1", "Body 2", "External volume"]);
    let ctx = context();
    for size in SIZES {
        frame_at(&mut app, &ctx, size, vec![]);
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(
            row_names(&app),
            ["Body 1", "Body 2", "External volume"],
            "{size:?}"
        );
    }
    app.set_piece_visible(&Key::Part(2), false);
    assert_eq!(app.status, "Body 2 hidden");
    assert_eq!(
        app.shown_faces(),
        [true, true, true, true, false, false, false, false]
    );
    // Its faces are not drawn for picking, and the model is not hidden.
    assert!(!app.body_hidden());
    app.set_piece_visible(&Key::Part(1), false);
    assert!(app.body_hidden(), "every body hidden is the model hidden");
    app.set_piece_visible(&Key::Part(1), true);
    // Saved and reopened: the hidden body stays hidden, its faces too.
    let path = dir.path().join("bodies.flc");
    // The frames above may have started a recovery snapshot: the app queues
    // Save behind it, so wait for it as the app would (#102).
    crate::home::tests::drain(&mut app);
    app.save_document(path.clone()).unwrap();
    crate::home::tests::drain(&mut app);
    let mut reopened = Workspace::default();
    reopened.open_document(path, false).unwrap();
    reopened.auto_load_results(&egui::Context::default());
    assert!(reopened.job.is_none(), "no tool runs on open");
    crate::home::tests::drain(&mut reopened);
    assert!(!reopened.piece_visible(&Key::Part(2)));
    assert_eq!(
        reopened.shown_faces(),
        [true, true, true, true, false, false, false, false]
    );
}

/// Review of #147, finding 5: a document saved before bodies were pieces
/// hid a model of several bodies with the whole-model key `body`. Once the
/// model reads as several bodies, that key becomes every body's, so the
/// model stays hidden and each body can be shown again from its row.
#[test]
fn a_hidden_model_from_before_bodies_were_pieces_hides_every_body() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let mut app = two_bodies(dir.path());
    app.geometry_tree.hidden = fluidcraft::geometry_tree::Hidden::from_value(
        &serde_json::json!({"version": 1, "hidden": ["body"]}),
    );
    let path = dir.path().join("older.flc");
    app.save_document(path.clone()).unwrap();
    crate::home::tests::drain(&mut app);
    let mut reopened = Workspace::default();
    reopened.open_document(path, false).unwrap();
    reopened.auto_load_results(&egui::Context::default());
    crate::home::tests::drain(&mut reopened);
    assert!(reopened.preview_ready(), "{}", reopened.status);
    assert!(!reopened.piece_visible(&Key::Part(1)));
    assert!(!reopened.piece_visible(&Key::Part(2)));
    assert!(reopened.piece_visible(&Key::Body), "no key without a row");
    assert!(reopened.body_hidden());
    assert_eq!(reopened.shown_faces(), [false; 8]);
    reopened.set_piece_visible(&Key::Part(1), true);
    assert_eq!(
        reopened.shown_faces(),
        [true, true, true, true, false, false, false, false]
    );
}

/// #147 with #149: a document saved before bodies were pieces assigned
/// the whole model's material to `body`. Reopened, once its model reads as
/// two bodies, each body has that material (none is left Unassigned), and
/// saving again keeps them.
#[test]
fn the_material_of_a_model_from_before_bodies_were_pieces_is_each_bodys() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let mut app = two_bodies(dir.path());
    let steel = fluidcraft::material_library::lookup("default/solid/stainless-steel-304").unwrap();
    app.materials = Default::default();
    app.materials.assign(&[Key::Body.text()], &steel);
    let path = dir.path().join("older-material.flc");
    app.save_document(path.clone()).unwrap();
    crate::home::tests::drain(&mut app);
    let mut reopened = Workspace::default();
    reopened.open_document(path.clone(), false).unwrap();
    reopened.auto_load_results(&egui::Context::default());
    crate::home::tests::drain(&mut reopened);
    assert!(reopened.preview_ready(), "{}", reopened.status);
    for body in [Key::Part(1), Key::Part(2)] {
        assert_eq!(
            reopened.materials.reference_of(&body.text()),
            Some("default/solid/stainless-steel-304"),
            "{body:?}"
        );
    }
    assert_eq!(reopened.materials.reference_of(&Key::Body.text()), None);
    let pieces = reopened.geometry_pieces();
    assert!(pieces
        .iter()
        .filter(|p| p.key != Key::FlowBox)
        .all(|p| reopened.piece_material(p).as_deref() == Some("Stainless steel 304")));
    reopened.save_document(path.clone()).unwrap();
    crate::home::tests::drain(&mut reopened);
    let mut again = Workspace::default();
    again.open_document(path, false).unwrap();
    assert_eq!(
        again.materials.reference_of(&Key::Part(2).text()),
        Some("default/solid/stainless-steel-304")
    );
}

/// Review of #147 (round 2), finding 6: an older document whose hidden
/// list is full keeps the whole model hidden (no body is shown by a half
/// migration); showing a body drops the keys of pieces no longer there,
/// which makes room, and shows that body alone.
#[test]
fn a_hidden_model_with_a_full_hidden_list_stays_hidden_whole() {
    use fluidcraft::geometry_tree::{Hidden, MAX_HIDDEN};
    let dir = crate::test_dirs::tempdir().unwrap();
    let mut app = two_bodies(dir.path());
    let mut hidden = Hidden::default();
    assert!(hidden.set_visible(&Key::Body, false));
    for n in 0..MAX_HIDDEN - 1 {
        assert!(hidden.set_visible(&Key::Region(format!("gone {n}")), false));
    }
    app.geometry_tree.hidden = hidden;
    let path = dir.path().join("full.flc");
    app.save_document(path.clone()).unwrap();
    crate::home::tests::drain(&mut app);
    let mut reopened = Workspace::default();
    reopened.open_document(path, false).unwrap();
    reopened.auto_load_results(&egui::Context::default());
    crate::home::tests::drain(&mut reopened);
    assert!(reopened.preview_ready(), "{}", reopened.status);
    assert!(!reopened.piece_visible(&Key::Part(1)));
    assert!(!reopened.piece_visible(&Key::Part(2)));
    assert!(reopened.body_hidden());
    assert_eq!(reopened.shown_faces(), [false; 8]);
    reopened.set_piece_visible(&Key::Part(1), true);
    assert_eq!(reopened.status, "Body 1 shown");
    assert_eq!(
        reopened.shown_faces(),
        [true, true, true, true, false, false, false, false]
    );
    assert!(!reopened.piece_visible(&Key::Part(2)));
}

/// A STEP model of two pipes side by side, previewed, on Geometry.
fn two_bodies(dir: &std::path::Path) -> Workspace {
    use fluidcraft::step_faces::FaceGroup;
    let one = crate::geometry_import::gui_tests::step_faces_text();
    let surface = fluidcraft::internal_flow::FluidRegion::parse(&one).unwrap();
    let mut faces = fluidcraft::step_faces::faces_of(&surface);
    let moved: Vec<FaceGroup> = faces
        .iter()
        .map(|f| FaceGroup {
            triangles: f
                .triangles
                .iter()
                .map(|t| t.map(|v| [v[0] + 20., v[1], v[2]]))
                .collect(),
        })
        .collect();
    faces.extend(moved);
    let text = fluidcraft::step_faces::tagged_surface(&faces).to_ascii();
    let (mut app, _root) = crate::home::tests::fixture_in(dir, "two-bodies", &text, 0.001);
    app.case = dir.join("case").to_string_lossy().into_owned();
    app.finish_preview(true);
    crate::home::tests::drain(&mut app);
    assert!(app.preview_ready(), "{}", app.status);
    app.navigate(Route::Setup(GEOMETRY));
    app
}

/// The face-tagged preview of two cubes side by side that touch on a
/// face, each its own body in the file, with or without the bodies in
/// its names.
pub(crate) fn two_touching_cubes(with_bodies: bool) -> String {
    use fluidcraft::step_faces::FaceGroup;
    let mut faces = Vec::new();
    let mut bodies = Vec::new();
    for (body, x0) in [(0, 0.0), (1, 10.0)] {
        let v = |x: f64, y: f64, z: f64| [x0 + x * 10.0, y * 10.0, z * 10.0];
        let p = [
            v(0., 0., 0.),
            v(1., 0., 0.),
            v(1., 1., 0.),
            v(0., 1., 0.),
            v(0., 0., 1.),
            v(1., 0., 1.),
            v(1., 1., 1.),
            v(0., 1., 1.),
        ];
        for [a, b, c, d] in [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [2, 3, 7, 6],
            [0, 4, 7, 3],
            [1, 2, 6, 5],
        ] {
            faces.push(FaceGroup {
                triangles: vec![[p[a], p[b], p[c]], [p[a], p[c], p[d]]],
            });
            bodies.push(body);
        }
    }
    if with_bodies {
        fluidcraft::step_faces::tagged_surface_with_bodies(&faces, &bodies).to_ascii()
    } else {
        fluidcraft::step_faces::tagged_surface(&faces).to_ascii()
    }
}

/// #39: two STEP bodies that touch are two Geometry pieces, read from the
/// file's bodies; a preview stored before (no bodies in its names) still
/// reads them as one, as then.
#[test]
fn touching_step_bodies_are_two_pieces() {
    for (with_bodies, count) in [(true, 2), (false, 1)] {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, _root) = crate::home::tests::fixture_with_model(
            dir.path(),
            "touching",
            &two_touching_cubes(with_bodies),
            1.0,
            false,
        );
        app.finish_preview(true);
        crate::home::tests::drain(&mut app);
        assert!(app.preview_ready(), "{}", app.status);
        assert_eq!(app.body_count(), count, "{with_bodies}");
        assert_eq!(app.bodies_from_file, with_bodies);
        if count == 2 {
            let pieces: Vec<String> = app.geometry_pieces().into_iter().map(|p| p.label).collect();
            assert_eq!(&pieces[..2], ["Body 1", "Body 2"]);
            // Each a row of the tree, with its eye, at both sizes.
            app.navigate(Route::Setup(GEOMETRY));
            for size in SIZES {
                let ctx = context();
                frame_at(&mut app, &ctx, size, vec![]);
                let names = labels(frame_at(&mut app, &ctx, size, vec![]));
                for row in ["Body 1", "Body 2"] {
                    assert!(
                        names.iter().any(|n| n == row),
                        "{size:?}: {row} in {names:?}"
                    );
                }
            }
        }
    }
}

/// #39 acceptance: hidden bodies saved with the earlier numbering (faces
/// that touch are one body) are never re-mapped when the file's bodies
/// number them otherwise: they are shown again, with a note. Saved with
/// the file's numbering, they stay hidden.
#[test]
fn hidden_bodies_of_the_earlier_numbering_are_shown_again_with_a_note() {
    for saved_by_file in [false, true] {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, _root) = crate::home::tests::fixture_with_model(
            dir.path(),
            "renumbered",
            &two_touching_cubes(true),
            1.0,
            false,
        );
        app.bodies_from_file = saved_by_file;
        app.geometry_tree.hidden.set_visible(&Key::Part(2), false);
        app.finish_preview(true);
        crate::home::tests::drain(&mut app);
        assert!(app.preview_ready(), "{}", app.status);
        assert_eq!(
            app.piece_visible(&Key::Part(2)),
            !saved_by_file,
            "{saved_by_file}"
        );
        assert_eq!(
            app.status.contains(crate::home::BODIES_RENUMBERED),
            !saved_by_file,
            "{}",
            app.status
        );
        assert!(app.bodies_from_file);
        // Saved with how its bodies are numbered.
        assert_eq!(app.hidden_value()["bodies"], "file");
    }
}

/// Two touching cubes read as two bodies from the file, previewed, with
/// Internal flow and a case folder holding its mesh dictionaries.
fn two_bodies_internal(dir: &std::path::Path) -> Workspace {
    let (mut app, root) = crate::home::tests::fixture_with_model(
        dir,
        "two-fluid-bodies",
        &two_touching_cubes(true),
        1.0,
        false,
    );
    app.finish_preview(true);
    crate::home::tests::drain(&mut app);
    assert!(app.preview_ready(), "{}", app.status);
    assert_eq!(app.body_count(), 2);
    app.domain.set_internal(true);
    let case = root.join("case");
    std::fs::create_dir_all(case.join("system")).unwrap();
    std::fs::write(case.join("system/blockMeshDict"), "").unwrap();
    app.case = case.to_string_lossy().into_owned();
    app
}

/// Review of #58: a STEP model of several bodies is refused plainly for
/// Internal flow until the fluid body can be chosen: the Geometry branch,
/// case creation, Solve's needs and Generate mesh all say so, naming the
/// bodies; nothing is meshed or solved, so no late "disjoint shells"
/// error comes from the mesher.
#[test]
fn a_model_of_several_bodies_is_refused_for_internal_flow_naming_them() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let mut app = two_bodies_internal(dir.path());
    let names = |text: &str| text.contains("2 bodies (Body 1, Body 2)");
    let blocker = app.internal_flow_blocker(true).expect("refused");
    assert!(names(&blocker), "{blocker}");
    assert!(app.creation_blocker().is_some_and(|b| names(&b)));
    let needs = app.solve_needs();
    assert!(needs.iter().any(|n| names(&n.text)), "{needs:?}");
    // Generate mesh (F7 on Mesh) refuses with the same words.
    app.select_branch(super::super::study_tree::Branch::Mesh);
    app.build_stage(None);
    assert!(app.job.is_none(), "nothing meshed");
    assert!(names(&app.status), "{}", app.status);
    // Solve lists it and starts nothing.
    app.start_solve();
    assert!(app.job.is_none(), "nothing solved");
    // External flow meshes around the model: not refused for this.
    app.domain.set_internal(false);
    assert!(app.internal_flow_blocker(true).is_none());
}

/// Review of #58: materials and initial conditions set on `body:N` with
/// the earlier numbering are reset with the hidden set, and the note says
/// so; never re-mapped onto whichever body now has that number. Saved with
/// the file's numbering, they stay.
#[test]
fn assignments_of_the_earlier_numbering_are_reset_with_the_note() {
    use fluidcraft::initial::Initial;
    let water = fluidcraft::material_library::lookup("default/fluid/water").unwrap();
    let moving = Initial {
        velocity: [0.0, 0.0, 0.5],
        pressure_pa: 0.0,
    };
    for saved_by_file in [false, true] {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, _root) = crate::home::tests::fixture_with_model(
            dir.path(),
            "renumbered-assignments",
            &two_touching_cubes(true),
            1.0,
            false,
        );
        app.bodies_from_file = saved_by_file;
        app.materials = Default::default();
        app.materials.assign(&[Key::Part(2).text()], &water);
        app.initial_conditions
            .set
            .insert(Key::Part(2).text(), moving);
        app.finish_preview(true);
        crate::home::tests::drain(&mut app);
        assert!(app.preview_ready(), "{}", app.status);
        let kept = saved_by_file;
        assert_eq!(
            app.materials.reference_of(&Key::Part(2).text()).is_some(),
            kept,
            "{saved_by_file}"
        );
        assert_eq!(
            app.initial_of(&Key::Part(2).text()) == moving,
            kept,
            "{saved_by_file}"
        );
        assert_eq!(
            app.status.contains(crate::home::BODIES_RENUMBERED),
            !kept,
            "{}",
            app.status
        );
        // The clear is one named command (ADR 0015): Undo puts both back,
        // Redo clears them again. Kept settings record nothing.
        if kept {
            assert_ne!(
                app.history.undo_name(),
                Some(crate::commands::CLEAR_RENUMBERED_BODIES)
            );
            continue;
        }
        assert_eq!(
            app.history.undo_name(),
            Some(crate::commands::CLEAR_RENUMBERED_BODIES)
        );
        app.undo();
        assert!(app.materials.reference_of(&Key::Part(2).text()).is_some());
        assert_eq!(app.initial_of(&Key::Part(2).text()), moving);
        app.redo();
        assert!(app.materials.reference_of(&Key::Part(2).text()).is_none());
        assert_ne!(app.initial_of(&Key::Part(2).text()), moving);
    }
}

/// An STL of two separate closed shells, in `dir`, imported and previewed.
fn two_shells(dir: &std::path::Path) -> Workspace {
    let stl = dir.join("two.stl");
    let mut surface = fluidcraft::internal_flow::fixtures::cylinder(5., 30., 16);
    let mut second = fluidcraft::internal_flow::fixtures::cylinder(5., 30., 16);
    for region in &mut second.regions {
        region.name = format!("{}_2", region.name);
        for t in &mut region.triangles {
            for v in t.iter_mut() {
                v[0] += 20.;
            }
        }
    }
    surface.regions.extend(second.regions);
    std::fs::write(&stl, surface.to_ascii()).unwrap();
    let mut app = Workspace {
        case: dir.join("case").to_string_lossy().into_owned(),
        ..Default::default()
    };
    app.finish_geometry_pick(Ok(Some(stl)));
    app.accept_import();
    crate::home::tests::drain(&mut app);
    assert!(app.preview_ready(), "{}", app.status);
    app
}

/// Review of #40: a study saved before an STL's shells were pieces kept
/// the whole model's hidden key, material and initial condition under
/// `body`. Reopened, once the STL reads as two shells, each body has them
/// (as a STEP model's do): hidden, the material and the starting values,
/// and no `body` key is left without a row.
#[test]
fn an_older_study_of_an_stl_of_two_shells_gives_each_body_its_settings() {
    use crate::home::tests::drain;
    use fluidcraft::initial::Initial;
    let dir = crate::test_dirs::tempdir().unwrap();
    let mut app = two_shells(dir.path());
    let water = fluidcraft::material_library::lookup("default/fluid/water").unwrap();
    app.materials = Default::default();
    app.materials.assign(&[Key::Body.text()], &water);
    app.geometry_tree.hidden = fluidcraft::geometry_tree::Hidden::from_value(
        &serde_json::json!({"version": 1, "hidden": ["body"]}),
    );
    let moving = Initial {
        velocity: [0.0, 0.0, 0.25],
        pressure_pa: 12.0,
    };
    app.initial_conditions.set.clear();
    app.initial_conditions.set.insert(Key::Body.text(), moving);
    let path = dir.path().join("older-stl.flc");
    app.save_document(path.clone()).unwrap();
    drain(&mut app);
    let mut reopened = Workspace::default();
    reopened.open_document(path.clone(), false).unwrap();
    reopened.preview_geometry();
    drain(&mut reopened);
    assert!(reopened.preview_ready(), "{}", reopened.status);
    assert_eq!(reopened.body_count(), 2);
    for body in [Key::Part(1), Key::Part(2)] {
        assert_eq!(
            reopened.materials.reference_of(&body.text()),
            Some("default/fluid/water"),
            "{body:?}"
        );
        assert!(!reopened.piece_visible(&body), "{body:?} hidden");
        assert_eq!(reopened.initial_of(&body.text()), moving, "{body:?}");
    }
    assert_eq!(reopened.materials.reference_of(&Key::Body.text()), None);
    assert!(!reopened
        .initial_conditions
        .set
        .contains_key(&Key::Body.text()));
    assert!(reopened.piece_visible(&Key::Body), "no key without a row");
    // Saved again, the bodies keep them.
    reopened.save_document(path.clone()).unwrap();
    drain(&mut reopened);
    let mut again = Workspace::default();
    again.open_document(path, false).unwrap();
    assert_eq!(again.initial_of(&Key::Part(2).text()), moving);
    assert_eq!(
        again.materials.reference_of(&Key::Part(2).text()),
        Some("default/fluid/water")
    );
}

/// #40: an STL of two separate closed shells lists two Geometry pieces,
/// each with its own eye; a hidden shell is left out of the wireframe, and
/// the hidden set is saved and reopened per piece.
#[test]
fn an_stl_of_two_shells_lists_two_pieces_hidden_per_piece() {
    use crate::home::tests::drain;
    let dir = crate::test_dirs::tempdir().unwrap();
    let mut app = two_shells(dir.path());
    app.domain.enabled = true;
    app.domain.set_internal(false);
    assert_eq!(app.body_count(), 2);
    let pieces: Vec<String> = app.geometry_pieces().into_iter().map(|p| p.label).collect();
    // With External flow's External volume after them (#169).
    assert_eq!(pieces, ["Body 1", "Body 2", "External volume"]);
    // Both drawn; hide the second: its triangles are left out.
    let drawn = |app: &Workspace| match app.view_surface() {
        crate::home::ViewSurface::Wireframe {
            shells: Some((of, shown)),
            ..
        } => of.iter().filter(|s| shown[**s]).count(),
        _ => panic!("a wireframe of shells"),
    };
    let all = app.preview_mesh.as_ref().unwrap().triangles.len();
    assert_eq!(drawn(&app), all);
    app.set_piece_visible(&Key::Part(2), false);
    assert_eq!(drawn(&app), all / 2);
    assert_eq!(app.status, "Body 2 hidden");
    assert!(
        app.surface_description()
            .contains(&format!("{all} triangles ({} hidden)", all / 2)),
        "{}",
        app.surface_description()
    );
    // Saved and reopened per piece.
    let path = dir.path().join("two.flc");
    app.save_document(path.clone()).unwrap();
    drain(&mut app);
    let mut reopened = Workspace::default();
    reopened.open_document(path, false).unwrap();
    reopened.preview_geometry();
    drain(&mut reopened);
    assert!(reopened.preview_ready(), "{}", reopened.status);
    assert_eq!(reopened.body_count(), 2);
    assert!(reopened.piece_visible(&Key::Part(1)));
    assert!(!reopened.piece_visible(&Key::Part(2)));
    // Rows with eyes, by keyboard and screen reader, at both sizes.
    for size in SIZES {
        let ctx = context();
        reopened.navigate(Route::Setup(GEOMETRY));
        frame_at(&mut reopened, &ctx, size, vec![]);
        let names = labels(frame_at(&mut reopened, &ctx, size, vec![]));
        for row in ["Body 1", "Body 2"] {
            assert!(
                names.iter().any(|n| n == row),
                "{size:?}: {row} in {names:?}"
            );
        }
    }
}

/// #165: renaming a body — the name shows in the tree, the material list
/// and messages; blank or duplicate names are refused, keeping the old
/// name; renaming changes no hidden state and is a named, undoable command
/// (ADR 0015). The name editor is the kit's (the menu's Rename, F2 or a
/// slower second click open it); the kept name arrives as Rename.
#[test]
fn renaming_a_body_changes_its_name_everywhere_and_is_undoable() {
    for size in SIZES {
        let dir = crate::test_dirs::tempdir().unwrap();
        let mut app = two_bodies(dir.path());
        app.navigate(Route::Setup(GEOMETRY));
        let ctx = context();
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(
            row_names(&app),
            ["Body 1", "Body 2", "External volume"],
            "{size:?}"
        );

        // Rename the first body.
        app.geometry_row_event(0, geometry_tree::GeometryEvent::Rename("Heater".into()));
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(
            app.geometry_tree.names.get(&Key::Part(1)),
            Some("Heater"),
            "{size:?}"
        );
        assert_eq!(
            row_names(&app),
            ["Heater", "Body 2", "External volume"],
            "{size:?}"
        );
        // The name shows where the body is named: the material list, and
        // the message that says the rename.
        assert_eq!(app.body_label(&Key::Part(1).text()), "Heater", "{size:?}");
        assert!(app.status.contains("Heater"), "{}", app.status);
        // Renaming changes no hidden state.
        assert!(app.geometry_tree.hidden.is_empty(), "{size:?}");

        // A named, undoable command: Undo restores the name, Redo re-applies it.
        assert_eq!(
            app.history.undo_name(),
            Some(crate::commands::RENAME_BODY),
            "{size:?}"
        );
        app.undo();
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(
            row_names(&app),
            ["Body 1", "Body 2", "External volume"],
            "{size:?}"
        );
        assert_eq!(app.geometry_tree.names.get(&Key::Part(1)), None, "{size:?}");
        app.redo();
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(
            row_names(&app),
            ["Heater", "Body 2", "External volume"],
            "{size:?}"
        );
        assert_eq!(
            app.geometry_tree.names.get(&Key::Part(1)),
            Some("Heater"),
            "{size:?}"
        );

        // A blank name is refused, keeping the old name.
        app.geometry_row_event(1, geometry_tree::GeometryEvent::Rename("   ".into()));
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(app.geometry_tree.names.get(&Key::Part(2)), None, "{size:?}");
        assert!(app.status.contains("cannot be empty"), "{}", app.status);

        // A duplicate name is refused, keeping the old name.
        app.geometry_row_event(1, geometry_tree::GeometryEvent::Rename("Heater".into()));
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(app.geometry_tree.names.get(&Key::Part(2)), None, "{size:?}");
        assert!(
            app.status.contains("already has that name"),
            "{}",
            app.status
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// #165: a single-body model's body ("Fluid region" / "Body") can be
/// renamed too, and its name shows in the tree and the material list.
#[test]
fn a_single_body_model_s_body_can_be_renamed_too() {
    let (mut app, root) = internal_pipe("single-rename");
    app.rename_piece(&Key::Body, "Main fluid");
    assert_eq!(app.geometry_tree.names.get(&Key::Body), Some("Main fluid"));
    let labels: Vec<String> = app.geometry_pieces().into_iter().map(|p| p.label).collect();
    assert_eq!(labels[0], "Main fluid");
    assert_eq!(app.body_label(&Key::Body.text()), "Main fluid");
    assert_eq!(app.history.undo_name(), Some(crate::commands::RENAME_BODY));
    app.undo();
    assert_eq!(app.geometry_tree.names.get(&Key::Body), None);
    assert_eq!(app.geometry_pieces()[0].label, "Fluid region");
    let _ = std::fs::remove_dir_all(root);
}

/// #214: the External volume takes a name too, as its own command
/// (Rename External volume), undoable like a body's (#165).
#[test]
fn the_external_volume_can_be_renamed_and_is_undoable() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let mut app = two_bodies(dir.path());
    app.rename_piece(&Key::FlowBox, "Coolant box");
    assert_eq!(
        app.geometry_tree.names.get(&Key::FlowBox),
        Some("Coolant box")
    );
    let labels: Vec<String> = app.geometry_pieces().into_iter().map(|p| p.label).collect();
    assert!(labels.contains(&"Coolant box".to_owned()), "{labels:?}");
    assert_eq!(
        app.history.undo_name(),
        Some(crate::commands::RENAME_VOLUME)
    );
    app.undo();
    let labels: Vec<String> = app.geometry_pieces().into_iter().map(|p| p.label).collect();
    assert!(labels.iter().any(|l| l == "External volume"), "{labels:?}");
    assert_eq!(app.geometry_tree.names.get(&Key::FlowBox), None);
    let _ = std::fs::remove_dir_all(dir);
}

/// #165: on a re-read, a body's name follows its body when the faces still
/// match (even swapped between bodies); a body that no longer matches is
/// dropped, and its name is said (so Messages can report it).
#[test]
fn body_names_follow_their_bodies_across_a_re_read() {
    use fluidcraft::step_faces::FaceFingerprint;
    let fp = |area: f64, z: f64| -> FaceFingerprint { [area, 0., 0., z] };
    let named_app = || {
        // Two saved bodies, each named, with their faces' fingerprints.
        let mut app = Workspace {
            body_fingerprints: vec![vec![fp(1., 0.)], vec![fp(2., 5.)]],
            ..Default::default()
        };
        app.geometry_tree.names.set(&Key::Part(1), "Heater");
        app.geometry_tree.names.set(&Key::Part(2), "Housing");
        app
    };

    // The same model read again: each name stays on its body.
    let mut app = named_app();
    let same = app.body_fingerprints.clone();
    assert!(app.rematch_body_names(&same).is_empty());
    assert_eq!(app.geometry_tree.names.get(&Key::Part(1)), Some("Heater"));
    assert_eq!(app.geometry_tree.names.get(&Key::Part(2)), Some("Housing"));

    // The bodies swapped: each name follows its own body.
    let mut app = named_app();
    let swapped = vec![vec![fp(2., 5.)], vec![fp(1., 0.)]];
    assert!(app.rematch_body_names(&swapped).is_empty());
    assert_eq!(app.geometry_tree.names.get(&Key::Part(1)), Some("Housing"));
    assert_eq!(app.geometry_tree.names.get(&Key::Part(2)), Some("Heater"));

    // The second body changed beyond tolerance: its name is dropped and
    // said; the first stays.
    let mut app = named_app();
    let changed = vec![vec![fp(1., 0.)], vec![fp(9., 5.)]];
    assert_eq!(app.rematch_body_names(&changed), ["Housing"]);
    assert_eq!(app.geometry_tree.names.get(&Key::Part(1)), Some("Heater"));
    assert_eq!(app.geometry_tree.names.get(&Key::Part(2)), None);
}
