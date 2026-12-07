//! The imported model stays in the 3D view on every Setup branch (#132):
//! Materials, Boundary conditions, Initial conditions, Mesh and Solve draw
//! it as Geometry does (its shaded faces, without picking), with the same
//! camera, and pieces hidden in the tree stay hidden. When the model cannot
//! be drawn, the view says why in the same words as its description.
use super::geometry_import::gui_tests::step_pipe;
use super::home::tests::drain;
use super::stage_layout_tests::{context, frame, frame_at, SIZES};
use super::study_tree::Branch;
use super::*;
use fluidcraft::geometry_tree::Key;

/// The text the view showed instead of the model before #132.
const OLD_TEXT: &str = "load its generated surface";

/// The Setup branches other than Geometry, in tree order.
const BRANCHES: [Branch; 5] = [
    Branch::Materials,
    Branch::BoundaryConditions,
    Branch::InitialConditions,
    Branch::Mesh,
    Branch::Solve,
];

/// Every Setup branch, Geometry first.
const SETUP: [Branch; 6] = [
    Branch::Geometry,
    Branch::Materials,
    Branch::BoundaryConditions,
    Branch::InitialConditions,
    Branch::Mesh,
    Branch::Solve,
];

/// A study with the STEP pipe imported as the Fluid region, on Geometry.
fn imported(name: &str) -> (Workspace, std::path::PathBuf) {
    let (mut app, root) = step_pipe(name);
    app.domain.enabled = true;
    app.domain.set_internal(true);
    app.navigate(Route::Setup(GEOMETRY));
    (app, root)
}

/// A tetrahedron 2 × 3 × 4 m, written as the case's generated surface.
const GENERATED: &str = "solid generated
facet normal 0 0 -1
outer loop
vertex 0 0 0
vertex 0 3 0
vertex 2 0 0
endloop
endfacet
facet normal 0 -1 0
outer loop
vertex 0 0 0
vertex 2 0 0
vertex 0 0 4
endloop
endfacet
facet normal -1 0 0
outer loop
vertex 0 0 0
vertex 0 0 4
vertex 0 3 0
endloop
endfacet
facet normal 1 1 1
outer loop
vertex 2 0 0
vertex 0 3 0
vertex 0 0 4
endloop
endfacet
endsolid generated
";

/// Write [`GENERATED`] where Load generated surface reads it.
fn write_generated(app: &Workspace) {
    let dir = std::path::Path::new(&app.case).join("constant/geometry");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("surface.stl"), GENERATED).unwrap();
}

/// The wireframe edges a frame drew (the 3D view's thin lines: the
/// imported model's in its material's colour, the generated surface's in
/// the accent colour).
fn wireframe_edges(output: &egui::FullOutput) -> usize {
    output
        .shapes
        .iter()
        .filter(|clipped| match &clipped.shape {
            egui::Shape::LineSegment { stroke, .. } => stroke.width == 0.6,
            _ => false,
        })
        .count()
}

/// The colours of the wireframe edges a frame drew.
fn wireframe_colours(output: &egui::FullOutput) -> std::collections::BTreeSet<[u8; 4]> {
    output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::LineSegment { stroke, .. } if stroke.width == 0.6 => {
                Some(stroke.color.to_array())
            }
            _ => None,
        })
        .collect()
}

/// Whether the frame painted the model's shaded faces: the face image the
/// face cache made.
fn model_image(app: &Workspace, output: &egui::FullOutput) -> bool {
    let Some(texture) = app.face_cache.as_ref().and_then(|c| c.texture_id()) else {
        return false;
    };
    output.shapes.iter().any(|clipped| match &clipped.shape {
        egui::Shape::Mesh(mesh) => mesh.texture_id == texture,
        _ => false,
    })
}

/// The faces the model's image shows.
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

/// Every text the frame shows or gives to assistive technology: labels,
/// values and descriptions.
fn all_text(output: &egui::FullOutput) -> Vec<String> {
    let tree = output.platform_output.accesskit_update.as_ref().unwrap();
    let mut texts: Vec<String> = tree
        .nodes
        .iter()
        .flat_map(|(_, n)| [n.label(), n.value(), n.description()])
        .flatten()
        .map(str::to_owned)
        .collect();
    texts.extend(painted_text(output));
    texts
}

/// The texts painted on screen (not the accessibility tree).
fn painted_text(output: &egui::FullOutput) -> Vec<String> {
    output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
            _ => None,
        })
        .collect()
}

/// The texts painted inside the 3D view.
fn view_text(output: &egui::FullOutput) -> Vec<String> {
    let tree = output.platform_output.accesskit_update.as_ref().unwrap();
    let ppp = f64::from(output.pixels_per_point);
    let view = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("Surface camera"))
        .and_then(|(_, n)| n.bounds())
        .map(|b| {
            Rect::from_min_max(
                pos2((b.x0 / ppp) as f32, (b.y0 / ppp) as f32),
                pos2((b.x1 / ppp) as f32, (b.y1 / ppp) as f32),
            )
        })
        .expect("the 3D view has bounds");
    output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) if view.contains(text.visual_bounding_rect().center()) => {
                Some(text.galley.text().to_owned())
            }
            _ => None,
        })
        .collect()
}

/// The 3D view's accessible description.
fn view_description(output: &egui::FullOutput) -> String {
    let tree = output.platform_output.accesskit_update.as_ref().unwrap();
    tree.nodes
        .iter()
        .find(|(_, n)| n.label() == Some("Surface camera"))
        .and_then(|(_, n)| n.description().map(str::to_owned))
        .expect("the 3D view is described")
}

/// Two frames (the second one settled) on the current branch.
fn settled(app: &mut Workspace, ctx: &egui::Context) -> egui::FullOutput {
    frame(app, ctx, vec![]);
    frame(app, ctx, vec![])
}

/// On every Setup branch, the view paints `sentence` (and no model) and its
/// description starts with the same sentence.
fn says_on_every_branch(app: &mut Workspace, ctx: &egui::Context, sentence: &str) {
    for branch in SETUP {
        app.select_branch(branch);
        let output = settled(app, ctx);
        assert_eq!(wireframe_edges(&output), 0, "{branch:?} drew a wireframe");
        assert!(!model_image(app, &output), "{branch:?} drew the model");
        assert!(
            view_text(&output).iter().any(|t| t == sentence),
            "{branch:?} does not paint {sentence:?}: {:?}",
            view_text(&output)
        );
        let description = view_description(&output);
        assert!(
            description.starts_with(sentence),
            "{branch:?} describes: {description}"
        );
    }
}

#[test]
fn the_imported_model_is_drawn_on_every_setup_branch() {
    let (mut app, root) = imported("model-view-branches");
    let ctx = context();
    settled(&mut app, &ctx);
    // A camera the user moved: no branch may move it back.
    app.yaw = 1.1;
    app.pitch = -0.3;
    app.zoom = 2.5;
    app.pan = vec2(40.0, -25.0);
    let camera = (app.yaw, app.pitch, app.zoom, app.pan);
    for branch in BRANCHES {
        app.select_branch(branch);
        assert_eq!(app.selected_branch(), branch, "{}", app.status);
        let output = settled(&mut app, &ctx);
        assert!(
            model_image(&app, &output),
            "{branch:?} does not draw the model"
        );
        let texts = all_text(&output);
        assert!(
            texts.iter().all(|t| !t.contains(OLD_TEXT)),
            "{branch:?} still says: {:?}",
            texts.iter().find(|t| t.contains(OLD_TEXT))
        );
        // The view's description is of the model it draws.
        let description = view_description(&output);
        assert!(
            description.contains("Surface faces") && description.contains("dimensions in mm"),
            "{branch:?}: no description of the model: {description}"
        );
        assert_eq!(
            (app.yaw, app.pitch, app.zoom, app.pan),
            camera,
            "{branch:?} moved the camera"
        );
        // Faces are picked on Boundary conditions only (#150).
        assert_eq!(
            app.pickable_faces().is_some(),
            branch == Branch::BoundaryConditions,
            "{branch:?} picks faces"
        );
    }
    // Back on Geometry the faces are drawn without picking (#150).
    app.select_branch(Branch::Geometry);
    settled(&mut app, &ctx);
    assert!(app.pickable_faces().is_none());
    assert_eq!((app.yaw, app.pitch, app.zoom, app.pan), camera);
    // Initial conditions has no panel of its own: it picks nothing.
    app.select_branch(Branch::InitialConditions);
    settled(&mut app, &ctx);
    assert!(app.pickable_faces().is_none());
    let _ = std::fs::remove_dir_all(root);
}

/// Internal flow, and External flow (#184), whose model is framed with its
/// External volume on every branch, not only where the box is drawn.
#[test]
fn the_model_has_the_same_size_and_place_on_geometry_and_other_branches() {
    for internal in [true, false] {
        let (mut app, root) = imported("model-view-same-size");
        if !internal {
            app.domain.enabled = false;
            app.domain.set_internal(false);
        }
        same_size_and_place(&mut app, internal);
        let _ = std::fs::remove_dir_all(root);
    }
}

fn same_size_and_place(app: &mut Workspace, internal: bool) {
    let ctx = context();
    for size in SIZES {
        app.select_branch(Branch::Geometry);
        frame_at(app, &ctx, size, vec![]);
        frame_at(app, &ctx, size, vec![]);
        // Geometry has no task pane (#147), so its view is wider than the
        // other branches': the model keeps its orientation and its size and
        // place relative to the view (the same framing, zoom and pan).
        let framing = |rect: Rect, camera: fluidcraft::face_raster::Camera| {
            let (w, h) = (f64::from(rect.width()), f64::from(rect.height()));
            let round = |v: f64| (v * 1e6).round();
            (
                camera.right.map(round),
                camera.up.map(round),
                camera.back.map(round),
                camera.centre.map(round),
                round(camera.origin[0] / w),
                round(camera.origin[1] / h),
                round(camera.scale / w.min(h)),
            )
        };
        let cache = app.face_cache.as_ref().expect("faces drawn on Geometry");
        let geometry = framing(cache.rect, cache.camera);
        for branch in BRANCHES {
            app.select_branch(branch);
            frame_at(app, &ctx, size, vec![]);
            frame_at(app, &ctx, size, vec![]);
            let cache = app.face_cache.as_ref().expect("faces drawn");
            assert_eq!(
                framing(cache.rect, cache.camera),
                geometry,
                "{size:?} {branch:?} (internal {internal}): the model is framed otherwise than on Geometry"
            );
        }
    }
}

#[test]
fn a_face_under_a_still_pointer_is_hovered_again_back_on_boundary_conditions() {
    let (mut app, root) = imported("model-view-hover");
    app.select_branch(Branch::BoundaryConditions);
    let ctx = context();
    settled(&mut app, &ctx);
    let cap = super::geometry_import::gui_tests::face_point(&app, 0);
    let moved = || vec![egui::Event::PointerMoved(cap)];
    frame(&mut app, &ctx, moved());
    frame(&mut app, &ctx, moved());
    assert_eq!(app.face_hover, Some(0));
    // Other branches draw no hover.
    app.select_branch(Branch::Materials);
    frame(&mut app, &ctx, moved());
    frame(&mut app, &ctx, moved());
    assert_eq!(app.face_hover, None);
    // Back on Boundary conditions with the pointer where it was, the face
    // under it is hovered again (the cache does not keep the old pointer).
    app.select_branch(Branch::BoundaryConditions);
    frame(&mut app, &ctx, moved());
    frame(&mut app, &ctx, moved());
    assert_eq!(app.face_hover, Some(0), "stale hover");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn other_branches_paint_the_shaded_faces_from_the_cache_without_a_wireframe() {
    let (mut app, root) = imported("model-view-shaded");
    let ctx = context();
    let geometry = settled(&mut app, &ctx);
    assert!(model_image(&app, &geometry));
    let faces = drawn_faces(&app);
    for branch in BRANCHES {
        app.select_branch(branch);
        let mut output = settled(&mut app, &ctx);
        assert_eq!(wireframe_edges(&output), 0, "{branch:?} drew a wireframe");
        assert!(model_image(&app, &output), "{branch:?}: no shaded faces");
        assert_eq!(drawn_faces(&app), faces, "{branch:?} drew other faces");
        // Repaints with nothing changed paint the cached image: the faces
        // are not drawn again.
        let cache = app.face_cache.as_ref().unwrap();
        let (rasterized, coloured) = (cache.rasterized, cache.coloured);
        for _ in 0..3 {
            output = frame(&mut app, &ctx, vec![]);
        }
        assert!(model_image(&app, &output), "{branch:?}");
        let cache = app.face_cache.as_ref().unwrap();
        assert_eq!(
            (cache.rasterized, cache.coloured),
            (rasterized, coloured),
            "{branch:?} drew the faces again"
        );
    }
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_hidden_piece_stays_hidden_on_other_branches() {
    let (mut app, root) = imported("model-view-hidden");
    let ctx = context();
    settled(&mut app, &ctx);
    app.set_piece_visible(&Key::Body, false);
    assert!(!app.piece_visible(&Key::Body), "{}", app.status);
    // Boundary conditions keeps its (hidden) faces for picking: below.
    for branch in BRANCHES
        .into_iter()
        .filter(|b| *b != Branch::BoundaryConditions)
    {
        app.select_branch(branch);
        let output = settled(&mut app, &ctx);
        assert_eq!(wireframe_edges(&output), 0, "{branch:?} drew a hidden body");
        assert!(!model_image(&app, &output), "{branch:?} drew a hidden body");
        assert!(
            view_text(&output).iter().any(|t| t == MODEL_HIDDEN),
            "{branch:?}: the view does not say the model is hidden"
        );
        assert!(
            view_description(&output).starts_with(MODEL_HIDDEN),
            "{branch:?}: the description does not say the model is hidden"
        );
    }
    // On Geometry a STEP model's faces stay pickable (the face toolbar and
    // picking keep working), none is drawn, and the view says why it is
    // blank.
    app.select_branch(Branch::BoundaryConditions);
    let output = settled(&mut app, &ctx);
    assert!(app.pickable_faces().is_some());
    assert_eq!(wireframe_edges(&output), 0, "Geometry drew a hidden body");
    assert!(drawn_faces(&app).is_empty(), "Geometry drew a hidden face");
    assert!(
        view_text(&output).iter().any(|t| t == MODEL_HIDDEN),
        "Geometry: the view does not say the model is hidden: {:?}",
        view_text(&output)
    );
    assert!(
        view_description(&output).starts_with(MODEL_HIDDEN),
        "Geometry: {}",
        view_description(&output)
    );
    // An STL model (no faces): its wireframe is left out on every branch,
    // Geometry included.
    let step = app.step_faces.take();
    for branch in SETUP {
        app.select_branch(branch);
        let output = settled(&mut app, &ctx);
        assert_eq!(
            wireframe_edges(&output),
            0,
            "STL on {branch:?}: a hidden body drawn"
        );
        assert!(
            view_text(&output).iter().any(|t| t == MODEL_HIDDEN),
            "STL on {branch:?}: the view does not say the model is hidden"
        );
        let description = view_description(&output);
        assert!(
            description.starts_with(MODEL_HIDDEN) && !description.contains("wireframe"),
            "STL on {branch:?}: {description}"
        );
    }
    // Shown again, the STL model's wireframe is drawn on every branch, in
    // its material's colour (grey while Unassigned), and in the regions'
    // place on Boundary conditions in the accent colour.
    app.set_piece_visible(&Key::Body, true);
    for branch in SETUP {
        app.select_branch(branch);
        let output = settled(&mut app, &ctx);
        assert!(wireframe_edges(&output) > 0, "STL on {branch:?}: not drawn");
        let expected = if branch == Branch::BoundaryConditions {
            Tokens::get().accent
        } else {
            crate::material_dialogs::UNASSIGNED_COLOUR
        };
        assert_eq!(
            wireframe_colours(&output),
            [expected.to_array()].into(),
            "STL on {branch:?}"
        );
    }
    app.give_water();
    app.select_branch(Branch::Materials);
    let output = settled(&mut app, &ctx);
    let water = app.body_colour(&Key::Body);
    assert_ne!(water, crate::material_dialogs::UNASSIGNED_COLOUR);
    assert_eq!(wireframe_colours(&output), [water.to_array()].into());
    app.step_faces = step;
    app.select_branch(Branch::Materials);
    // A hidden boundary region leaves only its own faces out, and the
    // model keeps its size and place.
    let region = app.face_regions()[0].clone();
    let key = Key::Region(region.clone());
    let hidden: std::collections::BTreeSet<u32> = app
        .face_names
        .iter()
        .enumerate()
        .filter(|(_, name)| **name == region)
        .map(|(i, _)| i as u32)
        .collect();
    for branch in BRANCHES {
        app.select_branch(branch);
        app.set_piece_visible(&key, true);
        let output = settled(&mut app, &ctx);
        assert!(model_image(&app, &output), "{branch:?}");
        let whole = drawn_faces(&app);
        let cache = app.face_cache.as_ref().unwrap();
        let (camera, rasterized) = (cache.camera, cache.rasterized);
        app.set_piece_visible(&key, false);
        assert!(!app.piece_visible(&key), "{}", app.status);
        let output = settled(&mut app, &ctx);
        assert!(model_image(&app, &output), "{branch:?}");
        let drawn = drawn_faces(&app);
        assert!(
            drawn.is_disjoint(&hidden) && !drawn.is_empty() && drawn.len() < whole.len(),
            "{branch:?} with {region} hidden draws {drawn:?} of {whole:?}"
        );
        let cache = app.face_cache.as_ref().unwrap();
        assert_eq!(cache.camera, camera, "{branch:?}: the model moved");
        // Drawn again once, for the new hidden set.
        assert_eq!(cache.rasterized, rasterized + 1, "{branch:?}");
        let description = view_description(&output);
        assert!(
            description.contains(" hidden)"),
            "{branch:?}: the description counts no hidden triangles: {description}"
        );
    }
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn regions_hidden_with_unmatched_face_names_stay_hidden() {
    let (mut app, root) = imported("model-view-unmatched");
    let ctx = context();
    app.select_branch(Branch::Materials);
    let total: usize = app.step_faces.as_ref().unwrap().faces.len();
    let region = app.face_regions()[0].clone();
    let first = app
        .face_names
        .iter()
        .position(|name| *name == region)
        .unwrap() as u32;
    app.set_piece_visible(&Key::Region(region.clone()), false);
    // One name fewer than faces, as a document from another model may give.
    let last = app.face_names.len() - 1;
    let dropped = app.face_names.remove(last);
    assert_ne!(dropped, region, "the fixture's last face is {region}");
    assert_eq!(app.face_names.len() + 1, total);
    let output = settled(&mut app, &ctx);
    assert_eq!(wireframe_edges(&output), 0);
    assert!(model_image(&app, &output));
    let drawn = drawn_faces(&app);
    assert!(!drawn.contains(&first), "{region} drawn: {drawn:?}");
    assert!(
        view_description(&output).contains(" hidden)"),
        "{}",
        view_description(&output)
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_loaded_generated_surface_is_drawn_on_mesh_only() {
    let (mut app, root) = imported("model-view-generated");
    let ctx = context();
    settled(&mut app, &ctx);
    write_generated(&app);
    app.yaw = 1.1;
    app.pitch = -0.3;
    app.zoom = 2.5;
    app.pan = vec2(40.0, -25.0);
    let camera = (app.yaw, app.pitch, app.zoom, app.pan);
    app.load_surface();
    drain(&mut app);
    assert!(app.mesh.is_some(), "{} {}", app.status, app.detail);
    // Geometry keeps the model, so nothing moves and nothing is claimed
    // loaded into the view.
    assert_eq!((app.yaw, app.pitch, app.zoom, app.pan), camera);
    // It says where it is, in glossary words, and claims nothing about
    // other branches (the model there may not be ready).
    assert_eq!(
        app.status,
        "Generated surface read (not a volume mesh): select Mesh to see it."
    );
    let output = settled(&mut app, &ctx);
    assert!(model_image(&app, &output));
    app.select_branch(Branch::Mesh);
    let output = settled(&mut app, &ctx);
    assert!(wireframe_edges(&output) > 0, "Mesh: no generated surface");
    assert!(!model_image(&app, &output), "Mesh drew the model");
    let description = view_description(&output);
    assert!(
        description.contains("Generated surface") && description.contains("4 triangles"),
        "{description}"
    );
    assert_eq!((app.yaw, app.pitch, app.zoom, app.pan), camera);
    app.select_branch(Branch::Materials);
    let output = settled(&mut app, &ctx);
    assert!(model_image(&app, &output), "Materials: no model");
    assert_eq!(wireframe_edges(&output), 0);
    assert_eq!((app.yaw, app.pitch, app.zoom, app.pan), camera);
    // Loaded again while Mesh shows it: the view changes, so it is framed
    // and said.
    app.select_branch(Branch::Mesh);
    app.load_surface();
    drain(&mut app);
    assert!(app.status.contains("loaded"), "{}", app.status);
    // A surface generated for another scale is not drawn on Mesh.
    app.scale *= 2.0;
    app.select_branch(Branch::Mesh);
    let output = settled(&mut app, &ctx);
    assert_eq!(wireframe_edges(&output), 0, "stale generated surface drawn");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn while_the_model_loads_every_branch_says_so() {
    let (mut app, root) = super::home::tests::fixture("model-view-loading");
    app.case = root.join("case").to_string_lossy().into_owned();
    app.navigate(Route::Setup(GEOMETRY));
    assert!(!app.preview_ready());
    let ctx = context();
    says_on_every_branch(&mut app, &ctx, MODEL_LOADING);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_failed_preview_is_said_on_every_branch() {
    let (mut app, root) = super::home::tests::fixture("model-view-failed");
    app.case = root.join("case").to_string_lossy().into_owned();
    app.preview_file = None;
    app.preview_failed = Some((app.geometry.clone(), app.scale.to_bits()));
    app.navigate(Route::Setup(GEOMETRY));
    let ctx = context();
    says_on_every_branch(&mut app, &ctx, toolbar::PREVIEW_FAILED);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_stale_model_is_not_drawn_at_another_size_on_any_branch() {
    let (mut app, root) = imported("model-view-stale");
    let ctx = context();
    settled(&mut app, &ctx);
    // A generated surface from before, then the scale changed: the preview
    // is no longer current and neither is that surface.
    app.mesh = app.preview_mesh.clone();
    app.scale *= 2.0;
    assert!(!app.preview_ready());
    says_on_every_branch(&mut app, &ctx, MODEL_NOT_PREVIEWED);
    let _ = std::fs::remove_dir_all(root);
}

/// A study with no geometry, External flow.
fn external(root: &std::path::Path) -> Workspace {
    let mut app = Workspace {
        case: root.join("case").to_string_lossy().into_owned(),
        ..Default::default()
    };
    app.domain.enabled = true;
    app.domain.set_internal(false);
    app.navigate(Route::Setup(GEOMETRY));
    app
}

#[test]
fn with_no_geometry_the_view_says_to_import_it() {
    let root = crate::test_dirs::tempdir().unwrap();
    for internal in [true, false] {
        let mut app = external(root.path());
        app.domain.set_internal(internal);
        let ctx = context();
        for branch in SETUP {
            app.select_branch(branch);
            let output = settled(&mut app, &ctx);
            assert_eq!(wireframe_edges(&output), 0);
            // Drawn in the view, and the start of the view's description.
            assert!(
                view_text(&output).iter().any(|t| t == NO_GEOMETRY_HINT),
                "{branch:?}: the view does not paint the hint"
            );
            assert!(view_description(&output).starts_with(NO_GEOMETRY_HINT));
            // What the view paints and says is in glossary terms.
            let texts = all_text(&output);
            let mut hints = view_text(&output);
            assert!(
                hints.iter().any(|t| t.contains("Import geometry")),
                "{branch:?}: {hints:?}"
            );
            hints.push(view_description(&output));
            for hint in hints {
                for avoided in ["case", "stage", "generated surface"] {
                    assert!(
                        !hint.to_lowercase().contains(avoided),
                        "{branch:?}: the view says {avoided:?}: {hint}"
                    );
                }
            }
            assert!(texts.iter().all(|t| !t.contains(OLD_TEXT)), "{branch:?}");
        }
    }
}

#[test]
fn with_no_geometry_external_flow_draws_its_flow_box() {
    let root = crate::test_dirs::tempdir().unwrap();
    let mut app = external(root.path());
    write_generated(&app);
    app.load_surface();
    drain(&mut app);
    assert!(app.mesh.is_some(), "{} {}", app.status, app.detail);
    let ctx = context();
    for branch in SETUP {
        app.select_branch(branch);
        let output = settled(&mut app, &ctx);
        assert!(wireframe_edges(&output) > 0, "{branch:?}: no flow box");
        let texts = all_text(&output);
        assert!(
            texts.iter().all(|t| !t.contains(NO_GEOMETRY_HINT)),
            "{branch:?} says there is nothing to draw"
        );
        assert!(
            view_description(&output).contains("4 triangles"),
            "{branch:?}: {}",
            view_description(&output)
        );
    }
}
