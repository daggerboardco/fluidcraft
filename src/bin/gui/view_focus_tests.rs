//! A click or drag in a 3D view focuses it without drawing its focus ring;
//! the ring shows only when focus arrives by keyboard (#131). Either way the
//! focused view takes its camera keys.
use super::stage_layout_tests::{
    compass_at, context, drag, focus_label, frame_at, key, press, tab_to_at, SIZES,
};
use super::*;

/// Whether `output` paints anything with the focus ring's stroke, anywhere:
/// a rect, path, line, circle or curve (#131). The check that no ring shows.
pub(super) fn focus_ring_painted(output: &egui::FullOutput) -> bool {
    let ring = accessibility::FOCUS_RING;
    let path = |s: &egui::epaint::PathStroke| {
        s.width == ring.width && s.color == egui::epaint::ColorMode::Solid(ring.color)
    };
    fn any(shape: &egui::Shape, stroke: &dyn Fn(&egui::Shape) -> bool) -> bool {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().any(|s| any(s, stroke)),
            shape => stroke(shape),
        }
    }
    let stroke = |shape: &egui::Shape| match shape {
        egui::Shape::Rect(r) => r.stroke == ring,
        egui::Shape::Circle(c) => c.stroke == ring,
        egui::Shape::Ellipse(e) => e.stroke == ring,
        egui::Shape::LineSegment { stroke, .. } => *stroke == ring,
        egui::Shape::Path(p) => path(&p.stroke),
        egui::Shape::QuadraticBezier(b) => path(&b.stroke),
        egui::Shape::CubicBezier(b) => path(&b.stroke),
        _ => false,
    };
    output.shapes.iter().any(|c| any(&c.shape, &stroke))
}

/// Whether `output` paints the focus ring just inside `view`, the visible
/// part of a 3D view, on all four edges. The check that the ring shows.
pub(super) fn focus_ring_at(output: &egui::FullOutput, view: Rect) -> bool {
    fn ring(shape: &egui::Shape, view: Rect) -> bool {
        match shape {
            egui::Shape::Rect(r) => {
                r.stroke == accessibility::FOCUS_RING && r.rect == view.shrink(2.0)
            }
            egui::Shape::Vec(shapes) => shapes.iter().any(|s| ring(s, view)),
            _ => false,
        }
    }
    output.shapes.iter().any(|c| ring(&c.shape, view))
}

/// Space, Enter and an accessibility Click on the view named `label`, which
/// has focus by Tab: each is a keyboard action, so focus stays on the view
/// and its ring stays painted at `view` (#131). `view` gives the view's
/// visible part from a frame's output.
pub(super) fn keyboard_activation_keeps_the_ring(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    label: &str,
    view: &dyn Fn(&mut Workspace, &egui::FullOutput) -> Rect,
) {
    let target = |output: &egui::FullOutput| {
        let tree = output.platform_output.accesskit_update.as_ref().unwrap();
        tree.nodes
            .iter()
            .find(|(_, n)| n.label() == Some(label))
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("no {label}"))
    };
    let click = egui::Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
        action: egui::accesskit::Action::Click,
        target_tree: egui::accesskit::TreeId::ROOT,
        target_node: target(&frame_at(app, ctx, size, vec![])),
        data: None,
    });
    for (name, event) in [
        ("Space", key(egui::Key::Space, egui::Modifiers::NONE)),
        ("Enter", key(egui::Key::Enter, egui::Modifiers::NONE)),
        ("an accessibility Click", click),
    ] {
        frame_at(app, ctx, size, vec![event]);
        let mut output = frame_at(app, ctx, size, vec![]);
        for _ in 0..3 {
            output = frame_at(app, ctx, size, vec![]);
        }
        let shown = view(app, &output);
        let at = format!("{size:?} {label}: {name}");
        assert!(focus_ring_at(&output, shown), "{at} keeps the focus ring");
        assert_eq!(
            focus_label(output).as_deref(),
            Some(label),
            "{at} keeps focus"
        );
    }
}

/// The bounds of the node named `label`, in points.
fn node_rect(output: &egui::FullOutput, label: &str) -> Rect {
    let p = output.pixels_per_point as f64;
    let tree = output.platform_output.accesskit_update.as_ref().unwrap();
    let b = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some(label))
        .and_then(|(_, n)| n.bounds())
        .unwrap_or_else(|| panic!("no {label}"));
    Rect::from_min_max(
        pos2((b.x0 / p) as f32, (b.y0 / p) as f32),
        pos2((b.x1 / p) as f32, (b.y1 / p) as f32),
    )
}

/// The focus after a few frames, and in the last of them whether the Setup
/// view's ring is painted around the view, and whether any ring is painted.
fn settled(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
) -> (Option<String>, bool, bool) {
    let mut output = frame_at(app, ctx, size, vec![]);
    for _ in 0..3 {
        output = frame_at(app, ctx, size, vec![]);
    }
    let at_view = focus_ring_at(&output, node_rect(&output, "Surface camera"));
    let any = focus_ring_painted(&output);
    (focus_label(output), at_view, any)
}

/// A primary click at `at`.
fn click(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2, at: egui::Pos2) {
    geometry_import::gui_tests::click_at(
        app,
        ctx,
        size,
        at,
        egui::PointerButton::Primary,
        egui::Modifiers::NONE,
    );
}

/// The Setup 3D view, on Geometry and on Mesh, at both sizes.
#[test]
fn the_setup_view_shows_its_focus_ring_after_tab_but_not_after_a_click_or_drag() {
    for size in SIZES {
        for stage in [GEOMETRY, MESH] {
            let ctx = context();
            let mut app = Workspace::default();
            app.navigate(Route::Setup(stage));
            settled(&mut app, &ctx, size);
            let (view, _) = compass_at(&mut app, &ctx, size);
            let inside = view.center() + vec2(0.0, 40.0);
            let at = format!("{size:?} stage {stage}");

            click(&mut app, &ctx, size, inside);
            let (focus, _, ring) = settled(&mut app, &ctx, size);
            assert_eq!(
                focus.as_deref(),
                Some("Surface camera"),
                "{at}: a click focuses"
            );
            assert!(!ring, "{at}: no focus ring after a click");
            let yaw = app.yaw;
            press(
                &mut app,
                &ctx,
                size,
                egui::Key::ArrowLeft,
                egui::Modifiers::NONE,
            );
            assert!(
                (app.yaw - (yaw - 0.1)).abs() < 1e-9,
                "{at}: arrows orbit after a click"
            );
            assert!(!settled(&mut app, &ctx, size).2, "{at}: keys bring no ring");

            // Tab away and back: focus arrives by keyboard.
            assert!(tab_to_at(&mut app, &ctx, size, "Surface camera"), "{at}");
            let (focus, ring, any) = settled(&mut app, &ctx, size);
            assert_eq!(focus.as_deref(), Some("Surface camera"), "{at}");
            assert!(ring, "{at}: the focus ring after Tab");
            assert!(any, "{at}: the no-ring check sees the ring");
            // Space, Enter and an accessibility Click are not pointer clicks.
            keyboard_activation_keeps_the_ring(
                &mut app,
                &ctx,
                size,
                "Surface camera",
                &|_, output| node_rect(output, "Surface camera"),
            );
            let yaw = app.yaw;
            press(
                &mut app,
                &ctx,
                size,
                egui::Key::ArrowRight,
                egui::Modifiers::NONE,
            );
            assert!(
                (app.yaw - (yaw + 0.1)).abs() < 1e-9,
                "{at}: arrows orbit after Tab"
            );
            assert!(settled(&mut app, &ctx, size).1, "{at}: the ring stays");

            // A click on the keyboard-focused view hides the ring.
            click(&mut app, &ctx, size, inside);
            let (focus, _, ring) = settled(&mut app, &ctx, size);
            assert_eq!(focus.as_deref(), Some("Surface camera"), "{at}");
            assert!(!ring, "{at}: a click hides the ring");

            // A right-drag (orbit) from an unfocused view focuses it, without a ring.
            assert!(tab_to_at(&mut app, &ctx, size, "Solve"), "{at}: Tab away");
            let yaw = app.yaw;
            drag(
                &mut app,
                &ctx,
                size,
                egui::PointerButton::Secondary,
                inside,
                &[inside + vec2(20.0, 0.0), inside + vec2(40.0, 0.0)],
                egui::Modifiers::NONE,
            );
            assert!(app.yaw != yaw, "{at}: the drag orbited");
            let (focus, _, ring) = settled(&mut app, &ctx, size);
            assert_eq!(
                focus.as_deref(),
                Some("Surface camera"),
                "{at}: a drag focuses"
            );
            assert!(!ring, "{at}: no focus ring after a drag");
            let zoom = app.zoom;
            press(
                &mut app,
                &ctx,
                size,
                egui::Key::Minus,
                egui::Modifiers::NONE,
            );
            assert!(app.zoom < zoom, "{at}: minus zooms out after a drag");
        }
    }
}

/// Holding a pointer button on the view takes focus once, on the press:
/// Tab still moves focus on while the button is held (#131).
#[test]
fn tab_moves_focus_on_while_a_button_is_held_on_the_setup_view() {
    for size in SIZES {
        for button in [
            egui::PointerButton::Primary,
            egui::PointerButton::Secondary,
            egui::PointerButton::Middle,
        ] {
            let ctx = context();
            let mut app = Workspace::default();
            app.navigate(Route::Setup(GEOMETRY));
            settled(&mut app, &ctx, size);
            let (view, _) = compass_at(&mut app, &ctx, size);
            let inside = view.center() + vec2(0.0, 40.0);
            let at = format!("{size:?} {button:?}");
            frame_at(
                &mut app,
                &ctx,
                size,
                vec![egui::Event::PointerMoved(inside)],
            );
            frame_at(
                &mut app,
                &ctx,
                size,
                vec![egui::Event::PointerButton {
                    pos: inside,
                    button,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
            let (focus, _, ring) = settled(&mut app, &ctx, size);
            assert_eq!(
                focus.as_deref(),
                Some("Surface camera"),
                "{at}: the press focuses"
            );
            assert!(!ring, "{at}: no ring while held");
            frame_at(
                &mut app,
                &ctx,
                size,
                vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
            );
            let (focus, _, _) = settled(&mut app, &ctx, size);
            assert!(
                focus.is_some() && focus.as_deref() != Some("Surface camera"),
                "{at}: Tab moves on while the button is held, focus {focus:?}"
            );
            frame_at(
                &mut app,
                &ctx,
                size,
                vec![egui::Event::PointerButton {
                    pos: inside,
                    button,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
        }
    }
}
