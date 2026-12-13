//! The Scenario's Solve settings (#157): saved in the document's setup as
//! `solve_settings`, set in the Solve dialog (#183, docs/adr/0013) and taken
//! by `fluidcraft new --solve-settings`. Each
//! setting is saved only when it differs from its default, so a setup
//! without one takes the default (docs/adr/0026).
use serde::{Deserialize, Serialize};

/// The Scenario's Solve settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SolveSettings {
    /// How the run advances in time (#48); transient: the default.
    #[serde(default, skip_serializing_if = "RunMode::is_default")]
    pub run_mode: RunMode,
    /// How velocity is carried from cell to cell (CONTEXT.md, **Advection**).
    #[serde(default, skip_serializing_if = "Advection::is_default")]
    pub advection: Advection,
    /// Iterations of a steady run (#48); unset: [`DEFAULT_STEADY_ITERATIONS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iterations: Option<u64>,
    /// The position on the Loose ↔ Tight convergence slider (#48), 0.0 =
    /// Loose to 1.0 = Tight; unset: Loose. Steady runs only: a transient
    /// run keeps its stop-time and step limits as its stop condition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub convergence: Option<f64>,
    /// Transient run control (#160); unset: the generated run control.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_control: Option<crate::run_control::RunControl>,
}

/// How a run advances in time (#48).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum RunMode {
    /// The flow evolves in time: the run stops at its stop time or step cap.
    #[default]
    Transient,
    /// The time derivative is switched off (`ddtSchemes`' `steadyState`):
    /// the run iterates up to its iteration count, stopping early when the
    /// residual controls are met.
    Steady,
}

impl RunMode {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// The iterations a steady run takes when none is set (#48): OpenFOAM's
/// steady tutorials converge within 500–2000 iterations, and the residual
/// controls are the real limiter, ending a converged run sooner.
pub const DEFAULT_STEADY_ITERATIONS: u64 = 1000;

/// The residual controls of a steady run (#48): the initial-residual limits
/// `residualControl` stops the run on, for pressure, velocity and the
/// turbulence fields.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResidualControls {
    /// p's limit.
    pub p: f64,
    /// U's limit.
    pub u: f64,
    /// The turbulence fields' limit (k, omega), interpolated with U's.
    pub turbulence: f64,
}

/// The Loose preset (#48): the tutorials' preliminary values (e.g.
/// pitzDailySteady).
pub const RESIDUAL_LOOSE: ResidualControls = ResidualControls {
    p: 1e-2,
    u: 1e-3,
    turbulence: 1e-3,
};

/// The Tight preset (#48): the tutorials' most common values (U 1e-4).
pub const RESIDUAL_TIGHT: ResidualControls = ResidualControls {
    p: 1e-4,
    u: 1e-4,
    turbulence: 1e-4,
};

/// The residual controls (#48) at slider position `t` (0.0 = Loose, 1.0 =
/// Tight), interpolated in log space between the two presets.
pub fn residual_controls(t: f64) -> ResidualControls {
    let log =
        |loose: f64, tight: f64| 10f64.powf(loose.log10() + t * (tight.log10() - loose.log10()));
    ResidualControls {
        p: log(RESIDUAL_LOOSE.p, RESIDUAL_TIGHT.p),
        u: log(RESIDUAL_LOOSE.u, RESIDUAL_TIGHT.u),
        turbulence: log(RESIDUAL_LOOSE.turbulence, RESIDUAL_TIGHT.turbulence),
    }
}

/// A residual control as OpenFOAM reads it: the presets' powers of ten as
/// "1e-3", values in between with two significant digits ("3.2e-4").
pub fn format_tolerance(t: f64) -> String {
    let mut exp = t.log10().floor() as i32;
    let mut mantissa = t / 10f64.powi(exp);
    if mantissa >= 9.95 {
        // 9.99e-4 reads as 1.0e-3 rather than 10.0e-4.
        exp += 1;
        mantissa /= 10.;
    }
    if (mantissa - 1.0).abs() < 0.05 {
        format!("1e{exp}")
    } else {
        format!("{mantissa:.1}e{exp}")
    }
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

    /// The OpenFOAM convection scheme of velocity, `div(phi,U)`. Steady
    /// runs could use the `bounded` variants, which are written for
    /// steady-state runs; the linear form solves in both modes, so both
    /// modes write it.
    pub fn velocity_scheme(self) -> &'static str {
        match self {
            Self::FirstOrder => "Gauss upwind",
            Self::SecondOrder => "Gauss linearUpwind grad(U)",
        }
    }
}

impl SolveSettings {
    /// Refuse settings a run cannot work with, before anything is written.
    pub fn validate(&self) -> anyhow::Result<()> {
        use anyhow::ensure;
        if let Some(n) = self.iterations {
            ensure!(n >= 1, "Steady run: the iterations must be at least 1");
        }
        if let Some(t) = self.convergence {
            ensure!(
                t.is_finite() && (0.0..=1.0).contains(&t),
                "Convergence: the setting must be between Loose and Tight"
            );
        }
        ensure!(
            !self.is_steady() || self.run_control.is_none(),
            "Steady State runs take iterations, not run control"
        );
        match &self.run_control {
            Some(run) => run.validate(),
            None => Ok(()),
        }
    }

    /// Whether the run is a steady run (#48).
    pub fn is_steady(&self) -> bool {
        self.run_mode == RunMode::Steady
    }

    /// The iterations of a steady run (#48): the set count, or the default.
    pub fn steady_iterations(&self) -> u64 {
        self.iterations.unwrap_or(DEFAULT_STEADY_ITERATIONS)
    }

    /// The position on the Loose ↔ Tight convergence slider (#48): the set
    /// value, or Loose (0.0).
    pub fn convergence_position(&self) -> f64 {
        self.convergence.unwrap_or(0.0)
    }

    /// The residual controls of a steady run (#48) at its slider position.
    pub fn residual_controls(&self) -> ResidualControls {
        residual_controls(self.convergence_position())
    }

    /// `generated` (a controlDict the case writer generates) with the run
    /// control, or unchanged when it is unset. A steady run (#48) takes
    /// the iteration count instead: endTime = iterations, deltaT 1, one
    /// save at the end.
    pub fn control_dict(&self, generated: &str) -> String {
        if self.is_steady() {
            return self.steady_control_dict(generated);
        }
        match &self.run_control {
            Some(run) => run.control_dict(generated),
            None => generated.to_owned(),
        }
    }

    /// `generated` with a steady run's time control (#48): endTime = the
    /// iteration count, deltaT 1, and one save at the end. A steady run is
    /// a run with the time derivative switched off, iterated up to endTime;
    /// the residual controls end it early, and OpenFOAM writes the final
    /// field when they are met (`convergenceControl::endIfConverged`).
    fn steady_control_dict(&self, generated: &str) -> String {
        let iterations = self.steady_iterations();
        let entries = [
            ("startTime", "0".to_owned()),
            ("stopAt", "endTime".to_owned()),
            ("endTime", format!("{iterations}")),
            ("deltaT", "1".to_owned()),
            ("writeControl", "timeStep".to_owned()),
            ("writeInterval", format!("{iterations}")),
            ("purgeWrite", "0".to_owned()),
            ("adjustTimeStep", "no".to_owned()),
        ];
        // The marker mechanism as RunControl::control_dict: a case written
        // again without the settings goes back to the generated one.
        let first = generated.find('\n').expect("a controlDict has lines");
        assert!(generated.starts_with("/*"), "a controlDict opens with /*");
        let mut dict = format!("{}{}", crate::run_control::MARKER, &generated[first..]);
        for (key, value) in entries {
            // Each entry is a line of its own: `key`, spaces, its value.
            let pad = 16usize.saturating_sub(key.len() + 1);
            dict = crate::of::replace_entry(
                &dict,
                &format!("\n{key} "),
                ";\n",
                &format!("{:pad$}{value}", ""),
                key,
            );
        }
        dict
    }

    /// `fv_schemes` (an fvSchemes dictionary with one `div(phi,U)` entry)
    /// with velocity's convection scheme set by [`Self::advection`]. A
    /// steady run (#48) switches the time derivative off: ddtSchemes'
    /// default becomes `steadyState`.
    pub fn fv_schemes(&self, fv_schemes: &str) -> String {
        let mut schemes = crate::of::replace_entry(
            fv_schemes,
            "    div(phi,U)      ",
            ";\n",
            self.advection.velocity_scheme(),
            "div(phi,U)",
        );
        if self.is_steady() {
            schemes = steady_fv_schemes(&schemes);
        }
        schemes
    }

    /// `fv_solution` (an fvSolution dictionary) for this run's mode (#48).
    /// A steady run takes a SIMPLE sub-dict with the residual controls
    /// instead of the transient PIMPLE one; every other entry is kept.
    /// OpenFOAM 14 has no `simpleFoam` binary: steady is an
    /// fvSchemes/fvSolution setting run through the same solver.
    pub fn fv_solution(&self, fv_solution: &str) -> String {
        if !self.is_steady() {
            return fv_solution.to_owned();
        }
        steady_fv_solution(fv_solution, &self.residual_controls())
    }
}

/// `fv_schemes` with the time derivative switched off (#48): ddtSchemes'
/// default becomes `steadyState`, keeping the entry's alignment. Both case
/// families write `default` as ddtSchemes' only entry.
fn steady_fv_schemes(fv_schemes: &str) -> String {
    let mut out = String::with_capacity(fv_schemes.len() + 16);
    let mut in_ddt = false;
    let mut replaced = false;
    for line in fv_schemes.lines() {
        let trimmed = line.trim_start();
        if !replaced {
            if trimmed == "ddtSchemes" {
                in_ddt = true;
            } else if in_ddt {
                if let Some(rest) = trimmed.strip_prefix("default") {
                    if rest.trim_start().strip_suffix(';').is_some() {
                        // Keep the indent and the gap before the value:
                        // only the value changes.
                        let indent = &line[..line.len() - trimmed.len()];
                        let gap = &rest[..rest.len() - rest.trim_start().len()];
                        out.push_str(indent);
                        out.push_str("default");
                        out.push_str(gap);
                        out.push_str("steadyState;\n");
                        replaced = true;
                        continue;
                    }
                }
                if trimmed == "}" || trimmed == "};" {
                    // The block ended without a default entry: leave it.
                    in_ddt = false;
                }
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    assert!(replaced, "fvSchemes has a ddtSchemes default entry");
    out
}

/// `fv_solution` as a steady run's fvSolution (#48): the PIMPLE block
/// becomes SIMPLE with the residual controls, the PIMPLE-only corrector
/// knobs are dropped, and the equations are under-relaxed (SIMPLE without
/// under-relaxation diverges on most meshes; 0.9 is the steady tutorials'
/// value). The pressure reference, if the case has one, is kept.
fn steady_fv_solution(fv_solution: &str, controls: &ResidualControls) -> String {
    // The turbulence fields are only controlled when the case solves them.
    let turbulence = fv_solution.contains("(U|k|omega)");
    let mut out = String::with_capacity(fv_solution.len() + 256);
    let mut in_pimple = false;
    let mut replaced = false;
    for line in fv_solution.lines() {
        let trimmed = line.trim_start();
        if !replaced && trimmed == "PIMPLE" {
            in_pimple = true;
            replaced = true;
            out.push_str("SIMPLE\n{\n");
            out.push_str("    nNonOrthogonalCorrectors 0;\n");
            out.push_str("    residualControl\n");
            out.push_str("    {\n");
            out.push_str(&format!(
                "        p               {};\n",
                format_tolerance(controls.p)
            ));
            out.push_str(&format!(
                "        U               {};\n",
                format_tolerance(controls.u)
            ));
            if turbulence {
                out.push_str(&format!(
                    "        \"(k|omega)\"     {};\n",
                    format_tolerance(controls.turbulence)
                ));
            }
            out.push_str("    }\n");
            continue;
        }
        if in_pimple {
            if trimmed == "{" {
                // The block's opening brace: the SIMPLE header above it.
                continue;
            }
            if trimmed == "}" {
                in_pimple = false;
                out.push_str("}\n");
                continue;
            }
            // PIMPLE-only knobs; everything else (the pressure reference)
            // is kept.
            if trimmed.starts_with("momentumPredictor")
                || trimmed.starts_with("nOuterCorrectors")
                || trimmed.starts_with("nCorrectors")
            {
                continue;
            }
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if trimmed.starts_with("\".*\"") && trimmed.ends_with(';') {
            // Under-relax the equations for SIMPLE, keeping the entry's
            // alignment: the needle and the original spacing before the
            // value stay; only the value changes.
            let needle = "\".*\"";
            let needle_end = line
                .find(needle)
                .map(|i| i + needle.len())
                .expect("the line has it");
            let spacing: String = line[needle_end..]
                .chars()
                .take_while(|c| c.is_whitespace())
                .collect();
            out.push_str(&line[..needle_end]);
            out.push_str(&spacing);
            out.push_str("0.9;\n");
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    assert!(replaced, "fvSolution has a PIMPLE block");
    // The header comment names the algorithm (#48).
    out.replace("fvSolution (PIMPLE)", "fvSolution (SIMPLE)")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The saved form holds a setting only off its default, and reads back
    /// the same; a setup without one takes the default.
    #[test]
    fn a_setting_is_saved_only_off_its_default() {
        let first = SolveSettings {
            advection: Advection::FirstOrder,
            ..Default::default()
        };
        for (settings, saved) in [
            (SolveSettings::default(), serde_json::json!({})),
            (first, serde_json::json!({"advection": "first_order"})),
        ] {
            assert_eq!(serde_json::to_value(settings).unwrap(), saved);
            assert_eq!(
                serde_json::from_value::<SolveSettings>(saved).unwrap(),
                settings
            );
        }
        let second: SolveSettings =
            serde_json::from_value(serde_json::json!({"advection": "second_order"})).unwrap();
        assert_eq!(second.advection, Advection::SecondOrder);
        assert_eq!(SolveSettings::default().advection, Advection::SecondOrder);
    }

    /// The run mode, iterations and convergence (#48): saved off their
    /// defaults and read back; a document without them stays transient.
    #[test]
    fn run_mode_settings_are_saved_off_their_defaults() {
        let steady = SolveSettings {
            run_mode: RunMode::Steady,
            iterations: Some(500),
            convergence: Some(0.5),
            ..Default::default()
        };
        let saved = serde_json::json!({
            "run_mode": "steady",
            "iterations": 500,
            "convergence": 0.5,
        });
        assert_eq!(serde_json::to_value(steady).unwrap(), saved);
        assert_eq!(
            serde_json::from_value::<SolveSettings>(saved).unwrap(),
            steady
        );
        // Unset: the default run, 1000 iterations, Loose convergence.
        let default = SolveSettings::default();
        assert_eq!(default.run_mode, RunMode::Transient);
        assert_eq!(default.steady_iterations(), 1000);
        assert_eq!(default.convergence_position(), 0.0);
    }

    /// The residual controls interpolate in log space between the presets
    /// (#48), and format as OpenFOAM reads them.
    #[test]
    fn residual_controls_interpolate_between_the_presets() {
        let loose = residual_controls(0.0);
        assert_eq!(loose.p, 1e-2);
        assert_eq!(loose.u, 1e-3);
        assert_eq!(loose.turbulence, 1e-3);
        let tight = residual_controls(1.0);
        assert_eq!(tight.p, 1e-4);
        assert_eq!(tight.u, 1e-4);
        assert_eq!(tight.turbulence, 1e-4);
        // Halfway is the geometric mean, in log space.
        let half = residual_controls(0.5);
        assert!((half.p - 1e-3).abs() < 1e-9, "{}", half.p);
        assert!((half.u - (1e-3f64 * 1e-4f64).sqrt()).abs() < 1e-12);
        // The formatting: powers of ten, then two significant digits.
        assert_eq!(format_tolerance(1e-3), "1e-3");
        assert_eq!(format_tolerance(1e-4), "1e-4");
        assert_eq!(format_tolerance(3.162e-4), "3.2e-4");
        assert_eq!(format_tolerance(9.99e-4), "1e-3");
    }

    /// Settings a steady run cannot work with are refused (#48).
    #[test]
    fn steady_settings_are_refused_when_they_cannot_run() {
        let ok = SolveSettings {
            run_mode: RunMode::Steady,
            ..Default::default()
        };
        assert!(ok.validate().is_ok());
        for bad in [
            SolveSettings {
                iterations: Some(0),
                ..ok
            },
            SolveSettings {
                convergence: Some(-0.1),
                ..ok
            },
            SolveSettings {
                convergence: Some(1.5),
                ..ok
            },
            SolveSettings {
                convergence: Some(f64::NAN),
                ..ok
            },
            // Run control belongs to transient runs.
            SolveSettings {
                run_control: Some(crate::run_control::RunControl {
                    time_step: 0.001,
                    stop_time: 1.0,
                    time_steps: None,
                    save_interval: crate::run_control::SaveInterval::Seconds(0.01),
                }),
                ..ok
            },
        ] {
            assert!(bad.validate().is_err(), "{bad:?}");
        }
    }

    /// A steady run's dictionaries (#48): fvSchemes switches the time
    /// derivative off, fvSolution takes SIMPLE with the residual controls,
    /// and controlDict iterates to the iteration count. Transient keeps
    /// Euler, PIMPLE and the generated run control.
    #[test]
    fn steady_runs_write_steady_state_simples_and_residual_controls() {
        // Whitespace-insensitive containment: alignment is the pad
        // formula's, not the test's.
        let has = |text: &str, entry: &str| {
            let norm = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
            norm(text).contains(&norm(entry))
        };
        let steady = SolveSettings {
            run_mode: RunMode::Steady,
            ..Default::default()
        };
        // fvSchemes: ddtSchemes' default becomes steadyState; the rest is
        // kept.
        let transient_schemes = crate::of::external_fv_schemes(&SolveSettings::default());
        let schemes = steady.fv_schemes(&transient_schemes);
        assert!(has(&schemes, "default steadyState;"), "{schemes}");
        assert!(!schemes.contains("Euler"));
        assert!(has(&schemes, "div(phi,U) Gauss linearUpwind grad(U);"));
        // fvSolution: SIMPLE replaces PIMPLE, with the Loose residuals;
        // the PIMPLE-only knobs are gone and the equations are relaxed.
        let solution = steady.fv_solution(crate::of::FV_SOLUTION);
        assert!(has(&solution, "SIMPLE {"), "{solution}");
        assert!(!solution.contains("PIMPLE"));
        assert!(!solution.contains("nOuterCorrectors"));
        assert!(has(&solution, "p 1e-2;"), "{solution}");
        assert!(has(&solution, "U 1e-3;"));
        // A laminar case solves no turbulence fields: none is controlled.
        assert!(!solution.contains("(k|omega)"));
        assert!(has(&solution, "\".*\" 0.9;"), "{solution}");
        // controlDict: endTime = 1000, deltaT 1, one save at the end.
        let generated = "/* Fluidcraft default controlDict */\n\
                         startTime       0;\nstopAt          endTime;\n\
                         endTime         1.0;\n\
                         deltaT          0.0001;\nwriteControl    adjustableRunTime;\n\
                         writeInterval   0.001;\npurgeWrite      20;\n\
                         adjustTimeStep  yes;\n";
        let dict = steady.control_dict(generated);
        assert!(has(&dict, "endTime 1000;"), "{dict}");
        assert!(has(&dict, "deltaT 1;"));
        assert!(has(&dict, "writeControl timeStep;"));
        assert!(has(&dict, "writeInterval 1000;"));
        assert!(has(&dict, "adjustTimeStep no;"));
        assert!(dict.starts_with(crate::run_control::MARKER));
        // An iteration count is honoured.
        let counted = SolveSettings {
            iterations: Some(250),
            ..steady
        };
        let dict = counted.control_dict(generated);
        assert!(has(&dict, "endTime 250;"));
        assert!(has(&dict, "writeInterval 250;"));
        // Transient is unchanged.
        let transient = SolveSettings::default();
        assert_eq!(transient.control_dict(generated), generated);
        assert_eq!(
            transient.fv_solution(crate::of::FV_SOLUTION),
            crate::of::FV_SOLUTION
        );
    }

    /// A turbulent case's steady fvSolution also controls the turbulence
    /// fields (#48), and the pressure reference is kept.
    #[test]
    fn steady_turbulent_solution_controls_turbulence_and_keeps_the_reference() {
        let mut turbulent = crate::of::FV_SOLUTION.to_string();
        turbulent = turbulent.replace("\"(U)\"", "\"(U|k|omega)\"");
        turbulent = turbulent.replace("PIMPLE\n{\n", "PIMPLE\n{\n    pRefPoint (0.1 0.2 0.3);\n");
        let steady = SolveSettings {
            run_mode: RunMode::Steady,
            ..Default::default()
        };
        let has = |text: &str, entry: &str| {
            let norm = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
            norm(text).contains(&norm(entry))
        };
        let solution = steady.fv_solution(&turbulent);
        assert!(has(&solution, "\"(k|omega)\" 1e-3;"), "{solution}");
        assert!(has(&solution, "pRefPoint (0.1 0.2 0.3);"), "{solution}");
        // Tight changes the controls, not the structure.
        let tight = SolveSettings {
            convergence: Some(1.0),
            ..steady
        };
        let solution = tight.fv_solution(&turbulent);
        assert!(has(&solution, "p 1e-4;"), "{solution}");
        assert!(has(&solution, "U 1e-4;"));
        assert!(has(&solution, "\"(k|omega)\" 1e-4;"));
    }
}
