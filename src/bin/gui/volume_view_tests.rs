//! The External volume's faces in the 3D view (#184): drawn on the Boundary
//! conditions branch of External flow, coloured by their conditions with a
//! legend, picked by a click in step with their rows in the Design study
//! tree, edited through Boundary condition…, and framed by the view's Fit,
//! at 900×600 and 1280×800.
use super::*;
use crate::geometry_import::gui_tests::{click_at, step_pipe};
use crate::stage_layout_tests::{context, frame_at, SIZES};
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
    assert_eq!(colours[Face::ZMin as usize], Color32::from_gray(170));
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
