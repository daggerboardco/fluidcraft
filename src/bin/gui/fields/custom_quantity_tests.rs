//! Tests for the custom result quantities (#336): the definition route
//! from the Global tool's strip, the checks a definition goes through,
//! loading a defined quantity like a built-in one, and the definitions'
//! persistence with the document's view.
use super::custom_quantity::CustomQuantities;
use super::*;

/// #336: a definition is checked against the saved results at the
/// current time: the name is valid and free, the expression parses, and
/// every quantity it reads was found. The reason a definition is
/// rejected says what is wrong.
#[cfg(feature = "gui-tests")]
#[test]
fn a_definition_is_checked_against_the_saved_results() {
    let mut view = View {
        fields: vec!["U".to_owned(), "p".to_owned()],
        vector_fields: vec!["phi".to_owned()],
        time: "1".to_owned(),
        ..Default::default()
    };

    // A valid definition reads a scalar and a vector and numbers.
    assert_eq!(
        view.check_custom("  q ", "2*U + phi^2"),
        Ok("q".to_owned()),
        "a definition over the saved quantities"
    );
    // The name must be valid and not taken by a built-in or another
    // custom quantity.
    assert!(view.check_custom("", "U").is_err(), "empty name");
    assert!(view.check_custom("U", "U").is_err(), "built-in");
    view.custom
        .defined
        .push(fluidcraft::custom::CustomQuantity {
            name: "q".to_owned(),
            expression: "U".to_owned(),
        });
    assert!(
        view.check_custom("q", "p").is_err(),
        "another custom quantity"
    );
    // The expression must parse and read only saved quantities.
    assert!(
        view.check_custom("r", "U +").is_err(),
        "malformed expression"
    );
    assert!(
        view.check_custom("r", "rho*U").is_err(),
        "a quantity not saved at the time"
    );
}

/// #336: defining adds the quantity to the study's custom quantities,
/// closes the dialog, and selects it as the result quantity — as
/// choosing a built-in quantity does. A rejected definition leaves the
/// dialog open with the reason.
#[cfg(feature = "gui-tests")]
#[test]
fn defining_adds_the_quantity_and_selects_it() {
    let ctx = egui::Context::default();
    let mut view = View {
        fields: vec!["U".to_owned(), "p".to_owned()],
        time: "1".to_owned(),
        ..Default::default()
    };
    view.open_custom_dialog();

    // A rejected definition: the dialog stays open with the reason.
    view.custom.name = "U".to_owned();
    view.custom.expression = "U".to_owned();
    assert!(view.define_custom(&ctx, "case").is_none());
    assert!(view.custom.open, "a rejected definition leaves the dialog");
    assert!(view.custom.error.is_some(), "the reason is kept");
    assert!(view.custom.defined.is_empty());

    // A valid one joins the definitions, closes the dialog, and is
    // selected as the result quantity.
    view.custom.name = " q ".to_owned();
    view.custom.expression = "2*U".to_owned();
    assert!(view.define_custom(&ctx, "case").is_none());
    assert!(!view.custom.open, "the definition closes the dialog");
    assert_eq!(view.custom.defined.len(), 1);
    assert_eq!(view.custom.defined[0].name, "q", "the name is trimmed");
    assert_eq!(view.field, "q", "the new quantity is selected");
    // It joins the scalar quantity choices after the built-ins.
    assert_eq!(view.scalar_choices(), vec!["U", "p", "q"]);
    assert!(view.has_quantity("q") && !view.has_quantity("rho"));
}

/// #336: removing a custom quantity drops its definition; while the
/// removed one was displayed, a discovered quantity takes its place.
#[cfg(feature = "gui-tests")]
#[test]
fn removing_falls_back_to_a_discovered_quantity() {
    let ctx = egui::Context::default();
    let mut view = View {
        fields: vec!["U".to_owned(), "p".to_owned()],
        ..Default::default()
    };
    view.custom
        .defined
        .push(fluidcraft::custom::CustomQuantity {
            name: "q".to_owned(),
            expression: "2*U".to_owned(),
        });
    view.field = "q".to_owned();
    // The time is empty (the default), so nothing loads: the fallback
    // is only chosen.
    view.remove_custom(&ctx, "case", 0);
    assert!(view.custom.defined.is_empty());
    assert_eq!(view.field, "U", "a discovered quantity takes its place");
}

/// #336: the definitions round-trip through the document's view as a
/// JSON list. An entry this build cannot read — a broken name or
/// expression, a repeated name — is dropped; the rest come back exactly
/// as they were saved (#349's unread-entry semantics).
#[cfg(feature = "gui-tests")]
#[test]
fn the_definitions_round_trip_through_the_documents_view() {
    let view = View {
        custom: CustomQuantities {
            defined: vec![
                fluidcraft::custom::CustomQuantity {
                    name: "q".to_owned(),
                    expression: "2*U + p".to_owned(),
                },
                fluidcraft::custom::CustomQuantity {
                    name: "dyn".to_owned(),
                    expression: "0.5*U^2".to_owned(),
                },
            ],
            ..Default::default()
        },
        ..Default::default()
    };
    let value = view.custom_value();
    assert_eq!(
        value,
        serde_json::json!([
            {"name": "q", "expression": "2*U + p"},
            {"name": "dyn", "expression": "0.5*U^2"},
        ])
    );

    // A document from before #336 saves no entry: none come back.
    let mut fresh = View::default();
    fresh.restore_custom(&serde_json::Value::Null);
    assert!(fresh.custom.defined.is_empty());

    // Unreadable entries are dropped, readable ones kept as saved.
    fresh.restore_custom(&serde_json::json!([
        {"name": "ok", "expression": "U+p"},
        {"name": "b/ad", "expression": "U"},
        {"expression": "U"},
        {"name": "also bad", "expression": "U +"},
        {"name": "ok", "expression": "U"},
        42,
    ]));
    let names: Vec<&str> = fresh
        .custom
        .defined
        .iter()
        .map(|q| q.name.as_str())
        .collect();
    assert_eq!(names, vec!["ok"], "only the readable entry survives");
}

/// #336: the definition route from the Global tool's strip at both test
/// sizes: the strip offers "Custom quantity…", its dialog takes a name
/// and an expression over the saved quantities, and the defined quantity
/// loads and displays like a built-in one — its value is the expression
/// over the operands — with the study's time and quantity semantics
/// intact (#326).
#[cfg(feature = "gui-tests")]
#[test]
fn a_custom_quantity_is_defined_from_the_global_strip() {
    use crate::animation::tests::{results, saved_case, settle, TIMES};
    use crate::stage_layout_tests::{click_named, context, SIZES};

    for size in SIZES {
        let dir = crate::test_dirs::tempdir().unwrap();
        let case = saved_case(dir.path(), &TIMES);
        let ctx = context();
        let mut app = results(&ctx, size, &case);
        assert!(click_named(&mut app, &ctx, size, "Global"), "{size:?}");
        assert!(
            click_named(&mut app, &ctx, size, "Custom quantity…"),
            "{size:?}: the strip offers the definition route"
        );
        assert!(app.fields.custom.open, "{size:?}: the dialog is open");

        // The dialog's entries are typed into the study's state; Add
        // defines the quantity (the typing route is the same handler).
        app.fields.custom.name = "2U".to_owned();
        app.fields.custom.expression = "2*U".to_owned();
        assert!(
            click_named(&mut app, &ctx, size, "Add"),
            "{size:?}: the dialog has Add"
        );
        assert!(!app.fields.custom.open, "{size:?}: defining closes it");
        settle(&mut app, &ctx, size);

        // The defined quantity displays like a built-in one: the whole
        // model shows its evaluated value — twice |U| at the latest
        // saved time, per saved_case — and its choices include it.
        let data = app.fields.data.as_ref().expect("{size:?}: loaded");
        assert_eq!(data.name, "2U", "{size:?}: the custom name");
        let t: f64 = TIMES[TIMES.len() - 1].parse().unwrap();
        for (c, v) in data.values.iter().enumerate() {
            assert!(
                (v - 2.0 * (100.0 * t + c as f64)).abs() < 1e-9,
                "{size:?}: cell {c} is {v}, expected twice |U|"
            );
        }
        assert!(
            app.fields.scalar_choices().contains(&"2U".to_owned()),
            "{size:?}: in the quantity choices"
        );
        assert_eq!(app.fields.field, "2U", "{size:?}: it is displayed");
    }
}
