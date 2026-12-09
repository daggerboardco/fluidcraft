//! Isothermal Newtonian material evaluation; no thermal or multiphase solver.
use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    pub temperature_k: f64,
    pub density_kg_m3: f64,
    pub dynamic_viscosity_pa_s: f64,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub schema_version: u32,
    pub id: String,
    pub composition: String,
    pub source: String,
    pub redistribution: String,
    /// The primary literature behind each property (docs/materials); a
    /// Default fluid cites at least one for density and one for viscosity.
    /// Absent in user definitions and in Local copies saved before it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<Source>,
    pub phase: String,
    pub pressure_pa: f64,
    pub single_phase_min_k: f64,
    pub single_phase_max_k: f64,
    pub samples: Vec<Sample>,
}

/// One upstream source of a material property: the publication its value
/// comes from, as the Default library records it for each fluid and solid.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    /// The property it gives: "density", "dynamic_viscosity",
    /// "thermal_conductivity" or "specific_heat".
    pub property: String,
    /// Its key: a BibTeX key of CoolProp's library for fluids, the source
    /// letter of docs/materials/default-solids.md for solids.
    pub key: String,
    /// Short form, "Wagner and Pruß (2002)".
    pub short: String,
    /// The full citation, as plain text.
    pub citation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doi: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// How the value relates to the source ("G-10 data"), where it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The terms the value is used under, where the library records them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub licence: Option<String>,
}

impl Source {
    /// Every text field, for length checks.
    pub fn texts(&self) -> impl Iterator<Item = &str> {
        [&self.property, &self.key, &self.short, &self.citation]
            .into_iter()
            .map(String::as_str)
            .chain(
                [&self.doi, &self.url, &self.note, &self.licence]
                    .into_iter()
                    .flatten()
                    .map(String::as_str),
            )
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Overrides {
    pub density_kg_m3: Option<f64>,
    pub dynamic_viscosity_pa_s: Option<f64>,
    pub reason: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Snapshot {
    pub schema_version: u32,
    pub model: String,
    pub interpolation: String,
    pub definition: Definition,
    /// The temperature the properties were taken at.
    pub temperature_k: f64,
    /// The Scenario's Environment temperature, when the properties were
    /// taken at the nearest end of the data because it lies outside
    /// ([`Definition::evaluate_clamped`]); absent when they were taken at
    /// `temperature_k` itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment_temperature_k: Option<f64>,
    pub density_kg_m3: f64,
    pub dynamic_viscosity_pa_s: f64,
    pub kinematic_viscosity_m2_s: f64,
    pub overrides: Option<Overrides>,
}

fn positive(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

impl Definition {
    /// Check the definition itself: identity, provenance, phase and a
    /// strictly increasing table of at least two positive samples inside
    /// the single-phase envelope.
    pub fn validate(&self) -> Result<()> {
        ensure!(self.schema_version == 1, "unsupported material schema");
        for s in [
            &self.id,
            &self.composition,
            &self.source,
            &self.redistribution,
        ] {
            ensure!(
                !s.trim().is_empty(),
                "material identity and provenance are required"
            );
        }
        ensure!(
            matches!(self.phase.as_str(), "liquid" | "gas"),
            "only single-phase liquid or gas definitions are supported"
        );
        ensure!(positive(self.pressure_pa), "invalid reference pressure");
        ensure!(
            positive(self.single_phase_min_k)
                && positive(self.single_phase_max_k)
                && self.single_phase_min_k < self.single_phase_max_k,
            "invalid phase interval"
        );
        ensure!(
            self.samples.len() >= 2,
            "at least two material samples required"
        );
        for (i, s) in self.samples.iter().enumerate() {
            ensure!(
                positive(s.temperature_k)
                    && positive(s.density_kg_m3)
                    && positive(s.dynamic_viscosity_pa_s),
                "invalid material sample"
            );
            ensure!(
                s.temperature_k > self.single_phase_min_k && s.temperature_k < self.single_phase_max_k,
                "sample outside the supported single-phase envelope (phase crossing or unsupported temperature)"
            );
            if i > 0 {
                ensure!(
                    s.temperature_k > self.samples[i - 1].temperature_k,
                    "sample temperatures must strictly increase"
                );
            }
        }
        Ok(())
    }

    /// The temperatures the data covers: its first and last sample.
    pub fn data_range_k(&self) -> Option<(f64, f64)> {
        Some((
            self.samples.first()?.temperature_k,
            self.samples.last()?.temperature_k,
        ))
    }

    /// Properties at `temperature_k`, which must lie inside the data and the
    /// single-phase envelope: never extrapolated (the CLI's evaluation).
    pub fn evaluate(&self, temperature_k: f64, overrides: Option<Overrides>) -> Result<Snapshot> {
        self.validate()?;
        ensure!(positive(temperature_k), "invalid operating temperature");
        ensure!(
            temperature_k > self.single_phase_min_k && temperature_k < self.single_phase_max_k,
            "operating temperature outside the supported single-phase envelope (phase crossing or unsupported temperature)"
        );
        let first = &self.samples[0];
        let last = &self.samples[self.samples.len() - 1];
        ensure!(
            temperature_k >= first.temperature_k && temperature_k <= last.temperature_k,
            "temperature outside tabulated range; extrapolation is prohibited"
        );
        self.interpolate(temperature_k, overrides)
    }

    /// Properties at the Scenario's Environment temperature: outside the
    /// data they are taken at its nearest end (CONTEXT.md, **Environment**;
    /// docs/adr/0009), never extrapolated. The snapshot records both the
    /// Environment temperature and the temperature used.
    pub fn evaluate_clamped(&self, environment_k: f64) -> Result<Snapshot> {
        self.validate()?;
        ensure!(environment_k.is_finite(), "invalid Environment temperature");
        let (low, high) = self.data_range_k().expect("validated samples");
        let used = environment_k.clamp(low, high);
        let mut snapshot = self.interpolate(used, None)?;
        if used != environment_k {
            snapshot.interpolation =
                "piecewise-linear; outside the data, the nearest end of the data".into();
            snapshot.environment_temperature_k = Some(environment_k);
        }
        Ok(snapshot)
    }

    fn interpolate(&self, temperature_k: f64, overrides: Option<Overrides>) -> Result<Snapshot> {
        let pair = self
            .samples
            .windows(2)
            .find(|p| temperature_k >= p[0].temperature_k && temperature_k <= p[1].temperature_k)
            .ok_or_else(|| anyhow::anyhow!("temperature outside tabulated range"))?;
        let fraction = (temperature_k - pair[0].temperature_k)
            / (pair[1].temperature_k - pair[0].temperature_k);
        let mut rho =
            pair[0].density_kg_m3 + fraction * (pair[1].density_kg_m3 - pair[0].density_kg_m3);
        let mut mu = pair[0].dynamic_viscosity_pa_s
            + fraction * (pair[1].dynamic_viscosity_pa_s - pair[0].dynamic_viscosity_pa_s);
        if let Some(o) = &overrides {
            ensure!(
                !o.reason.trim().is_empty(),
                "override requires provenance/reason"
            );
            ensure!(
                o.density_kg_m3.is_some() || o.dynamic_viscosity_pa_s.is_some(),
                "empty override"
            );
            if let Some(v) = o.density_kg_m3 {
                ensure!(positive(v), "invalid density override");
                rho = v;
            }
            if let Some(v) = o.dynamic_viscosity_pa_s {
                ensure!(positive(v), "invalid viscosity override");
                mu = v;
            }
        }
        let nu = mu / rho;
        ensure!(
            positive(rho) && positive(mu) && positive(nu),
            "invalid evaluated properties"
        );
        Ok(Snapshot {
            schema_version: 1,
            model: "isothermal-Newtonian".into(),
            interpolation: "piecewise-linear; no extrapolation".into(),
            definition: self.clone(),
            temperature_k,
            environment_temperature_k: None,
            density_kg_m3: rho,
            dynamic_viscosity_pa_s: mu,
            kinematic_viscosity_m2_s: nu,
            overrides,
        })
    }
}

/// Persist a self-contained definition and the exact properties consumed by OpenFOAM.
/// Existing cases are not refreshed when external library definitions change.
pub fn write_case(case: &std::path::Path, snapshot: &Snapshot) -> Result<()> {
    for (path, text) in case_files(snapshot)? {
        let path = case.join(path);
        std::fs::write(&path, text)?;
        crate::run_log::wrote(&path);
    }
    Ok(())
}

/// The case files a material snapshot writes: the transport properties
/// OpenFOAM reads and the self-contained snapshot, by case-relative path.
pub fn case_files(snapshot: &Snapshot) -> Result<[(&'static str, String); 2]> {
    let dictionary = format!(
        "FoamFile\n{{\n version 2.0;\n format ascii;\n class dictionary;\n object transportProperties;\n}}\ntransportModel Newtonian;\nviscosityModel constant;\nrho {:.17e};\nmu {:.17e};\nnu {:.17e};\n",
        snapshot.density_kg_m3, snapshot.dynamic_viscosity_pa_s, snapshot.kinematic_viscosity_m2_s
    );
    Ok([
        ("constant/transportProperties", dictionary),
        (
            "fluidcraft-material.json",
            String::from_utf8(serde_json::to_vec_pretty(snapshot)?)?,
        ),
    ])
}

/// A fluid of the Default library by id (see [`crate::default_fluids`]).
pub fn builtin(name: &str) -> Result<Definition> {
    let Some(data) = crate::default_fluids::table(name) else {
        anyhow::bail!("unknown fluid; available: {}", crate::default_fluids::ids());
    };
    Ok(serde_json::from_str(data)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Definition {
        Definition {
            schema_version: 1,
            id: "synthetic-test".into(),
            composition: "test".into(),
            source: "synthetic, not a physical fluid".into(),
            redistribution: "CC0".into(),
            sources: Vec::new(),
            phase: "liquid".into(),
            pressure_pa: 101325.0,
            single_phase_min_k: 270.0,
            single_phase_max_k: 400.0,
            samples: vec![
                Sample {
                    temperature_k: 280.0,
                    density_kg_m3: 1000.0,
                    dynamic_viscosity_pa_s: 0.002,
                },
                Sample {
                    temperature_k: 320.0,
                    density_kg_m3: 900.0,
                    dynamic_viscosity_pa_s: 0.001,
                },
            ],
        }
    }
    #[test]
    fn interpolation_and_units() {
        let s = fixture().evaluate(300.0, None).unwrap();
        assert_eq!(s.density_kg_m3, 950.0);
        assert_eq!(s.dynamic_viscosity_pa_s, 0.0015);
        assert_eq!(s.kinematic_viscosity_m2_s, 0.0015 / 950.0);
    }
    #[test]
    fn bounds_and_phase() {
        for t in [269.0, 279.0, 321.0, 400.0, f64::NAN] {
            assert!(fixture().evaluate(t, None).is_err());
        }
        for t in [280.0, 320.0] {
            assert!(fixture().evaluate(t, None).is_ok());
        }
    }
    #[test]
    fn snapshot_retains_definition_and_override() {
        let d = fixture();
        let s = d
            .evaluate(
                300.0,
                Some(Overrides {
                    density_kg_m3: Some(800.0),
                    dynamic_viscosity_pa_s: None,
                    reason: "measured sample".into(),
                }),
            )
            .unwrap();
        assert_eq!(s.definition.samples[0].density_kg_m3, 1000.0);
        assert_eq!(s.density_kg_m3, 800.0);
        assert!(serde_json::to_string(&s)
            .unwrap()
            .contains("measured sample"));
    }
    #[test]
    fn outside_the_data_the_nearest_end_is_used_and_both_temperatures_recorded() {
        let d = fixture();
        // Inside the data: the same values as the strict evaluation.
        let inside = d.evaluate_clamped(300.0).unwrap();
        assert_eq!(inside.density_kg_m3, 950.0);
        assert_eq!(inside.temperature_k, 300.0);
        assert_eq!(inside.environment_temperature_k, None);
        // Above and below: the end sample's values, never extrapolated,
        // even outside the single-phase envelope.
        for (environment, end, rho) in [
            (360.0, 320.0, 900.0),
            (500.0, 320.0, 900.0),
            (200.0, 280.0, 1000.0),
        ] {
            let s = d.evaluate_clamped(environment).unwrap();
            assert_eq!(s.temperature_k, end, "{environment}");
            assert_eq!(s.environment_temperature_k, Some(environment));
            assert_eq!(s.density_kg_m3, rho);
            assert!(s.interpolation.contains("nearest end"));
            let text = serde_json::to_string(&s).unwrap();
            assert!(text.contains("environment_temperature_k"), "{text}");
        }
        // The strict evaluation still refuses those temperatures.
        assert!(d.evaluate(360.0, None).is_err());
        assert!(d.evaluate_clamped(f64::NAN).is_err());
        assert_eq!(d.data_range_k(), Some((280.0, 320.0)));
        // A strict snapshot has no Environment field, as before.
        let strict = serde_json::to_string(&d.evaluate(300.0, None).unwrap()).unwrap();
        assert!(!strict.contains("environment_temperature_k"));
    }
    #[test]
    fn rejects_unsorted_table() {
        let mut d = fixture();
        d.samples.reverse();
        assert!(d.evaluate(300.0, None).is_err());
    }
}
