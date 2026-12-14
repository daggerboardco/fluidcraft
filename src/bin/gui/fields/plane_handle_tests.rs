//! A Plane's handle in the Results view (#195), at 900×600 and 1280×800:
//! a click on a drawn Plane selects it in step with its row; the selected
//! Plane's handle drags it along its normal in round steps of the study's
//! length unit, within the fluid's extent, with its offset shown as a
//! dimension; a drag gives what the Plane offset slider gives, and is not a
//! command, as the slider's change is not; the view names the keyboard
//! route.
use super::super::picture::{local, Projection};
use super::super::tests::slices_app;
use super::*;
use crate::stage_layout_tests::{context, frame_at, key, SIZES};
use egui::accesskit::{Action, ActionData, ActionRequest, Role, TreeId, TreeUpdate};

const PRIMARY: egui::PointerButton = egui::PointerButton::Primary;

/// Where the world point `p` (metres) is drawn in the Results view.
fn screen_of(app: &crate::Workspace, p: [f64; 3]) -> egui::Pos2 {
    let view = &app.fields;
    let (rect, _) = view.layout.expect("the field view is drawn");
    let mesh = view.mesh.as_ref().unwrap();
    Projection::new(rect, view.orientation(), view.zoom, view.pan).screen(&local(&mesh.bounds, &p))
}

/// The selected Plane's offset, in metres.
fn offset(app: &crate::Workspace) -> f64 {
    app.fields.slices.selected_slice().unwrap().offset
}

/// Press the selected Plane's handle and move the pointer `by` points along
/// its normal as drawn, in six steps; release when `release`. Frames go
/// through `frame`.
fn drag_with(
    app: &mut crate::Workspace,
    by: f32,
    release: bool,
    mut frame: impl FnMut(&mut crate::Workspace, Vec<egui::Event>),
) {
    for _ in 0..3 {
        frame(app, vec![]);
    }
    let handle = app
        .fields
        .handle_drawn()
        .expect("the selected plane's handle");
    let (from, along) = (handle.at, handle.along.normalized());
    let button = |pressed| egui::Event::PointerButton {
        pos: from,
        button: PRIMARY,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    frame(app, vec![egui::Event::PointerMoved(from)]);
    frame(app, vec![button(true)]);
    let mut last = from;
    for i in 1..=6 {
        last = from + along * by * i as f32 / 6.;
        frame(app, vec![egui::Event::PointerMoved(last)]);
    }
    if release {
        frame(
            app,
            vec![egui::Event::PointerButton {
                pos: last,
                button: PRIMARY,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        frame(app, vec![egui::Event::PointerGone]);
    }
}

/// How many points along its normal on screen move the selected Plane
/// `metres`.
fn points(app: &mut crate::Workspace, ctx: &egui::Context, size: egui::Vec2, metres: f64) -> f32 {
    frame_at(app, ctx, size, vec![]);
    app.fields.handle_points(metres).unwrap()
}

fn drag(app: &mut crate::Workspace, ctx: &egui::Context, size: egui::Vec2, by: f32, release: bool) {
    drag_with(app, by, release, |app, events| {
        frame_at(app, ctx, size, events);
    });
}

fn click(app: &mut crate::Workspace, ctx: &egui::Context, size: egui::Vec2, at: egui::Pos2) {
    super::super::tests::click_at(app, ctx, size, at);
}

fn tree(app: &mut crate::Workspace, ctx: &egui::Context, size: egui::Vec2) -> TreeUpdate {
    frame_at(app, ctx, size, vec![])
        .platform_output
        .accesskit_update
        .unwrap()
}

/// #195: a click on a drawn Plane selects it, its row and the Selected
/// plane combo; a click on no Plane keeps the selection; selecting a row
/// selects its Plane in the view, whose handle moves to it.
#[test]
fn clicking_a_plane_selects_it_and_its_row_and_the_row_selects_it_in_the_view() {
    for size in SIZES {
        let ctx = context();
        let mut app = slices_app(&ctx, size);
        let one = app.fields.slices.selected().unwrap();
        app.toolbar_slice();
        let two = app.fields.slices.selected().unwrap();
        assert_ne!(one, two);
        // The grid spans 4 × 1 × 2 m: Plane 1 at y = 0.5 m, Plane 2 at z = 1 m.
        let s = app.fields.slices.get_mut(two).unwrap();
        (s.axis, s.offset) = (Axis::Z, 1.0);
        // From -y, Plane 1 faces the view and Plane 2 is edge-on.
        app.fields.look_from([0., -1., 0.]);
        for _ in 0..3 {
            frame_at(&mut app, &ctx, size, vec![]);
        }
        let at = screen_of(&app, [1.5, 0.5, 0.4]);
        click(&mut app, &ctx, size, at);
        assert_eq!(
            app.fields.slices.selected(),
            Some(one),
            "{size:?}: {}",
            app.fields.status
        );
        assert!(
            app.fields
                .status
                .starts_with("Plane 1 selected. Plane 1: Y"),
            "{}",
            app.fields.status
        );
        // A long tree scrolls (#182): the Results rows as shown. The
        // strip under the Ribbon leaves the tree shorter, so the last
        // slice row is revealed; Results and the rows above it follow.
        let last = app.fields.slices.items().last().unwrap().id;
        let t = crate::stage_layout_tests::reveal_row(
            &mut app,
            &ctx,
            size,
            crate::study_tree::slice_row_id(last),
        )
        .platform_output
        .accesskit_update
        .unwrap();
        let row = |t: &TreeUpdate, name| {
            (t.nodes.iter())
                .find(|(_, n)| n.role() == Role::TreeItem && n.label() == Some(name))
                .and_then(|(_, n)| n.is_selected())
        };
        assert_eq!(row(&t, "Plane 1"), Some(true), "{size:?}");
        assert_eq!(row(&t, "Plane 2"), Some(false), "{size:?}");
        let combo = (t.nodes.iter())
            .find(|(_, n)| n.label().is_some_and(|l| l.starts_with("Selected plane")))
            .map(|(_, n)| n.label().unwrap().to_owned());
        assert!(combo.is_some_and(|c| c.contains("Plane 1")), "{size:?}");
        // From above, Plane 2 faces the view and Plane 1 is edge-on.
        app.fields.look_from([0., 0., 1.]);
        frame_at(&mut app, &ctx, size, vec![]);
        let at = screen_of(&app, [2.6, 0.2, 1.0]);
        click(&mut app, &ctx, size, at);
        assert_eq!(app.fields.slices.selected(), Some(two), "{size:?}");
        // A click on no Plane keeps the selection.
        let (rect, _) = app.fields.layout.unwrap();
        click(&mut app, &ctx, size, rect.left_bottom() + vec2(30., -40.));
        assert_eq!(app.fields.slices.selected(), Some(two), "{size:?}");
        // Its row, by keyboard, selects Plane 1 in the view: the handle
        // goes to its centre.
        assert!(
            crate::stage_layout_tests::tree_row_to(&mut app, &ctx, size, "Plane 1"),
            "{size:?}"
        );
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(app.fields.slices.selected(), Some(one), "{size:?}");
        let handle = app.fields.handle_drawn().unwrap();
        assert_eq!(handle.id, one);
        assert!(
            handle.at.distance(screen_of(&app, [2.0, 0.5, 1.0])) < 0.5,
            "{size:?}: at the centre of Plane 1"
        );
        // A hidden Plane shows no handle.
        app.fields.set_slice_visible(one, false);
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(app.fields.handle_drawn().is_none());
    }
}

/// #195: dragging the handle moves the Plane along its normal, snapping to
/// round values in the study's length unit (10 mm for the 4.6 m grid, 1 in
/// in inches); it is not a command, as the slider's change is not, and the
/// Plane's summary is said once it settles.
#[test]
fn dragging_the_handle_moves_the_plane_in_round_steps_of_the_study_unit() {
    use fluidcraft::units::UnitSystem;
    for (system, per_metre, step) in [
        (UnitSystem::Millimetre, 1000., 10.),
        (UnitSystem::Inch, 1. / 0.0254, 1.),
    ] {
        for size in SIZES {
            let ctx = context();
            let mut app = slices_app(&ctx, size);
            app.unit_system = system;
            app.history.clear();
            app.fields.look_from([0.9, 0., 0.436]);
            let before = offset(&app);
            let by = points(&mut app, &ctx, size, 0.2);
            drag(&mut app, &ctx, size, by, true);
            let moved = offset(&app);
            assert!(
                moved > before && moved < 1.0,
                "{system:?} {size:?}: {moved} from {before}"
            );
            let shown = moved * per_metre / step;
            assert!(
                (shown - shown.round()).abs() < 1e-9,
                "{system:?} {size:?}: {} is a round value",
                moved * per_metre
            );
            assert!(
                app.history.undo_names().is_empty(),
                "{system:?}: no command"
            );
            assert_eq!(app.fields.plane_dragging(), None);
            // The summary of the moved Plane, once it is cut.
            for _ in 0..4 {
                frame_at(&mut app, &ctx, size, vec![]);
            }
            assert!(
                app.fields.status.starts_with("Plane 1: Y = "),
                "{}",
                app.fields.status
            );
            assert_eq!(app.fields.status, app.fields.summary_text());
            // And back the other way.
            drag(&mut app, &ctx, size, -by, true);
            assert!(offset(&app) < moved, "{system:?} {size:?}");
        }
    }
}

/// #195: while the handle is dragged, the Plane's offset shows as a
/// dimension beside it ("Plane 1: Y = 620 mm"), inside the view and clear
/// of the compass, the legend and the handle; it goes when the drag ends.
/// Steps of the drag are not announced, as the slider's are not.
#[test]
fn the_offset_shows_as_a_dimension_while_dragging() {
    for size in SIZES {
        let ctx = context();
        let mut app = slices_app(&ctx, size);
        // From +x, a little above: the y normal is drawn at its full length.
        app.fields.look_from([0.9, 0., 0.436]);
        for _ in 0..4 {
            frame_at(&mut app, &ctx, size, vec![]);
        }
        let (said, before) = (app.fields.said, offset(&app));
        let by = points(&mut app, &ctx, size, 0.3);
        drag(&mut app, &ctx, size, by, false);
        assert!(app.fields.plane_dragging().is_some(), "{size:?}");
        frame_at(&mut app, &ctx, size, vec![]);
        // Each step is cut, and none is announced while it is held.
        assert!(offset(&app) > before && offset(&app) < 1.0, "{size:?}");
        assert_eq!(app.fields.said, said, "{size:?}: {}", app.fields.status);
        let mm = offset(&app) * 1000.;
        let mesh = app.fields.mesh.clone().unwrap();
        assert_eq!(
            app.fields.plane_dimension(&mesh).as_deref(),
            Some(format!("Plane 1: Y = {} mm", mm.round()).as_str()),
            "{size:?}"
        );
        let label = app
            .fields
            .dimension_drawn
            .get()
            .expect("the dimension is drawn");
        let (rect, _) = app.fields.layout.unwrap();
        assert!(rect.contains_rect(label), "{size:?}: {label:?} in {rect:?}");
        assert!(crate::clear_of_compass(rect, label), "{size:?}");
        let legend = app.fields.legend.expect("the legend");
        assert!(!legend.intersects(label), "{size:?}: {label:?} {legend:?}");
        let handle = app.fields.handle_drawn().unwrap();
        assert!(
            !crate::drag_handle::hit_area(handle.at).intersects(label),
            "{size:?}"
        );
        // Released, the dimension goes.
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![egui::Event::PointerButton {
                pos: handle.at,
                button: PRIMARY,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        frame_at(&mut app, &ctx, size, vec![egui::Event::PointerGone]);
        assert!(app.fields.dimension_drawn.get().is_none(), "{size:?}");
    }
}

/// #195: a drag ends in the state the Plane offset slider gives for the same
/// value: the same offset, to the bit, and the same document view saved.
#[test]
fn a_drag_gives_the_slider_offset_and_the_same_saved_document() {
    for size in SIZES {
        let ctx = context();
        let mut dragged = slices_app(&ctx, size);
        drag(&mut dragged, &ctx, size, 45., true);
        let mm = offset(&dragged) * 1000.;
        let ctx = context();
        let mut typed = slices_app(&ctx, size);
        let t = tree(&mut typed, &ctx, size);
        let slider = (t.nodes.iter())
            .find(|(_, n)| {
                n.role() == Role::Slider && super::super::tests::named(&t, n, "Plane offset [mm]")
            })
            .map(|(id, _)| *id)
            .expect("the Plane offset slider");
        frame_at(
            &mut typed,
            &ctx,
            size,
            vec![egui::Event::AccessKitActionRequest(ActionRequest {
                action: Action::SetValue,
                target_tree: TreeId::ROOT,
                target_node: slider,
                data: Some(ActionData::NumericValue(mm)),
            })],
        );
        frame_at(&mut typed, &ctx, size, vec![]);
        assert_eq!(
            offset(&typed).to_bits(),
            offset(&dragged).to_bits(),
            "{size:?}: {} and {}",
            offset(&typed),
            offset(&dragged)
        );
        assert_eq!(typed.view_value(), dragged.view_value(), "{size:?}");
        // Neither is a command (planes are saved with the document's view).
        assert!(
            typed.history.undo_names().is_empty(),
            "{size:?}: the slider"
        );
        assert!(
            dragged.history.undo_names().is_empty(),
            "{size:?}: the drag"
        );
    }
}

/// #195: the Plane can't be dragged out of the fluid's extent (the grid's y
/// 0 to 1 m), from inside it or from an offset set past it.
#[test]
fn the_plane_cant_be_dragged_out_of_the_fluids_extent() {
    for size in SIZES {
        let ctx = context();
        let mut app = slices_app(&ctx, size);
        drag(&mut app, &ctx, size, 2000., true);
        assert_eq!(offset(&app), 1.0, "{size:?}");
        drag(&mut app, &ctx, size, -4000., true);
        assert_eq!(offset(&app), 0.0, "{size:?}");
        // Past the extent, as the slider allows: a drag brings it in.
        app.fields.set_plane(Axis::Y, -0.05);
        drag(&mut app, &ctx, size, -20., true);
        assert_eq!(offset(&app), 0.0, "{size:?}");
    }
}

/// #195: a Plane whose normal points at the view can't be dragged along it;
/// the drag says so and neither moves the Plane nor turns the view.
#[test]
fn a_plane_facing_the_view_says_so_and_stays() {
    for size in SIZES {
        let ctx = context();
        let mut app = slices_app(&ctx, size);
        app.fields.look_from([0., -1., 0.]);
        let (before, yaw, pitch) = (offset(&app), app.fields.yaw, app.fields.pitch);
        let handle = {
            frame_at(&mut app, &ctx, size, vec![]);
            app.fields.handle_drawn().unwrap()
        };
        crate::stage_layout_tests::drag(
            &mut app,
            &ctx,
            size,
            PRIMARY,
            handle.at,
            &[handle.at + vec2(20., 10.), handle.at + vec2(40., 20.)],
            egui::Modifiers::NONE,
        );
        assert_eq!(offset(&app), before, "{size:?}");
        assert_eq!((app.fields.yaw, app.fields.pitch), (yaw, pitch), "{size:?}");
        assert_eq!(
            app.fields.status,
            "Plane 1 faces the view: turn the view to drag it, or use the Plane offset slider."
        );
    }
}

/// #195: the view's description names the handle and its keyboard route,
/// the Plane offset slider.
#[test]
fn the_view_names_the_handle_and_its_keyboard_route() {
    for size in SIZES {
        let ctx = context();
        let mut app = slices_app(&ctx, size);
        let t = tree(&mut app, &ctx, size);
        let description = (t.nodes.iter())
            .find(|(_, n)| n.role() == Role::Image && n.label() == Some("Field section view"))
            .and_then(|(_, n)| n.description().map(str::to_owned))
            .unwrap();
        assert!(
            description.contains(
                "Plane 1 is selected, outlined, with a handle: drag it to move the plane along its normal (Y), snapping to round values in mm. By keyboard, use the Plane offset slider beside the view; its arrow keys step it."
            ),
            "{size:?}: {description}"
        );
        // Hidden, the selected Plane has no handle to name.
        let id = app.fields.slices.selected().unwrap();
        app.fields.set_slice_visible(id, false);
        let t = tree(&mut app, &ctx, size);
        let description = (t.nodes.iter())
            .find(|(_, n)| n.role() == Role::Image && n.label() == Some("Field section view"))
            .and_then(|(_, n)| n.description().map(str::to_owned))
            .unwrap();
        assert!(!description.contains("handle"), "{size:?}: {description}");
    }
}

/// #195: the handle drags the Plane while an Animation plays: it keeps
/// playing, and the moved Plane is cut and drawn.
#[test]
fn the_handle_drags_the_plane_while_an_animation_plays() {
    use crate::animation::tests::{frame_at_time, playing, saved_case, TIMES};
    use crate::animation::State;
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    for size in SIZES {
        let ctx = context();
        let mut app = playing(&ctx, size, &case, 4);
        let before = offset(&app);
        drag_with(&mut app, 40., true, |app, events| {
            let now = ctx.input(|i| i.time);
            frame_at_time(app, &ctx, size, now + 0.02, events);
        });
        assert_eq!(app.fields.animation.state(), State::Playing, "{size:?}");
        assert_ne!(offset(&app), before, "{size:?}");
        for _ in 0..2000 {
            let now = ctx.input(|i| i.time);
            frame_at_time(&mut app, &ctx, size, now + 0.01, vec![]);
            if !app.fields.cutting()
                && app.fields.section().unwrap().plane == app.fields.current_plane()
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(
            app.fields.section().unwrap().plane,
            app.fields.current_plane(),
            "{size:?}"
        );
        assert_eq!(app.fields.animation.state(), State::Playing, "{size:?}");
    }
}

/// The hint line's accessibility node and its rows of text, and the field
/// view's rect, as drawn at `size`.
fn hint_rows(app: &mut crate::Workspace, ctx: &egui::Context, size: egui::Vec2) -> (usize, Rect) {
    let t = tree(app, ctx, size);
    let hint = crate::fields::FIELD_VIEW_HINT;
    assert!(
        (t.nodes.iter()).any(|(_, n)| n.role() == Role::Label && n.value() == Some(hint)),
        "{size:?}: the hint"
    );
    // Each row of a wrapped label is a text run of its own.
    let rows = (t.nodes.iter())
        .filter(|(_, n)| n.role() == Role::TextRun)
        .filter_map(|(_, n)| n.value())
        .filter(|v| hint.contains(v.trim()) && v.contains(" · "))
        .count();
    (rows, app.fields.layout.unwrap().0)
}

/// #195 review: the hint line over the view is one line at 900×600 and
/// 1280×800, the same whether the selected Plane is shown, hidden or there
/// are no Planes, so the view keeps its height.
#[test]
fn the_hint_is_one_line_and_the_view_keeps_its_height_when_a_plane_is_hidden() {
    for size in SIZES {
        let ctx = context();
        let mut app = slices_app(&ctx, size);
        let (rows, shown) = hint_rows(&mut app, &ctx, size);
        assert_eq!(rows, 1, "{size:?}: one line");
        let id = app.fields.slices.selected().unwrap();
        app.fields.set_slice_visible(id, false);
        frame_at(&mut app, &ctx, size, vec![]);
        let (rows, hidden) = hint_rows(&mut app, &ctx, size);
        assert_eq!(rows, 1, "{size:?}: hidden");
        assert_eq!(hidden, shown, "{size:?}: the view keeps its place and size");
        app.fields.remove_slice(id);
        frame_at(&mut app, &ctx, size, vec![]);
        let (_, none) = hint_rows(&mut app, &ctx, size);
        assert_eq!(none, shown, "{size:?}: no planes");
    }
}

/// The view's pixels (RGBA rows) and width, drawn from a fresh context at
/// `size`.
struct Pixels {
    rgba: Vec<u8>,
    width: u32,
    height: u32,
}

/// The view as pixels, drawn from a fresh context at `size`, and its rect.
fn view_pixels(app: &mut crate::Workspace, size: egui::Vec2) -> (Pixels, Rect) {
    let ctx = context();
    let mut textures = std::collections::HashMap::new();
    let mut last = None;
    for _ in 0..8 {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        solidcraft_ui_kit::test_support::textures_update(&mut textures, &output.textures_delta);
        output.textures_delta.clear();
        last = Some(output);
    }
    let output = last.unwrap();
    let (rect, _) = app.fields.layout.unwrap();
    let image = solidcraft_ui_kit::test_support::raster(
        &ctx,
        output.shapes,
        output.pixels_per_point,
        rect,
        &textures,
    );
    let (width, height) = (image.width(), image.height());
    let rgba = image.into_raw();
    (
        Pixels {
            rgba,
            width,
            height,
        },
        rect,
    )
}

/// Whether the pixels around `at` (view coordinates) show the selection
/// colour.
fn selection_colour_near(image: &Pixels, rect: Rect, at: egui::Pos2) -> bool {
    let want = crate::face_picking::SELECTED;
    let (x, y) = ((at.x - rect.min.x) as i64, (at.y - rect.min.y) as i64);
    (-2..=2)
        .flat_map(|dx| (-2..=2).map(move |dy| (dx, dy)))
        .any(|(dx, dy)| {
            let (px, py) = (x + dx, y + dy);
            if px < 0 || py < 0 || px >= image.width as i64 || py >= image.height as i64 {
                return false;
            }
            let i = ((py * image.width as i64 + px) * 4) as usize;
            let p = &image.rgba[i..i + 4];
            (p[0].abs_diff(want.r()) as u32)
                + (p[1].abs_diff(want.g()) as u32)
                + (p[2].abs_diff(want.b()) as u32)
                < 40
        })
}

/// #195 review: the selected Plane is outlined in the selection colour, so
/// with two Planes crossing it shows which is selected; the other is not.
#[test]
fn the_selected_plane_is_outlined_in_the_selection_colour() {
    for size in SIZES {
        let ctx = context();
        let mut app = slices_app(&ctx, size);
        let one = app.fields.slices.selected().unwrap();
        app.toolbar_slice();
        let two = app.fields.slices.selected().unwrap();
        let s = app.fields.slices.get_mut(two).unwrap();
        (s.axis, s.offset) = (Axis::Z, 1.0);
        (app.fields.yaw, app.fields.pitch) = (0.25, 0.2);
        // Plane 1 (y = 0.5 m) selected: its outline is along its cut's edges
        // at z = 0 and z = 2 m, where Plane 2 (z = 1 m) has none.
        app.fields.select_slice(one);
        for _ in 0..4 {
            frame_at(&mut app, &ctx, size, vec![]);
        }
        let edges = [[2.0, 0.5, 0.0], [2.0, 0.5, 2.0]];
        let (image, rect) = view_pixels(&mut app, size);
        let corners = app.fields.outline_drawn().expect("an outline");
        for (k, edge) in edges.iter().enumerate() {
            let at = screen_of(&app, *edge);
            let on = (0..4).any(|c| {
                let (a, b) = (corners[c], corners[(c + 1) % 4]);
                a.lerp(b, 0.5).distance(at) < 1.0
            });
            assert!(on, "{size:?}: edge {k} is an edge of the outline");
            assert!(
                selection_colour_near(&image, rect, at),
                "{size:?}: Plane 1's edge {k} in the selection colour"
            );
        }
        // Plane 2 selected: Plane 1's edges are no longer outlined.
        app.fields.select_slice(two);
        frame_at(&mut app, &ctx, size, vec![]);
        let (image, rect) = view_pixels(&mut app, size);
        for (k, edge) in edges.iter().enumerate() {
            let at = screen_of(&app, *edge);
            assert!(
                !selection_colour_near(&image, rect, at),
                "{size:?}: Plane 1's edge {k} not outlined"
            );
        }
        // A hidden Plane has no outline.
        app.fields.set_slice_visible(two, false);
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(app.fields.outline_drawn().is_none(), "{size:?}");
    }
}

/// #258: a rolled Results view turns the picture about its middle, at once,
/// and the selected Plane's handle turns with it and still drags the Plane
/// along its normal as drawn.
#[test]
fn a_rolled_view_turns_the_picture_and_the_handle_with_it() {
    for size in SIZES {
        let ctx = context();
        let mut app = slices_app(&ctx, size);
        // From the side, so the Plane's normal is seen.
        app.fields.look_from([0.9, 0., 0.436]);
        for _ in 0..3 {
            frame_at(&mut app, &ctx, size, vec![]);
        }
        let (rect, _) = app.fields.layout.unwrap();
        let corner = screen_of(&app, [2.0, 0.5, 2.0]);
        let vertices = |app: &crate::Workspace| app.fields.projected.as_ref().unwrap().1.clone();
        let level = vertices(&app);
        app.fields.roll = 0.6;
        let turn = egui::emath::Rot2::from_angle(0.6);
        let turned = |p: egui::Pos2| rect.center() + turn * (p - rect.center());
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(turned(corner).distance(screen_of(&app, [2.0, 0.5, 2.0])) < 0.05);
        for (before, after) in level.vertices.iter().zip(&vertices(&app).vertices) {
            assert!(turned(before.pos).distance(after.pos) < 0.05, "{size:?}");
        }
        let before = offset(&app);
        let by = points(&mut app, &ctx, size, 0.2);
        drag_with(&mut app, by, true, |app, events| {
            frame_at(app, &ctx, size, events);
        });
        let moved = offset(&app) - before;
        assert!((moved - 0.2).abs() < 0.03, "{size:?}: moved {moved} m");
    }
}

/// #195 review: the handle, and its hit area, stay clear of the view
/// compass and its Home chip and inside the view, at both sizes and many
/// orbits; where the Plane's centre falls under the compass, the handle
/// moves along the Plane, stays on it and still drags it.
#[test]
fn the_handle_stays_clear_of_the_compass() {
    let reach = crate::drag_handle::HANDLE_REACH;
    for size in SIZES {
        let ctx = context();
        let mut app = slices_app(&ctx, size);
        for yaw in (0..12).map(|k| k as f64 * std::f64::consts::TAU / 12.) {
            for pitch in [-1.2, -0.4, 0.2, 0.9, 1.4] {
                for zoom in [1.0, 2.5] {
                    (app.fields.yaw, app.fields.pitch, app.fields.zoom) = (yaw, pitch, zoom);
                    frame_at(&mut app, &ctx, size, vec![]);
                    let (rect, _) = app.fields.layout.unwrap();
                    if let Some(h) = app.fields.handle_drawn() {
                        assert!(
                            crate::compass_distance(rect, h.at) > reach
                                && !crate::compass_rect(rect).expand(reach).contains(h.at),
                            "{size:?} yaw {yaw} pitch {pitch} zoom {zoom}: {:?}",
                            h.at
                        );
                        assert!(rect.shrink(reach).contains(h.at), "{size:?}");
                    }
                }
            }
        }
        // Panned so the Plane's centre is under the compass.
        (app.fields.yaw, app.fields.pitch, app.fields.zoom) = (0.25, 0.2, 1.0);
        app.fields.pan = egui::Vec2::ZERO;
        frame_at(&mut app, &ctx, size, vec![]);
        let (rect, _) = app.fields.layout.unwrap();
        let centre = screen_of(&app, [2.0, 0.5, 1.0]);
        app.fields.pan = crate::compass_centre(rect) - centre;
        frame_at(&mut app, &ctx, size, vec![]);
        let centre = screen_of(&app, [2.0, 0.5, 1.0]);
        assert!(
            crate::compass_distance(rect, centre) < 0.0,
            "{size:?}: under it"
        );
        let h = app
            .fields
            .handle_drawn()
            .expect("a handle clear of the compass");
        assert!(crate::compass_distance(rect, h.at) > reach, "{size:?}");
        assert!(rect.shrink(reach).contains(h.at), "{size:?}");
        // On the Plane: the point drawn there lies at y = 0.5 m.
        let on_plane = (0..=24)
            .flat_map(|a| (0..=24).map(move |b| (a, b)))
            .any(|(a, b)| {
                let p = [4.0 * a as f64 / 24., 0.5, 2.0 * b as f64 / 24.];
                screen_of(&app, p).distance(h.at) < 0.5
            });
        assert!(on_plane, "{size:?}: on Plane 1");
        // And it still drags the Plane (its normal is short on screen here:
        // far enough to pass the drag threshold).
        let before = offset(&app);
        let by = points(&mut app, &ctx, size, 1.0);
        drag(&mut app, &ctx, size, by, true);
        assert_ne!(offset(&app), before, "{size:?}");
    }
}
