//! The Scenario's Solve settings (#157): saved in the document's setup as
//! `solve_settings` and taken by `fluidcraft new --solve-settings` until the
//! Solve dialog (#30) gives them their controls (docs/adr/0013). Each
//! setting is saved only when it differs from its default, so a setup
//! without one takes the default (docs/adr/0026).
use serde::{Deserialize, Serialize};

/// The Scenario's Solve settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SolveSettings {
    /// How velocity is carried from cell to cell (CONTEXT.md, **Advection**).
    #[serde(default, skip_serializing_if = "Advection::is_default")]
    pub advection: Advection,
}

/// How the solver carries velocity from cell to cell. Turbulence fields
/// keep their own schemes, whichever is chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Advection {
    /// Upwind: smears vortices and shear layers but rarely diverges.
    FirstOrder,
    /// Linear upwind with the velocity gradient: the default for every
    /// study (docs/adr/0026).
    #[default]
    SecondOrder,
}

impl Advection {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The OpenFOAM convection scheme of velocity, `div(phi,U)`. Every run
    /// Fluidcraft writes is transient (PIMPLE), so second order is never
    /// in its `bounded` form, which is for steady-state runs.
    pub fn velocity_scheme(self) -> &'static str {
        match self {
            Self::FirstOrder => "Gauss upwind",
            Self::SecondOrder => "Gauss linearUpwind grad(U)",
        }
    }
}

impl SolveSettings {
    /// `fv_schemes` (an fvSchemes dictionary with one `div(phi,U)` entry)
    /// with velocity's convection scheme set by [`Self::advection`].
    pub fn fv_schemes(&self, fv_schemes: &str) -> String {
        const KEY: &str = "    div(phi,U)      ";
        // The templates are the app's own: anything but one entry is a bug.
        assert_eq!(
            fv_schemes.matches(KEY).count(),
            1,
            "the fvSchemes template has no single div(phi,U) entry"
        );
        let start = fv_schemes.find(KEY).unwrap() + KEY.len();
        let end = start
            + fv_schemes[start..]
                .find(";\n")
                .expect("an entry ends with ;");
        format!(
            "{}{}{}",
            &fv_schemes[..start],
            self.advection.velocity_scheme(),
            &fv_schemes[end..]
        )
    }
}
