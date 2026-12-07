//! Boundary conditions on faces (#150): the listed conditions and the
//! automatic walls, the named commands and their Undo, the dialog's rules,
//! STL regions, the flow box, the striped colours and legend, and the
//! keyboard, pointer and screen-reader routes at 900×600 and 1280×800.
use super::super::study_tree::Branch;
use super::*;
use crate::geometry_import::gui_tests::{click_at, face_point, step_pipe};
use crate::stage_layout_tests::{context, focus_label, frame_at, key, labels, tree_row_to, SIZES};
use egui::accesskit::Role;
use fluidcraft::domain::Face;
use fluidcraft::internal_flow::{Boundary, InternalFlow, Profile};

const NONE: egui::Modifiers = egui::Modifiers::NONE;

/// The STEP pipe (faces outlet, inlet, wall, wall) on Boundary conditions.
fn pipe(name: &str) -> (Workspace, std::path::PathBuf) {
    let (mut app, root) = step_pipe(name);
    app.domain.set_internal(true);
    app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
    app.history.clear();
    (app, root)
}

fn boundaries(app: &Workspace) -> BTreeMap<String, Boundary> {
    app.domain
        .setup
        .internal
        .as_ref()
        .unwrap()
        .boundaries
        .clone()
}

/// The guessed inlet and outlet are listed with their types; the walls are
/// not, and the legend counts them.
#[test]
fn conditions_are_listed_and_the_walls_are_not() {
    let (app, root) = pipe("bc-listed");
    assert_eq!(app.face_names, ["outlet", "inlet", "wall", "wall"]);
    let rows = app.condition_rows();
    let labels: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(labels, ["inlet · Velocity", "outlet · Pressure"]);
    assert_eq!(
        rows[0].description,
        "Velocity 0.1 m/s. 1 face. Shift+F10 to edit or remove."
    );
    assert_eq!(
        rows[1].description,
        "Pressure 0 Pa (gage, static). 1 face. Shift+F10 to edit or remove."
    );
    assert_eq!(
        app.branch_settings(Branch::BoundaryConditions),
        "2 conditions"
    );
    let legend: Vec<String> = app.condition_legend().into_iter().map(|(_, t)| t).collect();
    assert_eq!(
        legend,
        [
            "inlet · Velocity · 1 face",
            "outlet · Pressure · 1 face",
            "Walls · 2 faces"
        ]
    );
    // Conditions are striped in their colours; walls are plain grey.
    let paint = app.condition_colours();
    assert!(paint[0].1 && paint[1].1, "conditions are striped");
    assert_eq!(paint[2], (Color32::from_gray(170), false));
    assert_ne!(paint[0].0, paint[1].0);
    let _ = std::fs::remove_dir_all(root);
}

/// Faces selected in the view get a new condition: one named command that
/// names the faces and sets the condition; Undo puts both back.
#[test]
fn a_condition_on_selected_faces_is_one_command_with_its_faces() {
    let (mut app, root) = pipe("bc-new");
    app.face_selection.toggle(3);
    app.open_boundary_dialog(None, None);
    let mut dialog = app.boundary_dialog.take().expect("opened");
    assert_eq!(dialog.subject, Subject::Region { original: None });
    assert_eq!(dialog.name, "opening", "a free name");
    assert_eq!(dialog.faces, [3]);
    dialog.boundary = Boundary::PressureOutlet {
        pressure_pa: 0.0,
        absolute: false,
        total: true,
    };
    assert!(app.apply_boundary(&dialog));
    assert_eq!(app.face_names, ["outlet", "inlet", "wall", "opening"]);
    assert_eq!(
        boundaries(&app).get("opening"),
        Some(&Boundary::PressureOutlet {
            pressure_pa: 0.0,
            absolute: false,
            total: true
        })
    );
    assert_eq!(
        app.regions.as_deref().unwrap(),
        ["outlet", "inlet", "wall", "opening"]
    );
    assert_eq!(app.history.undo_names(), vec![commands::BOUNDARY_CONDITION]);
    assert!(app.face_selection.is_empty(), "the selection is used up");
    assert!(!app.apply_boundary(&dialog), "nothing changes again");
    app.undo();
    assert_eq!(app.face_names, ["outlet", "inlet", "wall", "wall"]);
    assert!(!boundaries(&app).contains_key("opening"));
    assert!(
        app.status
            .contains("Boundary conditions: inlet Velocity 0.1 m/s; outlet Pressure 0 Pa"),
        "{}",
        app.status
    );
    app.redo();
    assert_eq!(app.face_names[3], "opening");
    assert!(boundaries(&app).contains_key("opening"));
    // The case is written with the new patch.
    let flow = app.domain.setup.internal.as_ref().unwrap();
    assert!(flow.validate().is_ok());
    let _ = std::fs::remove_dir_all(root);
}

/// Faces that all have one condition open it; renaming moves its faces and
/// its settings to the new name; unticking a face makes it a wall again.
#[test]
fn editing_a_condition_renames_it_and_left_out_faces_become_walls() {
    let (mut app, root) = pipe("bc-edit");
    app.face_selection.toggle(1);
    app.open_boundary_dialog(None, None);
    let mut dialog = app.boundary_dialog.take().unwrap();
    assert_eq!(
        dialog.subject,
        Subject::Region {
            original: Some("inlet".into())
        }
    );
    dialog.name = "pipe_in".into();
    dialog.boundary = Boundary::VelocityInlet {
        speed: 0.3,
        profile: Profile::FullyDeveloped,
        reverse: false,
    };
    dialog.faces = vec![1, 2];
    assert!(app.apply_boundary(&dialog));
    assert_eq!(app.face_names, ["outlet", "pipe_in", "pipe_in", "wall"]);
    let map = boundaries(&app);
    assert!(!map.contains_key("inlet"));
    assert_eq!(map["pipe_in"], dialog.boundary);
    assert_eq!(map["wall"], Boundary::Wall {});
    // Untick a face: it goes back to the walls.
    app.open_boundary_dialog(
        Some(Subject::Region {
            original: Some("pipe_in".into()),
        }),
        None,
    );
    let mut dialog = app.boundary_dialog.take().unwrap();
    assert_eq!(dialog.faces, [1, 2]);
    dialog.faces = vec![1];
    assert!(app.apply_boundary(&dialog));
    assert_eq!(app.face_names, ["outlet", "pipe_in", "wall", "wall"]);
    let _ = std::fs::remove_dir_all(root);
}

/// The dialog refuses a bad name, the walls' name and no faces, saying why,
/// and records nothing.
#[test]
fn bad_names_and_no_faces_are_refused_with_the_reason() {
    let (mut app, root) = pipe("bc-refused");
    app.face_selection.toggle(2);
    app.open_boundary_dialog(None, None);
    let mut dialog = app.boundary_dialog.take().unwrap();
    for (name, why) in [
        ("2in", "must start with a letter"),
        ("wall", "automatic walls"),
        ("", "must start with a letter"),
    ] {
        dialog.name = name.into();
        assert!(!app.apply_boundary(&dialog), "{name}");
        assert!(app.status.contains(why), "{name}: {}", app.status);
    }
    dialog.name = "side".into();
    dialog.faces.clear();
    assert!(!app.apply_boundary(&dialog));
    assert_eq!(app.status, NO_FACES);
    assert!(app.history.undo_names().is_empty());
    // Nothing selected: the dialog opens with no face ticked (its face
    // list is the keyboard route), and Apply says what is missing.
    app.face_selection.clear();
    assert!(app.boundary_menu_items()[0].enabled);
    app.open_boundary_dialog(None, None);
    let dialog = app.boundary_dialog.take().expect("opened");
    assert!(dialog.faces.is_empty());
    assert!(!app.apply_boundary(&dialog));
    assert_eq!(app.status, NO_FACES);
    let _ = std::fs::remove_dir_all(root);
}

/// Remove boundary condition: its faces become walls, Solve is blocked
/// for an inflow with no pressure, and Undo puts it back.
#[test]
fn removing_the_outlet_makes_its_faces_walls_and_blocks_an_inflow() {
    let (mut app, root) = pipe("bc-remove");
    assert!(app.remove_condition("outlet"));
    assert_eq!(app.face_names, ["wall", "inlet", "wall", "wall"]);
    assert!(!boundaries(&app).contains_key("outlet"));
    assert_eq!(
        app.history.undo_names(),
        vec![commands::REMOVE_BOUNDARY_CONDITION]
    );
    assert!(
        matches!(
            app.branch_mark(Branch::BoundaryConditions),
            study_tree::Mark::Needs(why) if why.contains("no pressure condition")
        ),
        "{:?}",
        app.branch_mark(Branch::BoundaryConditions)
    );
    // Solve's readiness list says it once, plainly, as a link to the branch.
    let needs = app.solve_needs();
    let need = (needs.iter())
        .find(|n| n.stage == Some(BOUNDARY_CONDITIONS))
        .expect("Boundary conditions holds Solve back");
    assert_eq!(
        need.text,
        fluidcraft::internal_flow::NO_PRESSURE,
        "{needs:?}"
    );
    assert!(
        !(needs.iter())
            .any(|n| n.stage != Some(BOUNDARY_CONDITIONS) && n.text.contains("pressure")),
        "said once: {needs:?}"
    );
    app.undo();
    assert_eq!(app.face_names, ["outlet", "inlet", "wall", "wall"]);
    assert_eq!(boundaries(&app)["outlet"], Boundary::pressure(0.0));
    let _ = std::fs::remove_dir_all(root);
}

/// A closed box (no velocity, flow rate or pressure condition) only warns:
/// the branch says so and stays ticked, Solve is not held back by it, and
/// Solve's start says the warning.
#[test]
fn a_closed_box_only_warns() {
    let (mut app, root) = pipe("bc-closed");
    assert!(app.boundary_warnings().is_empty());
    for name in ["inlet", "outlet"] {
        app.open_boundary_dialog(
            Some(Subject::Region {
                original: Some(name.into()),
            }),
            None,
        );
        let mut dialog = app.boundary_dialog.take().unwrap();
        dialog.boundary = Boundary::Slip {};
        assert!(app.apply_boundary(&dialog), "{}", app.status);
    }
    assert_eq!(
        app.boundary_warnings(),
        vec![fluidcraft::internal_flow::CLOSED_BOX]
    );
    assert_eq!(
        app.branch_mark(Branch::BoundaryConditions),
        study_tree::Mark::Done
    );
    assert!(
        !(app.solve_needs().iter()).any(|n| n.stage == Some(BOUNDARY_CONDITIONS)),
        "{:?}",
        app.solve_needs()
    );
    assert_eq!(
        app.branch_settings(Branch::BoundaryConditions),
        "2 conditions · closed box"
    );
    assert!(
        app.branch_description(Branch::BoundaryConditions)
            .contains(fluidcraft::internal_flow::CLOSED_BOX),
        "{}",
        app.branch_description(Branch::BoundaryConditions)
    );
    app.status = "Solving".into();
    app.say_solve_warnings();
    assert_eq!(
        app.status,
        format!("Solving {}", fluidcraft::internal_flow::CLOSED_BOX)
    );
    let _ = std::fs::remove_dir_all(root);
}

/// An STL's regions come named from its file: every region is listed (also
/// one named wall) and only its settings change; Remove makes it a wall.
#[test]
fn an_stl_lists_its_named_regions_and_keeps_their_names() {
    let mut app = Workspace::default();
    app.domain.set_internal(true);
    let mut flow = InternalFlow::default();
    flow.assign_regions(&["inlet", "outlet", "wall"]);
    app.domain.setup.internal = Some(flow);
    assert!(app.face_names.is_empty());
    let names: Vec<String> = app.condition_rows().into_iter().map(|r| r.name).collect();
    assert_eq!(names, ["inlet", "outlet", "wall"]);
    app.open_boundary_dialog(
        Some(Subject::Region {
            original: Some("wall".into()),
        }),
        None,
    );
    let mut dialog = app.boundary_dialog.take().unwrap();
    assert_eq!(
        dialog.boundary,
        Boundary::velocity(0.1),
        "a wall opens as a velocity"
    );
    dialog.boundary = Boundary::Slip {};
    dialog.name = "ignored".into();
    assert!(app.apply_boundary(&dialog));
    assert_eq!(boundaries(&app)["wall"], Boundary::Slip {});
    assert!(!boundaries(&app).contains_key("ignored"));
    assert!(app.remove_condition("inlet"));
    assert_eq!(boundaries(&app)["inlet"], Boundary::Wall {});
    // Selecting faces is a STEP model's: the branch says so.
    app.open_boundary_dialog(None, None);
    assert!(app.boundary_dialog.is_none());
    assert!(app.status.contains("named in its file"), "{}", app.status);
}

/// External flow on Boundary conditions, its size set or not.
fn external(size_set: bool) -> Workspace {
    let mut app = Workspace::default();
    app.domain.enabled = size_set;
    app.domain.set_internal(false);
    app.history.clear();
    app
}

/// The External volume's six faces are listed under Boundary conditions
/// whether or not its size is set (#182), each with its condition; a new
/// study has the inlet on x-min, the outlet on x-max and Slip/Symmetry on
/// the other four. A face is not removed, only edited.
#[test]
fn the_six_faces_are_listed_with_or_without_a_set_size() {
    for size_set in [false, true] {
        let app = external(size_set);
        let rows = app.condition_rows();
        let labels: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "x-min · Velocity",
                "x-max · Pressure",
                "y-min · Slip/Symmetry",
                "y-max · Slip/Symmetry",
                "z-min · Slip/Symmetry",
                "z-max · Slip/Symmetry",
            ],
            "size set: {size_set}"
        );
        assert_eq!(rows[0].subject, Subject::Face(Face::XMin));
        assert_eq!(
            rows[0].description,
            "External volume face x-min. Velocity 0.1 m/s. Enter or Shift+F10 to edit."
        );
        assert_eq!(
            rows[1].description,
            "External volume face x-max. Pressure 0 Pa (gage, static). Enter or Shift+F10 to edit."
        );
        for row in &rows {
            let items = Workspace::condition_menu_items(row);
            assert_eq!(
                items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
                ["edit_boundary"]
            );
        }
        assert_eq!(
            app.branch_settings(Branch::BoundaryConditions),
            "x-min 0.1 m/s → x-max"
        );
        // The faces' legend in the 3D view (#184).
        let legend: Vec<String> = app.condition_legend().into_iter().map(|(_, t)| t).collect();
        assert_eq!(legend[0], "Velocity · x-min", "size set: {size_set}");
    }
}

/// A new study's tree lists the six faces open under Boundary conditions
/// at both sizes, as tree items one level below it (#182): selectable and
/// editable without opening anything first.
#[test]
fn a_new_study_lists_the_six_faces_open_in_the_tree() {
    use crate::stage_layout_tests::reveal_row;
    let ctx = context();
    for size in SIZES {
        let mut app = Workspace {
            home_page: false,
            ..Default::default()
        };
        app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
        frame_at(&mut app, &ctx, size, vec![]);
        let out = reveal_row(&mut app, &ctx, size, Branch::BoundaryConditions.id());
        let tree = out.platform_output.accesskit_update.unwrap();
        let item = |label: &str| {
            (tree.nodes.iter())
                .find(|(_, n)| n.role() == Role::TreeItem && n.label() == Some(label))
                .map(|(_, n)| n.clone())
                .unwrap_or_else(|| panic!("{size:?}: no tree item {label}"))
        };
        let branch = item("Boundary conditions");
        assert_eq!(branch.is_expanded(), Some(true), "{size:?}");
        for row in app.condition_rows() {
            let node = item(&row.label);
            assert_eq!(
                node.level(),
                Some(branch.level().unwrap() + 1),
                "{}",
                row.label
            );
        }
        assert_eq!(app.condition_rows().len(), 6);
    }
}

/// Every face takes each type the dialog offers, a no-slip wall too, as
/// one named command that Undo and Redo reverse (ADR 0015).
#[test]
fn every_face_takes_each_type_as_one_undoable_command() {
    assert_eq!(FACE_TYPES.len(), 6);
    for face in Face::ALL {
        for kind in FACE_TYPES {
            let mut app = external(true);
            let before = app.domain.setup.faces.clone();
            app.open_boundary_dialog(Some(Subject::Face(face)), None);
            let mut dialog = app.boundary_dialog.take().expect("opened");
            assert_eq!(dialog.name, face.key());
            assert_eq!(&dialog.boundary, before.get(face));
            dialog.boundary = start(kind);
            let changed = &dialog.boundary != before.get(face);
            assert_eq!(app.apply_boundary(&dialog), changed, "{face:?} {kind}");
            assert_eq!(app.domain.setup.faces.get(face), &start(kind));
            if !changed {
                continue;
            }
            assert_eq!(app.history.undo_names(), vec![commands::BOUNDARY_CONDITION]);
            app.undo();
            assert_eq!(app.domain.setup.faces, before, "{face:?} {kind}");
            app.redo();
            assert_eq!(
                app.domain.setup.faces.get(face),
                &start(kind),
                "{face:?} {kind}"
            );
        }
    }
}

/// The inlet and outlet move to other faces: a Velocity on y-max and a
/// Pressure on y-min with x-min and x-max Slip/Symmetry is ready to solve;
/// a Wall on z-min alone gives a ground plane.
#[test]
fn the_inlet_and_outlet_can_move_to_any_face() {
    let mut app = external(false);
    for (face, boundary) in [
        (Face::YMax, Boundary::velocity(2.0)),
        (Face::YMin, Boundary::pressure(0.0)),
        (Face::XMin, Boundary::Slip {}),
        (Face::XMax, Boundary::Slip {}),
        (Face::ZMin, Boundary::Wall {}),
    ] {
        app.open_boundary_dialog(Some(Subject::Face(face)), None);
        let mut dialog = app.boundary_dialog.take().unwrap();
        dialog.boundary = boundary;
        assert!(app.apply_boundary(&dialog), "{face:?}: {}", app.status);
    }
    assert_eq!(app.history.undo_names().len(), 5);
    assert!(
        !(app.solve_needs().iter()).any(|n| n.stage == Some(BOUNDARY_CONDITIONS)),
        "{:?}",
        app.solve_needs()
    );
    assert_eq!(
        app.branch_settings(Branch::BoundaryConditions),
        "y-max 2 m/s → y-min"
    );
    assert_eq!(app.condition_rows()[4].label, "z-min · No-slip wall");
}

/// Solve is blocked until the faces have flow coming in and a pressure
/// condition, each time with what is missing named, said once as a link to
/// Boundary conditions. Only Solve: creating the case is not held back
/// (docs/adr/0010).
#[test]
fn solve_is_blocked_without_an_inflow_and_a_pressure() {
    use fluidcraft::domain::{NO_INFLOW, NO_INFLOW_OR_PRESSURE, NO_PRESSURE};
    let table = [
        (vec![(Face::XMax, Boundary::Wall {})], NO_PRESSURE),
        (vec![(Face::XMin, Boundary::Slip {})], NO_INFLOW),
        (
            vec![
                (Face::XMin, Boundary::Wall {}),
                (Face::XMax, Boundary::Slip {}),
            ],
            NO_INFLOW_OR_PRESSURE,
        ),
    ];
    for (set, why) in table {
        let mut app = external(false);
        app.case = "case".into();
        for (face, boundary) in set {
            app.domain.setup.faces.set(face, boundary);
        }
        assert!(
            matches!(
                app.branch_mark(Branch::BoundaryConditions),
                study_tree::Mark::Needs(ref text) if why.ends_with(text.as_str())
            ),
            "{why}: {:?}",
            app.branch_mark(Branch::BoundaryConditions)
        );
        let needs = app.solve_needs();
        let need = (needs.iter())
            .find(|n| n.stage == Some(BOUNDARY_CONDITIONS))
            .expect("Boundary conditions holds Solve back");
        assert_eq!(need.text, why, "{needs:?}");
        assert_eq!(app.creation_blocker(), None, "{why}");
    }
}

/// The routes to a face's dialog (#182): Enter on its row, a double-click
/// on it, and Boundary condition… on the branch once the row is selected;
/// without a selected face, Boundary condition… says what to do. The
/// dialog is named after the face and offers the six types.
#[test]
fn enter_double_click_and_boundary_condition_edit_the_selected_face() {
    let ctx = context();
    for size in SIZES {
        // Enter on the row.
        let mut app = external(false);
        app.home_page = false;
        app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
        frame_at(&mut app, &ctx, size, vec![]);
        // The faces are listed, open, under the branch.
        assert!(
            tree_row_to(&mut app, &ctx, size, "z-min · Slip/Symmetry"),
            "{size:?}"
        );
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
        frame_at(&mut app, &ctx, size, vec![]);
        let dialog = app.boundary_dialog.as_ref().unwrap_or_else(|| {
            panic!("{size:?}: Enter opens it: {} / {:?}", app.status, app.stage)
        });
        assert_eq!(dialog.subject, Subject::Face(Face::ZMin), "{size:?}");
        let out = frame_at(&mut app, &ctx, size, vec![]);
        let t = out.platform_output.accesskit_update.clone().unwrap();
        assert!(
            t.nodes.iter().any(|(_, n)| n.role() == Role::Dialog
                && n.label() == Some("Boundary condition: External volume face z-min")),
            "{size:?}: the dialog is named"
        );
        on_screen(&out, "Close", size);
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Escape, NONE)]);
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(app.boundary_dialog.is_none(), "{size:?}: closed");

        // A double-click on the row.
        let mut app = external(true);
        app.home_page = false;
        app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
        frame_at(&mut app, &ctx, size, vec![]);
        let row = crate::geometry_import::gui_tests::node_centre(
            frame_at(&mut app, &ctx, size, vec![]),
            "y-max · Slip/Symmetry",
        );
        for _ in 0..2 {
            click_at(
                &mut app,
                &ctx,
                size,
                row,
                egui::PointerButton::Primary,
                NONE,
            );
        }
        frame_at(&mut app, &ctx, size, vec![]);
        let dialog = app
            .boundary_dialog
            .as_ref()
            .expect("a double-click opens it");
        assert_eq!(dialog.subject, Subject::Face(Face::YMax), "{size:?}");
    }
    // Boundary condition… on the branch: the selected face, else guidance.
    let mut app = external(false);
    let item = &app.boundary_menu_items()[0];
    assert!(!item.enabled);
    assert_eq!(item.tip.as_deref(), Some(SELECT_A_FACE));
    app.open_boundary_dialog(None, None);
    assert!(app.boundary_dialog.is_none());
    assert_eq!(app.status, SELECT_A_FACE);
    app.condition_row_event(1, None, None);
    assert!(app.boundary_menu_items()[0].enabled);
    app.open_boundary_dialog(None, None);
    assert_eq!(
        app.boundary_dialog.as_ref().map(|d| &d.subject),
        Some(&Subject::Face(Face::XMax))
    );
}

/// A face's value that can't apply is said in the dialog, not applied.
#[test]
fn a_face_value_that_cannot_apply_is_refused_with_the_reason() {
    let mut app = external(true);
    app.open_boundary_dialog(Some(Subject::Face(Face::XMin)), None);
    let mut dialog = app.boundary_dialog.take().unwrap();
    dialog.boundary = Boundary::velocity(0.0);
    assert!(!app.apply_boundary(&dialog));
    assert!(
        app.status.contains("`x-min` needs a speed above 0"),
        "{}",
        app.status
    );
    assert!(app.history.undo_names().is_empty());
}

/// Boundary conditions has no task pane, and nothing on Geometry names
/// faces any more: no face toolbar, no Name faces… item.
#[test]
fn the_panel_and_the_separate_region_naming_are_gone() {
    let (mut app, root) = pipe("bc-no-panel");
    let ctx = context();
    for size in SIZES {
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        assert!(
            !names.iter().any(|l| l.starts_with("Boundary type for")),
            "{size:?}: no table"
        );
        assert!(!names.iter().any(|l| l.starts_with("Assign selection to")));
    }
    assert!(!app
        .geometry_menu_items()
        .iter()
        .any(|i| i.label.starts_with("Name faces")));
    let _ = std::fs::remove_dir_all(root);
}

/// Pointer route: click a face on Boundary conditions, right-click opens
/// the menu with Boundary condition…, which opens the dialog on it.
#[test]
fn a_right_click_on_a_face_offers_boundary_condition() {
    let ctx = context();
    for size in SIZES {
        let (mut app, root) = pipe("bc-pointer");
        frame_at(&mut app, &ctx, size, vec![]);
        frame_at(&mut app, &ctx, size, vec![]);
        let wall = face_point(&app, 3);
        click_at(
            &mut app,
            &ctx,
            size,
            wall,
            egui::PointerButton::Secondary,
            NONE,
        );
        assert_eq!(app.face_selection.faces(), [3], "{size:?}");
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        assert!(names.iter().any(|l| l == "1 face selected"), "{size:?}");
        let item = crate::geometry_import::gui_tests::node_centre(
            frame_at(&mut app, &ctx, size, vec![]),
            BOUNDARY_CONDITION_ITEM,
        );
        click_at(
            &mut app,
            &ctx,
            size,
            item,
            egui::PointerButton::Primary,
            NONE,
        );
        frame_at(&mut app, &ctx, size, vec![]);
        let dialog = app.boundary_dialog.as_ref().expect("opened");
        assert_eq!(dialog.faces, [3], "{size:?}");
        let _ = std::fs::remove_dir_all(root);
    }
}

/// Keyboard and screen-reader route: Shift+F10 (or the Menu key) on a
/// condition's row opens its menu; Edit boundary condition… opens the
/// dialog, named, with focus on Name and every control on screen; Escape
/// closes it and focus returns to the row.
#[test]
fn a_condition_row_is_a_keyboard_and_screen_reader_route() {
    let ctx = context();
    for size in SIZES {
        for menu_key in [
            key(egui::Key::F10, egui::Modifiers::SHIFT),
            key(egui::Key::Menu, NONE),
        ] {
            let (mut app, root) = pipe("bc-keys");
            frame_at(&mut app, &ctx, size, vec![]);
            assert!(
                tree_row_to(&mut app, &ctx, size, "inlet · Velocity"),
                "{size:?}"
            );
            let out = frame_at(&mut app, &ctx, size, vec![]);
            let t = out.platform_output.accesskit_update.clone().unwrap();
            assert!(
                t.nodes.iter().any(|(_, n)| n.role() == Role::TreeItem
                    && n.label() == Some("inlet · Velocity")
                    && n.description()
                        == Some("Velocity 0.1 m/s. 1 face. Shift+F10 to edit or remove.")),
                "{size:?}: the row is described"
            );
            frame_at(&mut app, &ctx, size, vec![menu_key.clone()]);
            let mut opened = false;
            for _ in 0..6 {
                let f = focus_label(frame_at(&mut app, &ctx, size, vec![]));
                if f.as_deref() == Some(EDIT_ITEM) {
                    frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
                    opened = true;
                    break;
                }
            }
            assert!(opened, "{size:?}: the menu's first item has focus");
            frame_at(&mut app, &ctx, size, vec![]);
            assert!(app.boundary_dialog.is_some(), "{size:?}: opened");
            frame_at(&mut app, &ctx, size, vec![]);
            let out = frame_at(&mut app, &ctx, size, vec![]);
            let t = out.platform_output.accesskit_update.clone().unwrap();
            assert!(
                t.nodes.iter().any(|(_, n)| n.role() == Role::Dialog
                    && n.label() == Some("Boundary condition: inlet")),
                "{size:?}: the dialog is named"
            );
            let mut focus = None;
            for _ in 0..4 {
                focus = focus_label(frame_at(&mut app, &ctx, size, vec![]));
            }
            assert_eq!(focus.as_deref(), Some("Name"), "{size:?}");
            for name in ["Name", "Velocity [m/s]", "Close"] {
                on_screen(&out, name, size);
            }
            frame_at(&mut app, &ctx, size, vec![key(egui::Key::Escape, NONE)]);
            frame_at(&mut app, &ctx, size, vec![]);
            assert!(app.boundary_dialog.is_none(), "{size:?}: closed");
            let mut focus = None;
            for _ in 0..4 {
                focus = focus_label(frame_at(&mut app, &ctx, size, vec![]));
            }
            assert_eq!(
                focus.as_deref(),
                Some("inlet · Velocity"),
                "{size:?}: focus returns to the row"
            );
            let _ = std::fs::remove_dir_all(root);
        }
    }
}

/// Apply in the dialog by keyboard: change the type, Tab to Apply, one
/// command.
#[test]
fn the_dialog_applies_by_keyboard() {
    let ctx = context();
    let size = SIZES[0];
    let (mut app, root) = pipe("bc-apply-keys");
    app.open_boundary_dialog(
        Some(Subject::Region {
            original: Some("outlet".into()),
        }),
        None,
    );
    frame_at(&mut app, &ctx, size, vec![]);
    if let Some(dialog) = app.boundary_dialog.as_mut() {
        dialog.boundary = Boundary::Slip {};
    }
    let mut applied = false;
    for _ in 0..20 {
        let f = focus_label(frame_at(&mut app, &ctx, size, vec![]));
        if f.as_deref() == Some("Apply") {
            frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
            applied = true;
            break;
        }
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Tab, NONE)]);
    }
    assert!(applied, "Apply reached by Tab");
    frame_at(&mut app, &ctx, size, vec![]);
    assert_eq!(boundaries(&app)["outlet"], Boundary::Slip {});
    assert_eq!(app.history.undo_names(), vec![commands::BOUNDARY_CONDITION]);
    let _ = std::fs::remove_dir_all(root);
}

fn on_screen(output: &egui::FullOutput, name: &str, size: egui::Vec2) {
    let t = output.platform_output.accesskit_update.clone().unwrap();
    let p = output.pixels_per_point as f64;
    let bounds = t
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some(name))
        .and_then(|(_, n)| n.bounds())
        .unwrap_or_else(|| panic!("{size:?}: {name} drawn"));
    assert!(
        bounds.x0 >= 0.0
            && bounds.y0 >= 0.0
            && bounds.x1 / p <= f64::from(size.x) + 0.5
            && bounds.y1 / p <= f64::from(size.y) + 0.5,
        "{size:?}: {name} at {bounds:?}"
    );
}

/// Keyboard route to faces: Shift+F10 on Boundary conditions → Boundary
/// condition… opens the dialog with its face list, each face named short
/// with its details in the description; a name typed, a face ticked with
/// Space and Apply give the face the condition, and the names are saved
/// with the document.
#[test]
fn faces_are_ticked_by_keyboard_in_the_dialog_and_saved() {
    let ctx = context();
    let size = SIZES[1];
    let (mut app, root) = pipe("bc-face-keys");
    frame_at(&mut app, &ctx, size, vec![]);
    assert!(tree_row_to(&mut app, &ctx, size, "Boundary conditions"));
    frame_at(
        &mut app,
        &ctx,
        size,
        vec![key(egui::Key::F10, egui::Modifiers::SHIFT)],
    );
    let mut chosen = false;
    for _ in 0..6 {
        if focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref()
            == Some(BOUNDARY_CONDITION_ITEM)
        {
            frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
            chosen = true;
            break;
        }
    }
    assert!(chosen, "the branch's menu offers Boundary condition…");
    frame_at(&mut app, &ctx, size, vec![]);
    assert!(app.boundary_dialog.is_some(), "{}", app.status);
    frame_at(&mut app, &ctx, size, vec![]);
    let out = frame_at(&mut app, &ctx, size, vec![]);
    let t = out.platform_output.accesskit_update.clone().unwrap();
    let face = t
        .nodes
        .iter()
        .find(|(_, n)| {
            n.label().is_some_and(|l| {
                l.starts_with("Face 1, planar, 78.0 mm²") && l.ends_with("(outlet)")
            })
        })
        .map(|(_, n)| n.description().unwrap_or_default().to_string())
        .expect("face 1 listed");
    assert!(
        face.contains("mm², centre (0.00, 0.00, 30.00) mm, normal (0.00, 0.00, 1.00)"),
        "{face}"
    );
    // Name: focus starts on it; type over the free name.
    for _ in 0..3 {
        frame_at(&mut app, &ctx, size, vec![]);
    }
    assert_eq!(
        focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref(),
        Some("Name")
    );
    frame_at(
        &mut app,
        &ctx,
        size,
        vec![key(egui::Key::A, egui::Modifiers::COMMAND)],
    );
    frame_at(&mut app, &ctx, size, vec![egui::Event::Text("bend".into())]);
    // Tab to face 4 and tick it with Space.
    let mut ticked = false;
    for _ in 0..30 {
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Tab, NONE)]);
        let f = focus_label(frame_at(&mut app, &ctx, size, vec![]));
        if f.as_deref().is_some_and(|l| l.starts_with("Face 4, ")) {
            frame_at(&mut app, &ctx, size, vec![key(egui::Key::Space, NONE)]);
            ticked = true;
            break;
        }
    }
    assert!(ticked, "face 4 reached by Tab");
    frame_at(&mut app, &ctx, size, vec![]);
    assert_eq!(app.boundary_dialog.as_ref().unwrap().faces, [3]);
    let mut applied = false;
    for _ in 0..12 {
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Tab, NONE)]);
        if focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref() == Some("Apply") {
            frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
            applied = true;
            break;
        }
    }
    assert!(applied, "Apply reached by Tab");
    frame_at(&mut app, &ctx, size, vec![]);
    assert_eq!(
        app.face_names,
        ["outlet", "inlet", "wall", "bend"],
        "{}",
        app.status
    );
    // Saved with the document and back with it.
    let path = root.join("pipe.flc");
    // The frames above may have started a recovery snapshot: the app queues
    // Save behind it, so wait for it as the app would (#102).
    crate::home::tests::drain(&mut app);
    app.save_document(path.clone()).unwrap();
    crate::home::tests::drain(&mut app);
    let mut reopened = Workspace::default();
    reopened.open_document(path, false).unwrap();
    assert_eq!(reopened.face_names, ["outlet", "inlet", "wall", "bend"]);
    assert!(boundaries(&reopened).contains_key("bend"));
    let _ = std::fs::remove_dir_all(root);
}

/// A new or renamed condition can't take another condition's name: the
/// dialog says which name exists and records nothing, so no condition is
/// silently overwritten.
#[test]
fn a_name_another_condition_has_is_refused() {
    let (mut app, root) = pipe("bc-taken");
    // Renaming the inlet to "outlet".
    app.open_boundary_dialog(
        Some(Subject::Region {
            original: Some("inlet".into()),
        }),
        None,
    );
    let mut dialog = app.boundary_dialog.take().unwrap();
    dialog.name = "outlet".into();
    assert!(!app.apply_boundary(&dialog));
    assert_eq!(
        app.status,
        "A condition named outlet exists: give this one another name."
    );
    // A new condition on a wall face named "inlet".
    app.face_selection.toggle(3);
    app.open_boundary_dialog(None, None);
    let mut dialog = app.boundary_dialog.take().unwrap();
    dialog.name = " inlet ".into();
    assert!(!app.apply_boundary(&dialog));
    assert_eq!(
        app.status,
        "A condition named inlet exists: give this one another name."
    );
    assert!(app.history.undo_names().is_empty());
    assert_eq!(app.face_names, ["outlet", "inlet", "wall", "wall"]);
    assert_eq!(boundaries(&app)["outlet"], Boundary::pressure(0.0));
    assert_eq!(boundaries(&app)["inlet"], Boundary::velocity(0.1));
    // Keeping its own name is no clash.
    app.open_boundary_dialog(
        Some(Subject::Region {
            original: Some("inlet".into()),
        }),
        None,
    );
    let mut dialog = app.boundary_dialog.take().unwrap();
    dialog.boundary = Boundary::velocity(0.2);
    assert!(app.apply_boundary(&dialog), "{}", app.status);
    let _ = std::fs::remove_dir_all(root);
}

/// Undo and Redo say the faces' values in the units their fields show,
/// not raw SI with fixed m/s and Pa.
#[test]
fn undo_says_the_faces_values_in_their_units() {
    use fluidcraft::units::Unit;
    let mut app = external(true);
    assert!(app.choose_field_unit(
        &velocity_key("x-min"),
        Quantity::Velocity,
        Unit::MillimetrePerSecond
    ));
    assert!(app.choose_field_unit(
        &domain_editor::outlet_pressure_key("x-max"),
        Quantity::Pressure,
        Unit::Kilopascal
    ));
    app.open_boundary_dialog(Some(Subject::Face(Face::XMax)), None);
    let mut dialog = app.boundary_dialog.take().unwrap();
    dialog.boundary = Boundary::pressure(2500.0);
    assert!(app.apply_boundary(&dialog));
    app.undo();
    let undone = app.status.clone();
    app.redo();
    let redone = app.status.clone();
    for (status, kpa) in [
        (&undone, "x-max Pressure 0 kPa"),
        (&redone, "x-max Pressure 2.5 kPa"),
    ] {
        assert!(status.contains(kpa), "{status}");
        assert!(status.contains("x-min Velocity 100 mm/s"), "{status}");
        assert!(!status.contains(" m/s"), "{status}");
        assert!(!status.contains(" Pa"), "{status}");
    }
}

/// #169: the Boundary conditions branch line shows each face that lets flow
/// in with its value in its field's unit, so a new External flow study's
/// 0.1 m/s is always on screen, and follows a unit chosen for the field.
#[test]
fn the_branch_line_shows_each_inflow_with_its_value() {
    use fluidcraft::units::Unit;
    let mut app = Workspace::default();
    assert_eq!(
        app.branch_settings(Branch::BoundaryConditions),
        "x-min 0.1 m/s → x-max"
    );
    assert!(app.execute(
        commands::CHANGE_UNIT,
        commands::Change::FieldUnit {
            key: super::velocity_key("x-min"),
            unit: Some(Unit::MillimetrePerSecond),
        }
    ));
    assert_eq!(
        app.branch_settings(Branch::BoundaryConditions),
        "x-min 100 mm/s → x-max"
    );
    // A second inflow, a volume flow rate, is listed with its own value.
    app.domain.setup.faces.set(
        Face::ZMin,
        Boundary::VolumeFlowRate {
            volume_flow_m3_s: 0.001,
            profile: Default::default(),
            reverse: false,
        },
    );
    assert_eq!(
        app.branch_settings(Branch::BoundaryConditions),
        "x-min 100 mm/s, z-min 60 L/min → x-max"
    );
}

/// #169: the inflow is on screen at every size: External flow's Boundary
/// conditions row shows its line under the name, not cut off beside it.
#[test]
fn the_inflow_line_is_painted_at_every_size() {
    for size in SIZES {
        let ctx = context();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
        frame_at(&mut app, &ctx, size, vec![]);
        let out = frame_at(&mut app, &ctx, size, vec![]);
        let texts = crate::stage_layout_tests::painted_texts(&out);
        assert!(
            texts.iter().any(|(t, _)| t == "x-min 0.1 m/s → x-max"),
            "{size:?}: {texts:?}"
        );
    }
}
