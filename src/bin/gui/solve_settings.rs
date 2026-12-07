//! The Scenario's Solve settings as the document saves them (#157), in the
//! setup's `solve_settings`. The Solve dialog (#30) will give them their
//! controls; until then they come from the document.
use fluidcraft::solve_settings::SolveSettings;

/// The Solve settings read from a document, and the entries this build
/// could not read (a key or a value from a later build), kept as saved so
/// a save gives them back.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct SavedSolveSettings {
    pub settings: SolveSettings,
    unread: serde_json::Map<String, serde_json::Value>,
}

impl SavedSolveSettings {
    /// Read the setup's `solve_settings` entry by entry: each one this
    /// build reads is taken, every other one is kept as saved and the
    /// setting it would set keeps its default. Nothing in it stops a
    /// document opening.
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

    /// The saved form: each setting off its default, over the entries
    /// that could not be read. An entry this build could not read stays
    /// unless its setting is set off the default here.
    pub fn value(&self) -> serde_json::Value {
        let mut object = self.unread.clone();
        object.extend(self.value_of_settings());
        serde_json::Value::Object(object)
    }

    fn value_of_settings(&self) -> serde_json::Map<String, serde_json::Value> {
        match serde_json::to_value(self.settings) {
            Ok(serde_json::Value::Object(object)) => object,
            _ => unreachable!("Solve settings are a JSON object"),
        }
    }
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "solve_settings_tests.rs"]
mod tests;

#[cfg(all(test, feature = "gui-tests"))]
#[path = "run_control_tests.rs"]
mod run_control_tests;
