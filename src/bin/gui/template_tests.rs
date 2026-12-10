//! The built-in templates (#121, docs/adr/0023): starting a New case from
//! the Internal flow or the External flow template gives its setup; with a
//! model, only the boundary conditions remain to be put on faces; a
//! condition waiting for faces is listed and holds Solve back; and Save
//! setup as template… keeps the template's setup.
use super::boundary_conditions::{Subject, NOT_ON_FACES};
use super::geometry_import::DEFAULT_SCALE;
use super::home::tests::drain;
use super::stage_layout_tests::{context, frame, labels};
use super::*;
use fluidcraft::internal_flow::Boundary;
use fluidcraft::template::{built_in, EXTERNAL_FLOW, INTERNAL_FLOW};
use std::collections::BTreeMap;

const WATER: &str = "default/fluid/water";
const AIR: &str = "default/fluid/dry_air";
const ALUMINIUM: &str = "default/solid/aluminium-6061-t6";

/// The pipe example's fluid region (a bent 10 mm bore, in mm). A STEP
/// file: only the OpenFOAM run, which needs the STEP converter, imports it.
fn pipe_fluid() -> String {
    concat!(env!("CARGO_MANIFEST_DIR"), "/examples/pipe/fluid.step").into()
}

/// A capsule with no flat face (tests/fixtures/templates/README.md): none
/// of its three faces is guessed as an inlet or an outlet.
pub(super) fn capsule() -> String {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/templates/capsule.step"
    )
    .into()
}

/// A pipe's fluid region as a named-region STL in `dir`: a capped 10 mm ×
/// 30 mm cylinder in millimetres whose open ends are the regions inlet and
/// outlet and its side wall. An STL needs no STEP converter, which CI does
/// not have.
fn pipe_stl(dir: &std::path::Path) -> String {
    let surface = fluidcraft::internal_flow::fixtures::cylinder(5., 30., 32);
    let path = dir.join("pipe.stl");
    std::fs::write(&path, surface.to_ascii()).unwrap();
    path.to_string_lossy().into_owned()
}

/// The pipe's fluid region without its outlet (#248): a replacement model
/// that lacks one of the pipe's surfaces.
fn pipe_without_outlet_stl(dir: &std::path::Path) -> String {
    let mut surface = fluidcraft::internal_flow::fixtures::cylinder(5., 30., 32);
    surface.regions.retain(|r| r.name != "outlet");
    let path = dir.join("pipe-no-outlet.stl");
    std::fs::write(&path, surface.to_ascii()).unwrap();
    path.to_string_lossy().into_owned()
}

/// The faces of a capsule as the STEP converter gives them: the side of a
/// 10 mm × 30 mm cylinder in millimetres, then its two ends, each a cone
/// 5 mm high. No face is flat, so none is guessed as an inlet or an outlet
/// (as [`capsule`]).
fn capsule_faces() -> Vec<fluidcraft::step_faces::FaceGroup> {
    use fluidcraft::step_faces::FaceGroup;
    let surface = fluidcraft::internal_flow::fixtures::cylinder(5., 30., 32);
    let region = |name: &str| {
        let region = surface.regions.iter().find(|r| r.name == name).unwrap();
        region.triangles.clone()
    };
    // Each flat end's fan centre, pushed out along the axis.
    let domed = |name: &str, centre: [f64; 3], tip: [f64; 3]| FaceGroup {
        triangles: region(name)
            .into_iter()
            .map(|t| t.map(|v| if v == centre { tip } else { v }))
            .collect(),
    };
    vec![
        FaceGroup {
            triangles: region("wall"),
        },
        domed("inlet", [0., 0., 0.], [0., 0., -5.]),
        domed("outlet", [0., 0., 30.], [0., 0., 35.]),
    ]
}

/// Put a STEP model in `app` whose converter output is `faces`, with no
/// converter run, as `geometry_import`'s `step_pipe` does: the preview is
/// read and its faces guessed as after Import geometry.
fn with_step_faces(app: &mut Workspace, root: &std::path::Path, faces: &str) {
    let (mut model, _) =
        home::tests::fixture_with_model(root, "template", faces, DEFAULT_SCALE, false);
    app.geometry = std::mem::take(&mut model.geometry);
    app.scale = model.scale;
    app.preview_source = model.preview_source.take();
    app.preview_file = model.preview_file.take();
    app.finish_preview(true);
    drain(app);
    assert!(app.preview_ready(), "{} {}", app.status, app.detail);
}

/// Undo of a model replacement puts back the condition table exactly as it
/// was before the import, edited values and options included, and Redo the
/// import's result (#124): the replaced model's regions are not guessed
/// again.
#[test]
fn undo_of_a_model_replacement_puts_back_the_edited_conditions() {
    let root = crate::test_dirs::tempdir().unwrap();
    let mut app = start_with(INTERNAL_FLOW, root.path(), &pipe_stl(root.path()));
    let edits = [
        ("inlet", Boundary::velocity(0.3)),
        (
            "outlet",
            Boundary::PressureOutlet {
                pressure_pa: 12.5,
                absolute: false,
                total: true,
            },
        ),
    ];
    for (name, boundary) in edits.clone() {
        app.open_boundary_dialog(
            Some(Subject::Region {
                original: Some(name.into()),
            }),
            None,
        );
        let mut dialog = app.boundary_dialog.take().expect("opened");
        dialog.boundary = boundary;
        assert!(app.apply_boundary(&dialog), "{}", app.status);
    }
    let before = app.domain.condition_table().expect("Internal flow");
    for (name, boundary) in &edits {
        assert_eq!(before.get(*name), Some(boundary), "{before:?}");
    }
    app.import_model_command(cube_stl(root.path()), None);
    drain(&mut app);
    if app.unit_dialog.is_some() {
        app.accept_import();
        drain(&mut app);
    }
    assert!(app.preview_ready(), "{} {}", app.status, app.detail);
    let after = app.domain.condition_table().expect("Internal flow");
    assert!(!after.contains_key("inlet"), "{after:?}");
    assert_eq!(commands::undo_label(&app.history), "Undo Import geometry");
    app.undo();
    drain(&mut app);
    assert!(app.preview_ready(), "{} {}", app.status, app.detail);
    assert_eq!(app.domain.condition_table().as_ref(), Some(&before));
    each_condition_in_one_place(&app, "replacement undone");
    app.redo();
    drain(&mut app);
    assert!(app.preview_ready(), "{} {}", app.status, app.detail);
    assert_eq!(app.domain.condition_table().as_ref(), Some(&after));
    // And back again: Undo after Redo is exact too.
    app.undo();
    drain(&mut app);
    assert_eq!(app.domain.condition_table().as_ref(), Some(&before));
}

/// Undo of a model replacement puts back the per-surface mesh sizes the
/// replacement dropped (#248): Autosize's sizes, the Size adjustment's,
/// and the Manual sizing with the Manual choice, exactly; Redo and Undo
/// after Redo are exact too, as they are for the condition table (#124).
#[test]
fn undo_of_a_model_replacement_puts_back_the_mesh_sizes() {
    let root = crate::test_dirs::tempdir().unwrap();
    let mut app = start_with(INTERNAL_FLOW, root.path(), &pipe_stl(root.path()));
    // Autosize sizes every surface of the pipe, Automatic.
    assert!(app.autosize(), "{}", app.status);
    let flow = app.domain.setup.internal.as_ref().expect("Internal flow");
    assert!(!flow.manual_sizes);
    assert_eq!(
        flow.sizes.keys().collect::<Vec<_>>(),
        ["inlet", "outlet", "wall"]
    );
    // A Size adjustment refines the wall, as the dialog's Apply changes
    // does.
    {
        app.open_mesh_dialog(None);
        let mut dialog = app.mesh_dialog.take().expect("opened");
        let sizing = dialog.draft.internal.as_mut().expect("Internal flow");
        fluidcraft::mesh_sizing::adjust(&mut sizing.sizes, &["wall".into()], 0.5).unwrap();
        if let Some(largest) = fluidcraft::mesh_sizing::background(&sizing.sizes) {
            sizing.cell_size = largest;
        }
        assert!(app.apply_mesh_dialog(&dialog), "{}", app.status);
    }
    // Manual sizing: the Manual choice with a typed outlet size.
    {
        app.open_mesh_dialog(None);
        let mut dialog = app.mesh_dialog.take().expect("opened");
        let sizing = dialog.draft.internal.as_mut().expect("Internal flow");
        sizing.manual = true;
        sizing.sizes.insert("outlet".into(), 0.001);
        assert!(app.apply_mesh_dialog(&dialog), "{}", app.status);
    }
    let flow = app.domain.setup.internal.as_ref().expect("Internal flow");
    let before = flow.sizes.clone();
    assert!(flow.manual_sizes, "the Manual choice is in effect");
    // The replacement lacks the outlet, so the outlet's size goes with it.
    app.import_model_command(pipe_without_outlet_stl(root.path()), None);
    drain(&mut app);
    if app.unit_dialog.is_some() {
        app.accept_import();
        drain(&mut app);
    }
    assert!(app.preview_ready(), "{} {}", app.status, app.detail);
    let after = app
        .domain
        .setup
        .internal
        .as_ref()
        .expect("Internal flow")
        .sizes
        .clone();
    assert!(!after.contains_key("outlet"), "{after:?}");
    assert_eq!(commands::undo_label(&app.history), "Undo Import geometry");
    // Undo puts every size back exactly, the Manual choice included.
    app.undo();
    drain(&mut app);
    assert!(app.preview_ready(), "{} {}", app.status, app.detail);
    let flow = app.domain.setup.internal.as_ref().expect("Internal flow");
    assert_eq!(flow.sizes, before, "{:?}", flow.sizes);
    assert!(flow.manual_sizes);
    // Redo puts back the import's result, and Undo after Redo is exact too.
    app.redo();
    drain(&mut app);
    assert!(app.preview_ready(), "{} {}", app.status, app.detail);
    assert_eq!(
        app.domain
            .setup
            .internal
            .as_ref()
            .expect("Internal flow")
            .sizes,
        after
    );
    app.undo();
    drain(&mut app);
    assert_eq!(
        app.domain
            .setup
            .internal
            .as_ref()
            .expect("Internal flow")
            .sizes,
        before
    );
}

/// Start a New case from built-in template `template` through the start
/// page's Templates section and the New case dialog, in `root`.
fn start(template: usize, root: &std::path::Path) -> Workspace {
    let ctx = context();
    let mut app = Workspace::default();
    app.run_menu_command(menu_bar::MenuCommand::Templates, &ctx);
    app.choose_home(HomeAction::Template(template), &ctx);
    app.pending_location = root.to_string_lossy().into_owned();
    app.request_setup_selection(&ctx);
    assert!(!app.selection_pending(), "{}", app.status);
    app
}

/// As [`start`], with `model` chosen in the dialog and its preview read.
fn start_with(template: usize, root: &std::path::Path, model: &str) -> Workspace {
    let mut app = Workspace::default();
    app.start_new_study(home::NewStudy {
        model: model.into(),
        name: "Study 1".into(),
        location: root.to_string_lossy().into_owned(),
        template: Some(template),
    });
    drain(&mut app);
    // An STL's unit is chosen once its size is read: millimetres.
    if app.unit_dialog.is_some() {
        app.accept_import();
        drain(&mut app);
    }
    assert!(app.preview_ready(), "{} {}", app.status, app.detail);
    app
}

/// docs/adr/0023: a condition waits for faces or is a row on them, never
/// both: no waiting condition is also a row of the table in use, in memory
/// and in the setup Save writes. `step` names the step for the message.
fn each_condition_in_one_place(app: &Workspace, step: &str) {
    let rows = app.domain.condition_table().unwrap_or_default();
    let both: Vec<&String> = (app.domain.unplaced.keys())
        .filter(|n| rows.contains_key(*n))
        .collect();
    assert!(both.is_empty(), "{step}: {both:?} wait and are rows");
    let setup = app.setup_value();
    let waiting = setup[fluidcraft::template::UNPLACED_CONDITIONS].as_object();
    let rows = setup["domain_setup"]["internal"]["boundaries"].as_object();
    if let (Some(waiting), Some(rows)) = (waiting, rows) {
        let both: Vec<&String> = waiting.keys().filter(|n| rows.contains_key(*n)).collect();
        assert!(
            both.is_empty(),
            "{step}: saved {both:?} as waiting and rows"
        );
    }
}

fn texts(needs: &[toolbar::Need]) -> Vec<&str> {
    needs.iter().map(|n| n.text.as_str()).collect()
}

/// The Templates page offers both templates; the New case dialog says
/// which one, its one-line description and its flow type.
#[test]
fn the_templates_page_and_the_dialog_name_each_template() {
    let ctx = context();
    let mut app = Workspace::default();
    app.run_menu_command(menu_bar::MenuCommand::Templates, &ctx);
    frame(&mut app, &ctx, vec![]);
    let names = labels(frame(&mut app, &ctx, vec![]));
    for template in built_in() {
        assert!(
            names.iter().any(|n| n.contains(&template.title)),
            "{} in {names:?}",
            template.title
        );
    }
    assert!(
        !names.iter().any(|n| n.contains("Box baseline")),
        "{names:?}"
    );
    for (template, flow) in [
        (INTERNAL_FLOW, "Internal flow"),
        (EXTERNAL_FLOW, "External flow"),
    ] {
        app.choose_home(HomeAction::Template(template), &ctx);
        frame(&mut app, &ctx, vec![]);
        let names = labels(frame(&mut app, &ctx, vec![]));
        let t = &built_in()[template];
        let said = format!("Template: {}. {}", t.title, t.description);
        assert!(names.contains(&said), "{said} in {names:?}");
        let said = format!("Flow type: {flow} (set by the template).");
        assert!(names.contains(&said), "{said} in {names:?}");
        app.cancel_selection();
        frame(&mut app, &ctx, vec![]);
    }
}

/// Internal flow: water in the model's body, laminar, the pipe example's
/// mesh sizes, and an inlet and an outlet that wait for faces.
#[test]
fn a_case_from_the_internal_flow_template_waits_for_a_model() {
    let root = crate::test_dirs::tempdir().unwrap();
    let mut app = start(INTERNAL_FLOW, root.path());
    app.prefs.internal_flow = false;
    assert!(app.domain.internal());
    assert!(app.case.ends_with("Scenario 1"), "{}", app.case);
    assert_eq!(app.materials.reference_of("body"), Some(WATER));
    let flow = app.domain.setup.internal.clone().unwrap();
    assert_eq!((flow.cell_size, flow.wall_layers), (0.0005, 3));
    assert!(flow.momentum.is_laminar());
    let waiting: BTreeMap<String, Boundary> = [
        ("inlet".to_string(), Boundary::velocity(0.1)),
        ("outlet".to_string(), Boundary::pressure(0.)),
    ]
    .into();
    assert_eq!(app.domain.unplaced, waiting);
    let rows = app.condition_rows();
    let shown: Vec<(&str, &str)> = rows
        .iter()
        .map(|r| (r.label.as_str(), r.description.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            (
                "inlet · Velocity",
                "Velocity 0.1 m/s. Not on any faces yet. Shift+F10 to edit or remove."
            ),
            (
                "outlet · Pressure",
                "Pressure 0 Pa (gage, static). Not on any faces yet. Shift+F10 to edit or remove."
            ),
        ]
    );
    // Before a model there are no faces to put them on.
    let needs = app.solve_needs();
    assert!(
        texts(&needs).contains(&"Boundary conditions: Import a model in Geometry first."),
        "{needs:?}"
    );
    // Saved with the study, and read back the same.
    let setup = app.setup_value();
    assert_eq!(
        setup[fluidcraft::template::UNPLACED_CONDITIONS],
        serde_json::to_value(&waiting).unwrap()
    );
    let mut again = Workspace::default();
    again.apply_setup_value(&setup, false);
    assert_eq!(again.domain.unplaced, waiting);
    each_condition_in_one_place(&app, "template");
    each_condition_in_one_place(&again, "read back");
}

/// A pipe's STEP model (a capped cylinder's faces, as the converter gives
/// them): its open ends are guessed as the inlet and the outlet, which take
/// the template's conditions, so Solve needs only the case and its mesh.
#[test]
fn the_internal_flow_template_puts_its_conditions_on_a_pipe_s_open_ends() {
    let root = crate::test_dirs::tempdir().unwrap();
    let mut app = start(INTERNAL_FLOW, root.path());
    let pipe = crate::geometry_import::gui_tests::step_faces_text();
    with_step_faces(&mut app, root.path(), &pipe);
    each_condition_in_one_place(&app, "pipe");
    let flow = app.domain.setup.internal.as_ref().unwrap();
    assert_eq!(flow.boundaries.get("inlet"), Some(&Boundary::velocity(0.1)));
    assert_eq!(flow.boundaries.get("outlet"), Some(&Boundary::pressure(0.)));
    assert!(app.face_names.iter().any(|n| n == "inlet"));
    assert!(app.face_names.iter().any(|n| n == "outlet"));
    assert!(app.domain.waiting().is_empty());
    assert_eq!(app.materials.reference_of("body"), Some(WATER));
    assert_eq!(app.creation_blocker(), None);
    let needs = app.solve_needs();
    assert_eq!(
        texts(&needs),
        ["Mesh: Create the case in Geometry."],
        "only the case and its mesh"
    );
}

/// A model none of whose faces is guessed as an inlet or an outlet (the
/// capsule: every face a wall): the template's conditions wait, Solve says
/// to put them on faces, and the Boundary condition dialog offers them by
/// name with their values.
#[test]
fn waiting_conditions_are_put_on_faces_or_removed() {
    let root = crate::test_dirs::tempdir().unwrap();
    let mut app = start(INTERNAL_FLOW, root.path());
    let capsule = fluidcraft::step_faces::tagged_surface(&capsule_faces()).to_ascii();
    with_step_faces(&mut app, root.path(), &capsule);
    assert_eq!(app.face_names, ["wall", "wall", "wall"]);
    each_condition_in_one_place(&app, "capsule");
    // The capsule's rounded ends.
    let (inlet_face, outlet_face) = (1, 2);
    let waiting: Vec<&str> = app
        .domain
        .waiting()
        .iter()
        .map(|(n, _)| n.as_str())
        .collect();
    assert_eq!(waiting, ["inlet", "outlet"]);
    let want = "Boundary conditions: Put inlet and outlet on faces: select them in the 3D view, then right-click → Boundary condition… Or remove a condition you do not need.";
    assert!(
        texts(&app.solve_needs()).contains(&want),
        "{:?}",
        app.solve_needs()
    );
    assert!(app
        .condition_rows()
        .iter()
        .all(|r| r.description.contains(NOT_ON_FACES)));
    // The selected faces get the first waiting condition, with its value.
    app.history.clear();
    app.face_selection.toggle(inlet_face);
    app.open_boundary_dialog(None, None);
    let dialog = app.boundary_dialog.take().expect("opened");
    assert_eq!(dialog.name, "inlet");
    assert_eq!(dialog.boundary, Boundary::velocity(0.1));
    assert!(app.apply_boundary(&dialog));
    each_condition_in_one_place(&app, "inlet placed");
    assert_eq!(app.face_names[inlet_face], "inlet");
    let want = "Boundary conditions: Put outlet on faces: select it in the 3D view, then right-click → Boundary condition… Or remove a condition you do not need.";
    assert!(
        texts(&app.solve_needs()).contains(&want),
        "{:?}",
        app.solve_needs()
    );
    // Undo puts it back to waiting; Redo places it again.
    app.undo();
    each_condition_in_one_place(&app, "placing undone");
    assert_eq!(app.domain.waiting().len(), 2);
    app.redo();
    each_condition_in_one_place(&app, "placing redone");
    assert_eq!(app.domain.waiting().len(), 1);
    // A waiting condition's row edits it where it waits.
    app.open_boundary_dialog(
        Some(Subject::Region {
            original: Some("outlet".into()),
        }),
        None,
    );
    let mut dialog = app.boundary_dialog.take().expect("opened");
    assert_eq!(dialog.boundary, Boundary::pressure(0.));
    assert!(dialog.faces.is_empty());
    dialog.boundary = Boundary::pressure(5.);
    assert!(app.apply_boundary(&dialog));
    assert_eq!(
        app.domain.unplaced.get("outlet"),
        Some(&Boundary::pressure(5.))
    );
    // Removed is removed: it neither waits nor comes back.
    assert!(app.remove_condition("outlet"));
    each_condition_in_one_place(&app, "outlet removed");
    assert!(app.domain.waiting().is_empty());
    assert!(!app.domain.unplaced.contains_key("outlet"));
    assert!(
        !texts(&app.solve_needs())
            .iter()
            .any(|t| t.contains("on faces")),
        "{:?}",
        app.solve_needs()
    );
    app.undo();
    assert_eq!(
        app.domain.unplaced.get("outlet"),
        Some(&Boundary::pressure(5.))
    );
    // Put on the outlet face: nothing waits, and the inflow has its outlet.
    app.face_selection.toggle(outlet_face);
    app.open_boundary_dialog(None, None);
    let dialog = app.boundary_dialog.take().expect("opened");
    assert_eq!(
        (dialog.name.as_str(), &dialog.boundary),
        ("outlet", &Boundary::pressure(5.))
    );
    assert!(app.apply_boundary(&dialog));
    each_condition_in_one_place(&app, "outlet placed");
    assert!(app.domain.waiting().is_empty());
    assert!(app.domain.unplaced.is_empty(), "placed: no longer waiting");
    assert_eq!(
        texts(&app.solve_needs()),
        ["Mesh: Create the case in Geometry."]
    );
}

/// One rule for waiting conditions (docs/adr/0023): the import whose faces
/// take a condition takes it out of the waiting ones, and Undo of that
/// import puts it back. Replacing the model then never brings a template's
/// condition back to wait, edited or not: a condition whose faces are gone
/// goes as any placed condition does.
#[test]
fn a_replaced_model_does_not_bring_back_a_template_condition() {
    for edited in [false, true] {
        let root = crate::test_dirs::tempdir().unwrap();
        let mut app = start_with(INTERNAL_FLOW, root.path(), &pipe_stl(root.path()));
        assert!(app.domain.unplaced.is_empty(), "taken by the pipe's ends");
        // Undo of the import puts the template's conditions back to wait.
        assert_eq!(app.history.undo_names(), [commands::IMPORT_GEOMETRY]);
        app.undo();
        drain(&mut app);
        each_condition_in_one_place(&app, "import undone");
        let names: Vec<&str> = app
            .domain
            .waiting()
            .iter()
            .map(|(n, _)| n.as_str())
            .collect();
        assert_eq!(names, ["inlet", "outlet"]);
        // Back to no model: each condition is in one place, waiting, not
        // also a row of the table the import filled.
        let flow = app.domain.setup.internal.as_ref().unwrap();
        assert!(!flow.boundaries.contains_key("inlet"), "{flow:?}");
        // Exactly the table before the import: the template's, empty, with
        // no row of the removed model's regions (#124).
        assert!(flow.boundaries.is_empty(), "{flow:?}");
        let setup = app.setup_value();
        assert!(
            setup[fluidcraft::template::UNPLACED_CONDITIONS]
                .get("inlet")
                .is_some(),
            "{setup}"
        );
        assert!(
            setup["domain_setup"]["internal"]["boundaries"]
                .get("inlet")
                .is_none(),
            "{setup}"
        );
        app.redo();
        drain(&mut app);
        each_condition_in_one_place(&app, "import redone");
        assert!(app.domain.unplaced.is_empty());
        let flow = app.domain.setup.internal.as_ref().unwrap();
        assert!(flow.boundaries.contains_key("inlet"), "{flow:?}");
        if edited {
            app.open_boundary_dialog(
                Some(Subject::Region {
                    original: Some("inlet".into()),
                }),
                None,
            );
            let mut dialog = app.boundary_dialog.take().expect("opened");
            dialog.boundary = Boundary::velocity(0.3);
            assert!(app.apply_boundary(&dialog), "{}", app.status);
        }
        app.import_model_command(cube_stl(root.path()), None);
        drain(&mut app);
        assert!(app.preview_ready(), "{} {}", app.status, app.detail);
        each_condition_in_one_place(&app, "replaced");
        assert!(app.domain.waiting().is_empty(), "edited: {edited}");
        let flow = app.domain.setup.internal.as_ref().unwrap();
        assert!(!flow.boundaries.contains_key("inlet"), "edited: {edited}");
        assert!(
            !texts(&app.solve_needs())
                .iter()
                .any(|t| t.contains("on faces")),
            "edited: {edited}: {:?}",
            app.solve_needs()
        );
        // Undo of the replacement: the pipe, its inlet on its faces again
        // with its value (#124) and nothing waiting.
        app.undo();
        drain(&mut app);
        each_condition_in_one_place(&app, "replacement undone");
        assert!(app.domain.waiting().is_empty(), "edited: {edited}");
        let flow = app.domain.setup.internal.as_ref().unwrap();
        let speed = if edited { 0.3 } else { 0.1 };
        assert_eq!(
            flow.boundaries.get("inlet"),
            Some(&Boundary::velocity(speed)),
            "edited: {edited}"
        );
    }
}

/// Undo of a switch to External flow, then of the first import: the switch
/// is its own command (#125), undone first, so back in Internal flow with
/// no model each condition is in one place only, waiting and not also a
/// row the import filled, on screen and in the saved setup.
#[test]
fn undo_of_a_flow_switch_and_the_import_leaves_each_condition_in_one_place() {
    let root = crate::test_dirs::tempdir().unwrap();
    let mut app = start_with(INTERNAL_FLOW, root.path(), &pipe_stl(root.path()));
    assert!(app.domain.unplaced.is_empty(), "taken by the pipe's ends");
    app.set_flow_type(false);
    each_condition_in_one_place(&app, "external");
    assert!(!app.domain.internal());
    assert_eq!(
        app.history.undo_names(),
        [commands::IMPORT_GEOMETRY, commands::CHANGE_FLOW_TYPE]
    );
    app.undo();
    each_condition_in_one_place(&app, "switch undone");
    assert!(app.domain.internal());
    app.undo();
    drain(&mut app);
    each_condition_in_one_place(&app, "import undone");
    assert!(app.domain.internal());
    let waiting: Vec<&str> = (app.domain.waiting().iter())
        .map(|(n, _)| n.as_str())
        .collect();
    assert_eq!(waiting, ["inlet", "outlet"]);
    let flow = app.domain.setup.internal.as_ref().unwrap();
    for name in ["inlet", "outlet", "wall"] {
        assert!(!flow.boundaries.contains_key(name), "{name}: {flow:?}");
    }
    let setup = app.setup_value();
    for name in ["inlet", "outlet"] {
        let waits = setup[fluidcraft::template::UNPLACED_CONDITIONS]
            .get(name)
            .is_some();
        let row = setup["domain_setup"]["internal"]["boundaries"]
            .get(name)
            .is_some();
        assert!(waits && !row, "{name}: {setup}");
    }
}

/// The flow switch that builds Internal flow's table from a model's regions
/// puts a waiting condition on the faces of its name, as Import geometry
/// does, and it waits no more. Reached with no Undo: the Internal flow
/// template with no model, External flow, Save, reopen (the kept table is
/// not saved), the pipe imported while External flow has no table, then
/// Internal flow.
#[test]
fn internal_flow_built_after_a_reopen_takes_the_waiting_conditions() -> anyhow::Result<()> {
    let root = crate::test_dirs::tempdir()?;
    let mut app = start(INTERNAL_FLOW, root.path());
    each_condition_in_one_place(&app, "template");
    app.set_flow_type(false);
    each_condition_in_one_place(&app, "external");
    let path = root.path().join("study.flc");
    drain(&mut app);
    app.save_document(path.clone())?;
    drain(&mut app);
    let mut app = Workspace::default();
    app.open_document(path, false)?;
    drain(&mut app);
    assert!(!app.domain.internal() && app.domain.internal_draft().is_none());
    assert_eq!(app.domain.unplaced.len(), 2, "saved as waiting");
    each_condition_in_one_place(&app, "reopened");
    app.import_model_command(pipe_stl(root.path()), None);
    drain(&mut app);
    assert!(app.preview_ready(), "{} {}", app.status, app.detail);
    assert_eq!(app.domain.condition_table(), None, "no table to fill");
    each_condition_in_one_place(&app, "imported");
    app.set_flow_type(true);
    let flow = app.domain.setup.internal.as_ref().unwrap();
    assert_eq!(flow.boundaries.get("inlet"), Some(&Boundary::velocity(0.1)));
    assert_eq!(flow.boundaries.get("outlet"), Some(&Boundary::pressure(0.)));
    assert!(app.domain.unplaced.is_empty(), "{:?}", app.domain.unplaced);
    assert!(app.domain.waiting().is_empty());
    let setup = app.setup_value();
    assert_eq!(
        setup[fluidcraft::template::UNPLACED_CONDITIONS],
        serde_json::json!({})
    );
    for name in ["inlet", "outlet"] {
        let row = &setup["domain_setup"]["internal"]["boundaries"][name];
        assert!(!row.is_null(), "{name}: {setup}");
    }
    each_condition_in_one_place(&app, "internal");
    // Undo of the switch (#125): External flow with no table again, and
    // the conditions the switch put on faces wait again, in one place.
    assert_eq!(
        app.history.undo_names(),
        [commands::IMPORT_GEOMETRY, commands::CHANGE_FLOW_TYPE]
    );
    app.undo();
    assert!(!app.domain.internal());
    assert_eq!(app.domain.condition_table(), None);
    let names: Vec<&str> = app.domain.unplaced.keys().map(String::as_str).collect();
    assert_eq!(names, ["inlet", "outlet"]);
    each_condition_in_one_place(&app, "switch undone");
    // Undo of the import: the model goes, the conditions still wait.
    app.undo();
    drain(&mut app);
    each_condition_in_one_place(&app, "import undone");
    assert_eq!(app.domain.unplaced.len(), 2);
    app.redo();
    drain(&mut app);
    app.redo();
    each_condition_in_one_place(&app, "redone");
    assert!(app.domain.internal());
    assert!(app.domain.unplaced.is_empty(), "{:?}", app.domain.unplaced);
    Ok(())
}

/// A condition already on faces is not saved as waiting: neither in the
/// study's document nor by Save setup as template….
#[test]
fn conditions_on_faces_are_not_saved_as_waiting() -> anyhow::Result<()> {
    let root = crate::test_dirs::tempdir()?;
    let mut app = start_with(INTERNAL_FLOW, root.path(), &pipe_stl(root.path()));
    let setup = app.setup_value();
    assert_eq!(
        setup[fluidcraft::template::UNPLACED_CONDITIONS],
        serde_json::json!({})
    );
    let mut again = Workspace::default();
    again.apply_setup_value(&setup, false);
    assert!(again.domain.unplaced.is_empty());
    let file = root.path().join("again.flc");
    app.sync_document(false)?;
    app.export_template(file.clone())?;
    drain(&mut app);
    let mut opened = Workspace::default();
    opened.open_document(file, false)?;
    drain(&mut opened);
    each_condition_in_one_place(&opened, "template opened");
    assert!(opened.domain.unplaced.is_empty());
    assert!(opened.domain.waiting().is_empty());
    let flow = opened.domain.setup.internal.as_ref().unwrap();
    assert_eq!(flow.boundaries.get("inlet"), Some(&Boundary::velocity(0.1)));
    Ok(())
}

/// External flow: air in the flow box, the first Default solid in the
/// part, the flow box's inlet and outlet, and the box fitted around the
/// first model.
#[test]
fn a_case_from_the_external_flow_template_fits_its_box_around_the_model() {
    let root = crate::test_dirs::tempdir().unwrap();
    let app = start(EXTERNAL_FLOW, root.path());
    assert!(app.domain.enabled && !app.domain.internal());
    assert!(app.domain.fit_to_model, "no model yet");
    assert_eq!(app.materials.reference_of("flow_box"), Some(AIR));
    assert_eq!(app.materials.reference_of("body"), Some(ALUMINIUM));
    let rows: Vec<String> = app.condition_rows().into_iter().map(|r| r.label).collect();
    assert_eq!(
        rows,
        [
            "x-min · Velocity",
            "x-max · Pressure",
            "y-min · Slip/Symmetry",
            "y-max · Slip/Symmetry",
            "z-min · Slip/Symmetry",
            "z-max · Slip/Symmetry"
        ]
    );
    // With a model: the box is fitted around it, once.
    let root = crate::test_dirs::tempdir().unwrap();
    let app = start_with(EXTERNAL_FLOW, root.path(), &pipe_stl(root.path()));
    assert!(!app.domain.fit_to_model);
    let bounds = app.preview_bounds().unwrap();
    let setup = &app.domain.setup;
    assert!(
        setup.validate(Some(bounds)).is_ok(),
        "{:?}",
        setup.validate(Some(bounds))
    );
    assert!((0..3)
        .all(|i| setup.envelope_min[i] < bounds.min[i] && setup.envelope_max[i] > bounds.max[i]));
    assert_eq!(setup.faces, fluidcraft::domain::ExternalFaces::default());
    assert_eq!(app.creation_blocker(), None);
    assert_eq!(
        texts(&app.solve_needs()),
        ["Mesh: Create the case in Geometry."],
        "only the case and its mesh"
    );
}

/// The flow box fit is part of Import geometry (docs/adr/0015): Undo of
/// the import puts back the box and the wish to fit it, Redo fits it again,
/// and the next model imported is fitted in its turn.
#[test]
fn undo_of_the_import_puts_back_the_flow_box_and_its_fit() {
    let root = crate::test_dirs::tempdir().unwrap();
    let mut app = start(EXTERNAL_FLOW, root.path());
    let unfitted = app.domain.setup.clone();
    let cube = cube_stl(root.path());
    app.import_model_command(cube, Some(0.001));
    drain(&mut app);
    assert!(app.preview_ready(), "{} {}", app.status, app.detail);
    assert!(!app.domain.fit_to_model);
    let fitted = app.domain.setup.clone();
    assert_ne!(fitted, unfitted);
    // 20 mm cube (read in single precision): #17's clearances (#169),
    // 5 H = 100 mm upstream and 15 H = 300 mm downstream, and cells as fine
    // as the background mesh's cap allows.
    assert!((fitted.envelope_min[0] + 0.1).abs() < 1e-6, "{fitted:?}");
    assert!((fitted.envelope_max[0] - 0.32).abs() < 1e-6, "{fitted:?}");
    assert!((fitted.cell_size - 0.0035).abs() < 1e-6, "{fitted:?}");
    assert_eq!(app.history.undo_names(), [commands::IMPORT_GEOMETRY]);
    app.undo();
    drain(&mut app);
    assert!(app.geometry.is_empty());
    assert_eq!(app.domain.setup, unfitted);
    assert!(app.domain.fit_to_model, "the next import fits again");
    app.redo();
    drain(&mut app);
    assert_eq!(app.domain.setup, fitted);
    assert!(!app.domain.fit_to_model);
    // Undo, then another model: fitted around it, and undone the same way.
    app.undo();
    drain(&mut app);
    let pipe = root.path().join("pipe.stl");
    std::fs::write(
        &pipe,
        fluidcraft::internal_flow::fixtures::cylinder(5., 30., 32).to_ascii(),
    )
    .unwrap();
    app.import_model_command(pipe.to_string_lossy().into_owned(), Some(0.001));
    drain(&mut app);
    assert!(!app.domain.fit_to_model);
    let bounds = app.preview_bounds().unwrap();
    let other = app.domain.setup.clone();
    assert!((0..3)
        .all(|i| other.envelope_min[i] < bounds.min[i] && other.envelope_max[i] > bounds.max[i]));
    assert_ne!(other, fitted);
    app.undo();
    drain(&mut app);
    assert_eq!(app.domain.setup, unfitted);
    assert!(app.domain.fit_to_model);
}

/// A model imported with no fit to make (a case not from the External
/// flow template) leaves the flow box alone, and so do its Undo and Redo.
#[test]
fn an_import_with_nothing_to_fit_leaves_the_flow_box_alone() {
    let root = crate::test_dirs::tempdir().unwrap();
    let mut app = start(EXTERNAL_FLOW, root.path());
    app.domain.fit_to_model = false;
    let before = app.domain.setup.clone();
    app.import_model_command(cube_stl(root.path()), Some(0.001));
    drain(&mut app);
    assert_eq!(app.domain.setup, before);
    // An edit to the box after the import is the Mesh sizes dialog's
    // Cell size, applied as its own command (#29; #169's box becomes
    // explicit with it): Undo takes the edit back and leaves the import's
    // untouched flow box alone.
    app.open_mesh_dialog(None);
    if let Some(dialog) = app.mesh_dialog.as_mut() {
        dialog.draft.cell_size = 0.003;
    }
    let dialog = app.mesh_dialog.clone().unwrap();
    assert!(app.apply_mesh_dialog(&dialog), "{}", app.status);
    assert_eq!(app.domain.setup.cell_size, 0.003);
    assert_eq!(
        app.history.undo_names().last().copied(),
        Some(commands::EDIT_MESH_SIZES)
    );
    app.undo();
    drain(&mut app);
    assert_ne!(app.domain.setup.cell_size, 0.003);
    assert_eq!(app.domain.setup, before);
    assert!(!app.domain.fit_to_model);
}

/// Save setup as template… writes the template's setup, and opening that
/// file starts an unsaved copy with it, as before.
#[test]
fn a_case_from_a_template_saves_as_a_template_with_the_same_setup() -> anyhow::Result<()> {
    for template in [INTERNAL_FLOW, EXTERNAL_FLOW] {
        let root = crate::test_dirs::tempdir()?;
        let mut app = start(template, root.path());
        let file = root.path().join("again.flc");
        app.sync_document(false)?;
        app.export_template(file.clone())?;
        drain(&mut app);
        let mut opened = Workspace::default();
        opened.open_document(file, false)?;
        drain(&mut opened);
        assert!(opened.documents.path.is_none(), "an unsaved copy");
        assert_eq!(opened.domain.internal(), app.domain.internal());
        assert_eq!(opened.domain.setup, app.domain.setup);
        assert_eq!(opened.domain.unplaced, app.domain.unplaced);
        assert_eq!(opened.domain.fit_to_model, app.domain.fit_to_model);
        assert_eq!(opened.materials, app.materials);
    }
    Ok(())
}

/// A 20 mm cube as an ASCII STL with one unnamed solid: a simple body for
/// External flow.
pub(super) fn cube_stl(dir: &std::path::Path) -> String {
    let s = 20.0_f64;
    let p = |x: u8, y: u8, z: u8| [f64::from(x) * s, f64::from(y) * s, f64::from(z) * s];
    // Each face as two triangles, wound outward.
    let quads = [
        [p(0, 0, 0), p(0, 1, 0), p(1, 1, 0), p(1, 0, 0)],
        [p(0, 0, 1), p(1, 0, 1), p(1, 1, 1), p(0, 1, 1)],
        [p(0, 0, 0), p(1, 0, 0), p(1, 0, 1), p(0, 0, 1)],
        [p(0, 1, 0), p(0, 1, 1), p(1, 1, 1), p(1, 1, 0)],
        [p(0, 0, 0), p(0, 0, 1), p(0, 1, 1), p(0, 1, 0)],
        [p(1, 0, 0), p(1, 1, 0), p(1, 1, 1), p(1, 0, 1)],
    ];
    let mut text = String::from("solid cube\n");
    for q in quads {
        for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
            text += "facet normal 0 0 0\nouter loop\n";
            for v in t {
                text += &format!("vertex {} {} {}\n", v[0], v[1], v[2]);
            }
            text += "endloop\nendfacet\n";
        }
    }
    text += "endsolid cube\n";
    let path = dir.join("cube.stl");
    std::fs::write(&path, text).unwrap();
    path.to_string_lossy().into_owned()
}

/// Wait for the running operation, however long a real mesh or solve takes.
fn finish_job(app: &mut Workspace) {
    let ctx = egui::Context::default();
    while app.job.is_some() || app.preview_read.is_some() || app.documents.persisting() {
        let outcome = app.job.as_mut().and_then(Job::poll);
        app.lifecycle(&ctx, outcome);
        app.poll_persistence(&ctx);
        app.poll_preview();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// #121 acceptance: a case from each template, with a matching model,
/// meshes and solves with OpenFOAM with nothing set beyond the conditions
/// on faces (the pipe's open ends take the Internal flow template's inlet
/// and outlet; the External flow template's box is fitted around the cube).
/// Each run is the generated one, not shortened. FLUIDCRAFT_TEMPLATE_RANKS
/// (default 8) sets the cores, FLUIDCRAFT_TEMPLATE_ONLY one template's id,
/// FLUIDCRAFT_TEMPLATE_KEEP a folder that keeps the studies, and
/// FLUIDCRAFT_TEMPLATE_COPY meshes and solves a copy of the case at a path
/// without spaces.
#[test]
#[ignore = "requires OpenFOAM 14 via FLUIDCRAFT_OPENFOAM_BASHRC; takes minutes"]
fn openfoam_cases_from_both_templates_mesh_and_solve() {
    let _lock = crate::openfoam_lock::openfoam_lock();
    let bashrc = std::env::var("FLUIDCRAFT_OPENFOAM_BASHRC").expect("FLUIDCRAFT_OPENFOAM_BASHRC");
    let ranks: usize = std::env::var("FLUIDCRAFT_TEMPLATE_RANKS").map_or(8, |v| v.parse().unwrap());
    let only = std::env::var("FLUIDCRAFT_TEMPLATE_ONLY").ok();
    let models = crate::test_dirs::tempdir().unwrap();
    for (template, model) in [
        (INTERNAL_FLOW, pipe_fluid()),
        (EXTERNAL_FLOW, cube_stl(models.path())),
    ] {
        let id = &built_in()[template].id;
        if only.as_ref().is_some_and(|o| o != id) {
            continue;
        }
        let root = crate::test_dirs::tempdir().unwrap();
        // The real converter, for the pipe's STEP model.
        let mut app = Workspace {
            converter: None,
            ..Default::default()
        };
        app.prefs.openfoam_bashrc = bashrc.clone();
        app.allow_openfoam_environment();
        app.start_new_study(home::NewStudy {
            model: model.clone(),
            name: "Study 1".into(),
            location: root.path().to_string_lossy().into_owned(),
            template: Some(template),
        });
        // An STL asks for its unit: millimetres, as offered.
        if app.unit_dialog.is_some() {
            app.accept_import();
        }
        finish_job(&mut app);
        assert!(app.preview_ready(), "{id}: {} {}", app.status, app.detail);
        app.ranks = ranks;
        assert_eq!(
            texts(&app.solve_needs()),
            ["Mesh: Create the case in Geometry."],
            "{id}: nothing to set"
        );
        let started = std::time::Instant::now();
        app.start(app.create_command());
        finish_job(&mut app);
        assert!(
            app.status.contains("completed"),
            "{id}: {} {}",
            app.status,
            app.detail
        );
        // OpenFOAM 14 refuses a case path with spaces (fileName::
        // stripInvalid), and a New case's folder is `Design 1/Scenario 1`:
        // with FLUIDCRAFT_TEMPLATE_COPY set, the created case is copied to a
        // path without spaces (OpenFOAM follows a link back to the spaces)
        // and meshed and solved there.
        let mut case = std::path::PathBuf::from(&app.case);
        if std::env::var_os("FLUIDCRAFT_TEMPLATE_COPY").is_some() {
            let copy = models.path().join(format!("{id}-case"));
            let copied = std::process::Command::new("cp")
                .arg("-a")
                .arg(&case)
                .arg(&copy)
                .status()
                .unwrap();
            assert!(copied.success());
            app.case = copy.to_string_lossy().into_owned();
            case = copy;
        }
        app.start(Command::Mesh { path: case.clone() });
        finish_job(&mut app);
        assert!(
            app.status.contains("completed"),
            "{id}: {} {}",
            app.status,
            app.detail
        );
        let owner = std::fs::read_to_string(case.join("constant/polyMesh/owner")).unwrap();
        let cells = owner
            .lines()
            .find(|l| l.contains("note"))
            .unwrap_or_default()
            .to_owned();
        println!(
            "{id}: case and mesh {:.1} s, {cells}",
            started.elapsed().as_secs_f64()
        );
        let started = std::time::Instant::now();
        app.start(app.solve_command());
        finish_job(&mut app);
        assert!(
            app.status.starts_with("Solve completed"),
            "{id}: {} {}",
            app.status,
            app.detail
        );
        println!(
            "{id}: solve {:.1} s on {ranks} ranks: {}",
            started.elapsed().as_secs_f64(),
            app.status
        );
        let report = std::fs::read_to_string(case.join("fluidcraft-run.json")).unwrap();
        println!("{id}: fluidcraft-run.json {report}");
        // Kept for inspection when asked.
        if let Ok(keep) = std::env::var("FLUIDCRAFT_TEMPLATE_KEEP") {
            let to = std::path::Path::new(&keep).join(id);
            let _ = std::fs::remove_dir_all(&to);
            std::fs::rename(root.keep(), &to).unwrap();
            let _ = std::fs::rename(&case, to.join("case-copy"));
        }
    }
}

/// What a flow switch changes, as the app shows and saves it: the flow
/// type, Internal flow's condition table and the one kept while External
/// flow is selected, and the conditions waiting for faces.
type FlowSnapshot = (
    bool,
    Option<BTreeMap<String, Boundary>>,
    Option<BTreeMap<String, Boundary>>,
    BTreeMap<String, Boundary>,
);

fn flow_snapshot(app: &Workspace) -> FlowSnapshot {
    let table = |flow: Option<&fluidcraft::internal_flow::InternalFlow>| {
        flow.map(|flow| flow.boundaries.clone())
    };
    (
        app.domain.internal(),
        table(app.domain.setup.internal.as_ref()),
        table(app.domain.internal_draft()),
        app.domain.unplaced.clone(),
    )
}

/// Undo or Redo once, and read the model again where it was put back.
fn step(app: &mut Workspace, undo: bool) {
    if undo {
        app.undo();
    } else {
        app.redo();
    }
    drain(app);
}

/// Switching the flow type is one named command, Change flow type (#125,
/// docs/adr/0015): after an import, in both directions, Undo puts back the
/// flow type, both condition tables and the waiting conditions, Redo the
/// switch's, and the import's own Undo and Redo, before or after it, are
/// exact too.
#[test]
fn changing_the_flow_type_is_undone_and_redone_in_one_step() {
    for template in [INTERNAL_FLOW, EXTERNAL_FLOW] {
        let root = crate::test_dirs::tempdir().unwrap();
        let mut app = start_with(template, root.path(), &pipe_stl(root.path()));
        let imported = flow_snapshot(&app);
        let internal = imported.0;
        assert_eq!(internal, template == INTERNAL_FLOW);
        app.set_flow_type(!internal);
        let switched = flow_snapshot(&app);
        assert_eq!(switched.0, !internal, "{template}: switched");
        assert_eq!(
            app.history.undo_names(),
            [commands::IMPORT_GEOMETRY, commands::CHANGE_FLOW_TYPE],
            "{template}"
        );
        assert_eq!(commands::undo_label(&app.history), "Undo Change flow type");
        let marked = |app: &Workspace| {
            [GEOMETRY, BOUNDARY_CONDITIONS].map(|stage| app.marks.review.contains(&stage))
        };
        assert_eq!(marked(&app), [true; 2], "{template}: marked for review");
        // Undo the switch, then Redo it.
        step(&mut app, true);
        assert_eq!(flow_snapshot(&app), imported, "{template}: switch undone");
        assert_eq!(marked(&app), [false; 2], "{template}: marks undone");
        each_condition_in_one_place(&app, "switch undone");
        step(&mut app, false);
        assert_eq!(flow_snapshot(&app), switched, "{template}: switch redone");
        assert_eq!(marked(&app), [true; 2], "{template}: marks redone");
        each_condition_in_one_place(&app, "switch redone");
        // Undo both, then Redo both: the import's own ends are as they were.
        step(&mut app, true);
        step(&mut app, true);
        let no_model = flow_snapshot(&app);
        assert_eq!(no_model.0, internal, "{template}: import undone");
        each_condition_in_one_place(&app, "both undone");
        step(&mut app, false);
        assert_eq!(flow_snapshot(&app), imported, "{template}: import redone");
        step(&mut app, false);
        assert_eq!(flow_snapshot(&app), switched, "{template}: both redone");
        each_condition_in_one_place(&app, "both redone");
        // A switch back is a second command, undone on its own.
        app.set_flow_type(internal);
        assert_eq!(flow_snapshot(&app).0, internal, "{template}: back");
        step(&mut app, true);
        assert_eq!(flow_snapshot(&app), switched, "{template}: back undone");
    }
}

/// An External volume edit still being typed when the flow type changes is
/// its own command, recorded before the switch, so Undo takes back the
/// switch first and then the edit (#125, review of #235).
#[test]
fn an_edit_in_progress_is_recorded_before_the_flow_switch() {
    let root = crate::test_dirs::tempdir().unwrap();
    let mut app = start_with(EXTERNAL_FLOW, root.path(), &pipe_stl(root.path()));
    let before = app.volume_state();
    app.begin_volume_edit(commands::EDIT_EXTERNAL_VOLUME, before);
    let cell = app.domain.setup.cell_size;
    app.domain.setup.cell_size = cell * 2.0;
    app.set_flow_type(true);
    assert_eq!(
        app.history.undo_names(),
        [
            commands::IMPORT_GEOMETRY,
            commands::EDIT_EXTERNAL_VOLUME,
            commands::CHANGE_FLOW_TYPE
        ]
    );
    step(&mut app, true);
    assert!(!app.domain.internal(), "the switch is undone first");
    assert_eq!(app.domain.setup.cell_size, cell * 2.0);
    step(&mut app, true);
    assert_eq!(app.domain.setup.cell_size, cell, "then the edit");
}

/// The other order: the flow type switched with no model, then a model
/// imported. Undo takes back the import, then the switch, each to its own
/// state, and Redo applies them again in order (#125).
#[test]
fn a_flow_switch_before_an_import_is_undone_after_it() {
    for template in [INTERNAL_FLOW, EXTERNAL_FLOW] {
        let root = crate::test_dirs::tempdir().unwrap();
        let mut app = start(template, root.path());
        let started = flow_snapshot(&app);
        app.set_flow_type(!started.0);
        let switched = flow_snapshot(&app);
        app.import_model_command(pipe_stl(root.path()), None);
        drain(&mut app);
        if app.unit_dialog.is_some() {
            app.accept_import();
            drain(&mut app);
        }
        assert!(app.preview_ready(), "{} {}", app.status, app.detail);
        let imported = flow_snapshot(&app);
        assert_eq!(
            app.history.undo_names(),
            [commands::CHANGE_FLOW_TYPE, commands::IMPORT_GEOMETRY],
            "{template}"
        );
        step(&mut app, true);
        assert_eq!(flow_snapshot(&app), switched, "{template}: import undone");
        step(&mut app, true);
        assert_eq!(flow_snapshot(&app), started, "{template}: switch undone");
        each_condition_in_one_place(&app, "switch undone");
        step(&mut app, false);
        assert_eq!(flow_snapshot(&app), switched, "{template}: switch redone");
        step(&mut app, false);
        assert_eq!(flow_snapshot(&app), imported, "{template}: import redone");
        each_condition_in_one_place(&app, "import redone");
    }
}
