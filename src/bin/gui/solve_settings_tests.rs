//! The Scenario's Solve settings in the document (#158): saved only when
//! they differ from the defaults, opened and saved unchanged, kept as saved
//! when they come from a later build, and written into the case.
use crate::Workspace;
use fluidcraft::solve_settings::Advection;
use serde_json::json;

/// `saved` opened as a study's setup.
fn opened(saved: &serde_json::Value) -> Workspace {
    let mut app = Workspace::default();
    app.apply_setup_value(saved, false);
    app
}

/// The `system/fvSchemes` of the case `app` creates.
fn created_schemes(app: &mut Workspace) -> String {
    let dir = crate::test_dirs::tempdir().unwrap();
    app.case = dir.path().join("case").to_string_lossy().into_owned();
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(fluidcraft::cli::run(fluidcraft::cli::Args {
            command: app.create_command(),
        }))
        .unwrap();
    std::fs::read_to_string(dir.path().join("case/system/fvSchemes")).unwrap()
}

/// A study saved with first order opens with it, saves it unchanged and
/// creates its case with it.
#[test]
fn first_order_opens_saves_unchanged_and_reaches_the_case() {
    let saved = json!({"ranks": 2, "solve_settings": {"advection": "first_order"}});
    let mut app = opened(&saved);
    assert_eq!(app.solve_settings.settings.advection, Advection::FirstOrder);
    assert_eq!(app.setup_value(), saved);
    let schemes = created_schemes(&mut app);
    assert!(
        schemes.contains("div(phi,U)      Gauss upwind;"),
        "{schemes}"
    );
}

/// A study saved before #158 opens without error with second order, and
/// saving it adds nothing.
#[test]
fn an_older_study_opens_with_second_order() {
    let older = json!({"ranks": 2, "domain_enabled": false});
    let mut app = opened(&older);
    assert_eq!(
        app.solve_settings.settings.advection,
        Advection::SecondOrder
    );
    assert_eq!(app.setup_value(), older);
    let schemes = created_schemes(&mut app);
    assert!(
        schemes.contains("div(phi,U)      Gauss linearUpwind grad(U);"),
        "{schemes}"
    );
}

/// The advection key is saved only when it differs from the default: a
/// new study saves none, first order is saved, and back at second order
/// the key is gone again.
#[test]
fn advection_is_saved_only_off_the_default() {
    let mut app = Workspace::default();
    app.apply_setup_value(&json!({}), true);
    assert_eq!(app.setup_value().get("solve_settings"), None);
    app.solve_settings.settings.advection = Advection::FirstOrder;
    assert_eq!(
        app.setup_value()["solve_settings"],
        json!({"advection": "first_order"})
    );
    app.solve_settings.settings.advection = Advection::SecondOrder;
    let saved = app.setup_value();
    assert!(
        saved
            .get("solve_settings")
            .is_none_or(|s| s.get("advection").is_none()),
        "{saved}"
    );
}

/// Settings from a later build (an advection value or a key this build
/// doesn't know) open without error, with the defaults for what can't be
/// read, and are saved as they were, also after another setting changed.
#[test]
fn settings_from_a_later_build_are_kept_as_saved() {
    for later in [
        json!({"advection": "third_order"}),
        json!({"advection": "first_order", "run_control": {"time_step_s": 0.001}}),
    ] {
        let saved = json!({"ranks": 2, "solve_settings": later});
        let mut app = opened(&saved);
        assert_eq!(app.setup_value(), saved);
        app.ranks = 3;
        assert_eq!(app.setup_value()["solve_settings"], later, "{later}");
    }
    let app = opened(&json!({"solve_settings": {"advection": "third_order"}}));
    assert_eq!(
        app.solve_settings.settings.advection,
        Advection::SecondOrder
    );
    let app = opened(&json!({"solve_settings": {"advection": "first_order", "run_control": 1}}));
    assert_eq!(app.solve_settings.settings.advection, Advection::FirstOrder);
}
