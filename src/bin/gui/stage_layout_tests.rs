//! Setup layout: the Design study tree, the Ribbon and the task pane on
//! setup pages (#146), a case starts from a template or as a new case, and
//! its Study folder is chosen once.
use super::study_tree::Branch;
use super::*;

pub(super) const SIZES: [egui::Vec2; 2] = [vec2(1280.0, 800.0), vec2(900.0, 600.0)];

pub(super) fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

pub(super) fn frame_at(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
            events,
            ..Default::default()
        },
        |ui| app.render(ui),
    );
    output.textures_delta.clear();
    output
}

/// Scroll the Design study tree to row `id` (a long tree scrolls, #182)
/// and draw until it settles; the last frame's output.
pub(super) fn reveal_row(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    id: u64,
) -> egui::FullOutput {
    app.browser.reveal(id);
    for _ in 0..12 {
        frame_at(app, ctx, size, vec![]);
    }
    frame_at(app, ctx, size, vec![])
}

pub(super) fn frame(
    app: &mut Workspace,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    frame_at(app, ctx, SIZES[0], events)
}

/// A context set up as the app's window is (`main`): the look and the
/// theme installed before the first frame, so the first frame is drawn in
/// the app's style and the second does not lay every text out again.
pub(super) fn context() -> egui::Context {
    let ctx = crate::text::test_context();
    ctx.enable_accesskit();
    super::icons::install(&ctx);
    solidcraft_theme::apply(&ctx);
    ctx
}

pub(super) fn focus_label(output: egui::FullOutput) -> Option<String> {
    let tree = output.platform_output.accesskit_update.unwrap();
    tree.nodes
        .iter()
        .find(|(id, _)| *id == tree.focus)
        .and_then(|(_, node)| node.label().map(str::to_owned))
}

pub(super) fn labels(output: egui::FullOutput) -> Vec<String> {
    let tree = output.platform_output.accesskit_update.unwrap();
    tree.nodes
        .iter()
        // A label's text is its value; its text runs repeat it in pieces.
        .filter(|(_, n)| n.role() != egui::accesskit::Role::TextRun)
        .filter_map(|(_, n)| n.label().or(n.value()).map(str::to_owned))
        .collect()
}

pub(super) fn tab_to(app: &mut Workspace, ctx: &egui::Context, target: &str) -> bool {
    for _ in 0..150 {
        frame(app, ctx, vec![key(egui::Key::Tab, egui::Modifiers::NONE)]);
        if focus_label(frame(app, ctx, vec![])).as_deref() == Some(target) {
            return true;
        }
    }
    false
}

pub(super) fn settled_focus(app: &mut Workspace, ctx: &egui::Context) -> Option<String> {
    let mut label = None;
    for _ in 0..4 {
        label = focus_label(frame(app, ctx, vec![]));
    }
    label
}

// Every named Tab stop of one forward lap, in order.
fn tab_stops(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2) -> Vec<String> {
    frame_at(app, ctx, size, vec![]);
    let mut stops = Vec::new();
    let mut first = None;
    for _ in 0..200 {
        frame_at(
            app,
            ctx,
            size,
            vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
        );
        let label = focus_label(frame_at(app, ctx, size, vec![])).unwrap_or_default();
        let focused = ctx.memory(|m| m.focused());
        if first.is_none() {
            first = focused;
        } else if focused == first {
            break;
        }
        stops.push(label);
    }
    stops
}

/// Controls that duplicated the stage list or the menu bar. ("Setup" was
/// an app bar button; it is now the Ribbon's tab.)
const REMOVED: [&str; 12] = [
    "Previous",
    "Next",
    "Start page",
    "Check OpenFOAM tools",
    "Workflow help",
    "Diagnostics",
    "Material setup",
    "Simulation tools",
    "Surface",
    "Run",
    "OpenFOAM case directory (not a .flc document)",
    "Browse…",
];

#[test]
fn previous_next_and_app_bar_buttons_are_gone() {
    for size in SIZES {
        for (stage, name) in STAGES.iter().enumerate() {
            let ctx = context();
            let mut app = Workspace::default();
            app.navigate(Route::Setup(stage));
            let stops = tab_stops(&mut app, &ctx, size);
            for removed in REMOVED {
                assert!(
                    !stops.iter().any(|s| s == removed),
                    "{size:?} stage {stage}: {removed} in {stops:?}"
                );
            }
            // The menu bar's Case is the only Case; the Design study tree is
            // one stop, at the shown panel's branch.
            assert_eq!(
                stops.iter().filter(|s| *s == "Case").count(),
                1,
                "{size:?} stage {stage}: {stops:?}"
            );
            assert!(
                stops.iter().any(|s| s == name),
                "{size:?} stage {stage}: {name} in {stops:?}"
            );
        }
    }
}

/// The toolbar's view buttons before #131, by accessible name.
pub(super) const REMOVED_VIEW_BUTTONS: [&str; 8] = [
    "Orbit view left",
    "Orbit view right",
    "Orbit view up",
    "Orbit view down",
    "Zoom view in",
    "Zoom view out",
    "Fit view",
    "Show surface",
];

/// View → Camera and surface's buttons: every removed button's action and
/// more (Show surface is its checkbox).
pub(super) const CAMERA_ITEMS: [&str; 17] = [
    "Fit view",
    "View +X",
    "View −X",
    "View +Y",
    "View −Y",
    "View +Z",
    "View −Z",
    "Orbit left",
    "Orbit right",
    "Orbit up",
    "Orbit down",
    "Zoom in",
    "Zoom out",
    "Pan left",
    "Pan right",
    "Pan up",
    "Pan down",
];

fn tree_of(output: egui::FullOutput) -> egui::accesskit::TreeUpdate {
    output.platform_output.accesskit_update.unwrap()
}

/// The centre of the node named `name`, in points; the right-most when the
/// name repeats (a submenu's "Zoom in" over the View menu's own).
fn named_centre(output: egui::FullOutput, name: &str) -> Option<egui::Pos2> {
    let p = output.pixels_per_point as f64;
    let tree = tree_of(output);
    tree.nodes
        .iter()
        .filter(|(_, n)| n.label() == Some(name))
        .filter_map(|(_, n)| n.bounds())
        .max_by(|a, b| a.x0.total_cmp(&b.x0))
        .map(|b| {
            pos2(
                ((b.x0 + b.x1) / 2. / p) as f32,
                ((b.y0 + b.y1) / 2. / p) as f32,
            )
        })
}

/// Click the node named `name` with the pointer (see [`named_centre`]).
pub(super) fn click_named(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    name: &str,
) -> bool {
    let Some(at) = named_centre(frame_at(app, ctx, size, vec![]), name) else {
        return false;
    };
    frame_at(app, ctx, size, vec![egui::Event::PointerMoved(at)]);
    for pressed in [true, false] {
        frame_at(
            app,
            ctx,
            size,
            vec![egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }],
        );
    }
    frame_at(app, ctx, size, vec![]);
    true
}

/// Choose `name` in View → Camera and surface (a choice closes the menu);
/// the right-most of that name (the submenu's "Zoom in", not the View
/// menu's own).
pub(super) fn camera_menu_click(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    name: &str,
) -> bool {
    let tree = open_camera_menu(app, ctx, size);
    // By its Click action, as assistive technology does: the submenu
    // scrolls, so an item may be outside its visible part.
    let Some(target) = tree
        .nodes
        .iter()
        .filter(|(_, n)| {
            n.label() == Some(name) && n.supports_action(egui::accesskit::Action::Click)
        })
        .filter_map(|(id, n)| n.bounds().map(|b| (*id, b.x0)))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
    else {
        return false;
    };
    frame_at(
        app,
        ctx,
        size,
        vec![egui::Event::AccessKitActionRequest(
            egui::accesskit::ActionRequest {
                action: egui::accesskit::Action::Click,
                target_tree: egui::accesskit::TreeId::ROOT,
                target_node: target,
                data: None,
            },
        )],
    );
    // Closed, whatever the item does.
    frame_at(
        app,
        ctx,
        size,
        vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
    );
    frame_at(app, ctx, size, vec![]);
    true
}

/// Open View → Camera and surface; returns its tree.
pub(super) fn open_camera_menu(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
) -> egui::accesskit::TreeUpdate {
    assert!(click_named(app, ctx, size, "View"), "{size:?}: View menu");
    assert!(
        click_named(app, ctx, size, "Camera and surface"),
        "{size:?}: Camera and surface"
    );
    tree_of(frame_at(app, ctx, size, vec![]))
}

/// One key press with `modifiers` held, then the modifiers let go.
pub(super) fn press(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    pressed: egui::Key,
    modifiers: egui::Modifiers,
) {
    frame_at(
        app,
        ctx,
        size,
        vec![
            egui::Event::ModifiersChanged(modifiers),
            key(pressed, modifiers),
        ],
    );
    frame_at(
        app,
        ctx,
        size,
        vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)],
    );
}

/// Tab until `target` has focus, at `size`.
pub(super) fn tab_to_at(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    target: &str,
) -> bool {
    for _ in 0..150 {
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

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn the_toolbar_has_no_view_buttons_and_tab_goes_from_solve_to_the_next_region() {
    for size in SIZES {
        for stage in [GEOMETRY, MESH, RESULTS] {
            let ctx = context();
            let mut app = Workspace::default();
            app.navigate(Route::Setup(stage));
            let stops = tab_stops(&mut app, &ctx, size);
            for removed in REMOVED_VIEW_BUTTONS {
                assert!(
                    !stops.iter().any(|s| s == removed),
                    "{size:?} stage {stage}: {removed} in {stops:?}"
                );
            }
            let solve = stops
                .iter()
                .position(|s| s == toolbar::SOLVE_NAME)
                .unwrap_or_else(|| panic!("{size:?} stage {stage}: no Solve in {stops:?}"));
            // The lap may start anywhere: the stop after the last is the first.
            let after = |i: usize| &stops[(solve + i) % stops.len()];
            let next = after(1);
            if stage == RESULTS {
                assert_eq!(next, "Plane", "{size:?}: {stops:?}");
                assert_ne!(after(2), "Plane", "{size:?}: {stops:?}");
            } else {
                assert_ne!(next, "Plane", "{size:?} stage {stage}: {stops:?}");
            }
        }
    }
}

#[test]
fn every_removed_view_action_is_in_the_view_menu_by_name() {
    for size in SIZES {
        let ctx = context();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(GEOMETRY));
        frame_at(&mut app, &ctx, size, vec![]);
        let tree = open_camera_menu(&mut app, &ctx, size);
        for name in CAMERA_ITEMS {
            assert!(
                tree.nodes
                    .iter()
                    .any(|(_, n)| n.role() == egui::accesskit::Role::Button
                        && n.label() == Some(name)
                        && n.supports_action(egui::accesskit::Action::Click)),
                "{size:?}: {name}"
            );
        }
        let show = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some("Show surface"))
            .map(|(_, n)| (n.role(), n.toggled()));
        assert_eq!(
            show,
            Some((
                egui::accesskit::Role::CheckBox,
                Some(egui::accesskit::Toggled::True)
            )),
            "{size:?}"
        );
        // Each acts on the surface camera.
        let (yaw, pitch, zoom) = (app.yaw, app.pitch, app.zoom);
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
        );
        let click =
            |app: &mut Workspace, name| assert!(camera_menu_click(app, &ctx, size, name), "{name}");
        click(&mut app, "Orbit left");
        assert!(close(app.yaw, yaw - 0.1), "{size:?}");
        click(&mut app, "Orbit right");
        assert!(close(app.yaw, yaw), "{size:?}");
        click(&mut app, "Orbit up");
        assert!(close(app.pitch, (pitch + 0.1).clamp(-1.55, 1.55)));
        click(&mut app, "Orbit down");
        assert!(close(app.pitch, pitch));
        click(&mut app, "Zoom in");
        assert!((app.zoom - zoom * 1.1).abs() < 1e-5, "{}", app.zoom);
        click(&mut app, "Zoom out");
        assert!((app.zoom - zoom).abs() < 1e-5);
        click(&mut app, "Pan left");
        assert_eq!(app.pan.x, -10.0);
        click(&mut app, "View +X");
        assert!(close(app.yaw, (-1.0_f64).atan2(-0.0)) && close(app.pitch, 0.0));
        click(&mut app, "Fit view");
        assert_eq!((app.yaw, app.pitch, app.zoom), (0.65, 0.45, 1.0));
        assert_eq!(app.pan, egui::Vec2::ZERO);
        click(&mut app, "Show surface");
        assert!(!app.visible, "{size:?}: Show surface unticked");
    }
}

#[test]
fn every_removed_view_action_has_a_key_on_the_focused_view() {
    for size in SIZES {
        let ctx = context();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(GEOMETRY));
        assert!(
            tab_to_at(&mut app, &ctx, size, "Surface camera"),
            "{size:?}"
        );
        let tree = tree_of(frame_at(&mut app, &ctx, size, vec![]));
        let description = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some("Surface camera"))
            .and_then(|(_, n)| n.description().map(str::to_owned))
            .unwrap_or_default();
        assert!(
            description.contains("arrows orbit, Shift+arrows pan, plus/minus zoom, Home fits")
                && description.contains("View → Camera and surface"),
            "{description}"
        );
        let none = egui::Modifiers::NONE;
        let (yaw, pitch, zoom) = (app.yaw, app.pitch, app.zoom);
        press(&mut app, &ctx, size, egui::Key::ArrowLeft, none);
        assert!(close(app.yaw, yaw - 0.1), "{size:?}");
        press(&mut app, &ctx, size, egui::Key::ArrowRight, none);
        press(&mut app, &ctx, size, egui::Key::ArrowUp, none);
        assert!(close(app.pitch, (pitch + 0.1).clamp(-1.55, 1.55)));
        press(&mut app, &ctx, size, egui::Key::ArrowDown, none);
        assert!(close(app.yaw, yaw) && close(app.pitch, pitch));
        press(&mut app, &ctx, size, egui::Key::Plus, none);
        assert!(app.zoom > zoom);
        press(&mut app, &ctx, size, egui::Key::Minus, none);
        assert!((app.zoom - zoom).abs() < 1e-5);
        press(
            &mut app,
            &ctx,
            size,
            egui::Key::ArrowRight,
            egui::Modifiers::SHIFT,
        );
        assert_eq!(app.pan.x, 10.0, "{size:?}: Shift+arrow pans");
        press(&mut app, &ctx, size, egui::Key::Home, none);
        assert_eq!((app.yaw, app.pitch, app.zoom), (0.65, 0.45, 1.0));
        assert_eq!(app.pan, egui::Vec2::ZERO);
        // The arrows stayed on the view.
        assert_eq!(
            focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref(),
            Some("Surface camera")
        );
    }
}

/// The view's rect and the compass centre, as drawn at `size`.
pub(super) fn compass_at(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
) -> (Rect, egui::Pos2) {
    let output = frame_at(app, ctx, size, vec![]);
    let p = output.pixels_per_point as f64;
    let tree = tree_of(output);
    let b = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("Surface camera"))
        .and_then(|(_, n)| n.bounds())
        .expect("the view");
    let rect = Rect::from_min_max(
        pos2((b.x0 / p) as f32, (b.y0 / p) as f32),
        pos2((b.x1 / p) as f32, (b.y1 / p) as f32),
    );
    (rect, pos2(rect.right() - 64.0, rect.top() + 63.0))
}

/// A press at `from`, moves through `to`, and a release, with `modifiers`.
pub(super) fn drag(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    button: egui::PointerButton,
    from: egui::Pos2,
    to: &[egui::Pos2],
    modifiers: egui::Modifiers,
) {
    let held = egui::Event::ModifiersChanged(modifiers);
    frame_at(
        app,
        ctx,
        size,
        vec![held.clone(), egui::Event::PointerMoved(from)],
    );
    frame_at(
        app,
        ctx,
        size,
        vec![
            held.clone(),
            egui::Event::PointerButton {
                pos: from,
                button,
                pressed: true,
                modifiers,
            },
        ],
    );
    let mut last = from;
    for at in to {
        frame_at(
            app,
            ctx,
            size,
            vec![held.clone(), egui::Event::PointerMoved(*at)],
        );
        last = *at;
    }
    frame_at(
        app,
        ctx,
        size,
        vec![
            held,
            egui::Event::PointerButton {
                pos: last,
                button,
                pressed: false,
                modifiers,
            },
        ],
    );
    frame_at(
        app,
        ctx,
        size,
        vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)],
    );
}

#[test]
fn dragging_the_compass_orbits_without_picking_faces_or_opening_menus() {
    for size in SIZES {
        let (mut app, root) =
            super::geometry_import::gui_tests::step_pipe(&format!("compass-drag-{}", size.x));
        app.domain.set_internal(true);
        app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
        let ctx = context();
        for _ in 0..3 {
            frame_at(&mut app, &ctx, size, vec![]);
        }
        assert!(app.pickable_faces().is_some(), "faces to pick");
        let (_, centre) = compass_at(&mut app, &ctx, size);
        let (yaw, pitch) = (app.yaw, app.pitch);
        let from = centre + vec2(-6.0, 22.0);
        let steps = [vec2(10.0, 0.0), vec2(30.0, 4.0), vec2(50.0, 8.0)].map(|d| from + d);
        drag(
            &mut app,
            &ctx,
            size,
            egui::PointerButton::Primary,
            from,
            &steps,
            egui::Modifiers::NONE,
        );
        assert!(
            close(app.yaw, yaw + 0.5),
            "{size:?}: yaw {} from {yaw}",
            app.yaw
        );
        assert!(
            close(app.pitch, (pitch + 0.08).clamp(-1.55, 1.55)),
            "{size:?}: pitch {} from {pitch}",
            app.pitch
        );
        assert!(
            app.face_selection.faces().is_empty(),
            "{size:?}: no face picked"
        );
        assert!(app.face_menu_at.is_none(), "{size:?}: no menu");
        let shown = labels(frame_at(&mut app, &ctx, size, vec![]));
        assert!(
            !shown.iter().any(|l| l == "No faces selected"),
            "{size:?}: the assignment menu stayed shut: {shown:?}"
        );
        // With Shift it snaps to the nearest axis view, with no roll.
        app.roll = 0.3;
        let (_, centre) = compass_at(&mut app, &ctx, size);
        let from = centre + vec2(-6.0, 22.0);
        let steps = [vec2(10.0, 0.0), vec2(20.0, 0.0)].map(|d| from + d);
        drag(
            &mut app,
            &ctx,
            size,
            egui::PointerButton::Primary,
            from,
            &steps,
            egui::Modifiers::SHIFT,
        );
        let snapped = kit::view_compass::AXES
            .iter()
            .any(|(_, d)| close(app.yaw, (-d[0]).atan2(-d[1])) && close(app.pitch, d[2].asin()));
        assert!(
            snapped && app.roll == 0.0,
            "{size:?}: ({}, {})",
            app.yaw,
            app.pitch
        );
        let _ = std::fs::remove_dir_all(root);
    }
}

#[test]
fn a_click_on_the_compass_still_snaps_and_home_still_fits() {
    for size in SIZES {
        let ctx = context();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(GEOMETRY));
        // The tips are drawn, and clicked, as the view is rolled (#258).
        app.roll = 0.8;
        let (_, centre) = compass_at(&mut app, &ctx, size);
        let axes = crate::view_axes((app.yaw, app.pitch, app.roll));
        // The front-most tip.
        let (_, direction, at, _) = *kit::view_compass::tips(&axes, centre).last().unwrap();
        for pressed in [true, false] {
            frame_at(
                &mut app,
                &ctx,
                size,
                vec![
                    egui::Event::PointerMoved(at),
                    egui::Event::PointerButton {
                        pos: at,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(
            close(app.yaw, (-direction[0]).atan2(-direction[1]))
                && close(app.pitch, direction[2].asin())
                && app.roll == 0.0,
            "{size:?}: ({}, {}) for {direction:?}",
            app.yaw,
            app.pitch
        );
        app.zoom = 3.0;
        app.roll = 0.8;
        let home = centre + vec2(-37.0, -37.0);
        for pressed in [true, false] {
            frame_at(
                &mut app,
                &ctx,
                size,
                vec![
                    egui::Event::PointerMoved(home),
                    egui::Event::PointerButton {
                        pos: home,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        assert_eq!(
            (app.yaw, app.pitch, app.roll, app.zoom),
            (0.65, 0.45, 0.0, 1.0),
            "{size:?}"
        );
    }
}

/// #258: in a rolled view a face is picked where it is drawn: the picture
/// turns about the model's centre, and the face under the pointer turns
/// with it. The edges of the External volume and the picking share that
/// camera.
#[test]
fn a_face_is_picked_where_a_rolled_view_draws_it() {
    for size in SIZES {
        let (mut app, root) =
            super::geometry_import::gui_tests::step_pipe(&format!("roll-pick-{}", size.x));
        app.domain.set_internal(true);
        app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
        let ctx = context();
        for _ in 0..3 {
            frame_at(&mut app, &ctx, size, vec![]);
        }
        let bounds = app.preview_bounds().expect("the model's size");
        let centre: [f64; 3] =
            std::array::from_fn(|i| (bounds.min[i] + bounds.max[i]) / 2.0 / f64::from(app.scale));
        let cache = app.face_cache.as_ref().expect("the faces are drawn");
        let middle = cache.to_screen(centre);
        let face = cache.face_at(middle).expect("a face at the middle");
        // Off the middle, so a camera that ignored the roll would miss.
        let at = cache.point_inside(face);
        let far = (0..400)
            .map(|k| middle + egui::Vec2::angled(k as f32 * 0.7) * (k as f32))
            .rfind(|p| cache.face_at(*p).is_some())
            .unwrap();
        let picked = cache.face_at(far);
        let level = app.face_cache.as_ref().unwrap().to_screen(centre);
        for roll in [0.9_f32, -2.0] {
            app.roll = f64::from(roll);
            frame_at(&mut app, &ctx, size, vec![]);
            let cache = app.face_cache.as_ref().unwrap();
            assert!((cache.to_screen(centre) - level).length() < 0.01);
            for (point, face) in [(at, Some(face)), (far, picked)] {
                let turned = middle + egui::emath::Rot2::from_angle(roll) * (point - middle);
                assert_eq!(
                    cache.face_at(turned),
                    face,
                    "{size:?} roll {roll}: {point:?}"
                );
            }
        }
        let _ = std::fs::remove_dir_all(root);
    }
}

/// #258: the arrow keys move a rolled view the way they go on screen:
/// upside down, the model still follows them.
#[test]
fn the_arrow_keys_orbit_a_rolled_view_on_screen() {
    let mut app = Workspace::default();
    app.navigate(Route::Setup(GEOMETRY));
    // Where the model's near side is drawn, right and up of its middle.
    let near = |app: &Workspace, front: [f64; 3]| {
        let axes = crate::view_axes((app.yaw, app.pitch, app.roll));
        let along = |axis: [f64; 3]| -> f64 { (0..3).map(|i| axis[i] * front[i]).sum() };
        (along(axes.right), along(axes.up))
    };
    for roll in [
        0.0,
        1.0,
        std::f64::consts::FRAC_PI_2,
        std::f64::consts::PI,
        -2.5,
    ] {
        for (key, right, up) in [
            (egui::Key::ArrowRight, 1.0, 0.0),
            (egui::Key::ArrowLeft, -1.0, 0.0),
            (egui::Key::ArrowUp, 0.0, -1.0),
            (egui::Key::ArrowDown, 0.0, 1.0),
        ] {
            (app.yaw, app.pitch, app.roll) = (0.3, 0.0, roll);
            let front = crate::view_axes((app.yaw, app.pitch, app.roll)).back;
            app.camera_key(key, false);
            let (x, y) = near(&app, front);
            assert!(
                (x - right * 0.1).abs() < 2e-3 && (y - up * 0.1).abs() < 2e-3,
                "roll {roll} {key:?}: ({x}, {y})"
            );
        }
    }
}

/// #258: on its side, a view dragged to the right tips the model instead of
/// turning it, by the right button and on the compass alike; after Shift
/// snapped it to an axis view, letting go of Shift gives the roll back.
#[test]
fn a_drag_orbits_a_rolled_view_on_screen() {
    let side = std::f64::consts::FRAC_PI_2;
    for size in SIZES {
        let ctx = context();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(GEOMETRY));
        let (rect, centre) = compass_at(&mut app, &ctx, size);
        for (button, from) in [
            (egui::PointerButton::Secondary, rect.center()),
            (egui::PointerButton::Primary, centre + vec2(-6.0, 22.0)),
        ] {
            (app.yaw, app.pitch, app.roll) = (0.3, 0.0, side);
            let steps = [10.0, 30.0, 50.0].map(|x| from + vec2(x, 0.0));
            drag(
                &mut app,
                &ctx,
                size,
                button,
                from,
                &steps,
                egui::Modifiers::NONE,
            );
            assert!(close(app.yaw, 0.3), "{size:?} {button:?}: {}", app.yaw);
            assert!(app.pitch < -0.3, "{size:?} {button:?}: {}", app.pitch);
            assert_eq!(app.roll, side);
        }
        (app.yaw, app.pitch, app.roll) = (0.3, 0.0, side);
        let from = centre + vec2(-6.0, 22.0);
        let shift = egui::Modifiers::SHIFT;
        let mut events = |events| {
            frame_at(&mut app, &ctx, size, events);
            app.roll
        };
        let held = egui::Event::ModifiersChanged;
        let moved = |x| egui::Event::PointerMoved(from + vec2(x, 0.0));
        events(vec![held(shift), moved(0.0)]);
        events(vec![egui::Event::PointerButton {
            pos: from,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: shift,
        }]);
        events(vec![moved(10.0)]);
        assert_eq!(events(vec![moved(20.0)]), 0.0, "{size:?}: snapped, level");
        events(vec![held(egui::Modifiers::NONE)]);
        assert_eq!(events(vec![moved(30.0)]), side, "{size:?}: free again");
    }
}

/// #258: a turn on screen leaves a view from straight above as it is, level
/// or upside down; the pitch limit is only for tilting.
#[test]
fn turning_a_view_from_straight_above_keeps_it_there() {
    let above = std::f64::consts::FRAC_PI_2;
    for roll in [0.0, std::f64::consts::PI] {
        let mut app = Workspace::default();
        (app.yaw, app.pitch, app.roll) = (0.3, above, roll);
        app.orbit(0.5, 0.0);
        assert_eq!(app.pitch, above, "roll {roll}");
        assert!((app.yaw - 0.3).abs() > 0.4, "roll {roll}");
    }
}

#[test]
fn dragging_elsewhere_in_the_view_is_unchanged() {
    for size in SIZES {
        let ctx = context();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(GEOMETRY));
        let (rect, _) = compass_at(&mut app, &ctx, size);
        let from = rect.center();
        let steps = [vec2(10.0, 0.0), vec2(30.0, 4.0), vec2(50.0, 8.0)].map(|d| from + d);
        let (yaw, pitch) = (app.yaw, app.pitch);
        // The left button does not orbit away from the compass.
        drag(
            &mut app,
            &ctx,
            size,
            egui::PointerButton::Primary,
            from,
            &steps,
            egui::Modifiers::NONE,
        );
        assert_eq!((app.yaw, app.pitch), (yaw, pitch), "{size:?}");
        // The right button still does.
        drag(
            &mut app,
            &ctx,
            size,
            egui::PointerButton::Secondary,
            from,
            &steps,
            egui::Modifiers::NONE,
        );
        assert!(app.yaw > yaw, "{size:?}: {} from {yaw}", app.yaw);
    }
}

/// The tree's rows: no icons on rows that do not open and close (their
/// names are the rows; a fold arrow is the only drawing on the others).
#[test]
fn tree_branch_rows_have_no_icons() {
    let ctx = context();
    let mut app = Workspace::default();
    app.navigate(Route::Setup(0));
    let mut output = frame(&mut app, &ctx, vec![]);
    for _ in 0..2 {
        output = frame(&mut app, &ctx, vec![]);
    }
    assert_eq!(app.study_tree.branch_rows.len(), Branch::ALL.len());
    let leaves: Vec<Rect> = app
        .study_tree
        .rows
        .iter()
        .filter(|r| r.fold.is_none())
        // A Geometry piece (the External volume, #169) has its eye.
        .filter(|r| {
            !matches!(
                super::study_tree::target(r.id),
                Some(super::study_tree::Target::Child {
                    stage: GEOMETRY,
                    ..
                })
            )
        })
        .map(|r| r.rect)
        .collect();
    // Icons are drawn from their own textures; text uses the font atlas.
    let icons: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Mesh(mesh) if mesh.texture_id != egui::TextureId::default() => {
                Some(mesh.calc_bounds())
            }
            _ => None,
        })
        .filter(|bounds| leaves.iter().any(|row| row.intersects(*bounds)))
        .collect();
    assert!(icons.is_empty(), "icons in branch rows: {icons:?}");
}

/// The focused node's label and the accessibility tree.
fn focused_node(output: egui::FullOutput) -> (Option<String>, egui::accesskit::TreeUpdate) {
    let tree = tree_of(output);
    let label = tree
        .nodes
        .iter()
        .find(|(id, _)| *id == tree.focus)
        .and_then(|(_, n)| n.label().map(str::to_owned));
    (label, tree)
}

/// One key, then the focused node's label once it has settled.
pub(super) fn key_focus(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    pressed: egui::Key,
) -> Option<String> {
    frame_at(app, ctx, size, vec![key(pressed, egui::Modifiers::NONE)]);
    frame_at(app, ctx, size, vec![]);
    // A row scrolled out of view is revealed first, then focused (#182).
    for _ in 0..30 {
        if !app.study_tree.focus_pending() {
            break;
        }
        frame_at(app, ctx, size, vec![]);
    }
    focused_node(frame_at(app, ctx, size, vec![])).0
}

/// The focused node's label and whether it is a tree item, once focus has
/// settled.
fn settled_tree_focus(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
) -> (Option<String>, bool) {
    frame_at(app, ctx, size, vec![]);
    // A selected row scrolled out of view is revealed first, then focused
    // (#182; the Output bar leaves the tree less height, #187).
    for _ in 0..30 {
        if !app.study_tree.focus_pending() {
            break;
        }
        frame_at(app, ctx, size, vec![]);
    }
    let (label, tree) = focused_node(frame_at(app, ctx, size, vec![]));
    let item = tree
        .nodes
        .iter()
        .find(|(id, _)| *id == tree.focus)
        .is_some_and(|(_, n)| n.role() == egui::accesskit::Role::TreeItem);
    (label, item)
}

/// Tab into the tree; the name of the row that takes focus.
fn tab_into_tree(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2) -> String {
    for _ in 0..150 {
        frame_at(
            app,
            ctx,
            size,
            vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
        );
        if let (Some(label), true) = settled_tree_focus(app, ctx, size) {
            return label;
        }
    }
    panic!("{size:?}: Tab never reached the tree");
}

/// Focus the tree row named `target`: Tab into the tree (one stop), then
/// Home and Down until it has focus.
pub(super) fn tree_row_to(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    target: &str,
) -> bool {
    if tab_into_tree(app, ctx, size) == target {
        return true;
    }
    if key_focus(app, ctx, size, egui::Key::Home).as_deref() == Some(target) {
        return true;
    }
    (0..80).any(|_| key_focus(app, ctx, size, egui::Key::ArrowDown).as_deref() == Some(target))
}

/// One Tab or Shift+Tab, then the focus once it has settled.
fn tab_once(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    modifiers: egui::Modifiers,
) -> (Option<String>, bool) {
    frame_at(app, ctx, size, vec![key(egui::Key::Tab, modifiers)]);
    settled_tree_focus(app, ctx, size)
}

/// The tree is one Tab stop (roving focus): Tab enters it at the selected
/// row, the arrow keys move within it, and one Tab or Shift+Tab leaves it;
/// coming back either way lands on the selected row again. With the
/// selected row closed away, Tab enters at the first row.
#[test]
fn the_tree_is_one_tab_stop_entered_at_the_selected_row() {
    use egui::Key::*;
    let shift = egui::Modifiers::SHIFT;
    let none = egui::Modifiers::NONE;
    for size in SIZES {
        let ctx = context();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(MESH));
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(tab_into_tree(&mut app, &ctx, size), "Mesh", "{size:?}");
        assert_eq!(
            key_focus(&mut app, &ctx, size, ArrowUp).as_deref(),
            Some("Initial conditions")
        );
        let (after, item) = tab_once(&mut app, &ctx, size, none);
        assert!(!item, "{size:?}: one Tab leaves the tree, not {after:?}");
        let (back, item) = tab_once(&mut app, &ctx, size, shift);
        assert!(item, "{size:?}: Shift+Tab comes back, not {back:?}");
        assert_eq!(back.as_deref(), Some("Mesh"), "{size:?}");
        let (before, item) = tab_once(&mut app, &ctx, size, shift);
        assert!(!item, "{size:?}: one Shift+Tab leaves, not {before:?}");
        let (again, item) = tab_once(&mut app, &ctx, size, none);
        assert!(item, "{size:?}: Tab comes back, not {again:?}");
        assert_eq!(again.as_deref(), Some("Mesh"), "{size:?}");
        // The selected row is not shown: Tab enters at the first row.
        app.study_tree.closed.insert(Branch::Scenario);
        tab_once(&mut app, &ctx, size, none);
        assert_eq!(tab_into_tree(&mut app, &ctx, size), "Note", "{size:?}");
    }
}

/// Space on a focused row opens it, as Enter does.
#[test]
fn space_opens_a_tree_row() {
    use egui::Key::*;
    for size in SIZES {
        let ctx = context();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(GEOMETRY));
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(tab_into_tree(&mut app, &ctx, size), "Geometry");
        // Its row: the External volume (#169).
        assert_eq!(
            key_focus(&mut app, &ctx, size, ArrowDown).as_deref(),
            Some("External volume")
        );
        assert_eq!(
            key_focus(&mut app, &ctx, size, ArrowDown).as_deref(),
            Some("Scenario 1")
        );
        assert_eq!(
            key_focus(&mut app, &ctx, size, ArrowDown).as_deref(),
            Some("Materials")
        );
        assert_eq!(app.route(), Route::Setup(GEOMETRY), "arrows only move");
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(Space, egui::Modifiers::NONE)],
        );
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(app.route(), Route::Setup(PHYSICS), "{size:?}");
        assert_eq!(app.selected_branch(), Branch::Materials);
    }
}

/// The tree takes focus and is walked with the arrow keys at both sizes:
/// Down and Up move a row, Left closes a branch (or goes to its parent),
/// Right opens it (or goes to its first row), End and Home go to the last
/// and first row, and Enter opens the focused branch's panel.
#[test]
fn the_tree_is_walked_with_the_arrow_keys_and_enter_opens_a_branch() {
    use egui::Key::*;
    for size in SIZES {
        let ctx = context();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(GEOMETRY));
        frame_at(&mut app, &ctx, size, vec![]);
        // Tab enters at the selected row; Home goes to the first.
        assert_eq!(tab_into_tree(&mut app, &ctx, size), "Geometry", "{size:?}");
        assert_eq!(
            key_focus(&mut app, &ctx, size, Home).as_deref(),
            Some("Note")
        );
        let walk = [
            "Design 1",
            "Geometry",
            // Its row: the External volume (#169).
            "External volume",
            "Scenario 1",
            "Materials",
            // Its rows: the flow box, with no material yet.
            "Unassigned",
            "External volume",
            "Boundary conditions",
            // Its rows: the External volume's six faces (#182).
            "x-min · Velocity",
            "x-max · Pressure",
            "y-min · Slip/Symmetry",
            "y-max · Slip/Symmetry",
            "z-min · Slip/Symmetry",
            "z-max · Slip/Symmetry",
            "Initial conditions",
            "Mesh",
        ];
        for name in walk {
            assert_eq!(
                key_focus(&mut app, &ctx, size, ArrowDown).as_deref(),
                Some(name),
                "{size:?}"
            );
        }
        assert_eq!(
            key_focus(&mut app, &ctx, size, ArrowUp).as_deref(),
            Some("Initial conditions")
        );
        // Left on a row that does not open goes to its parent; Left again
        // closes the Scenario, whose rows go; Right opens it again.
        assert_eq!(
            key_focus(&mut app, &ctx, size, ArrowLeft).as_deref(),
            Some("Scenario 1")
        );
        key_focus(&mut app, &ctx, size, ArrowLeft);
        assert!(app.study_tree.closed.contains(&Branch::Scenario));
        assert_eq!(
            key_focus(&mut app, &ctx, size, End).as_deref(),
            Some("Scenario 1"),
            "{size:?}: the Scenario's rows are closed"
        );
        let (_, tree) = focused_node(frame_at(&mut app, &ctx, size, vec![]));
        let scenario = tree
            .nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .unwrap()
            .1
            .clone();
        assert_eq!(scenario.role(), egui::accesskit::Role::TreeItem);
        assert_eq!(scenario.is_expanded(), Some(false));
        key_focus(&mut app, &ctx, size, ArrowRight);
        assert!(!app.study_tree.closed.contains(&Branch::Scenario));
        assert_eq!(
            key_focus(&mut app, &ctx, size, ArrowRight).as_deref(),
            Some("Materials"),
            "{size:?}: Right on an open branch goes to its first row"
        );
        assert_eq!(
            key_focus(&mut app, &ctx, size, End).as_deref(),
            Some("Results")
        );
        assert_eq!(
            app.route(),
            Route::Setup(GEOMETRY),
            "arrows only move focus"
        );
        key_focus(&mut app, &ctx, size, ArrowUp);
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(Enter, egui::Modifiers::NONE)],
        );
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(app.route(), Route::Setup(SOLVE), "{size:?}");
        // Enter on Solve also opens the Solve dialog (#183); Escape
        // closes it and focus comes back to the row.
        assert!(app.solve_dialog.is_some(), "{size:?}");
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(Escape, egui::Modifiers::NONE)],
        );
        for _ in 0..3 {
            frame_at(&mut app, &ctx, size, vec![]);
        }
        assert!(app.solve_dialog.is_none(), "{size:?}");
        assert!(labels(frame_at(&mut app, &ctx, size, vec![]))
            .iter()
            .any(|l| l == solve_dialog::SOLVE_ITEM));
        // Focus stays on the row, so the walk goes on from it.
        assert_eq!(
            focused_node(frame_at(&mut app, &ctx, size, vec![]))
                .0
                .as_deref(),
            Some("Solve")
        );
        assert_eq!(
            key_focus(&mut app, &ctx, size, Home).as_deref(),
            Some("Note")
        );
        // A branch without a panel of its own: the task pane says what it holds.
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(Enter, egui::Modifiers::NONE)],
        );
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(app.selected_branch(), Branch::Note);
        assert!(labels(frame_at(&mut app, &ctx, size, vec![]))
            .iter()
            .any(|l| l.starts_with("A note for the whole study")));
    }
}

#[test]
fn a_click_on_a_tree_row_opens_its_panel() {
    let ctx = context();
    let mut app = Workspace::default();
    app.navigate(Route::Setup(0));
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![]);
    let rect = app.branch_rect(Branch::Mesh);
    for pressed in [true, false] {
        frame(
            &mut app,
            &ctx,
            vec![
                egui::Event::PointerMoved(rect.center()),
                egui::Event::PointerButton {
                    pos: rect.center(),
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
    assert_eq!(app.route(), Route::Setup(MESH));
    assert_eq!(app.selected_branch(), Branch::Mesh);
}

/// The Case menu holds no setup steps (the tree is the route into setup)
/// and the View menu no Stage list.
#[test]
fn the_case_menu_has_no_stage_items_and_the_view_menu_no_stage_list() {
    let ctx = context();
    let mut app = Workspace::default();
    app.navigate(Route::Setup(0));
    frame(&mut app, &ctx, vec![]);
    for (menu, gone) in [("Case", "Boundary conditions"), ("View", "Stage list")] {
        assert!(tab_to(&mut app, &ctx, menu));
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        let tree = tree_of(frame(&mut app, &ctx, vec![]));
        let names: Vec<_> = tree
            .nodes
            .iter()
            .filter(|(_, n)| n.role() != egui::accesskit::Role::TreeItem)
            .filter_map(|(_, n)| n.label())
            .collect();
        assert!(
            names.contains(&"Resume current setup") || names.contains(&"Task pane"),
            "{menu}: {names:?}"
        );
        assert!(!names.contains(&gone), "{menu}: {names:?}");
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
        );
        frame(&mut app, &ctx, vec![]);
    }
}

/// Names that offered a STEP start or the old STEP converter controls.
const STEP_ENTRY: [&str; 7] = [
    "STEP",
    "Import geometry",
    "Import STEP",
    "Advanced geometry path",
    "Scale to metres",
    "Converter",
    "optional for box template",
];

/// A case starts from a template or a new case, never from geometry; the
/// Geometry stage imports STEP or STL into a case that already exists (#87).
#[test]
fn step_entry_points_are_gone() {
    let ctx = context();
    for route in [
        Route::Home,
        Route::New,
        Route::Templates,
        Route::Setup(0),
        Route::Setup(1),
    ] {
        let mut app = Workspace::default();
        app.navigate(route);
        frame(&mut app, &ctx, vec![]);
        let names = labels(frame(&mut app, &ctx, vec![]));
        // Setup pages offer Import geometry on the Ribbon (#147).
        let setup = matches!(route, Route::Setup(_));
        if setup {
            assert!(names.iter().any(|n| n == "Import geometry"), "{names:?}");
        }
        for removed in STEP_ENTRY
            .into_iter()
            .filter(|n| !setup || !matches!(*n, "STEP" | "Import geometry"))
        {
            assert!(
                !names.iter().any(|n| n.contains(removed)),
                "{route:?}: {removed} in {names:?}"
            );
        }
    }
    let mut app = Workspace::default();
    frame(&mut app, &ctx, vec![]);
    assert!(tab_to(&mut app, &ctx, "File"));
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    let names = labels(frame(&mut app, &ctx, vec![]));
    assert!(names.iter().any(|n| n == "New from template…"), "{names:?}");
    assert!(!names.iter().any(|n| n.contains("Import")), "{names:?}");
}

#[test]
fn templates_are_the_primary_start() {
    let ctx = context();
    for route in [Route::Home, Route::New] {
        let mut app = Workspace::default();
        app.navigate(route);
        frame(&mut app, &ctx, vec![]);
        // The action tiles only: the rail on the left repeats some names.
        let mut tiles = Vec::new();
        for _ in 0..40 {
            frame(
                &mut app,
                &ctx,
                vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
            );
            let label = focus_label(frame(&mut app, &ctx, vec![])).unwrap_or_default();
            let rect = ctx
                .memory(|m| m.focused())
                .and_then(|id| ctx.read_response(id))
                .map(|r| r.rect)
                .unwrap();
            if rect.left() > 260.0 && rect.top() > 60.0 && !tiles.contains(&label) {
                tiles.push(label);
            }
        }
        assert_eq!(
            tiles.get(..2),
            Some(&["New from template".to_owned(), "New case".to_owned()][..]),
            "{route:?}: {tiles:?}"
        );
    }
}

// Type into the focused field.
fn type_text(app: &mut Workspace, ctx: &egui::Context, text: &str) {
    frame(app, ctx, vec![egui::Event::Text(text.into())]);
    frame(app, ctx, vec![]);
}

fn asks_for_the_study_once(template: bool) {
    let ctx = context();
    let root = crate::test_dirs::tempdir().unwrap();
    let location = root.path().to_string_lossy().into_owned();
    let study = root.path().join(home::DEFAULT_STUDY_NAME);
    let case = study
        .join("Design 1")
        .join("Scenario 1")
        .to_string_lossy()
        .into_owned();
    let mut app = Workspace::default();
    if template {
        app.run_menu_command(menu_bar::MenuCommand::Templates, &ctx);
        app.choose_home(
            HomeAction::Template(fluidcraft::template::EXTERNAL_FLOW),
            &ctx,
        );
    } else {
        app.run_menu_command(menu_bar::MenuCommand::New, &ctx);
        app.choose_home(HomeAction::Blank, &ctx);
    }
    frame(&mut app, &ctx, vec![]);
    let tree = frame(&mut app, &ctx, vec![])
        .platform_output
        .accesskit_update
        .unwrap();
    let title = if template {
        "New case from template"
    } else {
        "New case"
    };
    assert!(tree
        .nodes
        .iter()
        .any(|(_, n)| n.role() == egui::accesskit::Role::Dialog && n.label() == Some(title)));
    // Safe initial focus; Start is disabled until a location is given.
    assert_eq!(
        settled_focus(&mut app, &ctx).as_deref(),
        Some("Cancel — keep current setup")
    );
    let names = labels(frame(&mut app, &ctx, vec![]));
    for field in [home::MODEL_FIELD, home::NAME_FIELD, home::LOCATION_FIELD] {
        assert!(names.iter().any(|n| n == field), "{names:?}");
    }
    assert!(!names.iter().any(|n| n == "Case directory"), "{names:?}");
    app.request_setup_selection(&ctx);
    assert!(app.case.is_empty() && app.selection_pending());
    // Start is disabled without a location, so Tab from Cancel wraps to
    // the first question: the flow type (a template sets it), then the
    // model, its chooser, the name and the location.
    let mut stops = vec![
        home::MODEL_FIELD,
        home::CHOOSE_MODEL,
        home::NAME_FIELD,
        home::LOCATION_FIELD,
    ];
    if !template {
        stops.splice(0..0, [physics::INTERNAL_FLOW, physics::EXTERNAL_FLOW]);
    }
    for stop in &stops {
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
        );
        assert_eq!(settled_focus(&mut app, &ctx).as_deref(), Some(*stop));
    }
    type_text(&mut app, &ctx, &location);
    // Back past the start of the dialog wraps to Start new case.
    for _ in 0..stops.len() {
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Tab, egui::Modifiers::SHIFT)],
        );
    }
    assert_eq!(
        settled_focus(&mut app, &ctx).as_deref(),
        Some("Start new case")
    );
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    frame(&mut app, &ctx, vec![]);
    assert!(!app.selection_pending());
    assert_eq!(app.case, case);
    // The Study folder and the first Design's first Case folder exist.
    assert!(std::path::Path::new(&case).is_dir());
    assert_eq!(app.route(), Route::Setup(0));
    // Shown once, in the status area, on every stage; never asked again.
    for stage in 0..STAGES.len() {
        app.navigate(Route::Setup(stage));
        frame(&mut app, &ctx, vec![]);
        let names = labels(frame(&mut app, &ctx, vec![]));
        let shown = format!("Study folder: {}", study.display());
        assert_eq!(
            names.iter().filter(|n| **n == shown).count(),
            1,
            "stage {stage}: {names:?}"
        );
        assert!(
            !names.iter().any(|n| n == home::LOCATION_FIELD
                || n == "Case directory"
                || n.starts_with("Case directory:")),
            "stage {stage} asks again: {names:?}"
        );
    }
}

#[test]
fn new_from_template_asks_for_the_study_once() {
    asks_for_the_study_once(true);
}

#[test]
fn new_case_asks_for_the_study_once() {
    asks_for_the_study_once(false);
}

/// The New case dialog asks for the flow type, defaulting to the last one
/// used; a template sets its own flow type.
#[test]
fn new_case_asks_for_the_flow_type_and_remembers_it() {
    let ctx = context();
    let root = crate::test_dirs::tempdir().unwrap();
    let mut prefs = preferences::Preferences::default();
    for (round, choose_internal) in [(0, true), (1, false)] {
        // The preference is what carries over to the next new case.
        let mut app = Workspace {
            prefs: prefs.clone(),
            ..Default::default()
        };
        app.run_menu_command(menu_bar::MenuCommand::New, &ctx);
        app.choose_home(HomeAction::Blank, &ctx);
        frame(&mut app, &ctx, vec![]);
        // The last flow type used is the default: External at first.
        assert_eq!(app.pending_internal, round == 1, "round {round}");
        let target = if choose_internal {
            physics::INTERNAL_FLOW
        } else {
            physics::EXTERNAL_FLOW
        };
        assert!(tab_to(&mut app, &ctx, target), "round {round}");
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Space, egui::Modifiers::NONE)],
        );
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.pending_internal, choose_internal);
        app.pending_location = root
            .path()
            .join(format!("case-{round}"))
            .to_string_lossy()
            .into_owned();
        app.request_setup_selection(&ctx);
        frame(&mut app, &ctx, vec![]);
        assert!(!app.selection_pending());
        assert_eq!(app.domain.internal(), choose_internal, "round {round}");
        assert_eq!(app.prefs.internal_flow, choose_internal);
        prefs = app.prefs.clone();
    }
    // A template sets the flow type: the External flow template.
    let mut app = Workspace::default();
    app.prefs.internal_flow = true;
    app.run_menu_command(menu_bar::MenuCommand::Templates, &ctx);
    app.choose_home(
        HomeAction::Template(fluidcraft::template::EXTERNAL_FLOW),
        &ctx,
    );
    frame(&mut app, &ctx, vec![]);
    let names = labels(frame(&mut app, &ctx, vec![]));
    assert!(names
        .iter()
        .any(|n| n == "Flow type: External flow (set by the template)."));
    assert!(!app.pending_internal);
    // Starting from the template does not change the remembered choice: only
    // a flow type chosen in the New case dialog is remembered.
    app.pending_location = root
        .path()
        .join("case-template")
        .to_string_lossy()
        .into_owned();
    app.request_setup_selection(&ctx);
    frame(&mut app, &ctx, vec![]);
    assert!(!app.selection_pending());
    assert!(
        !app.domain.internal(),
        "the template's External flow is used"
    );
    assert!(app.prefs.internal_flow, "the dialog's last choice is kept");
}

#[test]
fn picked_folder_fills_the_dialog_and_focus_returns_to_browse() {
    let ctx = context();
    let mut app = Workspace {
        pending_template: Some(fluidcraft::template::EXTERNAL_FLOW),
        ..Default::default()
    };
    frame(&mut app, &ctx, vec![]);
    assert!(tab_to(&mut app, &ctx, "Browse…"));
    // Stand in for the native chooser that Enter starts on this control.
    let (sender, receiver) = std::sync::mpsc::channel();
    app.folder_pick = Some(receiver);
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![]);
    sender.send(Ok(Some("picked-case".into()))).unwrap();
    frame(&mut app, &ctx, vec![]);
    assert!(app.folder_pick.is_none());
    assert_eq!(app.pending_location, "picked-case");
    assert!(app.case.is_empty(), "nothing changes until Start");
    assert_eq!(settled_focus(&mut app, &ctx).as_deref(), Some("Browse…"));
}

// A document with a path, a recent entry and retained-results state, on a setup page.
fn open_case() -> Workspace {
    let mut app = Workspace {
        case: "old-case".into(),
        recent: vec!["old-case".into()],
        ..Default::default()
    };
    app.documents.path = Some("saved.flc".into());
    // No automatic recovery write during the test (it would lock the case).
    app.documents.last_recovery = Some(std::time::Instant::now());
    app.simulations.source = "Simulation 7".into();
    app.navigate(Route::Setup(2));
    app
}

fn assert_case_untouched(app: &Workspace) {
    assert_eq!(app.case, "old-case");
    assert_eq!(app.recent, ["old-case"]);
    assert_eq!(app.route(), Route::Setup(2));
    assert_eq!(
        app.documents.path.as_deref(),
        Some(std::path::Path::new("saved.flc"))
    );
    assert_eq!(app.simulations.source, "Simulation 7");
}

#[test]
fn folder_chosen_after_the_dialog_is_cancelled_is_ignored() {
    let ctx = context();
    let mut app = open_case();
    frame(&mut app, &ctx, vec![]);
    app.choose_home(HomeAction::Blank, &ctx);
    frame(&mut app, &ctx, vec![]);
    assert!(tab_to(&mut app, &ctx, "Browse…"));
    // Stand in for the native chooser that Enter starts on this control.
    let (sender, receiver) = std::sync::mpsc::channel();
    app.folder_pick = Some(receiver);
    frame(&mut app, &ctx, vec![]);
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
    );
    frame(&mut app, &ctx, vec![]);
    assert!(!app.selection_pending(), "Escape cancels the dialog");
    sender.send(Ok(Some("late-folder".into()))).unwrap();
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![]);
    assert!(app.folder_pick.is_none());
    assert!(app.pending_location.is_empty());
    assert_case_untouched(&app);
}

#[test]
fn template_start_loads_the_template_setup() {
    let ctx = context();
    let mut app = Workspace {
        materials: fluidcraft::material_library::StudyMaterials::at(350.0),
        ranks: 7,
        layers: true,
        ..Default::default()
    };
    app.domain.enabled = true;
    app.give_water();
    app.run_menu_command(menu_bar::MenuCommand::Templates, &ctx);
    app.choose_home(
        HomeAction::Template(fluidcraft::template::EXTERNAL_FLOW),
        &ctx,
    );
    let root = crate::test_dirs::tempdir().unwrap();
    app.pending_location = root.path().to_string_lossy().into_owned();
    app.request_setup_selection(&ctx);
    assert!(!app.selection_pending());
    assert!(app.case.ends_with("Scenario 1"), "{}", app.case);
    let template = Workspace::default();
    // The template's materials replace the case's: air in the flow box at
    // the default Environment (docs/adr/0023).
    assert_eq!(
        app.materials.reference_of("flow_box"),
        Some("default/fluid/dry_air")
    );
    assert_eq!(app.materials.environment, template.materials.environment);
    assert_eq!(app.ranks, app.prefs.solver_cores());
    assert_eq!(app.layers, template.layers);
    assert!(app.domain.enabled && !app.domain.internal());
}

fn dialog_with_study(location: &std::path::Path, name: &str) -> (Workspace, Vec<String>, bool) {
    let ctx = context();
    let mut app = Workspace {
        pending_template: Some(fluidcraft::template::EXTERNAL_FLOW),
        pending_name: name.into(),
        pending_location: location.to_string_lossy().into_owned(),
        ..Default::default()
    };
    frame(&mut app, &ctx, vec![]);
    let tree = frame(&mut app, &ctx, vec![])
        .platform_output
        .accesskit_update
        .unwrap();
    let start_enabled = tree
        .nodes
        .iter()
        .any(|(_, n)| n.label() == Some("Start new case") && !n.is_disabled());
    let statuses = tree
        .nodes
        .iter()
        .filter(|(_, n)| {
            n.role() == egui::accesskit::Role::Status
                && n.live() == Some(egui::accesskit::Live::Polite)
        })
        .filter_map(|(_, n)| n.label().map(str::to_owned))
        .collect();
    app.request_setup_selection(&ctx);
    (app, statuses, start_enabled)
}

#[test]
fn non_empty_folder_is_refused_with_an_announced_message() {
    const NOT_EMPTY: &str =
        "A folder with this name already has files. Choose another name or location.";
    let root = crate::test_dirs::tempdir().unwrap();
    let full = root.path().join("full");
    std::fs::create_dir(&full).unwrap();
    std::fs::write(full.join("system"), b"x").unwrap();
    let (app, statuses, start) = dialog_with_study(root.path(), "full");
    assert!(!start, "Start disabled for a non-empty folder");
    assert!(statuses.iter().any(|s| s == NOT_EMPTY), "{statuses:?}");
    assert!(app.selection_pending() && app.case.is_empty());
    assert_eq!(
        std::fs::read_dir(&full).unwrap().count(),
        1,
        "nothing written"
    );
    std::fs::write(root.path().join("file"), b"x").unwrap();
    let (app, statuses, start) = dialog_with_study(root.path(), "file");
    assert!(!start && app.case.is_empty());
    assert!(statuses.iter().any(|s| s.contains("file")), "{statuses:?}");
    // A name that cannot be a folder is refused too.
    let (app, statuses, start) = dialog_with_study(root.path(), "a/b");
    assert!(!start && app.case.is_empty());
    assert!(!statuses.is_empty());
    // An empty existing folder and a new name are both fine.
    std::fs::create_dir(root.path().join("empty")).unwrap();
    for name in ["empty", "new"] {
        let (app, statuses, start) = dialog_with_study(root.path(), name);
        assert!(start, "{name}");
        assert!(!statuses.iter().any(|s| s == NOT_EMPTY));
        let case = root.path().join(name).join("Design 1").join("Scenario 1");
        assert_eq!(app.case, case.to_string_lossy());
        assert!(case.is_dir());
    }
}

fn polite_count(output: egui::FullOutput, text: &str) -> (usize, usize) {
    let tree = output.platform_output.accesskit_update.unwrap();
    let status = tree
        .nodes
        .iter()
        .filter(|(_, n)| {
            n.role() == egui::accesskit::Role::Status
                && n.live() == Some(egui::accesskit::Live::Polite)
                && n.label() == Some(text)
        })
        .count();
    let all = tree
        .nodes
        .iter()
        .filter(|(_, n)| n.role() != egui::accesskit::Role::TextRun)
        .filter(|(_, n)| n.label().or(n.value()).is_some_and(|l| l.contains(text)))
        .count();
    (status, all)
}

#[test]
fn folder_notices_are_announced_once_in_the_status_area() {
    let ctx = context();
    // Open Recent on a missing folder from a setup page.
    let mut app = open_case();
    app.recent.push("missing-recent-directory".into());
    app.run_menu_command(menu_bar::MenuCommand::Recent(1), &ctx);
    frame(&mut app, &ctx, vec![]);
    let missing = "Directory is missing; nothing changed.";
    assert_eq!(polite_count(frame(&mut app, &ctx, vec![]), missing), (1, 1));
    assert_eq!(app.recent, ["old-case", "missing-recent-directory"]);
    // Chooser unavailable while the dialog is open on the start page.
    let mut app = Workspace::default();
    app.choose_home(HomeAction::Blank, &ctx);
    app.finish_folder_pick(Err("no portal".into()));
    frame(&mut app, &ctx, vec![]);
    let unavailable = "Folder chooser unavailable: no portal. Retry selection.";
    assert_eq!(app.status, unavailable);
    assert_eq!(
        polite_count(frame(&mut app, &ctx, vec![]), unavailable),
        (1, 1),
        "announced once, not repeated in the Home banner"
    );
}

#[test]
fn invalid_document_scale_names_the_document() {
    let ctx = context();
    let mut app = Workspace {
        case: "case".into(),
        scale: -1.0,
        ..Default::default()
    };
    app.navigate(Route::Setup(0));
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![]);
    // Geometry's row says it (#147: Geometry has no task pane).
    let about = app.branch_description(Branch::Geometry);
    assert!(
        about.contains("Needs: This document's geometry scale is invalid"),
        "{about}"
    );
}

#[test]
fn leftover_setup_text_is_gone() {
    const LEFTOVER: [&str; 6] = [
        "(optional for box template)",
        "(not a .flc document)",
        "Converter coordinates",
        "Needs input —",
        "Material is collected before case generation",
        "OpenFOAM blockMesh + snappyHexMesh pipeline",
    ];
    let ctx = context();
    for stage in 0..STAGES.len() {
        let mut app = Workspace::default();
        app.navigate(Route::Setup(stage));
        frame(&mut app, &ctx, vec![]);
        let names = labels(frame(&mut app, &ctx, vec![]));
        for leftover in LEFTOVER {
            assert!(
                !names.iter().any(|n| n.contains(leftover)),
                "stage {stage}: {leftover} in {names:?}"
            );
        }
    }
}

/// Every painted text in `output`, with its screen rect.
pub(super) fn painted_texts(output: &egui::FullOutput) -> Vec<(String, Rect)> {
    output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => Some((
                text.galley.text().to_string(),
                text.galley.rect.translate(text.pos.to_vec2()),
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn branch_names_never_run_into_their_inline_settings() {
    let ctx = context();
    for size in SIZES {
        let mut app = Workspace::default();
        app.navigate(Route::Setup(PHYSICS));
        frame_at(&mut app, &ctx, size, vec![]);
        let mut rows = 0;
        for branch in Branch::ALL {
            // A long tree scrolls (#182): each row as it is shown.
            let texts = painted_texts(&reveal_row(&mut app, &ctx, size, branch.id()));
            let rect = app.branch_rect(branch);
            let name = app.branch_name(branch);
            let settings = app.branch_settings(branch);
            let in_row = |text: &Rect| rect.contains(text.center());
            let Some((_, name_rect)) = texts.iter().find(|(text, r)| {
                in_row(r)
                    && (*text == name
                        || (text.ends_with('…') && name.starts_with(text.trim_end_matches('…'))))
            }) else {
                panic!("{size:?}: no name for {branch:?} in {texts:?}");
            };
            if settings.is_empty() {
                continue;
            }
            // The settings may be cut short with an ellipsis, never overlap.
            if let Some((_, settings_rect)) = texts.iter().find(|(text, r)| {
                in_row(r)
                    && (r.center().y - name_rect.center().y).abs() < 4.0
                    && (*text == settings
                        || (text.ends_with('…')
                            && settings.starts_with(text.trim_end_matches('…'))))
            }) {
                rows += 1;
                assert!(
                    name_rect.right() <= settings_rect.left(),
                    "{size:?}: {name:?} ends at {} past {settings:?} at {}",
                    name_rect.right(),
                    settings_rect.left()
                );
            }
        }
        assert!(rows >= 5, "{size:?}: settings shown inline in {rows} rows");
    }
}

/// Every branch row is a tree item named by its branch, inside a tree
/// named "Design study tree", with its settings, its state and whether it
/// is the Next step as its description, focused or not; the Design and
/// Scenario rows say whether they are open.
#[test]
fn every_branch_row_is_a_tree_item_with_its_state_as_description() {
    for size in SIZES {
        let ctx = context();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(PHYSICS));
        frame_at(&mut app, &ctx, size, vec![]);
        ctx.memory_mut(|m| m.surrender_focus(m.focused().unwrap_or(egui::Id::NULL)));
        let tree = tree_of(frame_at(&mut app, &ctx, size, vec![]));
        let container = tree
            .nodes
            .iter()
            .find(|(_, n)| n.role() == egui::accesskit::Role::Tree)
            .expect("a tree");
        assert_eq!(container.1.label(), Some(study_tree::TREE_NAME));
        for branch in Branch::ALL {
            let name = app.branch_name(branch);
            // A long tree scrolls (#182): each row as it is shown.
            let tree = tree_of(reveal_row(&mut app, &ctx, size, branch.id()));
            let row = tree
                .nodes
                .iter()
                .find(|(_, n)| {
                    n.label() == Some(name.as_str()) && n.role() == egui::accesskit::Role::TreeItem
                })
                .unwrap_or_else(|| panic!("{size:?}: no tree item {name}"))
                .1
                .clone();
            assert_eq!(
                row.description(),
                Some(app.branch_description(branch).as_str()),
                "{size:?}: {name}"
            );
            assert_eq!(row.level(), Some(branch.depth() + 1), "{name}");
            assert_eq!(
                row.is_selected(),
                Some(branch == Branch::Materials),
                "{name}"
            );
            // Materials lists the flow box under Unassigned, and Boundary
            // conditions the External volume's six faces (#182), open.
            // Geometry holds the External volume's row (#169).
            let folds = matches!(
                branch,
                Branch::Design
                    | Branch::Geometry
                    | Branch::Scenario
                    | Branch::Materials
                    | Branch::BoundaryConditions
            );
            assert_eq!(row.is_expanded(), folds.then_some(true), "{name}");
        }
    }
}

/// Next step: each branch shows a tick or what it needs, and the first
/// unfinished one is marked Next, by text and in its description.
#[test]
fn the_first_unfinished_branch_is_marked_next() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let (mut app, _case) = stages::tests::open_case(dir.path());
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    // A created, meshed and solved internal-flow case without its model:
    // Geometry needs the fluid region and is Next; every later step is done.
    assert!(matches!(
        app.branch_mark(Branch::Geometry),
        study_tree::Mark::Needs(_)
    ));
    assert_eq!(app.next_branch(), Some(Branch::Geometry));
    assert_eq!(app.branch_mark(Branch::Design), study_tree::Mark::Plain);
    // As external flow (the flow box), Geometry is done too.
    app.domain.set_internal(false);
    frame(&mut app, &ctx, vec![]);
    for branch in Branch::STEPS {
        assert_eq!(
            app.branch_mark(branch),
            study_tree::Mark::Done,
            "{branch:?}"
        );
    }
    assert_eq!(app.next_branch(), None);
    assert_eq!(app.branch_mark(Branch::Scenario), study_tree::Mark::Done);
    // An Environment outside the fluid's data only warns: nothing is Next.
    app.materials.environment.temperature_k = 10.0;
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.next_branch(), None);
    assert!(app.material_warning().is_some());
    // A body with no material: Materials needs it and is Next.
    app.materials = Default::default();
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.next_branch(), Some(Branch::Materials));
    assert!(matches!(
        app.branch_mark(Branch::Materials),
        study_tree::Mark::Needs(_)
    ));
    let description = app.branch_description(Branch::Materials);
    assert!(
        description.contains("Needs: Assign a material to External volume")
            && description.ends_with("Next step"),
        "{description}"
    );
    assert_eq!(app.branch_mark(Branch::Scenario), study_tree::Mark::Plain);
    let texts = painted_texts(&frame(&mut app, &ctx, vec![]));
    let row = app.branch_rect(Branch::Materials);
    for text in ["Next", "Assign a material to External volume"] {
        assert!(
            texts
                .iter()
                .any(|(t, r)| t.starts_with(text) && row.contains(r.center())),
            "{text} in the Materials row: {texts:?}"
        );
    }
    // Without a study, Geometry is Next and says how to start one.
    let mut app = Workspace::default();
    app.navigate(Route::Setup(GEOMETRY));
    assert_eq!(app.next_branch(), Some(Branch::Geometry));
    assert_eq!(
        app.branch_mark(Branch::Geometry),
        study_tree::Mark::Needs("Start a study with File → New.".into())
    );
}

#[test]
fn tree_text_meets_text_contrast_in_both_themes() {
    // Small text (11 px): WCAG AA asks for 4.5:1 against the panel.
    let ctx = context();
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let visuals = ctx.style_of(theme).visuals.clone();
        let ratio = contrast(tree_text_color(&visuals), visuals.panel_fill);
        assert!(ratio >= 4.5, "{theme:?}: {ratio:.2}:1");
    }
}

/// The Next chip's text and outline (the accent's ink) on the panel and on
/// the selected row.
#[test]
fn the_next_chip_meets_text_contrast_plain_and_selected() {
    let ctx = context();
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let visuals = ctx.style_of(theme).visuals.clone();
        let tokens = Tokens::themed(theme == egui::Theme::Dark, Default::default());
        let accent =
            solidcraft_theme::TabAccent::for_ramp(&tokens, solidcraft_theme::AccentRamp::Main);
        let plain = contrast(accent.ink, visuals.panel_fill);
        assert!(plain >= 4.5, "{theme:?}: {plain:.2}:1 on the panel");
        let selected = contrast(accent.ink, over(accent.soft, visuals.panel_fill));
        assert!(
            selected >= 4.5,
            "{theme:?}: {selected:.2}:1 on the selected row"
        );
    }
}

/// Every text a frame shows or publishes: each painted text, each node's
/// label, value and description, and the status.
fn shown_texts(app: &Workspace, output: egui::FullOutput) -> Vec<String> {
    let mut seen: Vec<String> = painted_texts(&output)
        .into_iter()
        .map(|(text, _)| text)
        .collect();
    for (_, node) in &tree_of(output).nodes {
        seen.extend(
            [node.label(), node.value(), node.description()]
                .into_iter()
                .flatten()
                .map(str::to_owned),
        );
    }
    seen.push(app.status.clone());
    seen
}

/// Text that still names a stage: "stage" anywhere, or the old "Physics
/// fluid" for the Materials branch's fluid.
fn says_stage(text: &str) -> bool {
    let text = text.to_lowercase();
    text.contains("stage") || text.contains("physics fluid")
}

/// The tooltips of the controls on screen: each button, tree row, tab,
/// combo and check box hovered in turn.
fn hovered_texts(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2) -> Vec<String> {
    use egui::accesskit::Role;
    let output = frame_at(app, ctx, size, vec![]);
    let p = output.pixels_per_point as f64;
    let spots: Vec<egui::Pos2> = tree_of(output)
        .nodes
        .iter()
        .filter(|(_, n)| {
            matches!(
                n.role(),
                Role::Button | Role::TreeItem | Role::Tab | Role::ComboBox | Role::CheckBox
            )
        })
        .filter_map(|(_, n)| n.bounds())
        .map(|b| {
            pos2(
                ((b.x0 + b.x1) / 2. / p) as f32,
                ((b.y0 + b.y1) / 2. / p) as f32,
            )
        })
        .filter(|at| at.x < size.x && at.y < size.y)
        .collect();
    let mut seen = Vec::new();
    for at in spots {
        // A tooltip shows once the pointer has come to rest on it.
        for _ in 0..6 {
            frame_at(app, ctx, size, vec![egui::Event::PointerMoved(at)]);
        }
        let output = frame_at(app, ctx, size, vec![egui::Event::PointerMoved(at)]);
        seen.extend(shown_texts(app, output));
    }
    frame_at(app, ctx, size, vec![egui::Event::PointerGone]);
    seen
}

/// The items of each menu-bar menu, each opened by a click and closed by
/// Escape.
fn menu_texts(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2) -> Vec<String> {
    let mut seen = Vec::new();
    for menu in ["File", "Edit", "View", "Case", "Help"] {
        assert!(click_named(app, ctx, size, menu), "{menu}");
        let output = frame_at(app, ctx, size, vec![]);
        seen.extend(shown_texts(app, output));
        frame_at(
            app,
            ctx,
            size,
            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
        );
        frame_at(app, ctx, size, vec![]);
    }
    seen
}

/// No visible or spoken text says "stage" (the stages are gone, CONTEXT.md),
/// nor "Physics fluid": every label, value and description, every painted
/// text and the status, on every branch at 1280×800; the tooltips of the
/// controls on screen, the menu-bar menus and Solve's readiness list; for a
/// new study, a blocked one, a solved case, a solved case under review and
/// one with stale results.
#[test]
fn no_visible_text_says_stage() {
    let ctx = context();
    ctx.global_style_mut(|s| s.interaction.tooltip_delay = 0.0);
    let size = SIZES[0];
    let dir = crate::test_dirs::tempdir().unwrap();
    let new = || {
        let mut app = Workspace {
            case: "case".into(),
            ..Default::default()
        };
        app.navigate(Route::Setup(GEOMETRY));
        app
    };
    let solved = |name: &str| {
        let dir = dir.path().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        stages::tests::open_case(&dir).0
    };
    let none = |_: &mut Workspace| {};
    // A fluid out of its range: Solve's list and the Materials row need it.
    let blocked = |app: &mut Workspace| app.materials.environment.temperature_k = 400.;
    let review = |app: &mut Workspace| {
        app.marks.review.extend([GEOMETRY, BOUNDARY_CONDITIONS]);
    };
    let stale = |app: &mut Workspace| {
        app.marks.results_stale = true;
        app.marks.mesh_stale = true;
    };
    type Mark = fn(&mut Workspace);
    let states: [(&str, Workspace, Mark); 5] = [
        ("new", new(), none),
        ("blocked", new(), blocked),
        ("solved", solved("solved"), none),
        ("review", solved("review"), review),
        ("stale", solved("stale"), stale),
    ];
    let mut tooltips = 0;
    for (state, mut app, mark) in states {
        let mut seen = Vec::new();
        for branch in Branch::ALL {
            app.select_branch(branch);
            // Leaving a panel clears its review mark: mark the state again.
            mark(&mut app);
            for _ in 0..3 {
                frame_at(&mut app, &ctx, size, vec![]);
            }
            assert_eq!(app.selected_branch(), branch, "{state}");
            let output = frame_at(&mut app, &ctx, size, vec![]);
            let shown = shown_texts(&app, output);
            let bad: Vec<&String> = shown.iter().filter(|t| says_stage(t)).collect();
            assert!(bad.is_empty(), "{state} {branch:?}: {bad:?}");
        }
        app.select_branch(Branch::Geometry);
        mark(&mut app);
        let hovered = hovered_texts(&mut app, &ctx, size);
        // A Ribbon button's tooltip ("Open Geometry") was seen: the
        // hovering reached them.
        assert!(
            hovered.iter().any(|t| t.starts_with("Open ")),
            "{state}: no tooltip seen"
        );
        tooltips += hovered.len();
        seen.extend(hovered);
        seen.extend(menu_texts(&mut app, &ctx, size));
        // Solve's readiness list, when Solve has needs (a ready Solve
        // would start the solver). A solve whose only need is the mesh
        // meshes first instead (#48): no list, and the mesh is queued
        // before the solve. The queued mesh is cancelled here: this test
        // reads text, it must not run the mesher.
        if !app.solve_needs().is_empty() {
            let mesh_only = app.solve_needs().iter().all(|n| n.stage == Some(MESH));
            app.start_solve();
            if mesh_only {
                assert_eq!(app.status, toolbar::MESH_THEN_SOLVE, "{state}");
                app.cancel_pending_dispatch();
            } else {
                assert!(app.toolbar.readiness_open, "{state}");
                for _ in 0..2 {
                    frame_at(&mut app, &ctx, size, vec![]);
                }
                let output = frame_at(&mut app, &ctx, size, vec![]);
                seen.extend(shown_texts(&app, output));
            }
        }
        let bad: Vec<&String> = seen.iter().filter(|t| says_stage(t)).collect();
        assert!(bad.is_empty(), "{state}: {bad:?}");
    }
    assert!(tooltips > 0);
    // A model that cannot be copied for its preview says so plainly.
    let mut app = new();
    app.geometry = dir.path().join("missing.stl").display().to_string();
    app.preview_geometry();
    assert!(app.status.starts_with("Cannot "), "{}", app.status);
    assert!(!says_stage(&app.status), "{}", app.status);
    if let Some((_, kept)) = app.status.split_once("; retained ") {
        let _ = std::fs::remove_dir_all(kept);
    }
}

#[test]
fn tree_text_meets_text_contrast_on_the_selected_row_too() {
    let ctx = context();
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let visuals = ctx.style_of(theme).visuals.clone();
        let tokens = Tokens::themed(theme == egui::Theme::Dark, Default::default());
        let accent =
            solidcraft_theme::TabAccent::for_ramp(&tokens, solidcraft_theme::AccentRamp::Main);
        let background = over(accent.soft, visuals.panel_fill);
        let ratio = contrast(selected_tree_text_color(&visuals, accent), background);
        assert!(ratio >= 4.5, "{theme:?}: {ratio:.2}:1 on the selected row");
    }
}

/// The Ribbon under the menu bar: a tab list with Setup and Results; every
/// button opens the same panel as the matching tree row, tools not built
/// yet are greyed out, and the tab switches to Results once there are
/// results.
#[test]
fn every_ribbon_button_opens_the_same_panel_as_its_tree_row() {
    for size in SIZES {
        let ctx = context();
        let mut app = Workspace::default();
        // Counts the file chooser's openings (answered as cancelled).
        let asked = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        app.files = crate::file_chooser::Chooser::answering({
            let asked = asked.clone();
            move |_| {
                asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Ok(None)
            }
        });
        app.navigate(Route::Setup(GEOMETRY));
        frame_at(&mut app, &ctx, size, vec![]);
        let tree = tree_of(frame_at(&mut app, &ctx, size, vec![]));
        let tabs = tree
            .nodes
            .iter()
            .find(|(_, n)| n.role() == egui::accesskit::Role::TabList)
            .expect("the Ribbon's tab list");
        assert_eq!(tabs.1.label(), Some(ribbon::NAME));
        for tab in [ribbon::Tab::Setup, ribbon::Tab::Results] {
            app.ribbon.tab = tab;
            frame_at(&mut app, &ctx, size, vec![]);
            let tree = tree_of(frame_at(&mut app, &ctx, size, vec![]));
            let tab_node = tree
                .nodes
                .iter()
                .find(|(_, n)| {
                    n.role() == egui::accesskit::Role::Tab && n.label() == Some(tab.name())
                })
                .expect("tab");
            assert_eq!(tab_node.1.is_selected(), Some(true), "{tab:?}");
            for tool in ribbon::tools(tab) {
                let tree = tree_of(frame_at(&mut app, &ctx, size, vec![]));
                let button = tree
                    .nodes
                    .iter()
                    .find(|(_, n)| {
                        n.label() == Some(tool.label) && n.role() == egui::accesskit::Role::Button
                    })
                    .unwrap_or_else(|| panic!("{size:?}: no {} button", tool.label))
                    .1
                    .clone();
                assert_eq!(
                    button.is_disabled(),
                    tool.opens.is_none() && tool.panel.is_none(),
                    "{}",
                    tool.label
                );
                // On screen, on the Ribbon's one row, at both sizes.
                let bounds = button.bounds().expect("bounds");
                assert!(
                    bounds.x1 <= f64::from(size.x) && bounds.y1 <= 120.0,
                    "{size:?}: {} at {bounds:?}",
                    tool.label
                );
                let Some(branch) = tool.opens else {
                    continue;
                };
                app.navigate(Route::Setup(GEOMETRY));
                app.select_branch(Branch::Note);
                assert!(
                    click_named(&mut app, &ctx, size, tool.label),
                    "{}",
                    tool.label
                );
                if tool.action == Some(geometry_dialogs::action::EXTERNAL_VOLUME) {
                    // External volume opens its settings, over Geometry, with
                    // the box selected (#169).
                    assert_eq!(
                        app.geometry_dialog.map(|d| d.dialog),
                        Some(geometry_dialogs::GeometryDialog::ExternalVolume),
                        "{size:?}: {}",
                        tool.label
                    );
                    assert!(app.volume_selected());
                    app.geometry_dialog = None;
                    app.geometry_tree.selected = None;
                } else if tool.action == Some(crate::geometry_dialogs::action::IMPORT) {
                    // Import geometry runs the Geometry menu's action: the
                    // file chooser opens, over Geometry.
                    let opened = (0..2000).any(|_| {
                        std::thread::sleep(std::time::Duration::from_millis(1));
                        asked.load(std::sync::atomic::Ordering::SeqCst) > 0
                    });
                    assert!(opened, "{}", tool.label);
                    asked.store(0, std::sync::atomic::Ordering::SeqCst);
                    app.geometry_pick = None;
                }
                assert_eq!(app.selected_branch(), branch, "{size:?}: {}", tool.label);
                // Initial conditions has no panel: its pane is the branch's.
                if let Some(panel) = branch.panel() {
                    assert_eq!(app.route(), Route::Setup(panel));
                }
                // Materials also opens Edit material, as its right-click does.
                assert_eq!(
                    app.material_dialog.is_some(),
                    branch == Branch::Materials,
                    "{size:?}: {}",
                    tool.label
                );
                app.material_dialog = None;
                // Initial Conditions opens its dialog for the fluid body; with
                // no fluid yet it says why instead (#151).
                if branch == Branch::InitialConditions {
                    assert!(
                        app.initial_dialog.is_some()
                            || app.status == initial_conditions::NEEDS_FLUID_BODY,
                        "{size:?}: {}",
                        app.status
                    );
                }
                app.initial_dialog = None;
                // Solve opens the Solve dialog (#183).
                assert_eq!(
                    app.solve_dialog.is_some(),
                    branch == Branch::Solve,
                    "{size:?}: {}",
                    tool.label
                );
                app.solve_dialog = None;
                // Mesh opens Mesh sizes…, as its right-click does (#29).
                assert_eq!(
                    app.mesh_dialog.is_some(),
                    tool.label == "Mesh",
                    "{size:?}: {}",
                    tool.label
                );
                app.mesh_dialog = None;
            }
        }
        assert_eq!(app.ribbon.tab, ribbon::Tab::Results, "no results: stays");
    }
    // Results appear: the tab switches once, and may be switched back.
    let dir = crate::test_dirs::tempdir().unwrap();
    let (mut app, _case) = stages::tests::open_case(dir.path());
    let ctx = context();
    assert_eq!(app.ribbon.tab, ribbon::Tab::Setup);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.ribbon.tab, ribbon::Tab::Results);
    app.ribbon.tab = ribbon::Tab::Setup;
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.ribbon.tab, ribbon::Tab::Setup);
}

/// The keyboard route through the New case dialog at both window sizes:
/// a model, the default name and a typed location; Start creates the Study
/// folder and Design 1/Scenario 1, imports the model into Design 1 and the
/// status area names the Study folder. Without a model the study is empty.
#[test]
fn new_case_dialog_keyboard_route_creates_the_study_at_both_sizes() {
    for size in SIZES {
        for with_model in [true, false] {
            let ctx = context();
            let place = crate::test_dirs::tempdir().unwrap();
            let model = place.path().join("part.stl");
            std::fs::write(
                &model,
                "solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid t\n",
            )
            .unwrap();
            let mut app = Workspace::default();
            app.run_menu_command(menu_bar::MenuCommand::New, &ctx);
            app.choose_home(HomeAction::Blank, &ctx);
            let step = |app: &mut Workspace, events| {
                frame_at(app, &ctx, size, events);
                frame_at(app, &ctx, size, vec![])
            };
            let tab = |app: &mut Workspace| {
                focus_label(step(app, vec![key(egui::Key::Tab, egui::Modifiers::NONE)]))
            };
            step(&mut app, vec![]);
            // Every control is inside the window.
            let tree = step(&mut app, vec![])
                .platform_output
                .accesskit_update
                .unwrap();
            for name in [
                home::MODEL_FIELD,
                home::CHOOSE_MODEL,
                home::NAME_FIELD,
                home::LOCATION_FIELD,
                "Browse…",
                "Start new case",
            ] {
                let node = tree
                    .nodes
                    .iter()
                    .find(|(_, n)| n.label() == Some(name))
                    .unwrap_or_else(|| panic!("{size:?}: {name} missing"))
                    .1
                    .clone();
                let bounds = node
                    .bounds()
                    .unwrap_or_else(|| panic!("{name} has no bounds"));
                assert!(
                    bounds.x0 >= 0.0
                        && bounds.y0 >= 0.0
                        && bounds.x1 <= f64::from(size.x)
                        && bounds.y1 <= f64::from(size.y),
                    "{size:?}: {name} outside the window: {bounds:?}"
                );
            }
            // Flow type (two radios), then the model field.
            let mut focus = None;
            for _ in 0..3 {
                focus = tab(&mut app);
            }
            assert_eq!(focus.as_deref(), Some(home::MODEL_FIELD), "{size:?}");
            if with_model {
                step(
                    &mut app,
                    vec![egui::Event::Text(model.to_string_lossy().into())],
                );
            }
            assert_eq!(tab(&mut app).as_deref(), Some(home::CHOOSE_MODEL));
            assert_eq!(tab(&mut app).as_deref(), Some(home::NAME_FIELD));
            assert_eq!(tab(&mut app).as_deref(), Some(home::LOCATION_FIELD));
            step(
                &mut app,
                vec![egui::Event::Text(place.path().to_string_lossy().into())],
            );
            assert_eq!(tab(&mut app).as_deref(), Some("Browse…"));
            assert_eq!(
                tab(&mut app).as_deref(),
                Some("Cancel — keep current setup")
            );
            assert_eq!(tab(&mut app).as_deref(), Some("Start new case"));
            step(&mut app, vec![key(egui::Key::Enter, egui::Modifiers::NONE)]);
            step(&mut app, vec![]);
            assert!(!app.selection_pending(), "{size:?}");
            let root = place.path().join(home::DEFAULT_STUDY_NAME);
            let case = root.join("Design 1").join("Scenario 1");
            assert!(case.is_dir());
            assert_eq!(app.case, case.to_string_lossy());
            let names = labels(step(&mut app, vec![]));
            let shown = format!("Study folder: {}", root.display());
            assert_eq!(
                names.iter().filter(|n| **n == shown).count(),
                1,
                "{names:?}"
            );
            if with_model {
                // An STL asks its unit first (#147): its size is read, then
                // Tab reaches Import, which accepts the study's unit.
                assert!(app.unit_dialog.is_some(), "{size:?}: {}", app.status);
                let read = (0..400).any(|_| {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    labels(step(&mut app, vec![]))
                        .iter()
                        .any(|n| n.starts_with("Dimensions: "))
                });
                assert!(read, "{size:?}: the model's size is shown");
                assert!((0..4).any(|_| tab(&mut app).as_deref() == Some("Import")));
                step(&mut app, vec![key(egui::Key::Enter, egui::Modifiers::NONE)]);
                step(&mut app, vec![]);
                assert_eq!(
                    app.geometry,
                    model.to_string_lossy(),
                    "imported into Design 1"
                );
            } else {
                assert!(app.geometry.is_empty(), "the study opens empty");
            }
            super::home::tests::drain(&mut app);
        }
    }
}

/// A model that is not a STEP or STL file, or is missing, keeps Start
/// disabled and says why.
#[test]
fn new_case_model_must_be_a_step_or_stl_file() {
    let place = crate::test_dirs::tempdir().unwrap();
    let text = place.path().join("notes.txt");
    std::fs::write(&text, "x").unwrap();
    for (model, said) in [
        (text, "STEP or STL"),
        (place.path().join("missing.step"), "not found"),
    ] {
        let mut app = Workspace {
            pending_blank: true,
            pending_model: model.to_string_lossy().into_owned(),
            pending_location: place.path().to_string_lossy().into_owned(),
            ..Default::default()
        };
        assert!(!app.selection_ready());
        assert!(app.pending_study_problem().unwrap().contains(said));
        app.accept_selection();
        assert!(app.selection_pending() && app.case.is_empty());
    }
}

/// Choose model… only fills the dialog's model; nothing is imported until
/// Start, and a result after the dialog closed imports as Import geometry.
#[test]
fn chosen_model_fills_the_dialog_until_start() {
    let mut app = Workspace {
        pending_blank: true,
        ..Default::default()
    };
    app.finish_geometry_pick(Ok(Some("part.step".into())));
    assert_eq!(app.pending_model, "part.step");
    assert!(app.geometry.is_empty(), "imported before Start");
    app.cancel_selection();
    assert!(app.pending_model.is_empty());
}
