//! The External volume's faces in the 3D view (#184): drawn on the Boundary
//! conditions branch of External flow, coloured by their conditions with a
//! legend, picked by a click in step with their rows in the Design study
//! tree, edited through Boundary condition…, and framed by the view's Fit,
//! at 900×600 and 1280×800.
use super::*;
use crate::geometry_import::gui_tests::{click_at, step_model, step_pipe};
use crate::output_bar::Link;
use crate::stage_layout_tests::{context, frame_at, SIZES};
use crate::volume_view::PREVIEW_FOR_VOLUME;
use egui::accesskit::Role;
use fluidcraft::domain::Face;

const NONE: egui::Modifiers = egui::Modifiers::NONE;
const PRIMARY: egui::PointerButton = egui::PointerButton::Primary;

/// The STEP pipe in an External flow study (the generated box around it)
/// on Boundary conditions.
fn pipe_outside(name: &str) -> (Workspace, std::path::PathBuf) {
    let (mut app, root) = step_pipe(name);
    app.domain.set_internal(false);
    app.domain.enabled = false;
    app.home_page = false;
    app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
    app.history.clear();
    (app, root)
}

/// A screen point inside box face `face` as drawn, away from its edges.
fn volume_point(app: &Workspace, face: Face) -> egui::Pos2 {
    let cache = app.volume_cache.as_ref().expect("the box is drawn");
    cache.point_inside(face as usize)
}

/// Whether the tree row `label` is selected.
fn row_selected(output: egui::FullOutput, label: &str) -> Option<bool> {
    let tree = output.platform_output.accesskit_update.unwrap();
    (tree.nodes.iter())
        .find(|(_, n)| n.role() == Role::TreeItem && n.label() == Some(label))
        .unwrap_or_else(|| panic!("no tree item {label}"))
        .1
        .is_selected()
}

/// A click on a face of the box selects it and its row in the tree, and
/// says so; a click on another face moves the selection.
#[test]
fn clicking_a_face_of_the_box_selects_it_and_its_row() {
    let (mut app, root) = pipe_outside("volume-click");
    let ctx = context();
    for size in SIZES {
        app.selected_face = None;
        frame_at(&mut app, &ctx, size, vec![]);
        frame_at(&mut app, &ctx, size, vec![]);
        // The view looks down on x-min, y-min and z-max.
        for face in [Face::XMin, Face::YMin, Face::ZMax] {
            let at = volume_point(&app, face);
            click_at(&mut app, &ctx, size, at, PRIMARY, NONE);
            assert_eq!(app.selected_face, Some(face), "{size:?}: {}", app.status);
            assert!(app.status.starts_with(face.key()), "{}", app.status);
            let row = app.condition_rows()[face as usize].label.clone();
            // The row is scrolled into view and selected.
            for _ in 0..12 {
                frame_at(&mut app, &ctx, size, vec![]);
            }
            let out = frame_at(&mut app, &ctx, size, vec![]);
            assert_eq!(row_selected(out, &row), Some(true), "{size:?}: {row}");
        }
        // A click outside the box clears it.
        let empty = app.volume_cache.as_ref().unwrap().rect.left_center() + egui::vec2(8., 0.);
        click_at(&mut app, &ctx, size, empty, PRIMARY, NONE);
        assert_eq!(app.selected_face, None, "{size:?}");
        assert_eq!(app.status, "Face selection cleared");
    }
    let _ = std::fs::remove_dir_all(root);
}

/// Each face is drawn in its condition's colour, striped for a condition
/// and grey for a no-slip wall, and the legend names each condition with
/// its faces (docs/adr/0010); a changed condition changes both.
#[test]
fn the_faces_take_their_conditions_colours_and_the_legend_names_them() {
    use fluidcraft::internal_flow::Boundary;
    let (mut app, root) = pipe_outside("volume-colours");
    let ctx = context();
    let size = SIZES[1];
    // Away from the box, so nothing is hovered.
    let out = egui::Event::PointerGone;
    frame_at(&mut app, &ctx, size, vec![out.clone()]);
    frame_at(&mut app, &ctx, size, vec![out.clone()]);
    let legend = |app: &Workspace| -> Vec<String> {
        app.condition_legend().into_iter().map(|(_, t)| t).collect()
    };
    assert_eq!(
        legend(&app),
        [
            "Velocity · x-min",
            "Pressure · x-max",
            "Slip/Symmetry · y-min, y-max, z-min, z-max",
        ]
    );
    let painted = |app: &Workspace| {
        app.volume_cache
            .as_ref()
            .unwrap()
            .painted_colours()
            .to_vec()
    };
    let colours = painted(&app);
    assert_eq!(colours.len(), 6);
    let (velocity, pressure, slip) = (colours[0], colours[1], colours[2]);
    assert!(velocity != pressure && pressure != slip && slip != velocity);
    assert!(colours[2..].iter().all(|c| *c == slip), "{colours:?}");
    assert_eq!(app.condition_legend()[0].0, velocity);
    // The ground becomes a wall: grey, unstriped, and in the legend.
    app.domain.setup.faces.set(Face::ZMin, Boundary::Wall {});
    frame_at(&mut app, &ctx, size, vec![out.clone()]);
    let colours = painted(&app);
    assert_eq!(colours[Face::ZMin as usize], face_picking::WALL_GREY);
    assert_eq!(
        legend(&app),
        [
            "Velocity · x-min",
            "Pressure · x-max",
            "Slip/Symmetry · y-min, y-max, z-max",
            "No-slip wall · z-min",
        ]
    );
    let _ = std::fs::remove_dir_all(root);
}

/// Selecting a face's row in the tree highlights the face in the view;
/// selecting another row moves the highlight.
#[test]
fn selecting_a_row_highlights_its_face() {
    let (mut app, root) = pipe_outside("volume-row");
    let ctx = context();
    for size in SIZES {
        let out = egui::Event::PointerGone;
        app.selected_face = None;
        frame_at(&mut app, &ctx, size, vec![out.clone()]);
        let plain = app
            .volume_cache
            .as_ref()
            .unwrap()
            .painted_colours()
            .to_vec();
        for face in [Face::YMax, Face::XMin] {
            let row = crate::stage_layout_tests::reveal_row(
                &mut app,
                &ctx,
                size,
                crate::study_tree::child_id(BOUNDARY_CONDITIONS, face as u32),
            );
            let label = app.condition_rows()[face as usize].label.clone();
            let at = crate::geometry_import::gui_tests::node_centre(row, &label);
            click_at(&mut app, &ctx, size, at, PRIMARY, NONE);
            assert_eq!(app.selected_face, Some(face), "{size:?}");
            frame_at(&mut app, &ctx, size, vec![out.clone()]);
            let colours = app
                .volume_cache
                .as_ref()
                .unwrap()
                .painted_colours()
                .to_vec();
            for other in Face::ALL {
                let i = other as usize;
                if other == face {
                    assert_ne!(colours[i], plain[i], "{size:?}: {other:?} highlighted");
                } else {
                    assert_eq!(colours[i], plain[i], "{size:?}: {other:?} not");
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(root);
}

/// A right-click on a face of the box selects it and offers Boundary
/// condition…, which opens the dialog on that face; Apply changes that
/// face's condition as one command Undo reverses (ADR 0015).
#[test]
fn boundary_condition_edits_the_face_picked_in_the_view() {
    use crate::boundary_conditions::{Subject, BOUNDARY_CONDITION_ITEM};
    use crate::stage_layout_tests::labels;
    use fluidcraft::internal_flow::Boundary;
    let ctx = context();
    for size in SIZES {
        let (mut app, root) = pipe_outside("volume-menu");
        frame_at(&mut app, &ctx, size, vec![]);
        frame_at(&mut app, &ctx, size, vec![]);
        let at = volume_point(&app, Face::YMin);
        click_at(
            &mut app,
            &ctx,
            size,
            at,
            egui::PointerButton::Secondary,
            NONE,
        );
        assert_eq!(app.selected_face, Some(Face::YMin), "{size:?}");
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        assert!(
            names.iter().any(|l| l == "y-min selected"),
            "{size:?}: {names:?}"
        );
        let item = crate::geometry_import::gui_tests::node_centre(
            frame_at(&mut app, &ctx, size, vec![]),
            BOUNDARY_CONDITION_ITEM,
        );
        click_at(&mut app, &ctx, size, item, PRIMARY, NONE);
        frame_at(&mut app, &ctx, size, vec![]);
        let mut dialog = app.boundary_dialog.clone().expect("opened");
        assert_eq!(dialog.subject, Subject::Face(Face::YMin), "{size:?}");
        dialog.boundary = Boundary::Wall {};
        assert!(app.apply_boundary(&dialog));
        assert_eq!(*app.domain.setup.faces.get(Face::YMin), Boundary::Wall {});
        app.undo();
        assert_eq!(*app.domain.setup.faces.get(Face::YMin), Boundary::Slip {});
        let _ = std::fs::remove_dir_all(root);
    }
}

/// Keyboard route in the view: with a face picked and the view focused,
/// Shift+F10 opens the view's menu with Boundary condition… for it.
#[test]
fn shift_f10_in_the_view_offers_boundary_condition_for_the_picked_face() {
    use crate::boundary_conditions::BOUNDARY_CONDITION_ITEM;
    use crate::stage_layout_tests::{focus_label, key};
    let ctx = context();
    for size in SIZES {
        let (mut app, root) = pipe_outside("volume-keys");
        frame_at(&mut app, &ctx, size, vec![]);
        frame_at(&mut app, &ctx, size, vec![]);
        let at = volume_point(&app, Face::ZMax);
        click_at(&mut app, &ctx, size, at, PRIMARY, NONE);
        let picked = app.selected_face.expect("picked");
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::F10, egui::Modifiers::SHIFT)],
        );
        let out = frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(
            focus_label(out).as_deref(),
            Some(BOUNDARY_CONDITION_ITEM),
            "{size:?}: focus on the menu's first item"
        );
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
        frame_at(&mut app, &ctx, size, vec![]);
        let dialog = app.boundary_dialog.as_ref().expect("opened by keyboard");
        assert_eq!(
            dialog.subject,
            crate::boundary_conditions::Subject::Face(picked),
            "{size:?}"
        );
        let _ = std::fs::remove_dir_all(root);
    }
}

/// The view's Fit takes in the whole External volume, and the model is
/// drawn in the same frame: a point of the model is where the box puts
/// it.
#[test]
fn fit_takes_in_the_whole_box_with_the_model_in_its_frame() {
    let (mut app, root) = pipe_outside("volume-fit");
    let ctx = context();
    for size in SIZES {
        app.zoom = 3.;
        app.fit();
        frame_at(&mut app, &ctx, size, vec![]);
        frame_at(&mut app, &ctx, size, vec![]);
        let volume = app.volume_cache.as_ref().expect("the box is drawn");
        let model = app.face_cache.as_ref().expect("the model is drawn");
        let b = app.volume_box().unwrap();
        let scale = f64::from(app.scale);
        for corner in 0..8 {
            let v: [f64; 3] = std::array::from_fn(|i| {
                if corner >> i & 1 == 0 {
                    b.min[i]
                } else {
                    b.max[i]
                }
            });
            let on_screen = volume.to_screen(v);
            assert!(
                volume.rect.contains(on_screen),
                "{size:?}: corner {v:?} at {on_screen:?}"
            );
            let as_model = model.to_screen(v.map(|c| c / scale));
            assert!(
                (as_model - on_screen).length() < 0.01,
                "{size:?}: {as_model:?} and {on_screen:?}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(root);
}

/// The box is the size set under Geometry, or the box the case generates
/// (around the model, or the baseline box without one); it is drawn only
/// on External flow's Boundary conditions branch.
#[test]
fn the_box_drawn_is_the_case_box_and_only_on_boundary_conditions() {
    use fluidcraft::meshing::{generated_box, BASELINE_BOX};
    let ctx = context();
    let size = SIZES[0];
    // The generated box around the model.
    let (mut app, root) = pipe_outside("volume-which");
    frame_at(&mut app, &ctx, size, vec![]);
    assert!(app.volume_cache.is_some());
    let model = app.preview_bounds().unwrap();
    assert_eq!(app.volume_box(), Some(generated_box(&model)));
    // The size set.
    app.domain.enabled = true;
    app.domain.fit_around(model);
    app.domain.setup.envelope_max[0] += 1.;
    frame_at(&mut app, &ctx, size, vec![]);
    assert_eq!(app.volume_box(), Some(app.domain.setup.envelope()));
    // Its faces not on another branch, where it is an outline (#169), nor
    // for Internal flow.
    app.navigate(Route::Setup(GEOMETRY));
    frame_at(&mut app, &ctx, size, vec![]);
    assert!(app.volume_box().is_none());
    assert_eq!(app.volume_outline_box(), Some(app.domain.setup.envelope()));
    app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
    app.domain.set_internal(true);
    frame_at(&mut app, &ctx, size, vec![]);
    assert!(app.volume_box().is_none() && app.volume_cache.is_none());
    let _ = std::fs::remove_dir_all(root);
    // A new study without a model: the baseline box, drawn on its own.
    let mut app = Workspace {
        home_page: false,
        ..Default::default()
    };
    app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
    frame_at(&mut app, &ctx, size, vec![]);
    frame_at(&mut app, &ctx, size, vec![]);
    assert_eq!(app.volume_box(), Some(BASELINE_BOX));
    let at = volume_point(&app, Face::ZMax);
    click_at(&mut app, &ctx, size, at, PRIMARY, NONE);
    assert_eq!(app.selected_face, Some(Face::ZMax));
}

/// Screen readers: the 3D view's description names the External volume's
/// faces by condition, the face selected and the keyboard route, with or
/// without a model.
#[test]
fn the_view_describes_the_faces_the_selection_and_the_keyboard_route() {
    let (mut app, root) = pipe_outside("volume-description");
    let ctx = context();
    let size = SIZES[0];
    frame_at(&mut app, &ctx, size, vec![]);
    let text = app.surface_description();
    assert!(
        text.starts_with(
            "External volume faces by boundary condition, striped, walls grey: Velocity · x-min, Pressure · x-max, Slip/Symmetry · y-min, y-max, z-min, z-max. No face selected."
        ),
        "{text}"
    );
    assert!(
        text.contains("By keyboard, the faces are rows under Boundary conditions: Enter on a row opens its Boundary condition dialog."),
        "{text}"
    );
    let at = volume_point(&app, Face::YMin);
    click_at(&mut app, &ctx, size, at, PRIMARY, NONE);
    assert!(
        app.surface_description()
            .contains("Selected: y-min (Slip/Symmetry)."),
        "{}",
        app.surface_description()
    );
    let _ = std::fs::remove_dir_all(root);
    // Without a model: the sentence the view says, then the faces.
    let mut app = Workspace {
        home_page: false,
        ..Default::default()
    };
    app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
    frame_at(&mut app, &ctx, size, vec![]);
    assert!(
        (app.surface_description()).contains("External volume faces by boundary condition"),
        "{}",
        app.surface_description()
    );
}

/// The box is framed clear of the legend and the hint line at the bottom
/// of the view, at both sizes and whichever way the view is orbited: no
/// pixel under them shows a face of the box.
#[test]
fn the_box_keeps_clear_of_the_legend_and_the_hint() {
    use fluidcraft::internal_flow::{Boundary, Profile};
    let (mut app, root) = pipe_outside("volume-overlays");
    let ctx = context();
    // Every face a different type: the legend's largest, six rows.
    let six = [
        Boundary::velocity(1.),
        Boundary::pressure(0.),
        Boundary::Slip {},
        Boundary::MassFlowRate {
            mass_flow_kg_s: 0.1,
            reverse: false,
        },
        Boundary::VolumeFlowRate {
            volume_flow_m3_s: 1e-4,
            profile: Profile::Constant,
            reverse: false,
        },
        Boundary::Wall {},
    ];
    let defaults = app.domain.setup.faces.clone();
    for (rows, six_types) in [(3, false), (6, true)] {
        app.domain.setup.faces = defaults.clone();
        if six_types {
            for (face, boundary) in Face::ALL.into_iter().zip(six.clone()) {
                app.domain.setup.faces.set(face, boundary);
            }
        }
        assert_eq!(app.condition_legend().len(), rows);
        the_box_keeps_clear_at_every_size(&mut app, &ctx, rows);
    }
    let _ = std::fs::remove_dir_all(root);
}

fn the_box_keeps_clear_at_every_size(app: &mut Workspace, ctx: &egui::Context, rows: usize) {
    // Corners straight down too (a diagonal of the box upright).
    let views = [
        (0.65, 0.45, 0.),
        (0., 0., 0.),
        (1.2, -0.6, 0.),
        (2.4, 1.2, 0.),
        (3.9, 0.3, 0.),
        (0.785, 0.62, 0.),
        (3.93, -0.62, 0.),
        (2.36, 0.62, 0.),
        // Rolled (#258).
        (0.65, 0.45, 0.8),
        (2.4, 1.2, -1.6),
    ];
    for size in SIZES {
        for (yaw, pitch, roll) in views {
            app.fit();
            (app.yaw, app.pitch, app.roll) = (yaw, pitch, roll);
            frame_at(app, ctx, size, vec![egui::Event::PointerGone]);
            frame_at(app, ctx, size, vec![egui::Event::PointerGone]);
            let cache = app.volume_cache.as_ref().expect("the box is drawn");
            let (legend, hint) = app.volume_overlays;
            assert!(legend.is_positive() && hint.is_positive(), "{size:?}");
            assert!(
                legend.height() > 18. * (rows - 1) as f32,
                "{size:?}: {legend:?}"
            );
            // The band the legend and the hint take, across the view: no
            // face of the box in it.
            let view = cache.rect;
            let band = Rect::from_min_max(
                egui::pos2(view.left(), legend.top().min(hint.top())),
                egui::pos2(view.right(), view.bottom()),
            );
            let mut y = band.top();
            while y <= band.bottom() {
                let mut x = band.left();
                while x <= band.right() {
                    let at = egui::pos2(x, y);
                    assert_eq!(
                        cache.face_at(at),
                        None,
                        "{size:?} {rows} rows, yaw {yaw} pitch {pitch} roll {roll}: the box under {at:?} (band {band:?})"
                    );
                    x += 3.;
                }
                y += 3.;
            }
        }
    }
}

/// A model without a current preview (an older document, say) has no
/// known size, so the generated box can't be drawn: the view says so in its
/// hint line and its description, and the faces' rows stay the way to
/// edit them.
#[test]
fn without_a_preview_the_view_asks_for_one_and_the_rows_stay_editable() {
    use crate::stage_layout_tests::{key, painted_texts, tree_row_to};
    let (mut app, root) = pipe_outside("volume-no-preview");
    app.preview_mesh = None;
    let ctx = context();
    for size in SIZES {
        app.selected_face = None;
        app.boundary_dialog = None;
        let out = frame_at(&mut app, &ctx, size, vec![]);
        assert!(app.volume_box().is_none() && app.volume_cache.is_none());
        let texts = painted_texts(&out);
        assert!(
            texts.iter().any(|(t, _)| t.starts_with(PREVIEW_FOR_VOLUME)),
            "{size:?}: {texts:?}"
        );
        assert!(
            app.surface_description().contains(PREVIEW_FOR_VOLUME),
            "{}",
            app.surface_description()
        );
        // Enter on the face's row opens its dialog.
        let face = Face::XMax;
        let label = app.condition_rows()[face as usize].label.clone();
        assert!(tree_row_to(&mut app, &ctx, size, &label), "{size:?}");
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
        frame_at(&mut app, &ctx, size, vec![]);
        let dialog = app
            .boundary_dialog
            .as_ref()
            .expect("the row opens its dialog");
        assert_eq!(
            dialog.subject,
            crate::boundary_conditions::Subject::Face(face),
            "{size:?}"
        );
    }
    let _ = std::fs::remove_dir_all(root);
}

/// The faces are coloured by condition type from the colours Internal flow
/// uses for its condition names (no colour of their own): a Velocity the
/// inlet's, a Pressure the outlet's, each other type a palette colour,
/// striped, and a No-slip wall the view's wall grey, unstriped. Each type
/// has its own colour.
#[test]
fn each_condition_type_takes_a_shared_colour_of_its_own() {
    use crate::boundary_conditions::face_colour;
    use fluidcraft::internal_flow::{Boundary, Profile};
    use fluidcraft::step_faces::{region_colour, PALETTE};
    let rgb = |c: [u8; 3]| Color32::from_rgb(c[0], c[1], c[2]);
    let types = [
        Boundary::velocity(1.),
        Boundary::pressure(0.),
        Boundary::Slip {},
        Boundary::MassFlowRate {
            mass_flow_kg_s: 0.1,
            reverse: false,
        },
        Boundary::VolumeFlowRate {
            volume_flow_m3_s: 1e-4,
            profile: Profile::Constant,
            reverse: false,
        },
        Boundary::Wall {},
    ];
    let colours: Vec<(Color32, bool)> = types.iter().map(face_colour).collect();
    assert_eq!(
        colours,
        [
            (rgb(region_colour("inlet", &[])), true),
            (rgb(region_colour("outlet", &[])), true),
            (rgb(PALETTE[0]), true),
            (rgb(PALETTE[1]), true),
            (rgb(PALETTE[2]), true),
            (face_picking::WALL_GREY, false),
        ]
    );
    for (i, a) in colours.iter().enumerate() {
        assert!(colours[i + 1..].iter().all(|b| b.0 != a.0), "{i}");
    }
}

/// The node labelled `label` in the accessibility tree of `output`.
fn node_id(output: egui::FullOutput, label: &str) -> Option<egui::accesskit::NodeId> {
    let tree = output.platform_output.accesskit_update.unwrap();
    (tree.nodes.iter())
        .find(|(_, n)| n.label() == Some(label) && n.role() != Role::Label)
        .map(|(id, _)| *id)
}

/// An accessibility action on `label`, as a screen reader asks for it.
fn act(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    label: &str,
    action: egui::accesskit::Action,
    data: Option<egui::accesskit::ActionData>,
) {
    let out = frame_at(app, ctx, size, vec![]);
    let target = node_id(out, label).unwrap_or_else(|| panic!("{size:?}: no {label}"));
    frame_at(
        app,
        ctx,
        size,
        vec![egui::Event::AccessKitActionRequest(
            egui::accesskit::ActionRequest {
                action,
                target_tree: egui::accesskit::TreeId::ROOT,
                target_node: target,
                data,
            },
        )],
    );
    frame_at(app, ctx, size, vec![]);
}

/// The pipe in External flow on Geometry, its box made explicit (#169).
fn pipe_on_geometry(name: &str) -> (Workspace, std::path::PathBuf) {
    let (mut app, root) = pipe_outside(name);
    app.navigate(Route::Setup(GEOMETRY));
    // Opened as a document is: its box settled as it loads.
    app.legacy_box_pending = true;
    app.settle_legacy_box();
    assert!(app.domain.enabled);
    app.history.clear();
    (app, root)
}

/// #169: the box is there on every Setup branch: its faces on Boundary
/// conditions, an outline elsewhere, framed with the model; hidden from its
/// row, the outline goes.
#[test]
fn the_box_is_outlined_on_every_other_setup_branch() {
    let (mut app, root) = pipe_on_geometry("volume-outline");
    let ctx = context();
    for size in SIZES {
        for stage in [GEOMETRY, PHYSICS, MESH, SOLVE] {
            app.navigate(Route::Setup(stage));
            frame_at(&mut app, &ctx, size, vec![]);
            frame_at(&mut app, &ctx, size, vec![]);
            assert_eq!(
                app.volume_outline_box(),
                Some(app.domain.setup.envelope()),
                "{size:?} {stage}"
            );
            assert!(app.volume_cache.is_some(), "{size:?} {stage}");
        }
        app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(app.volume_outline_box(), None, "faces instead");
        assert!(app.volume_box().is_some());
    }
    app.navigate(Route::Setup(GEOMETRY));
    app.set_piece_visible(&fluidcraft::geometry_tree::Key::FlowBox, false);
    assert_eq!(app.volume_outline_box(), None);
    let _ = std::fs::remove_dir_all(root);
}

/// #169: a click on the box on Geometry, or on its row, selects it in step;
/// its settings show beside the view; a click away clears it.
#[test]
fn a_click_on_the_box_or_its_row_selects_it_and_shows_its_settings() {
    let (mut app, root) = pipe_on_geometry("volume-select");
    let ctx = context();
    for size in SIZES {
        app.geometry_tree.selected = None;
        frame_at(&mut app, &ctx, size, vec![]);
        frame_at(&mut app, &ctx, size, vec![]);
        let at = volume_point(&app, Face::ZMax);
        click_at(&mut app, &ctx, size, at, PRIMARY, NONE);
        assert!(app.volume_selected(), "{size:?}: {}", app.status);
        // Enter in the focused view (a keyboard click, not a pointer one)
        // leaves the box selected.
        frame_at(&mut app, &ctx, size, vec![]);
        let out = frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(
            crate::stage_layout_tests::focus_label(out).as_deref(),
            Some("Surface camera"),
            "{size:?}: the click focused the view"
        );
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![crate::stage_layout_tests::key(egui::Key::Enter, NONE)],
        );
        assert!(app.volume_selected(), "{size:?}: Enter keeps it");
        assert!(
            app.status.starts_with("External volume selected"),
            "{}",
            app.status
        );
        for _ in 0..4 {
            frame_at(&mut app, &ctx, size, vec![]);
        }
        let out = frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(row_selected(out, "External volume"), Some(true), "{size:?}");
        let out = frame_at(&mut app, &ctx, size, vec![]);
        assert!(
            node_id(out, "Downstream (x-max) [mm]").is_some(),
            "{size:?}: its settings"
        );
        let out = frame_at(&mut app, &ctx, size, vec![]);
        assert!(node_id(out, "Fit to model").is_some(), "{size:?}");
        // A click outside the box clears it, and its settings go.
        let empty = app.volume_cache.as_ref().unwrap().rect.left_top() + egui::vec2(8., 60.);
        click_at(&mut app, &ctx, size, empty, PRIMARY, NONE);
        assert!(!app.volume_selected(), "{size:?}: {}", app.status);
        let out = frame_at(&mut app, &ctx, size, vec![]);
        assert!(
            node_id(out, "Downstream (x-max) [mm]").is_none(),
            "{size:?}"
        );
        // Its row selects it too.
        let index = (app.geometry_pieces().iter())
            .position(|p| p.key == fluidcraft::geometry_tree::Key::FlowBox)
            .unwrap();
        app.geometry_row_event(index as u32, crate::geometry_tree::GeometryEvent::Select);
        assert!(app.volume_selected());
    }
    let _ = std::fs::remove_dir_all(root);
}

/// The selected box's handle for `face`, and a drag of it by `by` points
/// along its outward normal as drawn.
fn drag_handle(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2, face: Face, by: f32) {
    // The settings pane opens beside the view: the view settles first.
    for _ in 0..3 {
        frame_at(app, ctx, size, vec![]);
    }
    let from = app.volume_handle(face).expect("its handle is drawn");
    let cache = app.volume_cache.as_ref().unwrap();
    let bounds = app.domain.setup.envelope();
    let mut centre: [f64; 3] = std::array::from_fn(|i| (bounds.min[i] + bounds.max[i]) * 0.5);
    let axis = face as usize / 2;
    centre[axis] += face.outward()[axis] * bounds.max_extent();
    let along = (cache.to_screen(centre) - from).normalized();
    let steps: Vec<egui::Pos2> = (1..=6).map(|i| from + along * by * i as f32 / 6.).collect();
    crate::stage_layout_tests::drag(app, ctx, size, PRIMARY, from, &steps, NONE);
}

/// #169: dragging a face handle moves that face along its normal, snapping
/// its clearance to round values in the study's length unit, shows the
/// clearance while dragging, and is one Move External volume face command
/// that Undo and Redo reverse; typing the same clearance gives the same box.
#[test]
fn dragging_a_face_handle_is_one_command_and_gives_the_typed_box() {
    use super::commands::{EDIT_EXTERNAL_VOLUME, MOVE_VOLUME_FACE};
    use fluidcraft::external_volume::clearance;
    for size in SIZES {
        let (mut app, root) = pipe_on_geometry("volume-drag");
        let ctx = context();
        app.select_volume();
        let model = app.preview_bounds().unwrap();
        let before = app.domain.setup.clone();
        drag_handle(&mut app, &ctx, size, Face::XMax, 80.);
        assert_eq!(
            app.history.undo_names(),
            [MOVE_VOLUME_FACE],
            "{size:?}: {}",
            app.status
        );
        assert!(
            app.status.starts_with("x-max moved. External volume: "),
            "{}",
            app.status
        );
        let dragged = app.domain.setup.clone();
        let mm = clearance(&dragged.envelope(), &model, Face::XMax) * 1000.;
        assert!(
            mm > clearance(&before.envelope(), &model, Face::XMax) * 1000.,
            "{mm}"
        );
        assert!(
            (mm - mm.round()).abs() < 1e-6,
            "{size:?}: {mm} mm is a round value"
        );
        // Only x-max moved.
        for face in Face::ALL.into_iter().filter(|f| *f != Face::XMax) {
            assert_eq!(
                clearance(&dragged.envelope(), &model, face),
                clearance(&before.envelope(), &model, face),
                "{face:?}"
            );
        }
        app.undo();
        assert_eq!(app.domain.setup, before);
        app.redo();
        assert_eq!(app.domain.setup, dragged);
        // The same clearance typed gives the same box, as one command.
        app.undo();
        act(
            &mut app,
            &ctx,
            size,
            "Downstream (x-max) [mm]",
            egui::accesskit::Action::SetValue,
            Some(egui::accesskit::ActionData::NumericValue(mm.round())),
        );
        assert_eq!(app.domain.setup, dragged, "{size:?}");
        assert_eq!(app.history.undo_names(), [EDIT_EXTERNAL_VOLUME]);
        app.undo();
        assert_eq!(
            app.domain.setup, before,
            "{size:?}: Undo of the typed value"
        );
        app.redo();
        assert_eq!(
            app.domain.setup, dragged,
            "{size:?}: Redo of the typed value"
        );
        let _ = std::fs::remove_dir_all(root);
    }
}

/// While a handle is dragged the view shows its clearance, and the view's
/// description gives the handles' keyboard route.
#[test]
fn a_drag_shows_the_clearance_and_the_description_names_the_keyboard_route() {
    let (mut app, root) = pipe_on_geometry("volume-dimension");
    let ctx = context();
    let size = SIZES[0];
    app.select_volume();
    for _ in 0..3 {
        frame_at(&mut app, &ctx, size, vec![]);
    }
    let description = app.surface_description();
    assert!(
        description.contains("with a handle on each face"),
        "{description}"
    );
    assert!(description.contains("type the clearances"), "{description}");
    let from = app.volume_handle(Face::ZMax).unwrap();
    // Press and move, without releasing.
    frame_at(&mut app, &ctx, size, vec![egui::Event::PointerMoved(from)]);
    frame_at(
        &mut app,
        &ctx,
        size,
        vec![egui::Event::PointerButton {
            pos: from,
            button: PRIMARY,
            pressed: true,
            modifiers: NONE,
        }],
    );
    let mut out = None;
    for i in 1..=4 {
        out = Some(frame_at(
            &mut app,
            &ctx,
            size,
            vec![egui::Event::PointerMoved(
                from - egui::vec2(0., 10. * i as f32),
            )],
        ));
    }
    assert_eq!(app.volume_dragging(), Some(Face::ZMax));
    let texts = crate::stage_layout_tests::painted_texts(&out.unwrap());
    assert!(
        texts
            .iter()
            .any(|(t, _)| t.starts_with("Above (z-max): ") && t.ends_with(" H")),
        "{texts:?}"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// #169: Fit to model in the settings is one command with #17's clearances
/// (15 H downstream, 5 H elsewhere), which Undo reverses.
#[test]
fn fit_to_model_is_one_command_with_seventeens_clearances() {
    use fluidcraft::external_volume::{clearances, height};
    let (mut app, root) = pipe_on_geometry("volume-fit-17");
    let ctx = context();
    let size = SIZES[1];
    app.select_volume();
    let before = app.domain.setup.clone();
    act(
        &mut app,
        &ctx,
        size,
        "Fit to model",
        egui::accesskit::Action::Click,
        None,
    );
    assert_eq!(
        app.history.undo_names(),
        [super::commands::FIT_EXTERNAL_VOLUME]
    );
    let model = app.preview_bounds().unwrap();
    let h = height(&model);
    let got = clearances(&app.domain.setup.envelope(), &model);
    let want = [5., 15., 5., 5., 5., 5.].map(|n| n * h);
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() < 1e-9, "{got:?} {want:?}");
    }
    assert!(
        app.status
            .starts_with("External volume fitted to the model"),
        "{}",
        app.status
    );
    let fitted = app.domain.setup.clone();
    app.undo();
    assert_eq!(app.domain.setup, before);
    app.redo();
    assert_eq!(app.domain.setup, fitted);
    assert!(app.domain.enabled);
    let _ = std::fs::remove_dir_all(root);
}

/// #169: the External volume's settings are reached without a right-click:
/// the Ribbon's External volume button and Enter on its row open them.
#[test]
fn the_ribbon_and_its_row_open_the_settings_without_a_right_click() {
    use super::geometry_dialogs::GeometryDialog;
    for size in SIZES {
        let (mut app, root) = pipe_on_geometry("volume-routes");
        let ctx = context();
        // The Ribbon's button (the tree's row has the same name).
        let out = frame_at(&mut app, &ctx, size, vec![]);
        let tree = out.platform_output.accesskit_update.unwrap();
        let button = (tree.nodes.iter())
            .find(|(_, n)| {
                n.label() == Some("External volume")
                    && n.description()
                        .is_some_and(|d| d.contains("right-click Geometry"))
            })
            .map(|(id, _)| *id)
            .expect("the Ribbon's External volume");
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![egui::Event::AccessKitActionRequest(
                egui::accesskit::ActionRequest {
                    action: egui::accesskit::Action::Click,
                    target_tree: egui::accesskit::TreeId::ROOT,
                    target_node: button,
                    data: None,
                },
            )],
        );
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(
            app.geometry_dialog.map(|d| d.dialog),
            Some(GeometryDialog::ExternalVolume),
            "{size:?}: {}",
            app.status
        );
        assert!(app.volume_selected());
        app.geometry_dialog = None;
        app.geometry_tree.selected = None;
        assert!(crate::stage_layout_tests::tree_row_to(
            &mut app,
            &ctx,
            size,
            "External volume"
        ));
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![crate::stage_layout_tests::key(egui::Key::Enter, NONE)],
        );
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(
            app.geometry_dialog.map(|d| d.dialog),
            Some(GeometryDialog::ExternalVolume),
            "{size:?}: Enter on its row"
        );
        assert!(app.volume_selected());
        let _ = std::fs::remove_dir_all(root);
    }
}

/// #169: Solve warns, without blocking, of a side closer than #17 asks and
/// of a background cell larger than half the model's smallest extent,
/// naming both lengths in the study's unit; Mesh warns of the cell too.
#[test]
fn solve_warns_of_short_clearances_and_a_coarse_cell() {
    use super::output_bar::Kind;
    let (mut app, root) = pipe_on_geometry("volume-warnings");
    let model = app.preview_bounds().unwrap();
    fluidcraft::external_volume::fit(&mut app.domain.setup, &model);
    app.domain.setup.cell_size = fluidcraft::external_volume::smallest(&model) / 4.;
    assert!(
        app.volume_warnings().is_empty(),
        "{:?}",
        app.volume_warnings()
    );
    // The generated box's clearance: half the largest size, short of 15 H.
    app.domain.fit_generated(model);
    app.domain.setup.cell_size = fluidcraft::external_volume::smallest(&model);
    let warnings = app.volume_warnings();
    assert!(
        warnings.iter().any(|(w, stage)| *stage == GEOMETRY
            && w.starts_with("External volume: the downstream clearance (x-max) is ")
            && w.contains(" mm, less than the ")),
        "{warnings:?}"
    );
    let cell = warnings
        .iter()
        .find(|(_, stage)| *stage == MESH)
        .expect("cell warning");
    assert!(
        cell.0.starts_with("Mesh: the cell size (")
            && cell
                .0
                .contains(" mm) is larger than half the model's smallest extent ("),
        "{cell:?}"
    );
    app.output_started(Some(Operation::Solve));
    for (warning, stage) in &warnings {
        assert!(
            (app.output.messages.iter()).any(|m| m.kind == Kind::Warning
                && &m.text == warning
                && m.link == Some(Link::Stage(*stage))),
            "{warning}"
        );
    }
    assert!(
        !(app.solve_needs().iter())
            .any(|n| n.text.contains("clearance") || n.text.contains("cell size")),
        "warnings only, never a block"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// #169 review: a face's condition is edited from the view without a
/// right-click: a double-click on a face, or Enter in the focused view with
/// a face selected, opens that face's Boundary condition dialog; a single
/// click only selects. The hint and the description say so.
#[test]
fn a_double_click_or_enter_on_a_face_opens_its_boundary_condition() {
    use crate::boundary_conditions::Subject;
    use crate::stage_layout_tests::key;
    for size in SIZES {
        let ctx = context();
        let (mut app, root) = pipe_outside("volume-face-open");
        frame_at(&mut app, &ctx, size, vec![]);
        frame_at(&mut app, &ctx, size, vec![]);
        // A single click selects, and opens nothing.
        let at = volume_point(&app, Face::YMin);
        click_at(&mut app, &ctx, size, at, PRIMARY, NONE);
        assert_eq!(app.selected_face, Some(Face::YMin), "{size:?}");
        assert!(
            app.boundary_dialog.is_none(),
            "{size:?}: a click only selects"
        );
        // Enter in the view, focused by the click, opens it.
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
        frame_at(&mut app, &ctx, size, vec![]);
        let dialog = app.boundary_dialog.take().expect("Enter opens it");
        assert_eq!(dialog.subject, Subject::Face(Face::YMin), "{size:?}");
        for _ in 0..3 {
            frame_at(&mut app, &ctx, size, vec![]);
        }
        // A double-click on another face selects and opens it (in a new
        // context: the test clock stands still, so egui would count the
        // clicks so far and these two as a triple click).
        let ctx = context();
        frame_at(&mut app, &ctx, size, vec![]);
        frame_at(&mut app, &ctx, size, vec![]);
        let at = volume_point(&app, Face::ZMax);
        click_at(&mut app, &ctx, size, at, PRIMARY, NONE);
        click_at(&mut app, &ctx, size, at, PRIMARY, NONE);
        frame_at(&mut app, &ctx, size, vec![]);
        let dialog = app
            .boundary_dialog
            .as_ref()
            .expect("a double-click opens it");
        assert_eq!(dialog.subject, Subject::Face(Face::ZMax), "{size:?}");
        let _ = std::fs::remove_dir_all(root);
    }
    let (app, root) = pipe_outside("volume-face-open-words");
    let description = app.surface_description();
    assert!(
        description.contains(
            "Double-click a face, or press Enter with one selected, to open its Boundary condition"
        ),
        "{description}"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// The selected box's settings beside the view: the box is framed clear of
/// the view compass and of the model's dimensions text, at both sizes and
/// whichever way the view is orbited (#169 review).
#[test]
fn with_its_settings_open_the_box_keeps_clear_of_the_compass_and_the_dimensions() {
    use crate::stage_layout_tests::painted_texts;
    let views = [
        (0.65, 0.45, 0.),
        (0., 0., 0.),
        (1.2, -0.6, 0.),
        (2.4, 1.2, 0.),
        (0.785, 0.62, 0.),
        (3.93, -0.62, 0.),
        // Rolled (#258).
        (0.65, 0.45, 0.8),
        (2.4, 1.2, -1.6),
    ];
    for size in SIZES {
        let (mut app, root) = pipe_on_geometry("volume-clear-compass");
        let ctx = context();
        app.select_volume();
        for (yaw, pitch, roll) in views {
            app.fit();
            (app.yaw, app.pitch, app.roll) = (yaw, pitch, roll);
            frame_at(&mut app, &ctx, size, vec![egui::Event::PointerGone]);
            let out = frame_at(&mut app, &ctx, size, vec![egui::Event::PointerGone]);
            let texts = painted_texts(&out);
            let cache = app.volume_cache.as_ref().expect("the box is drawn");
            let view = cache.rect;
            let dimensions = (texts.iter())
                .find(|(t, _)| t.starts_with("Dimensions:"))
                .map(|(_, r)| *r)
                .unwrap_or_else(|| panic!("{size:?}: no dimensions text"));
            // The compass's own corner: its circle and its Home chip.
            for (what, area) in [
                ("the compass", crate::compass_rect(view)),
                ("the dimensions", dimensions),
            ] {
                let mut y = area.top();
                while y <= area.bottom() {
                    let mut x = area.left();
                    while x <= area.right() {
                        let at = egui::pos2(x, y);
                        let covered =
                            what == "the dimensions" || crate::compass_distance(view, at) <= 0.;
                        assert!(
                            !covered || cache.face_at(at).is_none(),
                            "{size:?} yaw {yaw} pitch {pitch} roll {roll}: the box under {what} at {at:?}"
                        );
                        x += 2.;
                    }
                    y += 2.;
                }
            }
        }
        let _ = std::fs::remove_dir_all(root);
    }
}

/// #258: rolling the view turns the External volume at once, on Boundary
/// conditions and as the outline on Geometry.
#[test]
fn the_box_rolls_with_the_view() {
    for size in SIZES {
        let (mut app, root) = pipe_on_geometry("volume-roll");
        let ctx = context();
        for stage in [GEOMETRY, BOUNDARY_CONDITIONS] {
            app.navigate(Route::Setup(stage));
            let mut edge = |roll: f32| {
                app.roll = f64::from(roll);
                for _ in 0..3 {
                    frame_at(&mut app, &ctx, size, vec![egui::Event::PointerGone]);
                }
                let envelope = app.domain.setup.envelope();
                let cache = app.volume_cache.as_ref().expect("the box is drawn");
                cache.to_screen(envelope.max) - cache.to_screen(envelope.min)
            };
            let level = edge(0.0);
            let turned = egui::emath::Rot2::from_angle(0.9) * level;
            assert!((edge(0.9) - turned).length() < 0.1, "{size:?} {stage}");
        }
        let _ = std::fs::remove_dir_all(root);
    }
}

/// #169 review: the selected box shows its clearances as dimensions, not
/// only while a handle is dragged: at least upstream, downstream and one
/// side, labels clear of each other and of the compass, at both sizes.
#[test]
fn the_selected_box_shows_its_clearances_as_dimensions() {
    use crate::stage_layout_tests::painted_texts;
    for size in SIZES {
        let (mut app, root) = pipe_on_geometry("volume-dimensions");
        let ctx = context();
        frame_at(&mut app, &ctx, size, vec![egui::Event::PointerGone]);
        let out = frame_at(&mut app, &ctx, size, vec![egui::Event::PointerGone]);
        let unselected = painted_texts(&out);
        assert!(
            !unselected.iter().any(|(t, _)| t.starts_with("Upstream ")),
            "{size:?}: only once selected"
        );
        app.select_volume();
        for _ in 0..3 {
            frame_at(&mut app, &ctx, size, vec![egui::Event::PointerGone]);
        }
        let out = frame_at(&mut app, &ctx, size, vec![egui::Event::PointerGone]);
        let texts = painted_texts(&out);
        let labels: Vec<&(String, Rect)> = (texts.iter())
            .filter(|(t, _)| {
                ["Upstream ", "Downstream ", "Side ", "Above ", "Below "]
                    .iter()
                    .any(|p| t.starts_with(p))
                    && t.ends_with(" mm")
            })
            .collect();
        for role in ["Upstream ", "Downstream ", "Side "] {
            assert!(
                labels.iter().any(|(t, _)| t.starts_with(role)),
                "{size:?}: no {role}: {labels:?}"
            );
        }
        // All six, or the three: upstream, downstream and the side facing
        // the viewer (#169 review).
        assert!(
            labels.len() == 6 || labels.len() == 3,
            "{size:?}: {labels:?}"
        );
        if labels.len() == 3 {
            let cache = app.volume_cache.as_ref().unwrap();
            let facing = [Face::YMin, Face::YMax]
                .into_iter()
                .max_by(|a, b| {
                    let dot = |f: &Face| -> f64 {
                        (0..3).map(|i| f.outward()[i] * cache.camera.back[i]).sum()
                    };
                    dot(a).total_cmp(&dot(b))
                })
                .unwrap();
            let model = app.preview_bounds().unwrap();
            let want = format!(
                "Side {}",
                crate::domain_editor::length_text(
                    app.domain.clearance_unit(),
                    fluidcraft::external_volume::clearance(
                        &app.domain.setup.envelope(),
                        &model,
                        facing
                    )
                )
            );
            assert!(
                labels.iter().any(|(t, _)| *t == want),
                "{size:?}: {labels:?} not {want}"
            );
        }
        // Clear of the handles' hit areas.
        for (face, at) in app.volume_handles_drawn() {
            for (text, rect) in &labels {
                assert!(
                    rect.clamp(at).distance(at) > crate::drag_handle::HANDLE_REACH,
                    "{size:?}: {text} over {face:?}'s handle"
                );
            }
        }
        let view = app.volume_cache.as_ref().unwrap().rect;

        for (i, (text, rect)) in labels.iter().enumerate() {
            assert!(
                view.contains_rect(*rect),
                "{size:?}: {text} outside the view"
            );
            assert!(
                crate::clear_of_compass(view, *rect),
                "{size:?}: {text} under the compass"
            );
            for (other, its) in &labels[i + 1..] {
                assert!(!rect.intersects(*its), "{size:?}: {text} over {other}");
            }
        }
        let _ = std::fs::remove_dir_all(root);
    }
}

/// #169 review, adapted to #29: the Mesh sizes dialog's Cell size, for
/// External flow, is applied as its own Edit mesh sizes command that makes
/// the box explicit; Undo puts back the generated box, Redo the edit.
/// (The Mesh settings panel that typed it in place is gone; #28.)
#[test]
fn the_mesh_dialog_cell_size_makes_the_box_explicit() {
    let (mut app, root) = pipe_outside("volume-mesh-cell");
    app.legacy_box_pending = false;
    assert!(app.domain.generated());
    let before = app.domain.setup.clone();
    app.open_mesh_dialog(None);
    if let Some(dialog) = app.mesh_dialog.as_mut() {
        dialog.draft.cell_size = 0.002;
    }
    let dialog = app.mesh_dialog.clone().unwrap();
    assert!(app.apply_mesh_dialog(&dialog), "{}", app.status);
    assert_eq!(app.history.undo_names(), [super::commands::EDIT_MESH_SIZES]);
    assert!(app.domain.enabled);
    assert!((app.domain.setup.cell_size - 0.002).abs() < 1e-12);
    let after = app.domain.setup.clone();
    app.undo();
    assert!(app.domain.generated());
    assert_eq!(app.domain.setup, before);
    app.redo();
    assert!(app.domain.enabled);
    assert_eq!(app.domain.setup, after);
    let _ = std::fs::remove_dir_all(root);
}

/// #169 review: a box saved without its size is settled only while the
/// document loads: once the model's size is known it becomes explicit, but
/// not after a command has been made since, nor after Undo puts back a
/// generated box.
#[test]
fn a_saved_generated_box_is_settled_only_while_the_document_loads() {
    let (mut app, root) = pipe_outside("volume-legacy-window");
    let model = app.preview_bounds().unwrap();
    // Loading: settled once the size is known.
    app.legacy_box_pending = true;
    app.settle_legacy_box();
    assert!(app.domain.enabled && !app.legacy_box_pending);
    assert_eq!(
        app.domain.setup.envelope(),
        fluidcraft::meshing::generated_box(&model)
    );
    // A command made before the size was known ends the loading.
    app.domain.enabled = false;
    app.legacy_box_pending = true;
    assert!(app.execute(
        super::commands::EDIT_SOLVE_SETTINGS,
        super::commands::Change::Ranks(5)
    ));
    let before = app.domain.setup.clone();
    app.settle_legacy_box();
    assert!(app.domain.generated(), "not settled after a command");
    assert_eq!(app.domain.setup, before);
    // Undo back to a generated box does not settle it again.
    app.fit_volume();
    assert!(app.domain.enabled);
    app.undo();
    assert!(app.domain.generated());
    app.settle_legacy_box();
    assert!(app.domain.generated(), "Undo's box stays as it was");
    assert_eq!(app.domain.setup, before);
    let _ = std::fs::remove_dir_all(root);
}

/// #169 review: with its settings open beside the view, the selected box
/// has room at 900×600 as at 1280×800: at least 150 px across on its widest
/// screen axis in the default orbit, and its handles' hit areas never
/// overlap, whichever way the view is orbited.
#[test]
fn the_selected_box_has_room_and_its_handles_never_overlap() {
    let orbits = [
        (0.65, 0.45),
        (0., 0.),
        (1.2, -0.6),
        (2.4, 1.2),
        (3.93, -0.62),
        (0.785, 0.62),
        (1.57, 0.3),
    ];
    for size in SIZES {
        let (mut app, root) = pipe_on_geometry("volume-room");
        let ctx = context();
        app.select_volume();
        for (yaw, pitch) in orbits {
            app.fit();
            (app.yaw, app.pitch) = (yaw, pitch);
            frame_at(&mut app, &ctx, size, vec![egui::Event::PointerGone]);
            let out = frame_at(&mut app, &ctx, size, vec![egui::Event::PointerGone]);
            assert!(
                node_id(out, "Downstream (x-max) [mm]").is_some(),
                "{size:?}: its settings are open beside the view"
            );
            let cache = app.volume_cache.as_ref().expect("the box is drawn");
            if (yaw, pitch) == (0.65, 0.45) {
                let envelope = app.domain.setup.envelope();
                let corners: Vec<egui::Pos2> = (0..8)
                    .map(|i| {
                        let p = std::array::from_fn(|axis| {
                            if i >> axis & 1 == 0 {
                                envelope.min[axis]
                            } else {
                                envelope.max[axis]
                            }
                        });
                        cache.to_screen(p)
                    })
                    .collect();
                let span = egui::Rect::from_points(&corners);
                let widest = span.width().max(span.height());
                assert!(widest >= 150., "{size:?}: the box is {widest} px across");
            }
            let handles = app.volume_handles_drawn();
            assert!(handles.len() >= 4, "{size:?} {yaw} {pitch}: {handles:?}");
            for (i, (face, at)) in handles.iter().enumerate() {
                for (other, its) in &handles[i + 1..] {
                    assert!(
                        at.distance(*its) > 2. * crate::drag_handle::HANDLE_REACH,
                        "{size:?} yaw {yaw} pitch {pitch}: {face:?} and {other:?} overlap"
                    );
                }
            }
        }
        let _ = std::fs::remove_dir_all(root);
    }
}

/// #169 review: the dragged face's label (the longest) is placed clear of
/// the view compass and inside the view, at both sizes, for a face whose
/// handle drags toward the compass.
#[test]
fn a_dragged_face_label_keeps_clear_of_the_compass() {
    use crate::stage_layout_tests::painted_texts;
    for size in SIZES {
        let (mut app, root) = pipe_on_geometry("volume-drag-label");
        let ctx = context();
        app.select_volume();
        for _ in 0..3 {
            frame_at(&mut app, &ctx, size, vec![]);
        }
        let from = app.volume_handle(Face::XMax).unwrap();
        let away = from - app.volume_handle(Face::XMin).unwrap();
        frame_at(&mut app, &ctx, size, vec![egui::Event::PointerMoved(from)]);
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![egui::Event::PointerButton {
                pos: from,
                button: PRIMARY,
                pressed: true,
                modifiers: NONE,
            }],
        );
        let mut out = None;
        for i in 1..=6 {
            out = Some(frame_at(
                &mut app,
                &ctx,
                size,
                vec![egui::Event::PointerMoved(
                    from + away.normalized() * 10. * i as f32,
                )],
            ));
        }
        assert_eq!(app.volume_dragging(), Some(Face::XMax), "{size:?}");
        let texts = painted_texts(&out.unwrap());
        let (_, rect) = (texts.iter())
            .find(|(t, _)| t.starts_with("Downstream (x-max): "))
            .unwrap_or_else(|| panic!("{size:?}: {texts:?}"));
        let view = app.volume_cache.as_ref().unwrap().rect;
        assert!(view.contains_rect(*rect), "{size:?}: {rect:?}");
        assert!(
            crate::clear_of_compass(view, *rect),
            "{size:?}: under the compass"
        );
        let _ = std::fs::remove_dir_all(root);
    }
}

/// The plate of #169 and #192 (4 × 80 × 120 mm) in a new External flow
/// study on `stage`, its External volume fitted as its import left it.
fn plate_on(stage: usize, name: &str) -> (Workspace, tempfile::TempDir) {
    let tmp = crate::test_dirs::tempdir().unwrap();
    let app = crate::screenshot_scenes::plate_study(tmp.path(), stage, name);
    (app, tmp)
}

/// #192: Fit on the plate coarsens the background within the cell cap and
/// adds a refinement region around the plate with cells of half its 4 mm
/// thickness, in the same command: Undo removes both, Redo puts both back,
/// and the cell size warning stops.
#[test]
fn fit_adds_a_refinement_region_near_the_plate_in_the_same_command() {
    use fluidcraft::external_volume::{cell_near_model, FIT_REGION};
    let (mut app, _tmp) = plate_on(GEOMETRY, "fit-192");
    let model = app.preview_bounds().unwrap();
    // As #169's Fit left it: the background as fine as the cap allows,
    // and no region.
    app.domain.setup.refinement_regions.clear();
    app.domain.setup.cell_size = 0.021;
    assert!(app.volume_warnings().iter().any(|(_, s)| *s == MESH));
    let before = app.domain.setup.clone();
    let ctx = context();
    app.select_volume();
    act(
        &mut app,
        &ctx,
        SIZES[0],
        "Fit to model",
        egui::accesskit::Action::Click,
        None,
    );
    assert_eq!(
        app.history.undo_names(),
        [super::commands::FIT_EXTERNAL_VOLUME]
    );
    let names: Vec<_> = (app.domain.setup.refinement_regions.iter())
        .map(|r| r.name().to_owned())
        .collect();
    assert_eq!(names, [FIT_REGION]);
    let near = cell_near_model(&app.domain.setup, &model);
    assert!((near - 0.002).abs() < 1e-9, "{near}");
    assert_eq!(
        fluidcraft::external_volume::cell_too_coarse(near, &model),
        None
    );
    assert!(
        fluidcraft::domain::cell_count(&app.domain.setup.envelope(), app.domain.setup.cell_size)
            <= fluidcraft::domain::CELL_CAP
    );
    assert!(
        !app.volume_warnings().iter().any(|(_, s)| *s == MESH),
        "{:?}",
        app.volume_warnings()
    );
    assert!(
        app.status
            .contains("a refinement region near the model with cells of 2 mm"),
        "{}",
        app.status
    );
    let fitted = app.domain.setup.clone();
    app.undo();
    assert_eq!(app.domain.setup, before);
    app.redo();
    assert_eq!(app.domain.setup, fitted);
}

/// The texts of the accessibility tree: labels and values, so text
/// scrolled out of the settings is found too.
fn tree_texts(out: egui::FullOutput) -> Vec<String> {
    let tree = out.platform_output.accesskit_update.unwrap();
    (tree.nodes.iter())
        .filter_map(|(_, n)| n.value().or(n.label()).map(str::to_owned))
        .collect()
}

/// The check box `label`'s state in `out`, if there is one.
fn check_box(out: egui::FullOutput, label: &str) -> Option<bool> {
    let tree = out.platform_output.accesskit_update.unwrap();
    (tree.nodes.iter())
        .find(|(_, n)| n.role() == Role::CheckBox && n.label() == Some(label))
        .map(|(_, n)| n.toggled() == Some(egui::accesskit::Toggled::True))
}

/// #192 (owner): the External volume's settings have Refine near the model,
/// checked, with Fit's region listed under it (size, level, cells and
/// estimate). Unchecking it is one command, Don't refine near the model:
/// the region stays in the setup, listed as not used, the case is written
/// without it, and the cell size warning is back, in the settings too;
/// checking it again is Refine near the model and puts the same setup
/// back. Undo and Redo reverse and repeat each.
#[test]
fn refine_near_model_is_a_check_box_and_each_toggle_a_command() {
    use super::commands::{DONT_REFINE_NEAR_MODEL, REFINE_NEAR_MODEL};
    for size in SIZES {
        let (mut app, _tmp) = plate_on(GEOMETRY, "refine-near-model");
        let ctx = context();
        app.select_volume();
        frame_at(&mut app, &ctx, size, vec![]);
        let out = frame_at(&mut app, &ctx, size, vec![]);
        let texts = tree_texts(out.clone());
        assert_eq!(check_box(out, REFINE_NEAR_MODEL), Some(true), "{size:?}");
        let listed = "Refinement region near the model: 68 mm × 144 mm × 184 mm, level 4 (cells of 2 mm), about 225,000 cells";
        assert!(
            texts.iter().any(|t| t.starts_with(listed)),
            "{size:?}: {texts:?}"
        );
        let on = app.domain.setup.clone();
        act(
            &mut app,
            &ctx,
            size,
            REFINE_NEAR_MODEL,
            egui::accesskit::Action::Click,
            None,
        );
        assert_eq!(
            app.history.undo_names(),
            [DONT_REFINE_NEAR_MODEL],
            "{size:?}"
        );
        assert!(!app.domain.setup.refine_near_model);
        assert_eq!(app.domain.setup.refinement_regions, on.refinement_regions);
        let warning = (app.volume_warnings().into_iter())
            .find(|(_, s)| *s == MESH)
            .expect("the cell warning is back")
            .0;
        let out = frame_at(&mut app, &ctx, size, vec![]);
        let texts = tree_texts(out.clone());
        assert_eq!(check_box(out, REFINE_NEAR_MODEL), Some(false), "{size:?}");
        let unused = "Refinement region near the model, not used: 68 mm × 144 mm × 184 mm";
        assert!(
            texts.iter().any(|t| t.starts_with(unused)),
            "{size:?}: {texts:?}"
        );
        assert!(texts.contains(&warning), "{size:?}: {texts:?}");
        let off = app.domain.setup.clone();
        app.undo();
        assert_eq!(app.domain.setup, on);
        app.redo();
        assert_eq!(app.domain.setup, off);
        act(
            &mut app,
            &ctx,
            size,
            REFINE_NEAR_MODEL,
            egui::accesskit::Action::Click,
            None,
        );
        assert_eq!(
            app.history.undo_names(),
            [DONT_REFINE_NEAR_MODEL, REFINE_NEAR_MODEL],
            "{size:?}"
        );
        assert_eq!(app.domain.setup, on);
        assert!(!app.volume_warnings().iter().any(|(_, s)| *s == MESH));
        app.undo();
        assert_eq!(app.domain.setup, off);
        app.redo();
        assert_eq!(app.domain.setup, on);
    }
}

/// #192 (owner): with Refine near the model off, Fit to model neither
/// adds nor changes the region; checked again after that Fit, the region
/// is the one Fit gives the box.
#[test]
fn fit_leaves_the_region_alone_while_refine_near_model_is_off() {
    let (mut app, _tmp) = plate_on(GEOMETRY, "fit-while-off");
    let on = app.domain.setup.clone();
    app.select_volume();
    assert!(app.set_refine_near_model(false));
    app.history.clear();
    app.fit_volume();
    assert_eq!(app.domain.setup.refinement_regions, on.refinement_regions);
    assert!((app.domain.setup.cell_size - 0.021).abs() < 1e-12);
    // The region kept unused is not named in Fit's status; the warning is.
    assert!(
        !app.status.contains("refinement region near the model"),
        "{}",
        app.status
    );
    assert!(app.status.contains("Mesh: the cell size"), "{}", app.status);
    assert!(app.set_refine_near_model(true));
    assert_eq!(app.domain.setup, on);
}

/// #192: Refine near the model is reached with Tab and read with its name
/// and state.
#[test]
fn refine_near_model_is_a_tab_stop_with_its_state() {
    use super::commands::REFINE_NEAR_MODEL;
    let (mut app, _tmp) = plate_on(GEOMETRY, "refine-near-model-tab");
    let ctx = context();
    let size = SIZES[0];
    app.select_volume();
    // The next Tab stop after Fit to model.
    act(
        &mut app,
        &ctx,
        size,
        "Fit to model",
        egui::accesskit::Action::Focus,
        None,
    );
    let tab = crate::stage_layout_tests::key(egui::Key::Tab, NONE);
    frame_at(&mut app, &ctx, size, vec![tab]);
    let out = frame_at(&mut app, &ctx, size, vec![]);
    assert_eq!(
        crate::stage_layout_tests::focus_label(out.clone()).as_deref(),
        Some(REFINE_NEAR_MODEL)
    );
    assert_eq!(check_box(out, REFINE_NEAR_MODEL), Some(true));
    app.history.clear();
    // Space toggles it, as one command.
    frame_at(
        &mut app,
        &ctx,
        size,
        vec![crate::stage_layout_tests::key(egui::Key::Space, NONE)],
    );
    frame_at(&mut app, &ctx, size, vec![]);
    assert!(!app.domain.setup.refine_near_model);
    assert_eq!(
        app.history.undo_names(),
        [super::commands::DONT_REFINE_NEAR_MODEL]
    );
}

/// #192: when Fit to model adds the region, its row is scrolled into view,
/// also at 900 × 600 where the settings scroll.
#[test]
fn fit_shows_the_region_it_added() {
    let (mut app, _tmp) = plate_on(GEOMETRY, "fit-region-shown");
    app.domain.setup.refinement_regions.clear();
    app.domain.setup.cell_size = 0.021;
    let ctx = context();
    let size = egui::vec2(900., 600.);
    app.select_volume();
    act(
        &mut app,
        &ctx,
        size,
        "Fit to model",
        egui::accesskit::Action::Click,
        None,
    );
    let mut shown = false;
    for _ in 0..30 {
        let out = frame_at(&mut app, &ctx, size, vec![]);
        let ppp = f64::from(out.pixels_per_point);
        let tree = out.platform_output.accesskit_update.unwrap();
        let bounds = (tree.nodes.iter())
            .find(|(_, n)| n.label() == Some(super::commands::REFINE_NEAR_MODEL))
            .and_then(|(_, n)| n.bounds())
            .expect("its check box");
        shown = bounds.y1 / ppp <= 600. && bounds.y0 >= 0.;
        if shown {
            break;
        }
    }
    assert!(shown, "{}", app.status);
}

/// #192: a 2 × 200 × 300 mm sheet can't be resolved within the mesher's
/// cell limit: Fit refines near it as far as the limit allows, and its
/// status, the Mesh settings and Solve's warning say the sheet's thickness
/// can't be resolved, naming the thickness, the cell it needs and the
/// finest cell the mesher can make near it (#224).
#[test]
fn fit_says_when_the_meshers_limit_keeps_the_cells_coarse() {
    let tmp = crate::test_dirs::tempdir().unwrap();
    let mut app =
        crate::screenshot_scenes::box_study(tmp.path(), GEOMETRY, "fit-sheet", [2., 200., 300.]);
    app.select_volume();
    app.fit_volume();
    let said = "the model's thinnest part is 2 mm thick and needs cells of 1 mm or finer to be resolved, but within the mesher's 500,000-cell limit it can make only cells of 8 mm near it";
    assert!(app.status.contains(said), "{}", app.status);
    let warnings = app.volume_warnings();
    let (warning, stage) = (warnings.iter())
        .find(|(_, s)| *s == MESH)
        .expect("the cell warning");
    assert_eq!(*stage, MESH);
    assert!(warning.contains(said), "{warning}");
    // The plate is resolved: no warning.
    let (mut plate, _tmp) = plate_on(GEOMETRY, "fit-plate-limit");
    plate.select_volume();
    plate.fit_volume();
    assert!(
        !plate.status.contains("can't be resolved"),
        "{}",
        plate.status
    );
    assert!(plate.volume_warnings().is_empty());
}

/// #190: `fluidcraft new --domain '{"fit":true}'` is the app's Fit to
/// model. The plate through Fit to model and the window's case creation,
/// and the same STL through the command line, give the same mesh
/// dictionaries, byte for byte, and the same recorded setup.
#[test]
fn the_command_lines_fit_writes_the_apps_case() {
    use clap::Parser;
    let (mut app, tmp) = plate_on(GEOMETRY, "cli-fit-190");
    // The import fitted it already; Fit to model again changes nothing.
    app.select_volume();
    app.fit_volume();
    assert!(
        app.status.starts_with("External volume fitted"),
        "{}",
        app.status
    );
    let window = tmp.path().join("window");
    app.case = window.to_string_lossy().into_owned();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime
        .block_on(fluidcraft::cli::run(fluidcraft::cli::Args {
            command: app.create_command(),
        }))
        .unwrap();
    let cli = tmp.path().join("cli");
    let args = fluidcraft::cli::Args::try_parse_from([
        "fluidcraft",
        "new",
        &cli.display().to_string(),
        "--geometry",
        &app.geometry,
        "--scale",
        "0.001",
        "--domain",
        r#"{"fit":true}"#,
    ])
    .unwrap();
    runtime.block_on(fluidcraft::cli::run(args)).unwrap();
    for file in [
        "system/blockMeshDict",
        "system/snappyHexMeshDict",
        "fluidcraft-domain.json",
    ] {
        let read = |case: &std::path::Path| std::fs::read_to_string(case.join(file)).unwrap();
        assert_eq!(read(&cli), read(&window), "{file}");
    }
    // The plate's #192 region is there: Fit's, not a copy of it.
    let snappy = std::fs::read_to_string(cli.join("system/snappyHexMeshDict")).unwrap();
    assert!(snappy.contains("region_near_model"), "{snappy}");
}

/// #198: after Fit to model, each clearance typed in turn below half of
/// Fit's (Fit puts the mesher's seed point halfway into the clearance)
/// leaves the setup valid, as do Undo and Redo of it; the settings show no
/// field for the point.
#[test]
fn a_clearance_typed_below_half_of_fits_keeps_the_setup_valid() {
    use fluidcraft::external_volume::{clearance, downstream, role};
    let ctx = context();
    let size = SIZES[1];
    let (mut app, root) = pipe_on_geometry("volume-seed-typed");
    app.select_volume();
    assert!(app.fit_volume());
    let model = app.preview_bounds().unwrap();
    frame_at(&mut app, &ctx, size, vec![]);
    let out = frame_at(&mut app, &ctx, size, vec![]);
    let tree = out.platform_output.accesskit_update.unwrap();
    assert!(
        !(tree.nodes.iter()).any(|(_, n)| [n.label(), n.value()]
            .into_iter()
            .flatten()
            .any(|t| t.contains("fluid point"))),
        "no field for the seed point"
    );
    let fitted = app.domain.setup.clone();
    for face in Face::ALL {
        let fit = clearance(&fitted.envelope(), &model, face);
        let down = downstream(&fitted.faces);
        let label = format!("{} ({}) [mm]", role(face, down).name(), face.key());
        let typed_mm = (0.4 * fit * 1000.).round();
        act(
            &mut app,
            &ctx,
            size,
            &label,
            egui::accesskit::Action::SetValue,
            Some(egui::accesskit::ActionData::NumericValue(typed_mm)),
        );
        let typed = app.domain.setup.clone();
        let now = clearance(&typed.envelope(), &model, face);
        assert!(now < 0.5 * fit, "{label}: {now} m of {fit} m");
        let valid = |app: &Workspace, when: &str| {
            if let Err(e) = app.domain.setup.validate(Some(model)) {
                panic!("{label}, {when}: {e}");
            }
        };
        valid(&app, "typed");
        app.undo();
        assert_eq!(app.domain.setup, fitted, "{label}: Undo");
        valid(&app, "Undo");
        app.redo();
        assert_eq!(app.domain.setup, typed, "{label}: Redo");
        valid(&app, "Redo");
        app.undo();
    }
    let _ = std::fs::remove_dir_all(root);
}

/// #198: the same with the face handles: after Fit to model, each handle
/// drawn and not seen edge-on (z-min and at least two more), dragged in
/// past half of Fit's clearance, leaves the setup valid, as do Undo and
/// Redo of the Move External volume face.
#[test]
fn a_handle_dragged_in_past_the_seed_point_keeps_the_setup_valid() {
    use fluidcraft::external_volume::clearance;
    let ctx = context();
    let size = SIZES[0];
    let (mut app, root) = pipe_on_geometry("volume-seed-drag");
    app.select_volume();
    assert!(app.fit_volume());
    let model = app.preview_bounds().unwrap();
    let fitted = app.domain.setup.clone();
    let mut dragged = Vec::new();
    for face in Face::ALL {
        for _ in 0..3 {
            frame_at(&mut app, &ctx, size, vec![]);
        }
        if app.volume_handle(face).is_none() {
            continue;
        }
        // Drags of four fifths of the way to the model's face, as seen on
        // screen, until the clearance is below half of Fit's (a face seen
        // at a slant may need more than one); each one is valid.
        let fit = clearance(&fitted.envelope(), &model, face);
        let mut drags = 0;
        let mut before = fitted.clone();
        while clearance(&app.domain.setup.envelope(), &model, face) >= 0.5 * fit {
            assert!(drags < 4, "{face:?}: {}", app.status);
            for _ in 0..3 {
                frame_at(&mut app, &ctx, size, vec![]);
            }
            let from = app.volume_handle(face).expect("still drawn");
            let cache = app.volume_cache.as_ref().unwrap();
            let bounds = app.domain.setup.envelope();
            let mut centre: [f64; 3] =
                std::array::from_fn(|i| (bounds.min[i] + bounds.max[i]) * 0.5);
            let axis = face.axis();
            centre[axis] += face.outward()[axis] * bounds.max_extent();
            let along = (cache.to_screen(centre) - from).normalized();
            let mut on_model = model.center();
            on_model[axis] = face.coordinate(&model);
            let to_model = (cache.to_screen(on_model) - from).dot(along);
            if drags == 0 && to_model.abs() < 40. {
                // Seen nearly edge-on: too short a drag to test here.
                break;
            }
            before = app.domain.setup.clone();
            drag_handle(&mut app, &ctx, size, face, 0.8 * to_model);
            drags += 1;
            assert_eq!(
                app.history.undo_names().last(),
                Some(&super::commands::MOVE_VOLUME_FACE),
                "{face:?}: {}",
                app.status
            );
            if let Err(e) = app.domain.setup.validate(Some(model)) {
                panic!("{face:?}, drag {drags}: {e}");
            }
        }
        if drags == 0 {
            continue;
        }
        let moved = app.domain.setup.clone();
        app.undo();
        assert_eq!(app.domain.setup, before, "{face:?}: Undo");
        app.domain.setup.validate(Some(model)).unwrap();
        app.redo();
        assert_eq!(app.domain.setup, moved, "{face:?}: Redo");
        app.domain.setup.validate(Some(model)).unwrap();
        for _ in 1..drags {
            app.undo();
        }
        app.undo();
        assert_eq!(app.domain.setup, fitted, "{face:?}: back to Fit's box");
        dragged.push(face);
    }
    assert!(dragged.contains(&Face::ZMin), "dragged {dragged:?}");
    assert!(dragged.len() >= 3, "dragged {dragged:?}");
    let _ = std::fs::remove_dir_all(root);
}

/// #198: opening a document, a seed point saved outside its box or inside
/// the model's bounds is placed again once the model's size is known; one
/// that fits is kept exactly, so the case files stay as they were.
#[test]
fn opening_a_document_places_a_bad_seed_point_and_keeps_a_good_one() {
    let (mut app, root) = pipe_on_geometry("volume-seed-open");
    let model = app.preview_bounds().unwrap();
    app.domain.fit_around(model);
    let good = app.domain.setup.fluid_point;
    let centre = model.center();
    for (point, kept) in [
        (good, true),
        (
            [good[0], good[1], app.domain.setup.envelope_min[2] - 0.01],
            false,
        ),
        (centre, false),
    ] {
        // Saved and read again as a document's setup is, then settled as
        // a document loads.
        let mut setup = app.domain.metadata_value();
        setup["fluid_point"] = serde_json::json!(point);
        let saved = serde_json::json!({"domain_enabled": true, "domain_setup": setup});
        app.domain = super::domain_editor::Editor::from_metadata(&saved).unwrap();
        assert_eq!(app.domain.setup.fluid_point, point, "read as saved");
        app.legacy_box_pending = true;
        app.settle_legacy_box();
        assert!(!app.legacy_box_pending);
        assert_eq!(app.domain.setup.fluid_point == point, kept, "{point:?}");
        app.domain.setup.validate(Some(model)).unwrap();
        assert!(app.history.undo_names().is_empty(), "not a command");
    }
    let _ = std::fs::remove_dir_all(root);
}

/// An ASCII STL of the box `min`…`max` (in the file's own unit).
fn cube_stl(min: [f64; 3], max: [f64; 3]) -> String {
    let c = |i: usize| {
        [
            if i & 1 == 0 { min[0] } else { max[0] },
            if i & 2 == 0 { min[1] } else { max[1] },
            if i & 4 == 0 { min[2] } else { max[2] },
        ]
    };
    let quads: [[usize; 4]; 6] = [
        [0, 4, 6, 2],
        [1, 3, 7, 5],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 2, 3, 1],
        [4, 5, 7, 6],
    ];
    let mut text = String::from("solid cover\n");
    for q in quads {
        for tri in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
            text.push_str("facet normal 0 0 0\nouter loop\n");
            for v in tri.map(c) {
                text.push_str(&format!("vertex {} {} {}\n", v[0], v[1], v[2]));
            }
            text.push_str("endloop\nendfacet\n");
        }
    }
    text.push_str("endsolid cover\n");
    text
}

/// Whether `point` is within `bounds` on every axis.
fn within(point: [f64; 3], bounds: &fluidcraft::meshing::BoundingBox) -> bool {
    (0..3).all(|i| point[i] >= bounds.min[i] && point[i] <= bounds.max[i])
}

/// A STEP pipe in External flow on Geometry whose model file outlives the
/// preview's snapshot, as a user's file does: the tests below read the
/// model again (#198).
fn seed_pipe_on_geometry(name: &str) -> (Workspace, tempfile::TempDir) {
    let (mut app, dir) = step_model(name);
    app.domain.set_internal(false);
    app.domain.enabled = false;
    app.home_page = false;
    app.navigate(Route::Setup(GEOMETRY));
    // Opened as a document is: its box settled as it loads.
    app.legacy_box_pending = true;
    app.settle_legacy_box();
    assert!(app.domain.enabled);
    app.history.clear();
    (app, dir)
}

/// #198: Import geometry of a model over the box's seed point (the box kept
/// as it was) places the point again, as part of the import: Undo puts back
/// the model and the point, Redo the new ones.
#[test]
fn a_new_model_over_the_seed_point_moves_it_with_the_import() {
    let (mut app, dir) = seed_pipe_on_geometry("volume-seed-import");
    let root = dir.path();
    let pipe = app.preview_bounds().unwrap();
    app.domain.fit_around(pipe);
    app.history.clear();
    let before = app.domain.setup.clone();
    let point = before.fluid_point;
    // A 20 mm cube round the point, in millimetres.
    let stl = root.join("cover.stl");
    let mm = point.map(|v| v * 1000.);
    std::fs::write(&stl, cube_stl(mm.map(|v| v - 10.), mm.map(|v| v + 10.))).unwrap();
    app.import_model_command(stl.to_string_lossy().into_owned(), Some(0.001));
    let ctx = context();
    for _ in 0..3 {
        crate::home::tests::drain(&mut app);
        frame_at(&mut app, &ctx, SIZES[0], vec![]);
    }
    crate::home::tests::drain(&mut app);
    assert!(app.preview_ready(), "cover: {} {}", app.status, app.detail);
    let cover = app.preview_bounds().unwrap();
    assert!(within(point, &cover), "{cover:?} covers {point:?}");
    assert_eq!(
        app.domain.setup.envelope(),
        before.envelope(),
        "the box kept"
    );
    let after = app.domain.setup.clone();
    assert!(!within(after.fluid_point, &cover));
    after.validate(Some(cover)).unwrap();
    app.undo();
    crate::home::tests::drain(&mut app);
    assert_eq!(app.domain.setup, before, "Undo: the point with the pipe");
    app.domain.setup.validate(app.preview_bounds()).unwrap();
    app.redo();
    crate::home::tests::drain(&mut app);
    assert_eq!(app.domain.setup, after, "Redo: the point placed again");
}

/// #198: Model unit… reads the model again at another size, which may now
/// cover the seed point: it is placed again once the model is read, and
/// after Undo and Redo the setup is valid too.
#[test]
fn a_model_unit_change_keeps_the_seed_point_clear_of_the_model() {
    let (mut app, _dir) = seed_pipe_on_geometry("volume-seed-unit");
    let old = app.preview_bounds().unwrap();
    // A box roomy enough for the model ten times larger.
    app.domain.setup.envelope_min = [-100.; 3];
    app.domain.setup.envelope_max = [100.; 3];
    app.domain.setup.cell_size = 5.;
    let factor = 10.;
    let new = fluidcraft::meshing::BoundingBox {
        min: old.min.map(|v| v * factor),
        max: old.max.map(|v| v * factor),
    };
    // A point outside the model now, inside it once ten times larger.
    assert!(new.max[0] > old.max[0], "{old:?}");
    let mut point = new.center();
    point[0] = 0.5 * (old.max[0] + new.max[0]);
    app.domain.setup.fluid_point = point;
    app.domain.setup.validate(Some(old)).unwrap();
    app.history.clear();
    app.set_model_scale(app.scale * factor as f32);
    crate::home::tests::drain(&mut app);
    assert!(app.preview_ready(), "read: {} {}", app.status, app.detail);
    let read = app.preview_bounds().unwrap();
    assert!(within(point, &read), "{read:?} covers {point:?}");
    assert_ne!(app.domain.setup.fluid_point, point);
    app.domain.setup.validate(Some(read)).unwrap();
    for step in ["Undo", "Redo"] {
        if step == "Undo" {
            app.undo();
        } else {
            app.redo();
        }
        crate::home::tests::drain(&mut app);
        if let Err(e) = app.domain.setup.validate(app.preview_bounds()) {
            panic!("{step}: {e}");
        }
    }
}

/// #198: back to External flow, a seed point a model covers (imported
/// while Internal flow was selected, which has no External volume) is
/// placed again.
#[test]
fn back_to_external_flow_the_seed_point_is_clear_of_the_model() {
    let (mut app, root) = pipe_on_geometry("volume-seed-flow");
    let model = app.preview_bounds().unwrap();
    app.domain.fit_around(model);
    app.set_flow_type(true);
    assert!(app.domain.internal());
    app.domain.setup.fluid_point = model.center();
    app.set_flow_type(false);
    assert!(!app.domain.internal());
    assert!(!within(app.domain.setup.fluid_point, &model));
    app.domain.setup.validate(Some(model)).unwrap();
    let _ = std::fs::remove_dir_all(root);
}
