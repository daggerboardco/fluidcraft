//! #349: the vector display settings as the document saves them: saved
//! only when they differ from the defaults, read back entry by entry, and
//! a document from before them taking every default.
use super::*;
use serde_json::json;

/// The saved form holds a setting only off its default, and reads back the
/// same; a view without one takes the default.
#[test]
fn every_setting_is_saved_only_off_its_default() {
    assert_eq!(
        serde_json::to_value(VectorDisplaySettings::default()).unwrap(),
        json!({}),
        "the defaults save as an empty entry"
    );
    let set = VectorDisplaySettings {
        spacing: Some(0.02),
        scale_factor: Some(2.0),
        arrowheads_visible: Some(false),
        arrowhead_size: Some(1.5),
        filter: Some([1.0, 2.0]),
    };
    let saved = json!({
        "spacing": 0.02,
        "scale_factor": 2.0,
        "arrowheads_visible": false,
        "arrowhead_size": 1.5,
        "filter": [1.0, 2.0],
    });
    assert_eq!(serde_json::to_value(set).unwrap(), saved);
    assert_eq!(
        serde_json::from_value::<VectorDisplaySettings>(saved).unwrap(),
        set
    );
    // One setting off its default: only that one is saved.
    let one = VectorDisplaySettings {
        spacing: Some(0.25),
        ..Default::default()
    };
    assert_eq!(serde_json::to_value(one).unwrap(), json!({"spacing": 0.25}));
    // A saved value with one setting missing reads back with the default
    // for it.
    let partial: VectorDisplaySettings =
        serde_json::from_value(json!({"arrowheads_visible": false})).unwrap();
    assert_eq!(partial.arrowheads_visible, Some(false));
    assert_eq!(partial.spacing, None);
    assert_eq!(partial.scale_factor, None);
}

/// The wrapper reads the entry by entry: the settings the controls set
/// round-trip through it, and the saved form is the settings' own.
#[test]
fn the_wrapper_round_trips_the_settings() {
    let set = VectorDisplaySettings {
        scale_factor: Some(0.5),
        filter: Some([3.0, 12.0]),
        ..Default::default()
    };
    let saved = SavedVectorDisplay::new(set, serde_json::Map::new());
    assert_eq!(saved.value(), serde_json::to_value(set).unwrap());
    let read = SavedVectorDisplay::load(&saved.value());
    assert_eq!(read.settings, set);
    assert!(read.unread().is_empty());
    // The empty form: nothing saved, nothing read.
    let empty = SavedVectorDisplay::load(&json!({}));
    assert_eq!(empty.settings, VectorDisplaySettings::default());
    assert_eq!(empty.value(), json!({}));
}

/// A later build's entry — a key or a value this build cannot read — is
/// kept as saved so a save gives it back, while the settings this build
/// reads still read. An unread entry stays unless its setting is set off
/// the default here.
#[test]
fn a_later_builds_entry_is_kept_as_saved() {
    let value = json!({
        "spacing": 0.02,
        "scale_factor": "large",
        "legend": 3,
    });
    let saved = SavedVectorDisplay::load(&value);
    assert_eq!(saved.settings.spacing, Some(0.02));
    assert_eq!(
        saved.settings.scale_factor, None,
        "the unread value stays out"
    );
    let out = saved.value();
    assert_eq!(out["spacing"], 0.02);
    assert_eq!(out["scale_factor"], "large", "kept as saved");
    assert_eq!(out["legend"], 3, "kept as saved");
    // Setting the unread entry's setting off its default here replaces it.
    let overridden = SavedVectorDisplay::new(
        VectorDisplaySettings {
            scale_factor: Some(2.0),
            ..Default::default()
        },
        saved.unread().clone(),
    );
    let out = overridden.value();
    assert_eq!(out["scale_factor"], 2.0);
    assert_eq!(out["legend"], 3);
}

/// A document from before the settings — no `vector_display` entry, or one
/// of a shape this build never wrote — opens with every default and saves
/// back an empty entry, over nothing.
#[test]
fn a_document_from_before_the_settings_takes_every_default() {
    for value in [
        serde_json::Value::Null,
        json!({}),
        json!("wide"),
        json!([1.0, 2.0]),
        json!(3),
    ] {
        let saved = SavedVectorDisplay::load(&value);
        assert_eq!(saved.settings, VectorDisplaySettings::default(), "{value}");
        assert!(saved.unread().is_empty(), "{value}");
        assert_eq!(saved.value(), json!({}), "{value}");
    }
}
