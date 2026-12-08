//! Mesh sizing on the Mesh branch (#29, #28): Autosize, Remove all and
//! the dialog as named commands, the Size adjustment and the cell count,
//! Manual sizes, wall layers, External flow, sizes carried through a
//! condition's renaming (#150), Generate mesh and Solve running Autosize
//! first, the panel's removal, and the keyboard and screen-reader route at
//! 900×600 and 1280×800.
use super::super::study_tree::Branch;
use super::*;
use crate::boundary_conditions::Subject;
use crate::geometry_import::gui_tests::step_pipe;
use crate::stage_layout_tests::{context, focus_label, frame_at, key, tree_row_to, SIZES};
use egui::accesskit::Role;

const NONE: egui::Modifiers = egui::Modifiers::NONE;

/// The STEP pipe (10 mm across, 30 mm long; faces outlet, inlet, wall,
/// wall) on Mesh, with Internal flow.
fn pipe(name: &str) -> (Workspace, std::path::PathBuf) {
    let (mut app, root) = step_pipe(name);
    app.domain.set_internal(true);
    app.navigate(Route::Setup(MESH));
    app.history.clear();
    (app, root)
}

fn sizes(app: &Workspace) -> BTreeMap<String, f64> {
    app.domain.setup.internal.as_ref().unwrap().sizes.clone()
}

/// Autosize gives every surface a size as one command (0.5 mm: 20 cells
/// across the 10 mm openings); Undo takes it back to not sized.
#[test]
fn autosize_sizes_every_surface_as_one_command() {
    let (mut app, root) = pipe("mesh-autosize");
    assert!(app.needs_autosize());
    assert_eq!(app.branch_settings(Branch::Mesh), "Not sized");
    assert!(app.autosize(), "{}", app.status);
    let sized = sizes(&app);
    assert_eq!(
        sized.keys().collect::<Vec<_>>(),
        ["inlet", "outlet", "wall"]
    );
    // The openings: 20 cells across their 10 mm. The wall: the body's own
    // size, its thickness 4 V / A (8.6 mm for 10 mm by 30 mm) over 20, in
    // the openings' halving step.
    for name in ["inlet", "outlet"] {
        assert!(
            (sized[name] - 0.0005).abs() < 2e-5,
            "{name}: {}",
            sized[name]
        );
    }
    assert!((sized["wall"] - 0.00043).abs() < 1e-5, "{}", sized["wall"]);
    let flow = app.domain.setup.internal.as_ref().unwrap();
    assert_eq!(flow.surface_level("wall"), 0);
    assert!(!app.needs_autosize());
    assert_eq!(app.history.undo_names(), vec![commands::AUTOSIZE]);
    assert!(
        app.branch_settings(Branch::Mesh).starts_with("Sized "),
        "{}",
        app.branch_settings(Branch::Mesh)
    );
    assert!(
        app.status.starts_with("Autosize: Mesh sizes: inlet "),
        "{}",
        app.status
    );
    app.undo();
    assert!(sizes(&app).is_empty());
    assert!(app.status.contains("Not sized"), "{}", app.status);
    // Remove all: one command back to not sized.
    app.redo();
    assert!(app.remove_all_sizes());
    assert!(sizes(&app).is_empty());
    assert_eq!(
        app.history.undo_names(),
        vec![commands::AUTOSIZE, commands::REMOVE_ALL_SIZES]
    );
    assert!(!app.remove_all_sizes(), "nothing left to remove");
    let _ = std::fs::remove_dir_all(root);
}

/// Acceptance: a Size adjustment below 1 refines the ticked surface (by
/// keyboard: Tab to Apply changes) and raises the cell count; Apply is one
/// command.
#[test]
fn a_size_adjustment_below_one_refines_the_ticked_surface_and_raises_the_count() {
    let ctx = context();
    for size in SIZES {
        let (mut app, root) = pipe("mesh-adjust");
        assert!(app.autosize());
        app.open_mesh_dialog(None);
        let before = {
            let dialog = app.mesh_dialog.as_ref().unwrap();
            assert!(dialog.surface.is_ok());
            app.cells_line(dialog)
        };
        assert!(before.starts_with("About "), "{before}");
        let wall = sizes(&app)["wall"];
        if let Some(dialog) = app.mesh_dialog.as_mut() {
            dialog.chosen = vec!["wall".into()];
            dialog.adjustment = 0.5;
        }
        frame_at(&mut app, &ctx, size, vec![]);
        let mut pressed = false;
        for _ in 0..30 {
            let f = focus_label(frame_at(&mut app, &ctx, size, vec![]));
            if f.as_deref() == Some("Apply changes") {
                frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
                pressed = true;
                break;
            }
            frame_at(&mut app, &ctx, size, vec![key(egui::Key::Tab, NONE)]);
        }
        assert!(pressed, "{size:?}: Apply changes reached by Tab");
        frame_at(&mut app, &ctx, size, vec![]);
        let dialog = app.mesh_dialog.clone().unwrap();
        let draft = dialog.draft.internal.as_ref().unwrap();
        assert!((draft.sizes["wall"] - wall * 0.5).abs() < 1e-12, "{size:?}");
        assert_eq!(dialog.adjustment, 1.0, "{size:?}: the slider is back at 1");
        let after = app.cells_line(&dialog);
        let count = |line: &str| -> f64 {
            line.trim_start_matches("About ")
                .trim_end_matches(" cells.")
                .replace(',', "")
                .parse()
                .unwrap()
        };
        assert!(count(&after) > count(&before) * 1.5, "{before} → {after}");
        // Nothing is changed before Apply.
        assert_eq!(sizes(&app)["wall"], wall);
        assert!(app.apply_mesh_dialog(&dialog));
        assert!((sizes(&app)["wall"] - wall * 0.5).abs() < 1e-12);
        assert_eq!(
            app.history.undo_names(),
            vec![commands::AUTOSIZE, commands::EDIT_MESH_SIZES]
        );
        let _ = std::fs::remove_dir_all(root);
    }
}

/// Use uniform gives the ticked surfaces their smallest size; Cancel puts
/// the slider back at 1; Manual sizes are typed per surface; the wall
/// layers' settings are checked on Apply.
#[test]
fn use_uniform_manual_sizes_and_wall_layers() {
    let (mut app, root) = pipe("mesh-manual");
    assert!(app.autosize());
    let mut dialog = {
        app.open_mesh_dialog(None);
        app.mesh_dialog.take().unwrap()
    };
    let sizing = dialog.draft.internal.as_mut().unwrap();
    sizing.sizes.insert("wall".into(), 0.002);
    mesh_sizing::use_uniform(&mut sizing.sizes, &["inlet".into(), "wall".into()]);
    assert_eq!(sizing.sizes["wall"], sizing.sizes["inlet"]);
    sizing.manual = true;
    sizing.sizes.insert("outlet".into(), 0.001);
    sizing.wall_layers = 5;
    sizing.layer_factor = 1.2;
    sizing.layer_gradation = Some(1.1);
    assert!(app.apply_mesh_dialog(&dialog), "{}", app.status);
    let flow = app.domain.setup.internal.clone().unwrap();
    assert!(flow.manual_sizes);
    assert_eq!(flow.sizes["outlet"], 0.001);
    assert_eq!(
        (flow.wall_layers, flow.layer_factor, flow.layer_gradation),
        (5, 1.2, Some(1.1))
    );
    // Out of range: refused, with the reason said, and nothing recorded.
    dialog.draft.internal.as_mut().unwrap().layer_factor = 1.5;
    assert!(app.mesh_problem(&dialog.draft).is_some());
    assert!(!app.apply_mesh_dialog(&dialog));
    assert!(app.status.contains("Layer factor"), "{}", app.status);
    assert_eq!(
        app.history.undo_names(),
        vec![commands::AUTOSIZE, commands::EDIT_MESH_SIZES]
    );
    // Undo says what it put back.
    app.undo();
    assert!(
        app.status
            .starts_with("Undo Edit mesh sizes. Mesh sizes: inlet "),
        "{}",
        app.status
    );
    let _ = std::fs::remove_dir_all(root);
}

/// A condition that renames faces carries their sizes (#150): the inlet
/// renamed "opening" keeps its size, so the case is not blocked by a size
/// for a surface that no longer exists.
#[test]
fn sizes_follow_a_condition_that_renames_its_faces() {
    let (mut app, root) = pipe("mesh-rename");
    assert!(app.autosize());
    let mut finer = sizes(&app);
    finer.insert("inlet".into(), 0.0001);
    let mut state = app.mesh_state();
    state.internal.as_mut().unwrap().sizes = finer;
    app.execute(
        commands::EDIT_MESH_SIZES,
        commands::Change::Mesh(Box::new(state)),
    );
    app.open_boundary_dialog(
        Some(Subject::Region {
            original: Some("inlet".into()),
        }),
        None,
    );
    let mut dialog = app.boundary_dialog.take().unwrap();
    dialog.name = "opening".into();
    assert!(app.apply_boundary(&dialog), "{}", app.status);
    let now = sizes(&app);
    assert_eq!(
        now.keys().collect::<Vec<_>>(),
        ["opening", "outlet", "wall"]
    );
    assert_eq!(now["opening"], 0.0001);
    let flow = app.domain.setup.internal.as_ref().unwrap();
    let regions = app.face_regions();
    let names: Vec<&str> = regions.iter().map(String::as_str).collect();
    flow.validate_region_names(&names).unwrap();
    // One Undo puts back the names, the conditions and the sizes.
    app.undo();
    assert_eq!(sizes(&app)["inlet"], 0.0001);
    assert!(!sizes(&app).contains_key("opening"));
    let _ = std::fs::remove_dir_all(root);
}

/// External flow: the dialog holds the background cell size and the
/// boundary layers.
#[test]
fn external_flow_sets_its_cell_size_in_the_dialog() {
    let (mut app, root) = pipe("mesh-external");
    app.domain.set_internal(false);
    app.domain.enabled = true;
    app.open_mesh_dialog(None);
    let mut dialog = app.mesh_dialog.take().unwrap();
    dialog.draft.cell_size = 0.004;
    dialog.draft.layers = true;
    assert!(app.apply_mesh_dialog(&dialog));
    assert_eq!(app.domain.setup.cell_size, 0.004);
    assert!(app.layers);
    assert!(
        app.branch_settings(Branch::Mesh).starts_with("Cell size 4"),
        "{}",
        app.branch_settings(Branch::Mesh)
    );
    dialog.draft.cell_size = -1.0;
    assert!(!app.apply_mesh_dialog(&dialog));
    let _ = std::fs::remove_dir_all(root);
}

/// #220: in External flow, the Mesh menu's Autosize can be chosen and
/// sizes the External volume's cells from the model, as Fit to model
/// does, without moving the box: one command, which Undo and Redo take
/// back and forth. Remove all is not in the menu: External flow has no
/// surface sizes to remove.
#[test]
fn external_flow_autosize_sizes_the_cells_from_the_model_as_one_command() {
    let (mut app, root) = pipe("mesh-external-autosize");
    app.domain.set_internal(false);
    let model = app.preview_bounds().expect("the pipe is previewed");
    assert!(app.fit_volume(), "{}", app.status);
    // A coarse cell, in a study whose box is not explicit yet (#169).
    app.domain.setup.cell_size = 0.05;
    app.domain.enabled = false;
    app.history.clear();
    let items = app.mesh_menu_items();
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(labels, [MESH_SIZES_ITEM, AUTOSIZE_ITEM, GENERATE_ITEM]);
    let autosize = items.iter().find(|i| i.label == AUTOSIZE_ITEM).unwrap();
    assert!(autosize.enabled, "{:?}", autosize.tip);
    assert_eq!(autosize.tip, None);
    let before = app.domain.setup.clone();
    let mut want = before.clone();
    fluidcraft::external_volume::autosize(&mut want, &model);
    assert!(want.cell_size < 0.05, "{}", want.cell_size);
    app.mesh_action(action::AUTOSIZE, None);
    let after = app.domain.setup.clone();
    assert_eq!(after.cell_size, want.cell_size);
    assert_eq!(after.refinement_regions, want.refinement_regions);
    assert_eq!(after.envelope(), before.envelope());
    assert_eq!(after.fluid_point, before.fluid_point);
    assert!(app.domain.enabled, "Autosize makes the box explicit");
    assert_eq!(app.history.undo_names(), vec![commands::AUTOSIZE]);
    assert!(
        app.status.starts_with("Autosize: cells of "),
        "{}",
        app.status
    );
    assert!(
        app.branch_settings(Branch::Mesh).starts_with("Cell size "),
        "{}",
        app.branch_settings(Branch::Mesh)
    );
    app.undo();
    assert!(!app.domain.enabled);
    assert_eq!(app.domain.setup.cell_size, 0.05);
    assert_eq!(
        app.domain.setup.refinement_regions,
        before.refinement_regions
    );
    app.redo();
    assert_eq!(app.domain.setup.cell_size, want.cell_size);
    assert_eq!(app.domain.setup.refinement_regions, want.refinement_regions);
    // Again: nothing changes, and nothing is recorded.
    assert!(!app.autosize());
    assert_eq!(app.history.undo_names(), vec![commands::AUTOSIZE]);
    // Remove all, reached another way, leaves Internal flow's sizes kept
    // for a switch back alone.
    let kept = app.domain.setup.internal.clone();
    assert!(!app.remove_all_sizes());
    assert_eq!(app.status, "External flow has no surface sizes to remove.");
    assert_eq!(app.domain.setup.internal, kept);
    assert_eq!(app.history.undo_names(), vec![commands::AUTOSIZE]);
    let _ = std::fs::remove_dir_all(root);
}

/// #220: in External flow with no model previewed, Autosize is dimmed
/// with its reason (said by the keyboard menu and on hover), and choosing
/// it says the reason and records nothing.
#[test]
fn external_flow_autosize_waits_for_a_model_and_says_so() {
    let mut app = Workspace::default();
    app.domain.set_internal(false);
    app.navigate(Route::Setup(MESH));
    app.history.clear();
    assert!(app.preview_bounds().is_none());
    let items = app.mesh_menu_items();
    let autosize = items.iter().find(|i| i.label == AUTOSIZE_ITEM).unwrap();
    assert!(!autosize.enabled);
    assert_eq!(autosize.tip.as_deref(), Some(AUTOSIZE_NEEDS_MODEL));
    let cell = app.domain.setup.cell_size;
    assert!(!app.autosize());
    assert_eq!(app.status, AUTOSIZE_NEEDS_MODEL);
    assert_eq!(app.domain.setup.cell_size, cell);
    assert!(app.history.undo_names().is_empty());
}

/// The Mesh task pane panel is gone: selecting Mesh gives the view its
/// room, and no Mesh control is drawn outside the dialog.
#[test]
fn the_mesh_panel_is_gone() {
    let ctx = context();
    for size in SIZES {
        let (mut app, root) = pipe("mesh-no-pane");
        app.menu_bar.task_pane = true;
        frame_at(&mut app, &ctx, size, vec![]);
        let out = frame_at(&mut app, &ctx, size, vec![]);
        let t = out.platform_output.accesskit_update.unwrap();
        for gone in [
            "Internal-flow cell size [mm]",
            "Wall layers",
            "Generate mesh",
        ] {
            assert!(
                !t.nodes.iter().any(|(_, n)| n.label() == Some(gone)),
                "{size:?}: {gone}"
            );
        }
        let _ = std::fs::remove_dir_all(root);
    }
}

/// Keyboard and screen-reader route: Shift+F10 (or the Menu key) on the
/// Mesh row opens its menu (Mesh sizes…, Autosize, Generate mesh, Remove
/// all); Mesh sizes… opens the dialog, named, focus on its first control,
/// its controls on screen; Escape closes it and focus returns to the row.
#[test]
fn the_mesh_row_is_a_keyboard_and_screen_reader_route() {
    let ctx = context();
    for size in SIZES {
        for menu_key in [
            key(egui::Key::F10, egui::Modifiers::SHIFT),
            key(egui::Key::Menu, NONE),
        ] {
            let (mut app, root) = pipe("mesh-keys");
            assert!(app.autosize());
            frame_at(&mut app, &ctx, size, vec![]);
            assert!(tree_row_to(&mut app, &ctx, size, "Mesh"), "{size:?}");
            frame_at(&mut app, &ctx, size, vec![menu_key.clone()]);
            let mut opened = false;
            let mut seen = Vec::new();
            for _ in 0..8 {
                let f = focus_label(frame_at(&mut app, &ctx, size, vec![]));
                seen.push(f.clone());
                if f.as_deref() == Some(MESH_SIZES_ITEM) {
                    frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
                    opened = true;
                    break;
                }
            }
            assert!(
                opened,
                "{size:?}: the menu's first item has focus: {seen:?}"
            );
            frame_at(&mut app, &ctx, size, vec![]);
            assert!(app.mesh_dialog.is_some(), "{size:?}: opened");
            frame_at(&mut app, &ctx, size, vec![]);
            let out = frame_at(&mut app, &ctx, size, vec![]);
            let t = out.platform_output.accesskit_update.clone().unwrap();
            assert!(
                t.nodes
                    .iter()
                    .any(|(_, n)| n.role() == Role::Dialog && n.label() == Some("Mesh sizes")),
                "{size:?}: the dialog is named"
            );
            let mut focus = None;
            for _ in 0..4 {
                focus = focus_label(frame_at(&mut app, &ctx, size, vec![]));
            }
            assert_eq!(focus.as_deref(), Some("Sizing: Automatic"), "{size:?}");
            let named = |label: &str| t.nodes.iter().any(|(_, n)| n.label() == Some(label));
            for name in [
                "Autosize",
                "Size adjustment",
                "Wall layers",
                "Number of layers",
                "Layer factor",
                "Layer gradation: Auto (1.2)",
                "Close",
            ] {
                assert!(named(name), "{size:?}: {name}");
            }
            assert!(
                t.nodes.iter().any(|(_, n)| n.role() == Role::CheckBox
                    && n.label()
                        .is_some_and(|l| l.starts_with("wall: 0.") && l.contains(" mm"))),
                "{size:?}: each surface with its size"
            );
            assert!(
                t.nodes.iter().any(|(_, n)| (n.label().or(n.value()))
                    .is_some_and(|l| l.starts_with("About ") && l.ends_with(" cells."))),
                "{size:?}: the cell count"
            );
            frame_at(&mut app, &ctx, size, vec![key(egui::Key::Escape, NONE)]);
            frame_at(&mut app, &ctx, size, vec![]);
            assert!(app.mesh_dialog.is_none(), "{size:?}: closed");
            let mut focus = None;
            for _ in 0..4 {
                focus = focus_label(frame_at(&mut app, &ctx, size, vec![]));
            }
            assert_eq!(
                focus.as_deref(),
                Some("Mesh"),
                "{size:?}: focus returns to the row"
            );
            let _ = std::fs::remove_dir_all(root);
        }
    }
}

/// The Ribbon's Mesh opens Mesh sizes…; Autosize lives under Mesh (its menu
/// and the dialog), not on the Ribbon.
#[test]
fn the_ribbon_mesh_opens_mesh_sizes() {
    let ctx = context();
    let size = SIZES[1];
    let (mut app, root) = pipe("mesh-ribbon");
    app.navigate(Route::Setup(GEOMETRY));
    frame_at(&mut app, &ctx, size, vec![]);
    let press = |app: &mut Workspace, label: &str| {
        let t = frame_at(app, &ctx, size, vec![])
            .platform_output
            .accesskit_update
            .unwrap();
        let (id, _) = t
            .nodes
            .iter()
            .find(|(_, n)| n.role() == Role::Button && n.label() == Some(label))
            .unwrap_or_else(|| panic!("no Ribbon button {label}"));
        frame_at(
            app,
            &ctx,
            size,
            vec![egui::Event::AccessKitActionRequest(
                egui::accesskit::ActionRequest {
                    action: egui::accesskit::Action::Click,
                    target_tree: egui::accesskit::TreeId::ROOT,
                    target_node: *id,
                    data: None,
                },
            )],
        );
    };
    press(&mut app, "Mesh");
    assert!(app.mesh_dialog.is_some());
    assert_eq!(app.selected_branch(), Branch::Mesh);
    let _ = std::fs::remove_dir_all(root);
}

/// Acceptance: Generate mesh with no sizes set runs Autosize first, then
/// meshes (here with a stand-in OpenFOAM whose blockMesh only prints).
#[test]
fn generate_mesh_with_no_sizes_runs_autosize_first() {
    use std::os::unix::fs::PermissionsExt;
    let (mut app, root) = pipe("mesh-generate");
    let tools = crate::test_dirs::tempdir().unwrap();
    let home = tools.path().join("OpenFOAM-14");
    let bin = home.join("platforms/bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(home.join("etc")).unwrap();
    let tool = bin.join("blockMesh");
    std::fs::write(&tool, "#!/bin/sh\necho 'foamVersion : 14'\n").unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    let bashrc = home.join("etc/bashrc");
    std::fs::write(
        &bashrc,
        format!(
            "export WM_PROJECT_DIR={}\nexport PATH={}:$PATH\n",
            home.display(),
            bin.display()
        ),
    )
    .unwrap();
    app.prefs.openfoam_bashrc = bashrc.to_string_lossy().into_owned();
    app.allow_openfoam_environment();
    // Not created yet: Generate mesh says so and sizes nothing.
    app.case = tools.path().join("case").to_string_lossy().into_owned();
    app.generate_mesh();
    assert_eq!(app.status, toolbar::MESH_FIRST);
    assert!(sizes(&app).is_empty());
    // A case with its mesh dictionaries: Autosize, then the mesh.
    std::fs::create_dir_all(tools.path().join("case/system")).unwrap();
    std::fs::write(tools.path().join("case/system/blockMeshDict"), "").unwrap();
    app.generate_mesh();
    assert!(!sizes(&app).is_empty());
    assert_eq!(app.history.undo_names(), vec![commands::AUTOSIZE]);
    // The mesh starts once the document is captured.
    let ctx = context();
    for _ in 0..200 {
        if app.operation == Some(Operation::Mesh) {
            break;
        }
        frame_at(&mut app, &ctx, SIZES[0], vec![]);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(app.operation, Some(Operation::Mesh), "{}", app.status);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while app.job.is_some() {
        assert!(std::time::Instant::now() < deadline, "the job did not end");
        let outcome = app.job.as_mut().and_then(Job::poll);
        app.lifecycle(&egui::Context::default(), outcome);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    // Sized now: Generate mesh does not autosize again.
    app.generate_mesh();
    assert_eq!(app.history.undo_names(), vec![commands::AUTOSIZE]);
    if let Some(job) = &app.job {
        job.cancel();
    }
    while app.job.is_some() {
        let outcome = app.job.as_mut().and_then(Job::poll);
        app.lifecycle(&egui::Context::default(), outcome);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn cell_counts_read_to_three_figures() {
    assert_eq!(cells_text(265_432.0), "265,000");
    assert_eq!(cells_text(1_234_567.0), "1,230,000");
    assert_eq!(cells_text(987.0), "987");
    assert_eq!(cells_text(f64::NAN), "0");
}

/// Solve before there is a mesh runs Autosize first when no size is set
/// (CONTEXT.md **Solve**); the readiness list then says what it needs.
#[test]
fn solve_before_a_mesh_runs_autosize_first() {
    let (mut app, root) = pipe("mesh-solve");
    app.toolbar_solve();
    assert!(!sizes(&app).is_empty(), "{}", app.status);
    assert_eq!(app.history.undo_names(), vec![commands::AUTOSIZE]);
    assert!(app.job.is_none());
    // Sized: Solve does not autosize again.
    app.toolbar_solve();
    assert_eq!(app.history.undo_names(), vec![commands::AUTOSIZE]);
    let _ = std::fs::remove_dir_all(root);
}

/// Remove every `sizes` and `manual_sizes` beside a `cell_size` in `value`:
/// internal-flow settings as saved before mesh sizing.
fn strip_sizes(value: &mut serde_json::Value) -> usize {
    let mut stripped = 0;
    match value {
        serde_json::Value::Object(map) => {
            if map.contains_key("cell_size") && map.remove("sizes").is_some() {
                map.remove("manual_sizes");
                stripped += 1;
            }
            for v in map.values_mut() {
                stripped += strip_sizes(v);
            }
        }
        serde_json::Value::Array(items) => {
            for v in items {
                stripped += strip_sizes(v);
            }
        }
        _ => {}
    }
    stripped
}

/// Review of #43: a study saved before mesh sizing has one cell size the
/// user chose. Reopened, it reads as Manual sizes at that size, so Solve
/// (and Generate mesh) don't Autosize over it; a study whose sizes were
/// removed with Remove all still autosizes.
#[test]
fn a_study_saved_before_mesh_sizing_keeps_its_cell_size() {
    let (mut app, root) = pipe("mesh-old-study");
    app.domain.setup.internal.as_mut().unwrap().cell_size = 0.00125;
    let path = root.join("old.flc");
    app.save_document(path.clone()).unwrap();
    crate::home::tests::drain(&mut app);
    let mut document = fluidcraft::document::Document::open(&path, Default::default()).unwrap();
    let mut setup = document.manifest().setup.clone();
    assert!(strip_sizes(&mut setup) > 0, "{setup}");
    document.set_setup(setup);
    document.save(&path).unwrap();
    drop(document);
    let mut reopened = Workspace::default();
    reopened.open_document(path.clone(), false).unwrap();
    let flow = reopened.domain.setup.internal.clone().unwrap();
    assert!(flow.manual_sizes);
    assert_eq!(
        flow.sizes,
        BTreeMap::from([
            ("inlet".into(), 0.00125),
            ("outlet".into(), 0.00125),
            ("wall".into(), 0.00125)
        ])
    );
    assert!(!reopened.needs_autosize());
    reopened.toolbar_solve();
    assert!(reopened.history.undo_names().is_empty(), "no Autosize");
    assert_eq!(sizes(&reopened)["wall"], 0.00125);
    // Remove all, saved and reopened: not sized, so Autosize runs first.
    assert!(reopened.remove_all_sizes());
    reopened.save_document(path.clone()).unwrap();
    crate::home::tests::drain(&mut reopened);
    let mut again = Workspace::default();
    again.open_document(path, false).unwrap();
    assert!(again.needs_autosize());
    let _ = std::fs::remove_dir_all(root);
}
