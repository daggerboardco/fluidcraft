//! The built-in templates (#121, docs/adr/0023): starting a New case from
//! the Internal flow or the External flow template gives its setup; with a
//! model, only the boundary conditions remain to be put on faces; a
//! condition waiting for faces is listed and holds Solve back; and Save
//! setup as template… keeps the template's setup.
use super::boundary_conditions::{Subject, NOT_ON_FACES};
use super::home::tests::drain;
use super::stage_layout_tests::{context, frame, labels};
use super::*;
use fluidcraft::internal_flow::Boundary;
use fluidcraft::template::{built_in, EXTERNAL_FLOW, INTERNAL_FLOW};
use std::collections::BTreeMap;

const WATER: &str = "default/fluid/water";
const AIR: &str = "default/fluid/dry_air";
const ALUMINIUM: &str = "default/solid/aluminium-6061-t6";

/// The pipe example's fluid region (a bent 10 mm bore, in mm).
fn pipe_fluid() -> String {
    concat!(env!("CARGO_MANIFEST_DIR"), "/examples/pipe/fluid.step").into()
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
    assert!(app.preview_ready(), "{} {}", app.status, app.detail);
    app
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
    let root = tempfile::tempdir().unwrap();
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
}

/// The pipe example's geometry: its open ends are guessed as the inlet and
/// the outlet, which take the template's conditions, so Solve needs only
/// the case and its mesh.
#[test]
fn the_internal_flow_template_puts_its_conditions_on_a_pipe_s_open_ends() {
    let root = tempfile::tempdir().unwrap();
    let app = start_with(INTERNAL_FLOW, root.path(), &pipe_fluid());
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

/// A model whose faces are not guessed as an inlet and an outlet: the
/// template's conditions wait, Solve says to put them on faces, and the
/// Boundary condition dialog offers them by name with their values.
#[test]
fn waiting_conditions_are_put_on_faces_or_removed() {
    let root = tempfile::tempdir().unwrap();
    let mut app = start_with(INTERNAL_FLOW, root.path(), &pipe_fluid());
    let inlet_face = app.face_names.iter().position(|n| n == "inlet").unwrap();
    let outlet_face = app.face_names.iter().position(|n| n == "outlet").unwrap();
    // No face guessed: every face a wall.
    let walls = vec!["wall".to_string(); app.face_names.len()];
    app.execute(
        "Name faces",
        commands::Change::FaceNames(commands::FaceNaming {
            names: walls,
            choices: Vec::new(),
        }),
    );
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
    assert_eq!(app.face_names[inlet_face], "inlet");
    let want = "Boundary conditions: Put outlet on faces: select it in the 3D view, then right-click → Boundary condition… Or remove a condition you do not need.";
    assert!(
        texts(&app.solve_needs()).contains(&want),
        "{:?}",
        app.solve_needs()
    );
    // Undo puts it back to waiting; Redo places it again.
    app.undo();
    assert_eq!(app.domain.waiting().len(), 2);
    app.redo();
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
    assert!(app.domain.waiting().is_empty());
    assert!(app.domain.unplaced.is_empty(), "placed: no longer waiting");
    assert_eq!(
        texts(&app.solve_needs()),
        ["Mesh: Create the case in Geometry."]
    );
}

/// External flow: air in the flow box, the first Default solid in the
/// part, the flow box's inlet and outlet, and the box fitted around the
/// first model.
#[test]
fn a_case_from_the_external_flow_template_fits_its_box_around_the_model() {
    let root = tempfile::tempdir().unwrap();
    let app = start(EXTERNAL_FLOW, root.path());
    assert!(app.domain.enabled && !app.domain.internal());
    assert!(app.domain.fit_to_model, "no model yet");
    assert_eq!(app.materials.reference_of("flow_box"), Some(AIR));
    assert_eq!(app.materials.reference_of("body"), Some(ALUMINIUM));
    let rows: Vec<String> = app.condition_rows().into_iter().map(|r| r.label).collect();
    assert_eq!(rows, ["inlet · Velocity", "outlet · Pressure"]);
    // With a model: the box is fitted around it, once.
    let root = tempfile::tempdir().unwrap();
    let app = start_with(EXTERNAL_FLOW, root.path(), &pipe_fluid());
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
    assert_eq!(setup.inlet_velocity, [0.1, 0., 0.]);
    assert_eq!(app.creation_blocker(), None);
    assert_eq!(
        texts(&app.solve_needs()),
        ["Mesh: Create the case in Geometry."],
        "only the case and its mesh"
    );
}

/// Save setup as template… writes the template's setup, and opening that
/// file starts an unsaved copy with it, as before.
#[test]
fn a_case_from_a_template_saves_as_a_template_with_the_same_setup() -> anyhow::Result<()> {
    for template in [INTERNAL_FLOW, EXTERNAL_FLOW] {
        let root = tempfile::tempdir()?;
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
