//! Initial conditions (#151, CONTEXT.md **Initial condition**): the
//! starting velocity and pressure of the fluid before the solver runs.
//! The default is fluid at rest at 0 Pa; a set value is written as the
//! `internalField` of the case's `0/U` and `0/p`. The pressure is a static
//! gage pressure in Pa, relative to the Environment pressure, written as
//! p/ρ like the outlet pressure ([`crate::pressure::written`]).
use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};

/// The starting values of one fluid body.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Initial {
    /// Velocity in m/s; at rest by default.
    #[serde(default)]
    pub velocity: [f64; 3],
    /// Static gage pressure in Pa, relative to the Environment pressure.
    #[serde(default)]
    pub pressure_pa: f64,
}

impl Initial {
    /// Fluid at rest at 0 Pa.
    pub const AT_REST: Self = Self {
        velocity: [0.0; 3],
        pressure_pa: 0.0,
    };

    /// Every value is a finite number.
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.velocity.iter().all(|v| v.is_finite()),
            "The initial velocity must be finite numbers of metres per second"
        );
        ensure!(
            self.pressure_pa.is_finite(),
            "The initial pressure must be a finite number of pascals"
        );
        Ok(())
    }

    /// How many of its quantities differ from the default (velocity,
    /// pressure): what the Initial conditions branch counts.
    pub fn set_count(&self) -> usize {
        usize::from(self.velocity != [0.0; 3]) + usize::from(self.pressure_pa != 0.0)
    }
}

/// What the case writers need to write `0/U` and `0/p`: the fluid's density
/// (pressures are entered in Pa and written as p/ρ) and the initial
/// conditions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldInputs {
    /// The Scenario fluid's density in kg/m³; `None` with no fluid, when
    /// only 0 Pa pressures can be written.
    pub density_kg_m3: Option<f64>,
    pub initial: Initial,
    /// The Environment's absolute pressure in Pa, that gage pressures are
    /// relative to: an absolute boundary pressure is written less it
    /// (#150).
    pub environment_pressure_pa: f64,
}

impl Default for FieldInputs {
    fn default() -> Self {
        Self {
            density_kg_m3: None,
            initial: Initial::default(),
            environment_pressure_pa: crate::material_library::DEFAULT_PRESSURE_PA,
        }
    }
}

impl FieldInputs {
    /// A fluid of `density_kg_m3`, starting at rest.
    pub fn with_density(density_kg_m3: f64) -> Self {
        Self {
            density_kg_m3: Some(density_kg_m3),
            ..Self::default()
        }
    }

    /// `0/U` and `0/p` with the initial conditions as their
    /// `internalField`: each field text must have exactly one.
    pub fn apply(&self, u: &str, p: &str) -> Result<(String, String)> {
        self.initial.validate()?;
        let [x, y, z] = self.initial.velocity;
        ensure!(
            self.initial.pressure_pa == 0.0 || self.density_kg_m3.is_some(),
            "Assign a fluid in Materials first: the initial pressure in Pa is written with the fluid's density."
        );
        let pressure = crate::pressure::written(self.initial.pressure_pa, self.density_kg_m3)?;
        Ok((
            internal_field(u, &format!("({x} {y} {z})"))?,
            internal_field(p, &pressure.to_string())?,
        ))
    }
}

/// `text` with its one `internalField` line replaced by a uniform `value`.
fn internal_field(text: &str, value: &str) -> Result<String> {
    let is_field = |line: &str| {
        line.trim_start()
            .strip_prefix("internalField")
            .is_some_and(|rest| rest.starts_with(char::is_whitespace))
    };
    let count = text.lines().filter(|l| is_field(l)).count();
    ensure!(
        count == 1,
        "a field file has {count} internalField entries; expected one"
    );
    let mut out = String::with_capacity(text.len() + value.len());
    for line in text.split_inclusive('\n') {
        if is_field(line) {
            out.push_str(&format!("internalField uniform {value};"));
            if line.ends_with('\n') {
                out.push('\n');
            }
        } else {
            out.push_str(line);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const U: &str = "FoamFile { object U; }\ndimensions [0 1 -1 0 0 0 0];\ninternalField   uniform (0.1 0 0);\nboundaryField\n{\ninlet { type fixedValue; value uniform (0.1 0 0); }\n}\n";
    const P: &str = "FoamFile { object p; }\ndimensions [0 2 -2 0 0 0 0];\ninternalField uniform 0;\nboundaryField\n{\noutlet { type fixedValue; value uniform 0; }\n}\n";

    #[test]
    fn the_default_starts_the_fluid_at_rest_at_zero_pascals() {
        let (u, p) = FieldInputs::default().apply(U, P).unwrap();
        assert!(u.contains("\ninternalField uniform (0 0 0);\n"), "{u}");
        assert!(p.contains("\ninternalField uniform 0;\n"), "{p}");
        // Boundary values are untouched.
        assert!(u.contains("inlet { type fixedValue; value uniform (0.1 0 0); }"));
        assert_eq!(Initial::default(), Initial::AT_REST);
        assert_eq!(Initial::AT_REST.set_count(), 0);
    }

    #[test]
    fn a_set_velocity_and_pressure_are_written_as_the_internal_field() {
        let inputs = FieldInputs {
            density_kg_m3: Some(1000.0),
            initial: Initial {
                velocity: [0.5, 0.0, -0.25],
                pressure_pa: 2500.0,
            },
            ..FieldInputs::default()
        };
        let (u, p) = inputs.apply(U, P).unwrap();
        assert!(
            u.contains("\ninternalField uniform (0.5 0 -0.25);\n"),
            "{u}"
        );
        // 2500 Pa in a fluid of 1000 kg/m³ is 2.5 m²/s².
        assert!(p.contains("\ninternalField uniform 2.5;\n"), "{p}");
        assert_eq!(inputs.initial.set_count(), 2);
    }

    #[test]
    fn a_pressure_needs_a_fluid_and_values_must_be_finite() {
        let mut inputs = FieldInputs::default();
        inputs.initial.pressure_pa = 10.0;
        let error = inputs.apply(U, P).unwrap_err().to_string();
        assert!(error.contains("Assign a fluid"), "{error}");
        assert!(error.contains("initial pressure"), "{error}");
        inputs.initial.pressure_pa = f64::NAN;
        assert!(inputs.apply(U, P).is_err());
        let mut inputs = FieldInputs::with_density(1.0);
        inputs.initial.velocity[1] = f64::INFINITY;
        assert!(inputs.apply(U, P).is_err());
    }

    #[test]
    fn a_field_without_exactly_one_internal_field_is_refused() {
        let none = "FoamFile {}\nboundaryField {}\n";
        assert!(FieldInputs::default().apply(none, P).is_err());
        let two = format!("{U}internalField uniform 0;\n");
        assert!(FieldInputs::default().apply(&two, P).is_err());
        // `internalFieldX` is not the entry.
        let near = U.replace("boundaryField", "internalFieldX 1;\nboundaryField");
        assert!(FieldInputs::default().apply(&near, P).is_ok());
    }

    #[test]
    fn saved_initial_conditions_refuse_unknown_keys() {
        let ok: Initial = serde_json::from_str(r#"{"velocity":[1,0,0]}"#).unwrap();
        assert_eq!(ok.velocity, [1.0, 0.0, 0.0]);
        assert_eq!(ok.pressure_pa, 0.0);
        assert!(serde_json::from_str::<Initial>(r#"{"temperature":300}"#).is_err());
    }
}
