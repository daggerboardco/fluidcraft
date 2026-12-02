//! Outlet pressure: entered and saved as a static gage pressure in Pa
//! (relative to the Scenario's **Environment** pressure, CONTEXT.md), written
//! to the case's `0/p` as the kinematic pressure p/ρ (m²/s²) the
//! incompressible OpenFOAM solvers use (#171).
//!
//! ρ is the Scenario fluid's density from its Local copy evaluated at the
//! Environment ([`crate::materials::Definition::evaluate_clamped`]): the same
//! snapshot the case's `constant/transportProperties` and
//! `fluidcraft-material.json` hold. A pressure in Pa stays as entered when
//! the fluid changes; the kinematic value written to the case follows the
//! new density.
//!
//! Older saved forms held the kinematic value itself (`outlet_pressure` in
//! the setup, `pressure` in a pressure-outlet boundary). They are read only
//! here, converted once to Pa with the density of the fluid they were
//! written for, and never written again.
use anyhow::{ensure, Context, Result};
use serde_json::Value;
use std::path::Path;

/// The density of the default transport properties a case gets when no
/// fluid is chosen (`crate::of`'s default `constant/transportProperties`),
/// in kg/m³: what the command line converts with when it has no fluid.
pub const DEFAULT_PROPERTIES_DENSITY: f64 = 1.225;

/// Largest `fluidcraft-material.json` read for its density, in bytes.
const MAX_SNAPSHOT_BYTES: u64 = 16 * 1024 * 1024;

/// The kinematic pressure (m²/s²) of a static gage pressure in Pa:
/// p_gage / ρ. The one conversion the case writers use (`0/p`).
pub fn kinematic(p_gage_pa: f64, density_kg_m3: f64) -> f64 {
    p_gage_pa / density_kg_m3
}

/// The static gage pressure in Pa of a kinematic pressure (m²/s²): p × ρ.
/// Used for older saved values and for results.
pub fn static_pa(kinematic_m2_s2: f64, density_kg_m3: f64) -> f64 {
    kinematic_m2_s2 * density_kg_m3
}

/// The kinematic value written to `0/p` for an outlet at `p_gage_pa`, with
/// the fluid's density. Without a fluid only 0 Pa can be written (it is 0
/// whatever the density); any other pressure is refused, so a case is never
/// written with a density it does not have.
pub fn written(p_gage_pa: f64, density_kg_m3: Option<f64>) -> Result<f64> {
    ensure!(
        p_gage_pa.is_finite(),
        "The outlet pressure must be a finite number of pascals"
    );
    match density_kg_m3 {
        Some(rho) => {
            ensure!(
                rho.is_finite() && rho > 0.0,
                "The fluid's density must be above 0"
            );
            Ok(kinematic(p_gage_pa, rho))
        }
        None if p_gage_pa == 0.0 => Ok(0.0),
        None => anyhow::bail!(
            "Assign a fluid in Materials first: the outlet pressure in Pa is written with the fluid's density."
        ),
    }
}

/// Convert an older pressure-outlet boundary (`{"type":"pressure_outlet",
/// "pressure": <m²/s²>}`) to Pa in place. Returns whether it changed.
fn migrate_boundary(boundary: &mut Value, density_kg_m3: f64) -> bool {
    let Some(object) = boundary.as_object_mut() else {
        return false;
    };
    if object.get("type").and_then(Value::as_str) != Some("pressure_outlet")
        || object.contains_key("pressure_pa")
    {
        return false;
    }
    let Some(old) = object.get("pressure").and_then(Value::as_f64) else {
        return false;
    };
    object.remove("pressure");
    object.insert(
        "pressure_pa".into(),
        serde_json::json!(static_pa(old, density_kg_m3)),
    );
    true
}

/// Convert the older kinematic pressures of an internal-flow setup (the
/// JSON of [`crate::internal_flow::InternalFlow`]) to Pa in place, with the
/// density of the fluid it was written for. A value already in Pa is kept.
/// Returns whether anything changed.
pub fn migrate_internal_flow(flow: &mut Value, density_kg_m3: f64) -> bool {
    let mut changed = false;
    if let Some(boundaries) = flow.get_mut("boundaries").and_then(Value::as_object_mut) {
        for boundary in boundaries.values_mut() {
            changed |= migrate_boundary(boundary, density_kg_m3);
        }
    }
    changed
}

/// Convert the older kinematic pressures of a domain setup (the JSON of
/// [`crate::domain::Setup`]: a document's `domain_setup`, a case's
/// `fluidcraft-domain.json`, the command line's `--domain`) to Pa in place,
/// with the density of the fluid it was written for: `outlet_pressure`
/// (m²/s²) becomes `outlet_pressure_pa`, and so do the internal flow's
/// outlets. A value already in Pa is kept. Returns whether anything changed.
///
/// An older `outlet_pressure` that is not a number, or one given next to
/// `outlet_pressure_pa`, is refused and the setup left as it was: dropping
/// it would silently turn the outlet into 0 Pa or lose the older value.
pub fn migrate_setup(setup: &mut Value, density_kg_m3: f64) -> Result<bool> {
    let mut changed = false;
    if let Some(object) = setup.as_object_mut() {
        if let Some(old) = object.get("outlet_pressure") {
            ensure!(
                !object.contains_key("outlet_pressure_pa"),
                "The setup gives both an older outlet pressure (outlet_pressure, m²/s²) and one in Pa (outlet_pressure_pa): keep only one"
            );
            let old = old.as_f64().context(
                "The setup's older outlet pressure (outlet_pressure, m²/s²) is not a number",
            )?;
            object.remove("outlet_pressure");
            object.insert(
                "outlet_pressure_pa".into(),
                serde_json::json!(static_pa(old, density_kg_m3)),
            );
            changed = true;
        }
    }
    if let Some(flow) = setup.get_mut("internal").filter(|f| f.is_object()) {
        changed |= migrate_internal_flow(flow, density_kg_m3);
    }
    Ok(changed)
}

/// The density an older document's outlet pressures were meant for: its
/// Scenario fluid from its Local copy, evaluated at its Environment
/// (outside the data, at the nearest end), as its case was written with.
/// A setup with materials but no Scenario fluid had its case written with
/// the default transport properties, so it converts with
/// [`DEFAULT_PROPERTIES_DENSITY`], as the command line does without a
/// fluid. A setup saved before materials has a `fluid` and a
/// `temperature`; one with neither has the default fluid of those
/// documents, water (at its temperature, else 20 °C).
pub fn document_density(setup: &Value) -> f64 {
    use crate::material_library::{StudyMaterials, DEFAULT_TEMPERATURE_K};
    if setup.get("materials").is_some() {
        let materials = StudyMaterials::from_value(&setup["materials"]);
        let temperature_k = materials.environment.temperature_k;
        return materials
            .scenario_fluid()
            .and_then(|m| m.fluid_at(temperature_k))
            .and_then(Result::ok)
            .map_or(DEFAULT_PROPERTIES_DENSITY, |s| s.density_kg_m3);
    }
    let fluid = setup["fluid"].as_str();
    let temperature_k = setup["temperature"]
        .as_f64()
        .filter(|t| t.is_finite() && *t > 0.0)
        .unwrap_or(DEFAULT_TEMPERATURE_K);
    let water = || crate::materials::builtin("water").expect("built-in water");
    let definition = fluid
        .and_then(|id| crate::materials::builtin(id).ok())
        .unwrap_or_else(water);
    definition
        .evaluate_clamped(temperature_k)
        .or_else(|_| water().evaluate_clamped(DEFAULT_TEMPERATURE_K))
        .map(|s| s.density_kg_m3)
        .expect("built-in water evaluates at 20 °C")
}

/// Convert the older kinematic outlet pressures of a document's setup (its
/// `domain_setup`) to Pa in place, with [`document_density`]. Returns
/// whether anything changed; a setup already in Pa is left as it is.
pub fn migrate_document_setup(setup: &mut Value) -> Result<bool> {
    let older = |domain: &Value| {
        domain.get("outlet_pressure").is_some()
            || domain["internal"]["boundaries"]
                .as_object()
                .is_some_and(|b| b.values().any(|b| b.get("pressure").is_some()))
    };
    if !setup.get("domain_setup").is_some_and(older) {
        return Ok(false);
    }
    let density = document_density(setup);
    migrate_setup(&mut setup["domain_setup"], density)
}

/// The gravity (m/s²) a case was solved with (docs/adr/0017), from its
/// `fluidcraft-domain.json`; `None` for a case without gravity, without
/// that file, or for External flow.
pub fn case_gravity(case: &Path) -> Result<Option<[f64; 3]>> {
    let path = case.join("fluidcraft-domain.json");
    let metadata = match std::fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).context("reading the case's setup"),
    };
    ensure!(
        metadata.is_file() && metadata.len() <= MAX_SNAPSHOT_BYTES,
        "The case's fluidcraft-domain.json is not a small regular file"
    );
    let text = std::fs::read(&path).context("reading the case's setup")?;
    let value: Value = serde_json::from_slice(&text).context("reading the case's setup")?;
    let Some(g) = value["internal"]["gravity"].as_array() else {
        return Ok(None);
    };
    let g: Vec<f64> = g.iter().filter_map(Value::as_f64).collect();
    ensure!(
        g.len() == 3 && g.iter().all(|c| c.is_finite()),
        "The case's gravity must be three numbers"
    );
    Ok(Some([g[0], g[1], g[2]]))
}

/// The density in a case's `fluidcraft-material.json` (the snapshot its
/// transport properties were written from), or `None` when the case has
/// none (it has the default transport properties). A link or an over-long
/// file is refused.
pub fn case_density(case: &Path) -> Result<Option<f64>> {
    let path = case.join("fluidcraft-material.json");
    let metadata = match std::fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).context("reading the case's material"),
    };
    ensure!(
        metadata.is_file(),
        "The case's fluidcraft-material.json is not a regular file"
    );
    ensure!(
        metadata.len() <= MAX_SNAPSHOT_BYTES,
        "The case's fluidcraft-material.json is too large"
    );
    let text = std::fs::read(&path).context("reading the case's material")?;
    let value: Value = serde_json::from_slice(&text).context("reading the case's material")?;
    let rho = value["density_kg_m3"]
        .as_f64()
        .context("The case's material has no density")?;
    ensure!(
        rho.is_finite() && rho > 0.0,
        "The case's material density must be above 0"
    );
    Ok(Some(rho))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn water_20c() -> f64 {
        crate::materials::builtin("water")
            .unwrap()
            .evaluate_clamped(293.15)
            .unwrap()
            .density_kg_m3
    }

    #[test]
    fn kinematic_and_static_pressure_are_each_others_inverse() {
        assert_eq!(kinematic(998.2, 998.2), 1.0);
        assert_eq!(static_pa(2.0, 1000.0), 2000.0);
        assert_eq!(kinematic(-50.0, 1.25), -40.0);
        let rho = water_20c();
        assert!((rho - 998.2).abs() < 0.1, "{rho}");
        let back = kinematic(static_pa(2.0, rho), rho);
        assert!((back - 2.0).abs() <= 2.0 * 1e-12, "{back}");
    }

    #[test]
    fn a_pressure_is_written_with_the_density_and_zero_needs_none() {
        assert_eq!(written(1000.0, Some(1000.0)).unwrap(), 1.0);
        assert_eq!(written(0.0, None).unwrap(), 0.0);
        let error = written(10.0, None).unwrap_err().to_string();
        assert!(error.contains("Assign a fluid in Materials"), "{error}");
        assert!(written(f64::NAN, Some(1.0)).is_err());
        assert!(written(1.0, Some(0.0)).is_err());
        assert!(written(1.0, Some(f64::INFINITY)).is_err());
    }

    #[test]
    fn older_kinematic_values_become_pascals_once() {
        let rho = water_20c();
        let mut setup = serde_json::json!({
            "cell_size": 0.1,
            "outlet_pressure": 2.0,
            "internal": {
                "boundaries": {
                    "inlet": {"type": "velocity_inlet", "speed": 0.1},
                    "out": {"type": "pressure_outlet", "pressure": 2.0},
                    "new": {"type": "pressure_outlet", "pressure_pa": 5.0},
                    "wall": {"type": "wall"}
                }
            }
        });
        assert!(migrate_setup(&mut setup, rho).unwrap());
        assert_eq!(setup["outlet_pressure_pa"], serde_json::json!(2.0 * rho));
        assert!(setup.get("outlet_pressure").is_none());
        let out = &setup["internal"]["boundaries"]["out"];
        assert_eq!(out["pressure_pa"], serde_json::json!(2.0 * rho));
        assert!(out.get("pressure").is_none());
        // Already in Pa: kept as it is.
        assert_eq!(
            setup["internal"]["boundaries"]["new"]["pressure_pa"],
            serde_json::json!(5.0)
        );
        // A second pass changes nothing.
        let once = setup.clone();
        assert!(!migrate_setup(&mut setup, rho).unwrap());
        assert_eq!(setup, once);
        // External flow saves `internal` as null.
        let mut external = serde_json::json!({"outlet_pressure": 1.0, "internal": null});
        assert!(migrate_setup(&mut external, 2.0).unwrap());
        assert_eq!(external["outlet_pressure_pa"], serde_json::json!(2.0));
    }

    /// An older outlet pressure that is not a number, or one given next to
    /// a pressure in Pa, is refused rather than dropped: the outlet would
    /// otherwise silently become 0 Pa, or lose the older value.
    #[test]
    fn an_unreadable_or_doubled_older_pressure_is_refused() {
        for old in [
            serde_json::json!("2"),
            serde_json::json!(null),
            serde_json::json!({"value": 2.0}),
        ] {
            let mut setup = serde_json::json!({"outlet_pressure": old});
            let before = setup.clone();
            let error = migrate_setup(&mut setup, 1000.0).unwrap_err().to_string();
            assert!(error.contains("outlet pressure"), "{error}");
            assert_eq!(setup, before, "left as it was");
        }
        let mut both = serde_json::json!({"outlet_pressure": 2.0, "outlet_pressure_pa": 5.0});
        let before = both.clone();
        let error = migrate_setup(&mut both, 1000.0).unwrap_err().to_string();
        assert!(error.contains("both"), "{error}");
        assert_eq!(both, before);
        // A document with either is refused the same way.
        let mut document = serde_json::json!({"domain_setup": {"outlet_pressure": "x"}});
        assert!(migrate_document_setup(&mut document).is_err());
    }

    /// The density an older document converts with: its Scenario fluid at
    /// its Environment, or the default transport properties' density when
    /// it has none; before materials, its `fluid` at its `temperature`, or
    /// water.
    #[test]
    fn an_older_document_converts_with_its_own_fluid() {
        let at = |id: &str, t: f64| {
            crate::materials::builtin(id)
                .unwrap()
                .evaluate_clamped(t)
                .unwrap()
                .density_kg_m3
        };
        let mut materials = crate::material_library::StudyMaterials::at(313.15);
        let air = crate::material_library::lookup("default/fluid/dry_air").unwrap();
        materials.assign(&["flow_box".into()], &air);
        let with = serde_json::json!({"materials": materials.value()});
        assert_eq!(document_density(&with), at("dry_air", 313.15));
        let unassigned = serde_json::json!({
            "materials": crate::material_library::StudyMaterials::at(303.15).value()
        });
        // With materials but no Scenario fluid, the case was written with
        // the default transport properties: the command line's density.
        assert_eq!(document_density(&unassigned), DEFAULT_PROPERTIES_DENSITY);
        let legacy = serde_json::json!({"fluid": "liquid_sodium", "temperature": 500.0});
        assert_eq!(document_density(&legacy), at("liquid_sodium", 500.0));
        assert_eq!(
            document_density(&serde_json::json!({})),
            at("water", 293.15)
        );
        // The domain setup is converted once, with that density.
        let mut setup = serde_json::json!({
            "fluid": "water", "temperature": 293.15,
            "domain_setup": {"outlet_pressure": 2.0}
        });
        assert!(migrate_document_setup(&mut setup).unwrap());
        assert_eq!(
            setup["domain_setup"]["outlet_pressure_pa"],
            serde_json::json!(2.0 * at("water", 293.15))
        );
        assert!(!migrate_document_setup(&mut setup).unwrap());
    }

    #[test]
    fn a_cases_density_is_its_material_snapshots_and_a_link_is_refused() {
        let dir = std::env::temp_dir().join(format!("pressure-case-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("constant")).unwrap();
        // No material: no density (the default transport properties).
        assert_eq!(case_density(&dir).unwrap(), None);
        let snapshot = crate::materials::builtin("water")
            .unwrap()
            .evaluate_clamped(293.15)
            .unwrap();
        crate::materials::write_case(&dir, &snapshot).unwrap();
        assert_eq!(case_density(&dir).unwrap(), Some(snapshot.density_kg_m3));
        // A link in place of the snapshot is refused.
        std::fs::remove_file(dir.join("fluidcraft-material.json")).unwrap();
        std::fs::write(dir.join("other.json"), "{}").unwrap();
        std::os::unix::fs::symlink(dir.join("other.json"), dir.join("fluidcraft-material.json"))
            .unwrap();
        assert!(case_density(&dir).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[cfg(test)]
mod gravity_tests {
    use super::*;

    /// The case's gravity comes from its setup file; none without one.
    #[test]
    fn a_case_says_the_gravity_it_was_solved_with() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(case_gravity(dir.path()).unwrap(), None);
        let setup = dir.path().join("fluidcraft-domain.json");
        std::fs::write(&setup, r#"{"internal":{"cell_size":0.001}}"#).unwrap();
        assert_eq!(case_gravity(dir.path()).unwrap(), None);
        std::fs::write(
            &setup,
            r#"{"internal":{"cell_size":0.001,"gravity":[0,0,-9.80665]}}"#,
        )
        .unwrap();
        assert_eq!(case_gravity(dir.path()).unwrap(), Some([0., 0., -9.80665]));
        std::fs::write(&setup, r#"{"internal":{"gravity":[0,"x",1]}}"#).unwrap();
        assert!(case_gravity(dir.path()).is_err());
    }
}
