//! Documents, preferences and My Materials files saved by earlier
//! releases (tests/fixtures/documents, see its README): each opens without
//! error and without losing a setting, saves, and the saved file still
//! carries what the previous format's reader reads.
use super::*;
use fluidcraft::document::Document;
use fluidcraft::internal_flow::Boundary;
use fluidcraft::units::{Unit, UnitSystem};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn fixtures() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/documents")
}

fn finish(app: &mut Workspace) {
    while app.documents.worker.is_some() {
        app.poll_persistence(&egui::Context::default());
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// A copy of fixture `era`'s study (its document and Study folder), so a
/// fixture is never opened or written in place.
fn copy(era: &str) -> (tempfile::TempDir, PathBuf) {
    let tmp = crate::test_dirs::tempdir().unwrap();
    let from = fixtures().join(era);
    std::fs::create_dir_all(tmp.path().join("study/Design 1/Scenario 1")).unwrap();
    std::fs::copy(from.join("study.flc"), tmp.path().join("study.flc")).unwrap();
    std::fs::copy(
        from.join("study/.fluidcraft-study"),
        tmp.path().join("study/.fluidcraft-study"),
    )
    .unwrap();
    let document = tmp.path().join("study.flc");
    (tmp, document)
}

fn open(document: &Path) -> Workspace {
    let mut app = Workspace::default();
    app.open_document(document.to_owned(), false).unwrap();
    finish(&mut app);
    assert!(app.documents.error.is_empty(), "{}", app.documents.error);
    app
}

fn setup_of(document: &Path) -> serde_json::Value {
    Document::open(document, Default::default())
        .unwrap()
        .manifest()
        .setup
        .clone()
}

/// What every fixture study was saved with, in any format.
fn assert_common(app: &Workspace) {
    assert_eq!(app.ranks, 3);
    assert_eq!(app.scale, 0.001);
    assert!(app.layers);
    assert!(app.domain.enabled);
    assert_eq!(app.domain.setup.cell_size, 0.004);
    // The External volume's x-min inlet, kept while Internal flow is
    // selected (#182: from `inlet_velocity` before it).
    assert_eq!(
        app.domain.setup.faces.get(fluidcraft::domain::Face::XMin),
        &Boundary::velocity(0.25)
    );
    assert_eq!(app.face_names, ["inlet", "outlet", "wall"]);
    assert_eq!(app.face_name_choices, ["inlet", "outlet"]);
    let flow = app.domain.setup.internal.as_ref().expect("internal flow");
    assert_eq!(flow.cell_size, 0.002);
    assert_eq!(flow.wall_layers, 2);
    assert_eq!(app.materials.environment.temperature_k, 300.0);
    assert_eq!(
        app.materials.reference_of("body"),
        Some("default/fluid/water")
    );
}

/// The study's advection (#158): first order only where it was saved; a
/// study saved before it takes second order (docs/adr/0026).
fn assert_advection(app: &Workspace, first_order: bool) {
    use fluidcraft::solve_settings::Advection;
    let expected = if first_order {
        Advection::FirstOrder
    } else {
        Advection::SecondOrder
    };
    assert_eq!(app.solve_settings.settings.advection, expected);
}

/// The External volume's faces (#182), kept while Internal flow is
/// selected: a Wall on y-min where #159's `outer_faces` saved a wall below,
/// Slip/Symmetry there in a study saved before (docs/adr/0026). Opening and
/// saving unchanged keeps the older key as saved.
fn assert_outer_faces(app: &Workspace, wall_below: bool) {
    use fluidcraft::domain::Face;
    let y_min = if wall_below {
        Boundary::Wall {}
    } else {
        Boundary::Slip {}
    };
    assert_eq!(app.domain.setup.faces.get(Face::YMin), &y_min);
    for face in [Face::YMax, Face::ZMin, Face::ZMax] {
        assert_eq!(
            app.domain.setup.faces.get(face),
            &Boundary::Slip {},
            "{face:?}"
        );
    }
    let saved = &app.setup_value()["domain_setup"]["outer_faces"];
    if wall_below {
        assert_eq!(*saved, serde_json::json!({"lower": "wall"}));
    } else {
        assert!(saved.is_null(), "{saved}");
    }
}

fn assert_units(app: &Workspace, pressure_unit: bool) {
    assert_eq!(app.unit_system, UnitSystem::Centimetre);
    assert_eq!(
        app.field_units.get("inlet_velocity"),
        Some(&Unit::MillimetrePerSecond)
    );
    assert_eq!(
        app.field_units.get("outlet_pressure"),
        pressure_unit.then_some(&Unit::Kilopascal)
    );
}

/// Pressures saved before #181 were kinematic (p/ρ): read in Pa with the
/// water's density at 300 K. Since then, as entered.
fn assert_pressures(app: &Workspace, kinematic: bool) {
    // The External volume's x-max outlet (#182: `outlet_pressure_pa`, or
    // the kinematic `outlet_pressure`, before it).
    let Boundary::PressureOutlet {
        pressure_pa: outlet,
        ..
    } = *app.domain.setup.faces.get(fluidcraft::domain::Face::XMax)
    else {
        panic!(
            "x-max: {:?}",
            app.domain.setup.faces.get(fluidcraft::domain::Face::XMax)
        );
    };
    let flow = app.domain.setup.internal.as_ref().unwrap();
    let Some(Boundary::PressureOutlet { pressure_pa, .. }) = flow.boundaries.get("outlet") else {
        panic!("outlet: {:?}", flow.boundaries.get("outlet"));
    };
    if kinematic {
        let density = outlet / 0.05;
        assert!((995.0..998.0).contains(&density), "outlet {outlet} Pa");
        assert!(
            (pressure_pa / 0.1 - density).abs() < 1e-6,
            "{pressure_pa} Pa"
        );
    } else {
        assert_eq!((outlet, *pressure_pa), (120.0, 150.0));
    }
}

fn assert_boundaries_before_150(app: &Workspace) {
    let flow = app.domain.setup.internal.as_ref().unwrap();
    assert_eq!(
        flow.boundaries.get("inlet"),
        Some(&Boundary::VelocityInlet {
            speed: 0.5,
            profile: Default::default(),
            reverse: false
        })
    );
    assert_eq!(flow.boundaries.get("wall"), Some(&Boundary::Wall {}));
}

fn assert_initial(app: &Workspace, saved: bool) {
    let body = app.initial_conditions.set.get("body");
    if saved {
        let body = body.expect("the body's initial condition");
        assert_eq!((body.velocity, body.pressure_pa), ([0.1, 0.0, 0.0], 50.0));
    } else {
        assert!(app.initial_conditions.set.is_empty());
    }
    assert!(app.initial_conditions.unreadable.is_empty());
}

/// Open `era`, check it with `check`, save it unchanged and then changed,
/// and check each save: unchanged, the setup is as it was (so the release
/// that wrote it reads it as before); changed (the solve ranks, the body's
/// fluid and the Environment temperature, each through its command), it
/// carries the keys every earlier reader reads with the NEW values
/// (`scale`, and `fluid` and `temperature` before #149: an old key kept
/// from the opened document would hide a save that stopped writing it),
/// and the current reader opens it with nothing lost.
fn round_trip(era: &str, check: impl Fn(&Workspace)) {
    let (_tmp, document) = copy(era);
    let original = setup_of(&document);
    let mut app = open(&document);
    check(&app);
    app.save_document(document.clone()).unwrap();
    finish(&mut app);
    assert!(app.documents.error.is_empty(), "{}", app.documents.error);
    assert_eq!(
        setup_of(&document),
        original,
        "an unchanged save rewrote the setup"
    );
    check(&open(&document));

    app.execute(
        super::super::commands::EDIT_SOLVE_SETTINGS,
        super::super::commands::Change::Ranks(4),
    );
    let materials = app.materials.clone();
    assert!(app.apply_material(&["body".to_owned()], "default/fluid/dry_air"));
    let mut environment = app.materials.environment;
    environment.temperature_k = 310.0;
    assert!(app.apply_environment(environment));
    app.save_document(document.clone()).unwrap();
    finish(&mut app);
    assert!(app.documents.error.is_empty(), "{}", app.documents.error);
    let saved = setup_of(&document);
    assert_eq!(saved["ranks"], 4);
    assert_eq!(saved["scale"], original["scale"]);
    assert_eq!(
        saved["fluid"], "dry_air",
        "the changed fluid, as before #149"
    );
    assert_eq!(saved["temperature"], 310.0, "the changed temperature");
    let mut reopened = open(&document);
    assert_eq!(reopened.ranks, 4);
    assert_eq!(
        reopened.materials.reference_of("body"),
        Some("default/fluid/dry_air")
    );
    assert_eq!(reopened.materials.environment.temperature_k, 310.0);
    reopened.ranks = 3;
    reopened.materials = materials;
    check(&reopened);
}

#[test]
fn a_study_saved_before_units_148_opens_and_saves() {
    round_trip("before-148-units", |app| {
        assert_advection(app, false);
        assert_outer_faces(app, false);
        assert_common(app);
        // No Unit system then: none is written for it (it takes its
        // model's length unit); no field units.
        assert!(app.setup_value().get("unit_system").is_none());
        assert!(app.field_units.is_empty());
        assert_pressures(app, true);
        assert_boundaries_before_150(app);
        assert_initial(app, false);
    });
}

#[test]
fn a_study_saved_before_materials_149_opens_and_saves() {
    round_trip("before-149-materials", |app| {
        assert_advection(app, false);
        assert_outer_faces(app, false);
        assert_common(app);
        assert_units(app, false);
        assert_pressures(app, true);
        assert_boundaries_before_150(app);
        assert_initial(app, false);
    });
}

#[test]
fn a_study_saved_before_pressure_in_pa_181_opens_and_saves() {
    round_trip("before-181-pressure-pa", |app| {
        assert_advection(app, false);
        assert_outer_faces(app, false);
        assert_common(app);
        assert_units(app, false);
        assert_pressures(app, true);
        assert_boundaries_before_150(app);
        assert_initial(app, false);
    });
}

#[test]
fn a_study_saved_before_initial_conditions_182_opens_and_saves() {
    round_trip("before-182-initial-conditions", |app| {
        assert_advection(app, false);
        assert_outer_faces(app, false);
        assert_common(app);
        assert_units(app, true);
        assert_pressures(app, false);
        assert_boundaries_before_150(app);
        assert_initial(app, false);
    });
}

#[test]
fn a_study_saved_before_material_sources_189_opens_and_saves() {
    round_trip("before-189-material-sources", |app| {
        assert_advection(app, false);
        assert_outer_faces(app, false);
        assert_common(app);
        assert_units(app, true);
        assert_pressures(app, false);
        assert_boundaries_before_150(app);
        assert_initial(app, true);
    });
}

#[test]
fn a_study_saved_before_boundary_condition_types_150_opens_and_saves() {
    round_trip("before-150-boundary-conditions", |app| {
        assert_advection(app, false);
        assert_outer_faces(app, false);
        assert_common(app);
        assert_units(app, true);
        assert_pressures(app, false);
        assert_boundaries_before_150(app);
        assert_initial(app, true);
    });
}

/// The setup of `current` before the templates (#123): flow rates, Total
/// pressure and Slip.
fn assert_flow_rates_total_and_slip(app: &Workspace) {
    assert_common(app);
    assert_units(app, true);
    assert_pressures(app, false);
    assert_initial(app, true);
    let flow = app.domain.setup.internal.as_ref().unwrap();
    assert_eq!(
        flow.boundaries.get("inlet"),
        Some(&Boundary::VolumeFlowRate {
            volume_flow_m3_s: 0.0001,
            profile: Default::default(),
            reverse: false
        })
    );
    assert_eq!(
        flow.boundaries.get("outlet"),
        Some(&Boundary::PressureOutlet {
            pressure_pa: 150.0,
            absolute: false,
            total: true
        })
    );
    assert_eq!(flow.boundaries.get("side"), Some(&Boundary::Slip {}));
}

#[test]
fn a_study_saved_before_templates_123_opens_and_saves() {
    round_trip("before-123-templates", |app| {
        assert_advection(app, false);
        assert_outer_faces(app, false);
        assert_flow_rates_total_and_slip(app);
        // No waiting conditions and no flow box fit were saved then.
        assert!(app.domain.unplaced.is_empty());
        assert!(!app.domain.fit_to_model);
    });
}

/// The conditions waiting for a face and the flow box fit (#123), as
/// `before-58-step-bodies`, `before-158-advection` and `current` hold them.
fn assert_unplaced_and_fit(app: &Workspace) {
    assert_eq!(
        app.domain.unplaced.get("vent"),
        Some(&Boundary::PressureOutlet {
            pressure_pa: 20.0,
            absolute: false,
            total: false
        })
    );
    assert_eq!(app.domain.unplaced.len(), 1);
    assert!(app.domain.fit_to_model);
}

#[test]
fn a_study_saved_before_bodies_from_the_file_58_opens_and_saves() {
    round_trip("before-58-step-bodies", |app| {
        assert_flow_rates_total_and_slip(app);
        assert_unplaced_and_fit(app);
        assert_advection(app, false);
        assert_outer_faces(app, false);
        // Its hidden bodies, if any, were numbered by shared vertices.
        assert!(!app.bodies_from_file);
    });
}

/// #58's view: bodies numbered by the model file, body 2 hidden (checked
/// again after the unchanged save, so the key is written back).
fn assert_bodies_from_the_file(app: &Workspace) {
    assert!(app.bodies_from_file);
    assert!(!app.piece_visible(&fluidcraft::geometry_tree::Key::Part(2)));
    assert_eq!(app.hidden_value()["bodies"], "file");
}

#[test]
fn a_study_saved_before_advection_158_opens_and_saves() {
    round_trip("before-158-advection", |app| {
        assert_flow_rates_total_and_slip(app);
        assert_unplaced_and_fit(app);
        assert_bodies_from_the_file(app);
        assert_advection(app, false);
        assert_outer_faces(app, false);
        // Nothing is added for the default.
        assert!(app.setup_value().get("solve_settings").is_none());
    });
}

#[test]
fn a_study_saved_before_run_control_160_opens_and_saves() {
    round_trip("before-160-run-control", |app| {
        assert_flow_rates_total_and_slip(app);
        assert_unplaced_and_fit(app);
        assert_bodies_from_the_file(app);
        // First order, chosen (#158).
        assert_advection(app, true);
        // A wall below, kept for External flow (#159).
        assert_outer_faces(app, true);
        // No run control: the generated run control (#160).
        assert_eq!(app.solve_settings.settings.run_control, None);
        assert_eq!(
            app.setup_value()["solve_settings"],
            serde_json::json!({"advection": "first_order"})
        );
    });
}

/// Run control (#160): 0.5 ms time steps to 2.5 s, at most 4000, saved
/// every 5 ms, in `before-182-external-volume-faces` and `current`.
fn assert_run_control(app: &Workspace) {
    assert_eq!(
        app.solve_settings.settings.run_control,
        Some(fluidcraft::run_control::RunControl {
            time_step: 0.0005,
            stop_time: 2.5,
            time_steps: Some(4000),
            save_interval: fluidcraft::run_control::SaveInterval::Seconds(0.005),
        })
    );
    assert_eq!(
        app.setup_value()["solve_settings"],
        serde_json::json!({"advection": "first_order", "run_control": {
            "time_step": 0.0005, "stop_time": 2.5, "time_steps": 4000,
            "save_interval": {"seconds": 0.005}
        }})
    );
}

#[test]
fn a_study_saved_before_external_volume_faces_182_opens_and_saves() {
    round_trip("before-182-external-volume-faces", |app| {
        assert_flow_rates_total_and_slip(app);
        assert_unplaced_and_fit(app);
        assert_bodies_from_the_file(app);
        // First order, chosen (#158).
        assert_advection(app, true);
        // A wall below (#159), on y-min now (#182).
        assert_outer_faces(app, true);
        assert_run_control(app);
        // Opened and saved unchanged: no `faces` added.
        assert!(app.setup_value()["domain_setup"].get("faces").is_none());
    });
}

/// #182's faces and what `before-192-refine-near-model` and later folders share.
fn assert_saved_by_182(app: &Workspace) {
    {
        use fluidcraft::domain::Face;
        assert_flow_rates_total_and_slip(app);
        assert_unplaced_and_fit(app);
        assert_bodies_from_the_file(app);
        // First order, chosen (#158).
        assert_advection(app, true);
        // The External volume's faces (#182), kept while Internal flow is
        // selected: a wall on y-min and on z-max alone (one z end, which
        // #159's side groups could not give), Slip/Symmetry on y-max and
        // z-min, the inlet and outlet as before; no older keys saved.
        let faces = &app.domain.setup.faces;
        let table = [
            (Face::XMin, Boundary::velocity(0.25)),
            (Face::XMax, Boundary::pressure(120.0)),
            (Face::YMin, Boundary::Wall {}),
            (Face::YMax, Boundary::Slip {}),
            (Face::ZMin, Boundary::Slip {}),
            (Face::ZMax, Boundary::Wall {}),
        ];
        for (face, boundary) in table {
            assert_eq!(faces.get(face), &boundary, "{face:?}");
        }
        let saved = &app.setup_value()["domain_setup"];
        assert_eq!(saved["faces"]["z-max"], serde_json::json!({"type": "wall"}));
        for older in ["inlet_velocity", "outlet_pressure_pa", "outer_faces"] {
            assert!(saved.get(older).is_none(), "{older}: {saved}");
        }
        assert_run_control(app);
    }
}

#[test]
fn a_study_saved_before_refine_near_model_192_opens_and_saves() {
    round_trip("before-192-refine-near-model", |app| {
        assert_saved_by_182(app);
        // Refine near the model on, as a study saved without it (#192);
        // saved unchanged, the key is not written.
        assert!(app.domain.setup.refine_near_model);
        assert!(app.setup_value()["domain_setup"]
            .get("refine_near_model")
            .is_none());
    });
}

/// Refine near the model off (#192), saved as off.
fn assert_not_refined(app: &Workspace) {
    assert!(!app.domain.setup.refine_near_model);
    assert_eq!(
        app.setup_value()["domain_setup"]["refine_near_model"],
        serde_json::json!(false)
    );
}

#[test]
fn a_study_saved_before_the_view_rolled_258_opens_level_and_saves() {
    round_trip("before-258-view-roll", |app| {
        assert_saved_by_182(app);
        assert_not_refined(app);
        assert_eq!((app.yaw, app.pitch, app.roll), (0.65, 0.45, 0.0));
    });
}

#[test]
fn a_study_saved_before_old_recovery_snapshots_went_261_opens_and_saves() {
    round_trip("before-261-recovery-snapshots", |app| {
        assert_saved_by_182(app);
        assert_not_refined(app);
        // The view keeps its roll (#258).
        assert_eq!((app.yaw, app.pitch, app.roll), (0.65, 0.45, 0.5));
    });
}

#[test]
fn a_study_saved_before_the_vector_settings_349_opens_and_saves() {
    round_trip("before-349-vector-settings", |app| {
        assert_saved_by_182(app);
        assert_not_refined(app);
        // The view keeps its roll (#258).
        assert_eq!((app.yaw, app.pitch, app.roll), (0.65, 0.45, 0.5));
        // No vector display settings then: every default (#349).
        assert_eq!(app.fields.vector_spacing, None);
        assert_eq!(app.fields.vector_scale, None);
        assert_eq!(app.fields.arrowheads_visible, None);
        assert_eq!(app.fields.arrowhead_size, None);
        assert_eq!(app.fields.vector_filter, None);
    });
}

#[test]
fn a_study_saved_by_this_release_opens_and_saves() {
    round_trip("current", |app| {
        assert_saved_by_182(app);
        assert_not_refined(app);
        // The view keeps its roll (#258).
        assert_eq!((app.yaw, app.pitch, app.roll), (0.65, 0.45, 0.5));
        // The vector display settings come back as saved (#349).
        assert_eq!(app.fields.vector_spacing, Some(0.02));
        assert_eq!(app.fields.vector_scale, Some(1.5));
        assert_eq!(app.fields.arrowheads_visible, Some(false));
        assert_eq!(app.fields.arrowhead_size, Some(2.0));
        assert_eq!(app.fields.vector_filter, Some([0.5, 1.5]));
    });
}

/// Every fixture folder has a test above and a study; none is left out.
#[test]
fn every_fixture_folder_is_tested() {
    let mut eras: Vec<String> = std::fs::read_dir(fixtures())
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    eras.sort();
    assert_eq!(
        eras,
        [
            "before-123-templates",
            "before-148-units",
            "before-149-materials",
            "before-150-boundary-conditions",
            "before-158-advection",
            "before-160-run-control",
            "before-169-generated-box",
            "before-181-pressure-pa",
            "before-182-external-volume-faces",
            "before-182-initial-conditions",
            "before-189-material-sources",
            "before-192-refine-near-model",
            "before-258-view-roll",
            "before-261-recovery-snapshots",
            "before-349-vector-settings",
            "before-58-step-bodies",
            "current",
        ]
    );
    let source = include_str!("document_fixtures_tests.rs");
    for era in &eras {
        assert!(fixtures().join(era).join("study.flc").is_file(), "{era}");
        assert!(
            source.contains(&format!("round_trip(\"{era}\"")),
            "{era} has no test"
        );
    }
}

/// Each fixture folder's `patch.json` regenerates it (README, "Regenerating
/// a fixture"): its `setup` is the study's saved setup and its
/// `preferences`, if any, the saved preferences.
#[test]
fn every_fixture_has_the_patch_that_regenerates_it() {
    for entry in std::fs::read_dir(fixtures()).unwrap() {
        let folder = entry.unwrap().path();
        if !folder.is_dir() {
            continue;
        }
        let read = |name: &str| -> Option<serde_json::Value> {
            let text = std::fs::read(folder.join(name)).ok()?;
            Some(serde_json::from_slice(&text).unwrap())
        };
        let patch =
            read("patch.json").unwrap_or_else(|| panic!("{} has no patch.json", folder.display()));
        assert_eq!(
            patch["setup"],
            setup_of(&folder.join("study.flc")),
            "{}",
            folder.display()
        );
        assert_eq!(
            patch.get("preferences").cloned(),
            read("preferences.json"),
            "{}",
            folder.display()
        );
        // From #258, the view's roll where the fixture sets it.
        if let Some(roll) = patch.get("view_roll") {
            let document = Document::open(&folder.join("study.flc"), Default::default()).unwrap();
            assert_eq!(
                *roll,
                document.manifest().view["roll"],
                "{}",
                folder.display()
            );
        }
        // From #349, the view's vector display settings where the fixture
        // sets them.
        if let Some(display) = patch.get("view_vector_display") {
            let document = Document::open(&folder.join("study.flc"), Default::default()).unwrap();
            assert_eq!(
                *display,
                document.manifest().view["vector_display"],
                "{}",
                folder.display()
            );
        }
        // From #58, the view's geometry where the fixture sets it.
        if let Some(view) = patch.get("view_geometry") {
            assert_eq!(
                *view,
                Document::open(&folder.join("study.flc"), Default::default())
                    .unwrap()
                    .manifest()
                    .view["geometry"],
                "{}",
                folder.display()
            );
        }
    }
}

/// Preferences `era`: read with no notice, the values kept; saved, and the
/// saved file read again the same. It keeps version 2's `unit_system` for
/// an older release. Returns the saved file.
fn preferences(era: &str, check: impl Fn(&serde_json::Value)) -> serde_json::Value {
    let tmp = crate::test_dirs::tempdir().unwrap();
    let path = tmp.path().join("preferences.json");
    std::fs::copy(fixtures().join(era).join("preferences.json"), &path).unwrap();
    let (prefs, note, _) = super::super::preferences::load(&path);
    assert_eq!(note, None);
    let value = serde_json::to_value(&prefs).unwrap();
    check(&value);
    super::super::preferences::save(&path, &prefs).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert!(saved["unit_system"].is_string(), "version 2's key is kept");
    let (again, note, _) = super::super::preferences::load(&path);
    assert_eq!(note, None);
    check(&serde_json::to_value(&again).unwrap());
    saved
}

fn assert_preferences_common(value: &serde_json::Value) {
    assert_eq!(value["recovery_interval_secs"], 45);
    assert_eq!(value["recent_limit"], 7);
    assert_eq!(value["theme"], "Dark");
    assert_eq!(value["ui_scale"], 1.25);
    assert_eq!(value["reduce_motion"], true);
    assert_eq!(value["default_ranks"], 3);
}

#[test]
fn preferences_version_2_open_and_save() {
    let saved = preferences("before-148-units", |value| {
        assert_preferences_common(value);
        // Version 2's "us" system: a new study starts in inches (#315:
        // length only), with the bundled °F as the Startup temperature.
        assert_eq!(value["startup_length_units"], "in");
        assert_eq!(value["startup_temperature_units"], "fahrenheit");
    });
    // A version 2 reader still finds its system.
    assert_eq!(saved["unit_system"], "us");
}

#[test]
fn preferences_version_3_open_and_save() {
    for era in [
        "before-149-materials",
        "before-123-templates",
        "before-58-step-bodies",
        "before-158-advection",
        "before-160-run-control",
        "before-182-external-volume-faces",
        "before-192-refine-near-model",
        "before-258-view-roll",
        "before-261-recovery-snapshots",
        "before-349-vector-settings",
        "current",
    ] {
        let saved = preferences(era, |value| {
            assert_preferences_common(value);
            assert_eq!(value["startup_length_units"], "cm");
            assert_eq!(value["setup_units"]["pressure"], "kilopascal");
            assert_eq!(value["result_units"]["velocity"], "millimetre_per_second");
            // Old recovery snapshots (#261): as chosen, or the defaults in a
            // file from before they were deleted.
            let chosen = match era {
                "before-349-vector-settings" | "current" => (false, 90),
                _ => (true, 30),
            };
            assert_eq!(value["recovery_delete_old"], chosen.0);
            assert_eq!(value["recovery_keep_days"], chosen.1);
        });
        assert_eq!(saved["version"], 3);
    }
}

/// My Materials, its first and only format so far: both materials read,
/// saved and read again.
#[test]
fn my_materials_open_and_save() {
    use fluidcraft::material_library::MaterialType;
    use fluidcraft::my_materials::MyMaterials;
    let tmp = crate::test_dirs::tempdir().unwrap();
    let path = tmp.path().join("my-materials.json");
    std::fs::copy(fixtures().join("current/my-materials.json"), &path).unwrap();
    for _ in 0..2 {
        let loaded = MyMaterials::load(&path).unwrap();
        assert_eq!(loaded.skipped, 0);
        let mine = loaded.library;
        assert!(mine.named("Fixture oil", MaterialType::Fluid).is_some());
        assert!(mine.named("Fixture alloy", MaterialType::Solid).is_some());
        mine.save(&path).unwrap();
    }
}

/// #169: a document saved without the External volume's size (`domain_enabled`
/// false, External flow) opens unchanged and saves unchanged; once its
/// model's size is known the box is the one its case generated, made
/// explicit, and the case is written with the same mesh dictionaries and
/// fields as before.
#[test]
fn a_study_saved_without_the_external_volume_size_169_keeps_its_case_files() {
    round_trip("before-169-generated-box", |app| {
        assert!(
            !app.domain.enabled,
            "kept as saved until the model is known"
        );
        assert!(!app.domain.internal());
        assert_eq!(app.domain.setup.cell_size, 0.05);
        assert_eq!(
            app.domain.setup.faces.get(fluidcraft::domain::Face::YMin),
            &Boundary::Wall {}
        );
    });
    let (tmp, document) = copy("before-169-generated-box");
    let mut app = open(&document);
    // Its model: a 20 mm cube.
    let cube = super::super::template_tests::cube_stl(tmp.path());
    app.geometry = cube;
    app.scale = 0.001;
    app.preview_geometry();
    super::super::home::tests::drain(&mut app);
    let model = app.preview_bounds().expect("the model's size");
    // The case as the build before #169 wrote it: the generated box.
    let write = |app: &Workspace, name: &str| -> std::collections::BTreeMap<String, String> {
        let case = tmp.path().join(name);
        let mut command = app.create_command();
        if let Command::New { path, .. } = &mut command {
            *path = case.clone();
        }
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(fluidcraft::cli::run(fluidcraft::cli::Args { command }))
            .unwrap();
        [
            "system/blockMeshDict",
            "system/snappyHexMeshDict",
            "0/U",
            "0/p",
            "0/nut",
            "0/nuTilda",
        ]
        .into_iter()
        .map(|f| (f.to_owned(), std::fs::read_to_string(case.join(f)).unwrap()))
        .collect()
    };
    assert!(!app.domain.enabled);
    let before = write(&app, "before");
    app.settle_legacy_box();
    assert!(
        app.domain.enabled,
        "explicit once the model's size is known"
    );
    assert_eq!(
        app.domain.setup.envelope(),
        fluidcraft::meshing::generated_box(&model)
    );
    assert!(
        app.history.undo_names().is_empty(),
        "not a command: the same box"
    );
    let after = write(&app, "after");
    for (file, text) in &before {
        assert_eq!(&after[file], text, "{file}");
    }
}
