//! The Material Editor and My Materials in the window (#114): copying a
//! material, saving and choosing it, editing it without changing a study's
//! Local copy, start-up reading and its failures, and the keyboard and
//! screen-reader route at 900×600 and 1280×800.
use super::*;
use crate::geometry_import::gui_tests::step_pipe;
use crate::stage_layout_tests::{context, focus_label, frame_at, key, SIZES};
use egui::accesskit::Role;
use fluidcraft::geometry_tree::Key;

const NONE: egui::Modifiers = egui::Modifiers::NONE;

fn water() -> Material {
    library::lookup("default/fluid/water").unwrap()
}

/// A study with My Materials written to `dir`.
fn app_in(dir: &std::path::Path) -> Workspace {
    library::set_my_materials(Vec::new());
    let store = preferences::Store::File(dir.join("prefs.json"));
    Workspace::with_preferences(Default::default(), store, None, Default::default())
}

fn density_at_20c(m: &Material) -> f64 {
    m.fluid_at(293.15).unwrap().unwrap().density_kg_m3
}

/// A copy is saved in My Materials, chosen in Edit material, assigned with
/// Apply; editing it later in the editor leaves the study's Local copy.
#[test]
fn a_copy_is_saved_chosen_and_assigned_and_the_study_keeps_its_local_copy() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let mut app = app_in(dir.path());
    assert_eq!(
        app.my_store,
        MyStore::File(dir.path().join(fluidcraft::my_materials::FILE_NAME))
    );
    app.open_material_dialog(vec![Key::FlowBox.text()], None);
    app.open_material_editor(&water(), false, None);
    let mut editor = app.material_editor.clone().unwrap();
    assert_eq!(editor.draft.name, "Water copy");
    editor.draft.name = "Lab water".into();
    let saved = app.save_material_editor(&editor).unwrap();
    assert_eq!(saved.reference, "my/fluid/lab-water");
    assert_eq!(app.status, "Lab water saved in My Materials.");
    let dialog = app.material_dialog.clone().unwrap();
    assert_eq!(dialog.library, Library::MyMaterials);
    assert_eq!(dialog.chosen.as_deref(), Some("my/fluid/lab-water"));
    // Written beside the preferences, and listed.
    let file = dir.path().join(fluidcraft::my_materials::FILE_NAME);
    let loaded = MyMaterials::load(&file).unwrap();
    assert_eq!(loaded.library.materials, vec![saved.clone()]);
    assert_eq!(
        library::materials(Library::MyMaterials, MaterialType::Fluid),
        vec![saved.clone()]
    );
    // Apply assigns it, as a command.
    assert!(app.apply_material(&[Key::FlowBox.text()], &saved.reference));
    assert_eq!(app.history.undo_names(), vec![commands::EDIT_MATERIAL]);
    let before = density_at_20c(app.materials.scenario_fluid().unwrap());
    // Edit it in place: denser.
    app.open_material_editor(&saved, true, None);
    let mut editor = app.material_editor.clone().unwrap();
    assert_eq!(editor.editing.as_deref(), Some("my/fluid/lab-water"));
    if let Properties::Fluid {
        properties: FluidProperties::PiecewiseLinear(rows),
        ..
    } = &mut editor.draft.properties
    {
        for row in rows {
            row.density_kg_m3 += 100.0;
        }
    }
    let edited = app.save_material_editor(&editor).unwrap();
    assert_eq!(edited.reference, saved.reference, "the same material");
    assert!((density_at_20c(&edited) - before - 100.0).abs() < 1e-9);
    // The study still has its Local copy.
    assert_eq!(
        density_at_20c(app.materials.scenario_fluid().unwrap()),
        before
    );
    assert_eq!(app.my_materials.materials.len(), 1);
    library::set_my_materials(Vec::new());
}

/// Two windows saving My Materials (#114 review): each save reads the
/// file again under its lock, so neither overwrites the other's material,
/// and an in-place edit changes only that material.
#[test]
fn two_windows_saving_keep_each_others_materials() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let file = dir.path().join(fluidcraft::my_materials::FILE_NAME);
    let editor = |name: &str, editing: Option<String>, density: f64| MaterialEditor {
        editing,
        draft: Draft {
            properties: Properties::Solid {
                density_kg_m3: density,
                conductivity_w_m_k: None,
                specific_heat_j_kg_k: None,
            },
            ..Draft::template(name, MaterialType::Solid)
        },
        units: Default::default(),
        first: false,
        back: None,
    };
    let mut one = app_in(dir.path());
    let mut two = app_in(dir.path());
    let resin = one
        .save_material_editor(&editor("Resin", None, 1200.0))
        .unwrap();
    // The second window started before Resin was saved.
    let glass = two
        .save_material_editor(&editor("Glass", None, 2500.0))
        .unwrap();
    let names = |my: &MyMaterials| {
        let mut n: Vec<String> = my.materials.iter().map(|m| m.name.clone()).collect();
        n.sort();
        n
    };
    let on_disk = || MyMaterials::load(&file).unwrap().library;
    assert_eq!(names(&on_disk()), ["Glass", "Resin"]);
    assert_eq!(names(&two.my_materials), ["Glass", "Resin"]);
    // The first window, still without Glass, edits Resin: Glass stays.
    let denser = one
        .save_material_editor(&editor("Resin", Some(resin.reference.clone()), 1300.0))
        .unwrap();
    assert_eq!(on_disk().get(&glass.reference), Some(&glass));
    assert_eq!(on_disk().get(&resin.reference), Some(&denser));
    // A file changed outside so it can no longer be read: refused, kept.
    std::fs::write(&file, "{not json").unwrap();
    assert!(one
        .save_material_editor(&editor("Wax", None, 900.0))
        .is_none());
    assert!(one.status.contains("nothing was saved"), "{}", one.status);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{not json");
    library::set_my_materials(Vec::new());
}

/// After a My Materials material is edited, a study using it keeps its
/// Local copy, and Edit material says the library's version differs;
/// Apply takes it, as one undoable Edit material command (#114 review).
#[test]
fn edit_material_offers_the_edited_library_version() {
    let ctx = context();
    let size = SIZES[1];
    let (mut app, root) = step_pipe("material-library-version");
    library::set_my_materials(Vec::new());
    app.domain.enabled = true;
    app.domain.set_internal(false);
    app.navigate(Route::Setup(PHYSICS));
    app.open_material_dialog(vec![Key::FlowBox.text()], None);
    app.open_material_editor(&water(), false, None);
    let mut editor = app.material_editor.clone().unwrap();
    editor.draft.name = "Lab water".into();
    let saved = app.save_material_editor(&editor).unwrap();
    app.material_editor = None;
    assert!(app.apply_material(&[Key::FlowBox.text()], &saved.reference));
    assert_eq!(app.library_version(&saved.reference), None, "the same");
    let before = density_at_20c(app.materials.scenario_fluid().unwrap());
    // Edited in My Materials: denser.
    app.open_material_editor(&saved, true, None);
    let mut editor = app.material_editor.clone().unwrap();
    if let Properties::Fluid {
        properties: FluidProperties::PiecewiseLinear(rows),
        ..
    } = &mut editor.draft.properties
    {
        for row in rows {
            row.density_kg_m3 += 100.0;
        }
    }
    let edited = app.save_material_editor(&editor).unwrap();
    app.material_editor = None;
    assert_eq!(
        density_at_20c(app.materials.scenario_fluid().unwrap()),
        before,
        "the study keeps its Local copy"
    );
    assert_eq!(app.library_version(&saved.reference), Some(edited.clone()));
    // Edit material says so, for the chosen material.
    if let Some(dialog) = app.material_dialog.as_mut() {
        dialog.library = Library::MyMaterials;
        dialog.chosen = Some(saved.reference.clone());
    }
    frame_at(&mut app, &ctx, size, vec![]);
    let out = frame_at(&mut app, &ctx, size, vec![]);
    let t = out.platform_output.accesskit_update.clone().unwrap();
    let notice = t
        .nodes
        .iter()
        .filter_map(|(_, n)| n.label().or(n.value()).map(str::to_owned))
        .find(|l| l.contains("differs from the study's copy"));
    assert!(notice.is_some(), "Edit material shows the newer version");
    // Assigning it without the check box keeps the study's copy.
    assert!(!app.apply_material(&[Key::FlowBox.text()], &saved.reference));
    assert!(app.material_dialog.as_ref().unwrap().take_newer, "checked");
    // Apply with it takes the library's version, as one command; Undo
    // puts the study's copy back.
    let undo_before = app.history.undo_names().len();
    assert!(app.apply_material_with(&[Key::FlowBox.text()], &saved.reference, true));
    assert_eq!(app.history.undo_names().len(), undo_before + 1);
    assert_eq!(
        app.history.undo_names().last().copied(),
        Some(commands::EDIT_MATERIAL)
    );
    assert!(
        (density_at_20c(app.materials.scenario_fluid().unwrap()) - before - 100.0).abs() < 1e-9
    );
    assert_eq!(app.library_version(&saved.reference), None);
    app.undo();
    assert_eq!(
        density_at_20c(app.materials.scenario_fluid().unwrap()),
        before
    );
    library::set_my_materials(Vec::new());
    let _ = std::fs::remove_dir_all(root);
}

/// A unit chosen in the Material Editor is the editor's: the study's units
/// and its Undo stay as they were (#114 review).
#[test]
fn a_unit_chosen_in_the_editor_stays_in_the_editor() {
    let ctx = context();
    let size = SIZES[1];
    let (mut app, root) = step_pipe("material-editor-unit");
    library::set_my_materials(Vec::new());
    app.domain.enabled = true;
    app.domain.set_internal(false);
    app.navigate(Route::Setup(PHYSICS));
    app.history.clear();
    let units_before = app.field_units.clone();
    app.open_material_dialog(vec![Key::FlowBox.text()], None);
    app.open_material_editor(&water(), false, None);
    frame_at(&mut app, &ctx, size, vec![]);
    let reached = (0..20).any(|_| {
        let f = focus_label(frame_at(&mut app, &ctx, size, vec![]));
        f.as_deref() == Some("Density unit: kg/m³") || {
            frame_at(&mut app, &ctx, size, vec![key(egui::Key::Tab, NONE)]);
            false
        }
    });
    assert!(reached, "Tab reaches the density unit");
    frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
    let found = (0..10).any(|_| {
        let f = focus_label(frame_at(&mut app, &ctx, size, vec![]));
        f.as_deref() == Some("lb/ft³") || {
            frame_at(&mut app, &ctx, size, vec![key(egui::Key::ArrowDown, NONE)]);
            false
        }
    });
    assert!(found, "lb/ft³ in the list");
    frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
    for _ in 0..3 {
        frame_at(&mut app, &ctx, size, vec![]);
    }
    let out = frame_at(&mut app, &ctx, size, vec![]);
    on_screen(&out, "Row 1 Density [lb/ft³]", size);
    assert_eq!(app.field_units, units_before, "the study's units");
    assert!(app.history.undo_names().is_empty(), "nothing recorded");
    library::set_my_materials(Vec::new());
    let _ = std::fs::remove_dir_all(root);
}

/// A write that fails leaves My Materials as it was and says why; a name
/// already used is refused.
#[test]
fn a_failed_save_changes_nothing_and_says_why() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let editor = || MaterialEditor {
        editing: None,
        draft: Draft::template("Resin", MaterialType::Solid),
        units: Default::default(),
        first: false,
        back: None,
    };
    assert!(app.save_material_editor(&editor()).is_some());
    assert!(app.save_material_editor(&editor()).is_none());
    assert!(
        app.status.contains("already has a solid named Resin"),
        "{}",
        app.status
    );
    // The folder is a file now: the write fails.
    let blocked = dir.path().join("blocked");
    std::fs::write(&blocked, "").unwrap();
    app.my_store = MyStore::File(blocked.join(fluidcraft::my_materials::FILE_NAME));
    let mut other = editor();
    other.draft.name = "Glass".into();
    assert!(app.save_material_editor(&other).is_none());
    assert!(
        app.status.starts_with("My Materials could not be saved"),
        "{}",
        app.status
    );
    assert_eq!(app.my_materials.materials.len(), 1, "unchanged");
    assert_eq!(
        library::materials(Library::MyMaterials, MaterialType::Solid).len(),
        1
    );
    library::set_my_materials(Vec::new());
}

/// Start-up reads My Materials beside the preferences; a file it cannot
/// read is left as it is and new materials are kept for the session.
#[test]
fn start_up_reads_my_materials_and_never_overwrites_a_file_it_cannot_read() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let file = dir.path().join(fluidcraft::my_materials::FILE_NAME);
    let mut my = MyMaterials::default();
    let resin = my
        .add(&Draft::template("Resin", MaterialType::Solid))
        .unwrap();
    my.save(&file).unwrap();
    let app = app_in(dir.path());
    assert_eq!(app.my_materials.materials, vec![resin.clone()]);
    assert_eq!(library::lookup(&resin.reference), Some(resin));
    // Damaged: left alone, session only.
    std::fs::write(&file, "{not json").unwrap();
    let mut app = app_in(dir.path());
    assert!(
        app.status.contains("My Materials could not be read"),
        "{}",
        app.status
    );
    assert!(matches!(app.my_store, MyStore::SessionOnly(_)));
    let editor = MaterialEditor {
        editing: None,
        draft: Draft::template("Glass", MaterialType::Solid),
        units: Default::default(),
        first: false,
        back: None,
    };
    assert!(app.save_material_editor(&editor).is_some());
    assert!(
        app.status.contains("Kept for this session only"),
        "{}",
        app.status
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{not json");
    library::set_my_materials(Vec::new());
}

/// From Edit material, Copy to Material Editor… opens the editor as a
/// named dialog over it: focus starts on Name, Tab stays in the editor,
/// Escape closes the editor only and focus returns to the button. Every
/// control fits the window, with water's whole table.
#[test]
fn the_editor_is_a_keyboard_and_screen_reader_route_over_edit_material() {
    let ctx = context();
    for size in SIZES {
        let (mut app, root) = step_pipe("material-editor-keys");
        library::set_my_materials(Vec::new());
        app.domain.enabled = true;
        app.domain.set_internal(false);
        app.navigate(Route::Setup(PHYSICS));
        app.open_material_dialog(vec![Key::FlowBox.text()], None);
        if let Some(dialog) = app.material_dialog.as_mut() {
            dialog.chosen = Some("default/fluid/water".into());
        }
        let mut found = false;
        for _ in 0..30 {
            let focused = focus_label(frame_at(&mut app, &ctx, size, vec![]));
            if focused.as_deref() == Some(COPY_ITEM) {
                found = true;
                break;
            }
            frame_at(&mut app, &ctx, size, vec![key(egui::Key::Tab, NONE)]);
        }
        assert!(found, "{size:?}: Tab reaches {COPY_ITEM}");
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
        assert!(app.material_editor.is_some(), "{size:?}: opened");
        frame_at(&mut app, &ctx, size, vec![]);
        let out = frame_at(&mut app, &ctx, size, vec![]);
        let t = out.platform_output.accesskit_update.clone().unwrap();
        assert!(
            t.nodes.iter().any(|(_, n)| n.role() == Role::Dialog
                && n.label() == Some("Material Editor: new material")),
            "{size:?}: named dialog"
        );
        for name in ["Row 1 Temperature [°C]", "Save", "Cancel"] {
            on_screen(&out, name, size);
        }
        assert_eq!(
            focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref(),
            Some("Name")
        );
        // Tab goes round the editor only.
        let mut seen = Vec::new();
        for _ in 0..1000 {
            frame_at(&mut app, &ctx, size, vec![key(egui::Key::Tab, NONE)]);
            let f = focus_label(frame_at(&mut app, &ctx, size, vec![])).unwrap_or_default();
            if f == "Name" {
                break;
            }
            seen.push(f);
        }
        assert!(seen.contains(&"Save".to_owned()), "{size:?}: {seen:?}");
        assert!(
            !seen.iter().any(|f| f == "Apply" || f == "Close"),
            "{size:?}: {seen:?}"
        );
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Escape, NONE)]);
        for _ in 0..3 {
            frame_at(&mut app, &ctx, size, vec![]);
        }
        assert!(app.material_editor.is_none(), "{size:?}: editor closed");
        assert!(
            app.material_dialog.is_some(),
            "{size:?}: Edit material stays"
        );
        assert_eq!(
            focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref(),
            Some(COPY_ITEM),
            "{size:?}: focus returns"
        );
        let _ = std::fs::remove_dir_all(root);
    }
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
