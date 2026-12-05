//! Immutable execution evidence and independent editable configurations.
use crate::document::{Asset, Document};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Scenario {
    pub name: String,
    pub setup: serde_json::Value,
    pub needs_geometry_review: bool,
    #[serde(flatten)]
    extensions: BTreeMap<String, serde_json::Value>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Status {
    Completed,
    Failed,
    Interrupted,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Simulation {
    name: String,
    scenario_id: u64,
    configuration: Scenario,
    status: Status,
    recorded_at: String,
    assets: BTreeMap<String, Asset>,
    #[serde(flatten)]
    extensions: BTreeMap<String, serde_json::Value>,
}
impl Simulation {
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn configuration(&self) -> &Scenario {
        &self.configuration
    }
    pub fn status(&self) -> &Status {
        &self.status
    }
    pub fn recorded_at(&self) -> &str {
        &self.recorded_at
    }
    pub fn assets(&self) -> &BTreeMap<String, Asset> {
        &self.assets
    }
}
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct History {
    next_id: u64,
    scenarios: BTreeMap<u64, Scenario>,
    simulations: BTreeMap<u64, Simulation>,
    #[serde(flatten)]
    extensions: BTreeMap<String, serde_json::Value>,
}
fn name_ok(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= 256 && !name.chars().any(char::is_control)
}
impl History {
    fn id(&mut self) -> Result<u64> {
        ensure!(
            self.scenarios.len() + self.simulations.len() < 100_000,
            "history count limit"
        );
        self.next_id = self
            .next_id
            .checked_add(1)
            .context("history identity exhausted")?;
        Ok(self.next_id)
    }
    pub fn scenarios(&self) -> &BTreeMap<u64, Scenario> {
        &self.scenarios
    }
    pub fn simulations(&self) -> &BTreeMap<u64, Simulation> {
        &self.simulations
    }
    pub fn add_scenario(&mut self, name: &str, setup: serde_json::Value) -> Result<u64> {
        ensure!(name_ok(name), "provide a descriptive scenario name");
        let id = self.id()?;
        self.scenarios.insert(
            id,
            Scenario {
                name: name.into(),
                setup,
                needs_geometry_review: false,
                extensions: BTreeMap::new(),
            },
        );
        Ok(id)
    }
    pub fn edit_setup(&mut self, id: u64, setup: serde_json::Value) -> Result<()> {
        let scenario = self.scenarios.get_mut(&id).context("unknown scenario")?;
        ensure!(
            scenario.setup.is_null() || scenario.setup.is_object(),
            "unsupported scenario setup shape"
        );
        if let (Some(original), Some(patch)) = (scenario.setup.as_object_mut(), setup.as_object()) {
            original.extend(patch.clone());
        } else {
            scenario.setup = setup;
        }
        Ok(())
    }
    pub fn replace_geometry(&mut self, id: u64) -> Result<()> {
        let scenario = self.scenarios.get_mut(&id).context("unknown scenario")?;
        scenario.needs_geometry_review = true;
        Ok(())
    }
    /// Called only after explicit domain/boundary/mesh review in the editor.
    pub fn confirm_geometry_review(&mut self, id: u64) -> Result<()> {
        self.scenarios
            .get_mut(&id)
            .context("unknown scenario")?
            .needs_geometry_review = false;
        Ok(())
    }
    /// Record a terminal execution against its captured start configuration, NOT
    /// the current mutable scenario. Asset descriptors preserve exact chunk identity.
    pub fn record(
        &mut self,
        scenario_id: u64,
        captured: Scenario,
        name: &str,
        status: Status,
        recorded_at: &str,
        assets: BTreeMap<String, Asset>,
    ) -> Result<u64> {
        ensure!(
            self.scenarios.contains_key(&scenario_id),
            "unknown scenario"
        );
        ensure!(name_ok(name), "provide a descriptive simulation name");
        ensure!(name_ok(&captured.name), "invalid captured scenario name");
        ensure!(
            !captured.needs_geometry_review,
            "geometry assignments require review"
        );
        ensure!(
            !recorded_at.trim().is_empty() && recorded_at.len() <= 64,
            "missing execution time"
        );
        let id = self.id()?;
        self.simulations.insert(
            id,
            Simulation {
                name: name.into(),
                scenario_id,
                configuration: captured,
                status,
                recorded_at: recorded_at.into(),
                assets,
                extensions: BTreeMap::new(),
            },
        );
        Ok(id)
    }
    pub fn rename_simulation(&mut self, id: u64, name: &str) -> Result<()> {
        ensure!(name_ok(name), "provide a descriptive simulation name");
        self.simulations
            .get_mut(&id)
            .context("unknown simulation")?
            .name = name.into();
        Ok(())
    }
    /// Fork configuration only: not solver restart, and no copied result ownership.
    pub fn create_variation(&mut self, simulation: u64, name: &str) -> Result<u64> {
        ensure!(name_ok(name), "provide a variation name");
        let mut configuration = self
            .simulations
            .get(&simulation)
            .context("unknown simulation")?
            .configuration
            .clone();
        configuration.name = name.into();
        let id = self.id()?;
        self.scenarios.insert(id, configuration);
        Ok(id)
    }
    pub fn delete_simulation(&mut self, id: u64) -> bool {
        self.simulations.remove(&id).is_some()
    }
    pub fn result_source(&self, id: u64) -> Result<String> {
        let simulation = self.simulations.get(&id).context("unknown simulation")?;
        Ok(format!(
            "{} · simulation {} · {}",
            simulation.name, id, simulation.recorded_at
        ))
    }
    /// Persist in bounded native metadata. Saving does not import missing assets.
    pub fn save_to(&self, document: &mut Document) -> Result<()> {
        self.validate()?;
        let mut retained = BTreeMap::new();
        for simulation in self.simulations.values() {
            for asset in simulation.assets.values() {
                let key = serde_json::to_string(asset)?;
                retained.entry(key).or_insert_with(|| asset.clone());
            }
        }
        let retained = retained
            .into_values()
            .enumerate()
            .map(|(i, a)| (format!("history/{i}"), a))
            .collect();
        document.set_retained(retained)?;
        document.set_history(serde_json::to_value(self)?);
        Ok(())
    }
    fn validate(&self) -> Result<()> {
        ensure!(
            self.scenarios.len() + self.simulations.len() <= 100_000,
            "history count limit"
        );
        for (&id, s) in &self.scenarios {
            ensure!(
                s.setup.is_null() || s.setup.is_object(),
                "unsupported scenario setup shape"
            );
            ensure!(
                id > 0 && id <= self.next_id && name_ok(&s.name),
                "invalid scenario identity"
            );
        }
        for (&id, s) in &self.simulations {
            ensure!(
                s.configuration.setup.is_null() || s.configuration.setup.is_object(),
                "unsupported captured setup shape"
            );
            ensure!(
                id > 0
                    && id <= self.next_id
                    && !self.scenarios.contains_key(&id)
                    && self.scenarios.contains_key(&s.scenario_id)
                    && name_ok(&s.name)
                    && name_ok(&s.configuration.name)
                    && !s.configuration.needs_geometry_review
                    && !s.recorded_at.trim().is_empty()
                    && s.recorded_at.len() <= 64,
                "invalid simulation record"
            );
        }
        Ok(())
    }
    pub fn load_from(document: &Document) -> Result<Self> {
        if document.history().is_null() {
            return Ok(Self::default());
        }
        #[derive(Deserialize)]
        struct Stored {
            next_id: u64,
            scenarios: BTreeMap<u64, Scenario>,
            simulations: BTreeMap<u64, Simulation>,
            #[serde(flatten)]
            extensions: BTreeMap<String, serde_json::Value>,
        }
        let stored: Stored = serde_json::from_value(document.history().clone())?;
        let history = Self {
            next_id: stored.next_id,
            scenarios: stored.scenarios,
            simulations: stored.simulations,
            extensions: stored.extensions,
        };
        history.validate()?;
        ensure!(
            history.scenarios.len() + history.simulations.len() <= 100_000,
            "history count limit"
        );
        for (&id, scenario) in &history.scenarios {
            ensure!(
                id > 0 && id <= history.next_id && name_ok(&scenario.name),
                "invalid scenario identity"
            );
        }
        for (&id, simulation) in &history.simulations {
            ensure!(
                id > 0
                    && id <= history.next_id
                    && !history.scenarios.contains_key(&id)
                    && name_ok(&simulation.name)
                    && history.scenarios.contains_key(&simulation.scenario_id),
                "invalid simulation identity"
            );
            for asset in simulation.assets.values() {
                ensure!(
                    document
                        .manifest()
                        .retained
                        .values()
                        .any(|retained| retained == asset),
                    "history evidence is not retained by document"
                );
            }
        }
        Ok(history)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{AssetKind, Limits};
    #[test]
    fn unsupported_scenario_and_captured_setup_rejected_without_mutation() -> Result<()> {
        let mut doc = Document::new("study", Limits::default())?;
        let mut h = History::default();
        let id = h.add_scenario("scenario", serde_json::json!(["opaque", 42]))?;
        let before = h.clone();
        assert!(h
            .edit_setup(id, serde_json::json!({"temperature":315}))
            .is_err());
        assert_eq!(h, before);
        doc.set_history(serde_json::to_value(&h)?);
        assert!(History::load_from(&doc).is_err());
        h.scenarios.get_mut(&id).unwrap().setup = serde_json::json!({});
        h.record(
            id,
            h.scenarios()[&id].clone(),
            "run",
            Status::Completed,
            "time",
            BTreeMap::new(),
        )?;
        let mut value = serde_json::to_value(&h)?;
        value["simulations"]["2"]["configuration"]["setup"] = serde_json::json!("opaque");
        doc.set_history(value);
        assert!(History::load_from(&doc).is_err());
        Ok(())
    }
    #[test]
    fn nested_extensions_survive_history_edits_and_disk_roundtrip() -> Result<()> {
        let mut doc = Document::new("study", Limits::default())?;
        let mut h = History::default();
        let scenario = h.add_scenario(
            "baseline",
            serde_json::json!({"temperature":300,"domain_setup":{"future":42}}),
        )?;
        let simulation = h.record(
            scenario,
            h.scenarios()[&scenario].clone(),
            "run",
            Status::Completed,
            "time",
            BTreeMap::new(),
        )?;
        h.save_to(&mut doc)?;
        let mut value = doc.history().clone();
        value["future_history"] = serde_json::json!({"nested":[1,2]});
        value["scenarios"]["1"]["future_scenario"] = serde_json::json!(true);
        value["simulations"]["2"]["future_simulation"] = serde_json::json!("retained");
        value["simulations"]["2"]["configuration"]["future_configuration"] =
            serde_json::json!([42]);
        doc.set_history(value.clone());
        let mut h = History::load_from(&doc)?;
        h.edit_setup(scenario, serde_json::json!({"temperature":315}))?;
        h.rename_simulation(simulation, "renamed")?;
        h.save_to(&mut doc)?;
        value["scenarios"]["1"]["setup"]["temperature"] = serde_json::json!(315);
        value["simulations"]["2"]["name"] = serde_json::json!("renamed");
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join("history.flc");
        doc.save(&path)?;
        let reopened = Document::open(&path, Limits::default())?;
        assert_eq!(reopened.history(), &value);
        assert_eq!(serde_json::to_value(History::load_from(&reopened)?)?, value);
        Ok(())
    }
    #[test]
    fn malformed_identity_and_aggregate_limits() -> Result<()> {
        let mut doc = Document::new(
            "study",
            Limits {
                expanded_bytes: 10,
                ..Limits::default()
            },
        )?;
        let mut h = History::default();
        let s = h.add_scenario("scenario", serde_json::json!({}))?;
        doc.set_history(serde_json::json!({"next_id":0,"scenarios":{"1":{"name":"scenario","setup":null,"needs_geometry_review":false}},"simulations":{}}));
        assert!(History::load_from(&doc).is_err());
        doc.add_reader("mesh", AssetKind::Mesh, &b"123456"[..])?;
        h.record(
            s,
            h.scenarios()[&s].clone(),
            "run",
            Status::Completed,
            "time",
            doc.manifest().assets.clone(),
        )?;
        assert!(h.save_to(&mut doc).is_err());
        let mut invalid = h.scenarios()[&s].clone();
        invalid.name.clear();
        let before = h.next_id;
        assert!(h
            .record(
                s,
                invalid,
                "run",
                Status::Completed,
                "time",
                BTreeMap::new()
            )
            .is_err());
        assert_eq!(before, h.next_id);
        h.next_id = u64::MAX;
        assert!(h.add_scenario("overflow", serde_json::Value::Null).is_err());
        Ok(())
    }
    #[test]
    fn variation_isolation_source_labels_and_shared_assets() -> Result<()> {
        let mut doc = Document::new("study", Limits::default())?;
        doc.add_reader("mesh", AssetKind::Mesh, &b"mesh bytes"[..])?;
        let mut h = History::default();
        let s = h.add_scenario("baseline", serde_json::json!({"velocity":1}))?;
        let captured = h.scenarios()[&s].clone();
        h.edit_setup(s, serde_json::json!({"velocity":2}))?;
        let sim = h.record(
            s,
            captured,
            "Baseline flow",
            Status::Completed,
            "2026-01-01T00:00:00Z",
            doc.manifest().assets.clone(),
        )?;
        let label = h.result_source(sim)?;
        let v = h.create_variation(sim, "Higher flow")?;
        h.edit_setup(v, serde_json::json!({"velocity":3}))?;
        assert_eq!(h.simulations()[&sim].configuration().setup["velocity"], 1);
        assert_eq!(h.scenarios()[&s].setup["velocity"], 2);
        assert_eq!(h.result_source(sim)?, label);
        h.save_to(&mut doc)?;
        doc.add_reader("mesh", AssetKind::Mesh, &b"replacement"[..])?;
        doc.delete_asset("mesh");
        h.save_to(&mut doc)?;
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join("study.flc");
        doc.save(&path)?;
        let reopened = Document::open(&path, Limits::default())?;
        assert_eq!(History::load_from(&reopened)?, h);
        let mut retained = Vec::new();
        reopened.read_retained_asset(&h.simulations()[&sim].assets()["mesh"], &mut retained)?;
        assert_eq!(retained, b"mesh bytes");
        assert_eq!(reopened.retained_bytes(), 10);
        h.replace_geometry(v)?;
        assert!(h.scenarios()[&v].needs_geometry_review);
        assert!(!h.simulations()[&sim].configuration().needs_geometry_review);
        Ok(())
    }
}
