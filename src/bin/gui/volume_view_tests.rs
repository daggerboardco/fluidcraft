//! The External volume's faces in the 3D view (#184): drawn on the Boundary
//! conditions branch of External flow, coloured by their conditions with a
//! legend, picked by a click in step with their rows in the Design study
//! tree, edited through Boundary condition…, and framed by the view's Fit,
//! at 900×600 and 1280×800.
use super::*;
use crate::geometry_import::gui_tests::{click_at, step_pipe};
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
    // Not on another branch, nor for Internal flow.
    app.navigate(Route::Setup(GEOMETRY));
    frame_at(&mut app, &ctx, size, vec![]);
    assert!(app.volume_box().is_none() && app.volume_cache.is_none());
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
        (0.65, 0.45),
        (0., 0.),
        (1.2, -0.6),
        (2.4, 1.2),
        (3.9, 0.3),
        (0.785, 0.62),
        (3.93, -0.62),
        (2.36, 0.62),
    ];
    for size in SIZES {
        for (yaw, pitch) in views {
            app.fit();
            (app.yaw, app.pitch) = (yaw, pitch);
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
                        "{size:?} {rows} rows, yaw {yaw} pitch {pitch}: the box under {at:?} (band {band:?})"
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
