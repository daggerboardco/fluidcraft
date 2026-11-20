//! Isothermal Newtonian material evaluation; no thermal or multiphase solver.
use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    pub temperature_k: f64,
    pub density_kg_m3: f64,
    pub dynamic_viscosity_pa_s: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub schema_version: u32,
    pub id: String,
    pub composition: String,
    pub source: String,
    pub redistribution: String,
    pub phase: String,
    pub pressure_pa: f64,
    pub single_phase_min_k: f64,
    pub single_phase_max_k: f64,
    pub samples: Vec<Sample>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Overrides {
    pub density_kg_m3: Option<f64>,
    pub dynamic_viscosity_pa_s: Option<f64>,
    pub reason: String,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Snapshot {
    pub schema_version: u32,
    pub model: String,
    pub interpolation: String,
    pub definition: Definition,
    pub temperature_k: f64,
    pub density_kg_m3: f64,
    pub dynamic_viscosity_pa_s: f64,
    pub kinematic_viscosity_m2_s: f64,
    pub overrides: Option<Overrides>,
}

fn positive(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

impl Definition {
    pub fn evaluate(&self, temperature_k: f64, overrides: Option<Overrides>) -> Result<Snapshot> {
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
        let pair = self
            .samples
            .windows(2)
            .find(|p| temperature_k >= p[0].temperature_k && temperature_k <= p[1].temperature_k)
            .unwrap();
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
        std::fs::write(case.join(path), text)?;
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

pub fn builtin(name: &str) -> Result<Definition> {
    let data = match name {
        "water" => include_str!("../data/fluids/water.json"),
        "dry_air" => include_str!("../data/fluids/dry_air.json"),
        "therminol_66" => include_str!("../data/fluids/therminol_66.json"),
        "liquid_sodium" => include_str!("../data/fluids/liquid_sodium.json"),
        _ => anyhow::bail!("unknown fluid; available: water, dry_air, therminol_66, liquid_sodium"),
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
    fn rejects_unsorted_table() {
        let mut d = fixture();
        d.samples.reverse();
        assert!(d.evaluate(300.0, None).is_err());
    }
}
