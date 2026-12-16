//! The vector display settings as the document saves them (#349): saved in
//! the document's view as `vector_display`, set by the Global strip's
//! vector controls (#345, #346, #347, #348). The global vector view is a
//! document-level display setting: not per result file or saved time.
//! Each setting is saved only when it differs from its default, so a view
//! without one takes the default, and a document from before these
//! settings opens with every default.
use serde::{Deserialize, Serialize};

/// The vector display settings: every setting the Global strip's vector
/// controls change, in the units the app keeps them in — the spacing in
/// metres and the filter range in the vectors' own SI units, the scalers
/// as multipliers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VectorDisplaySettings {
    /// The lattice spacing in metres, as applied: a density-clamp-adjusted
    /// spacing (#346) round-trips as the value it was adjusted to. Unset:
    /// the readable default for the loaded model (#345).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing: Option<f64>,
    /// The uniform scale factor on the arrows' drawn lengths (#347).
    /// Unset: 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_factor: Option<f64>,
    /// Whether the arrowheads show (#347). Unset: shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrowheads_visible: Option<bool>,
    /// The arrowhead size multiplier (#347). Unset: 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrowhead_size: Option<f64>,
    /// The magnitude filter's inclusive range in the vectors' own SI
    /// units (#348). Unset: filtering off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<[f64; 2]>,
}

/// The vector display settings read from a document, and the entries this
/// build could not read (a key or a value from a later build), kept as
/// saved so a save gives them back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedVectorDisplay {
    pub settings: VectorDisplaySettings,
    unread: serde_json::Map<String, serde_json::Value>,
}

impl SavedVectorDisplay {
    /// Read the view's `vector_display` entry by entry: each one this
    /// build reads is taken, every other one is kept as saved and the
    /// setting it would set keeps its default. Nothing in it stops a
    /// document opening; a document from before these settings has no
    /// entry at all and takes every default.
    pub fn load(value: &serde_json::Value) -> Self {
        let mut saved = Self::default();
        let Some(object) = value.as_object() else {
            return saved;
        };
        for (key, entry) in object {
            let mut with = saved.value_of_settings();
            with.insert(key.clone(), entry.clone());
            match serde_json::from_value(serde_json::Value::Object(with)) {
                Ok(read) => saved.settings = read,
                Err(_) => {
                    saved.unread.insert(key.clone(), entry.clone());
                }
            }
        }
        saved
    }

    /// The settings as the controls left them, over the entries this build
    /// could not read.
    pub fn new(
        settings: VectorDisplaySettings,
        unread: serde_json::Map<String, serde_json::Value>,
    ) -> Self {
        Self { settings, unread }
    }

    /// The saved form: each setting off its default, over the entries that
    /// could not be read. An entry this build could not read stays unless
    /// its setting is set off the default here.
    pub fn value(&self) -> serde_json::Value {
        let mut object = self.unread.clone();
        object.extend(self.value_of_settings());
        serde_json::Value::Object(object)
    }

    /// The entries this build could not read, as saved: a save gives them
    /// back.
    pub fn unread(&self) -> &serde_json::Map<String, serde_json::Value> {
        &self.unread
    }

    fn value_of_settings(&self) -> serde_json::Map<String, serde_json::Value> {
        match serde_json::to_value(self.settings) {
            Ok(serde_json::Value::Object(object)) => object,
            _ => unreachable!("vector display settings are a JSON object"),
        }
    }
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "vector_settings_tests.rs"]
mod tests;
