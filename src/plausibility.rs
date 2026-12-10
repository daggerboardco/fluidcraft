//! Plausibility of a transient run (#241), in two parts.
//!
//! Before the run, the Solve dialog estimates the Courant number the
//! typed time step gives at the setup's inflow speed and smallest cell
//! ([`courant_warning`]): a fixed time step is never adjusted, so a time
//! step that lets the flow cross a cell in less than one step can diverge
//! before the residuals say anything.
//!
//! After the run, [`check_saved_run`] reads the case's last saved time and
//! refuses results that cannot be right: a speed far beyond the inflow the
//! case was set up with. The solver's own residuals say the linear solver
//! converged, not that the results are plausible.
use crate::domain::Setup;
use crate::internal_flow::Boundary;
use crate::run_control::RunControl;
use crate::units::Unit;
use std::path::Path;

/// The Courant number a fixed time step is expected to keep at or below:
/// the flow may not cross a cell in less than one time step.
pub const MAX_COURANT: f64 = 1.0;

/// How far past the inflow a saved speed may go before the results are
/// called implausible: ten times the largest inflow speed of the setup.
pub const SPEED_RATIO: f64 = 10.0;

/// The Courant number `speed` m/s over a `cell` m cell at a time step of
/// `dt` s: how many cells the flow crosses in one time step.
pub fn courant_number(speed: f64, cell: f64, dt: f64) -> f64 {
    speed * dt / cell
}

/// The largest time step, s, that keeps the Courant number at or below
/// `max_co` at `speed` m/s over a `cell` m cell; `None` when there is no
/// positive speed, cell or limit.
pub fn stable_time_step(speed: f64, cell: f64, max_co: f64) -> Option<f64> {
    if speed > 0. && cell > 0. && max_co > 0. {
        Some(cell * max_co / speed)
    } else {
        None
    }
}

/// The largest velocity inflow speed the setup names, m/s: an External
/// volume face or an Internal flow region set to a Velocity inlet. Flow
/// rates and pressures name no speed, so they do not count. `None` when
/// the setup names no velocity inflow.
pub fn largest_inflow_speed(setup: &Setup) -> Option<f64> {
    let speed_of = |boundary: &Boundary| match boundary {
        Boundary::VelocityInlet { speed, .. } => (*speed > 0.).then_some(*speed),
        _ => None,
    };
    let mut largest = None;
    if let Some(internal) = &setup.internal {
        for boundary in internal.boundaries.values() {
            if let Some(speed) = speed_of(boundary) {
                largest = Some(largest.map_or(speed, |m: f64| m.max(speed)));
            }
        }
    } else {
        for (_, boundary) in setup.faces.iter() {
            if let Some(speed) = speed_of(boundary) {
                largest = Some(largest.map_or(speed, |m: f64| m.max(speed)));
            }
        }
    }
    largest
}

/// The smallest cell edge the setup meshes with, m: the base cell size,
/// the cells of its meshed refinement regions (halving steps of the base,
/// [`crate::domain::RefinementRegion::level`]), and for Internal flow the
/// surface sizes and the base size. `None` when no positive size is set.
pub fn smallest_cell(setup: &Setup) -> Option<f64> {
    let mut smallest = (setup.cell_size > 0.).then_some(setup.cell_size);
    let base = setup.cell_size;
    if base > 0. {
        for region in setup.meshed_regions() {
            let cell = base / 2f64.powi(region.level(base) as i32);
            smallest = Some(smallest.map_or(cell, |m| m.min(cell)));
        }
    }
    if let Some(internal) = &setup.internal {
        for size in std::iter::once(&internal.cell_size).chain(internal.sizes.values()) {
            if *size > 0. {
                smallest = Some(smallest.map_or(*size, |m| m.min(*size)));
            }
        }
    }
    smallest.filter(|cell| *cell > 0.)
}

/// What the Solve dialog says under its fields when the typed time step
/// gives a Courant number above [`MAX_COURANT`] at the setup's inflow
/// speed and smallest cell: lengths in `unit`, the study's. Empty when the
/// setup names no velocity inflow or no cell size, or the Courant number
/// is at or below the limit.
pub fn courant_warning(run: &RunControl, setup: &Setup, unit: Unit) -> Vec<String> {
    let (Some(speed), Some(cell)) = (largest_inflow_speed(setup), smallest_cell(setup)) else {
        return Vec::new();
    };
    let co = courant_number(speed, cell, run.time_step);
    // A rounding's worth above the limit is at the limit.
    if co <= MAX_COURANT * (1. + 1e-9) {
        return Vec::new();
    }
    // Both are positive here: the inflow speed passed the > 0 filter and
    // the smallest cell is filtered positive.
    let stable = num(cell * MAX_COURANT / speed);
    vec![format!(
        "Warning: the time step of {} s gives a Courant number of {} ({speed} m/s inflow over {} \
         cells; the limit is {}). The run may diverge: a time step of {stable} s or smaller keeps \
         the Courant number at or below {}.",
        num(run.time_step),
        num(co),
        crate::external_volume::length_text(unit, cell),
        num(MAX_COURANT),
        num(MAX_COURANT),
    )]
}

/// A value with up to three decimals, trailing zeros dropped ("5",
/// "0.01"), as the run control's texts say numbers.
fn num(value: f64) -> String {
    crate::units::trim_zeros(format!("{value:.3}"))
}

/// What [`check_saved_run`] found in the case's last saved time.
#[derive(Clone, Debug, PartialEq)]
pub struct Plausibility {
    /// The saved time checked, as its folder names it; `None` when the run
    /// saved no time above 0 s.
    pub time: Option<String>,
    /// The largest speed magnitude in the saved fields, m/s; `None` when
    /// no vector field is saved.
    pub max_speed: Option<f64>,
    /// The largest inflow speed the case's recorded setup names, m/s;
    /// `None` when the record is missing or names no velocity inflow.
    pub inflow_speed: Option<f64>,
}

/// Why a run's saved results were not checked or not accepted.
#[derive(Debug)]
pub enum PlausibilityError {
    /// The saved results cannot be read: the case is incomplete, a file is
    /// damaged, or it holds a value that is not a number.
    Unreadable(anyhow::Error),
    /// The run finished, but the saved results are not plausible; the text
    /// says what was found and at which saved time.
    Implausible(String),
}

/// Checks the case's last saved time for plausibility: every saved field's
/// values, and the largest speed against the inflow the case's recorded
/// setup names ([`crate::external_volume::CASE_RECORD`]). A speed more
/// than [`SPEED_RATIO`] times the inflow is a run that may have diverged:
/// the solver's residuals alone cannot say the results are right.
///
/// `lock_held`: the caller holds the case's own run lock and is its only
/// writer ([`crate::reports::execute`] checks a run's results under its
/// own lock), so the reads skip the lock check that guards other readers.
/// With no lock at all ([`crate::reports::inspect`]), pass `false`.
pub fn check_saved_run(case: &Path, lock_held: bool) -> Result<Plausibility, PlausibilityError> {
    let unreadable = |error: anyhow::Error| PlausibilityError::Unreadable(error);
    let times = crate::fields::times(case).map_err(unreadable)?;
    let Some(time) = times
        .iter()
        .rev()
        .find(|t| t.parse::<f64>().is_ok_and(|n| n > 0.))
        .cloned()
    else {
        // Nothing saved above the initial fields: nothing to check.
        return Ok(Plausibility {
            time: None,
            max_speed: None,
            inflow_speed: None,
        });
    };
    let names = if lock_held {
        crate::fields::field_names_held(case, &time)
    } else {
        crate::fields::field_names(case, &time)
    }
    .map_err(unreadable)?;
    let limits = crate::fields::Limits::default();
    let progress = crate::foam::Progress::default();
    let mesh = if lock_held {
        crate::fields::load_mesh_held(case, &limits, &progress)
    } else {
        crate::fields::load_mesh(case, &limits, &progress)
    }
    .map_err(unreadable)?;
    let mut max_speed = None;
    for (name, vector) in &names {
        if *vector {
            let values = if lock_held {
                crate::fields::load_vectors_held(&mesh, &time, name, &limits, &progress)
            } else {
                crate::fields::load_vectors(&mesh, &time, name, &limits, &progress)
            }
            .map_err(unreadable)?;
            for v in values {
                // The readers refuse non-finite tokens, so this is a guard
                // against anything that slips past them (another writer's
                // file, a future reader that admits them).
                if !v.iter().all(|component| component.is_finite()) {
                    return Err(PlausibilityError::Implausible(not_a_number(&time, name)));
                }
                let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                max_speed = Some(max_speed.map_or(speed, |m: f64| m.max(speed)));
            }
        } else {
            let field = if lock_held {
                crate::fields::load_field_held(&mesh, &time, name, &limits, &progress)
            } else {
                crate::fields::load_field(&mesh, &time, name, &limits, &progress)
            }
            .map_err(unreadable)?;
            if !field.values.iter().all(|value| value.is_finite()) {
                return Err(PlausibilityError::Implausible(not_a_number(&time, name)));
            }
        }
    }
    let inflow = recorded_inflow_speed(case);
    if let (Some(max), Some(inflow)) = (max_speed, inflow) {
        if max > SPEED_RATIO * inflow * (1. + 1e-9) {
            return Err(PlausibilityError::Implausible(format!(
                "the saved results at {time} s reach {} m/s, more than {} times the {} m/s \
                 inflow the case was set up with; the run may have diverged",
                num(max),
                num(SPEED_RATIO),
                num(inflow)
            )));
        }
    }
    Ok(Plausibility {
        time: Some(time),
        max_speed,
        inflow_speed: inflow,
    })
}

/// Why a field's values were not accepted: the reader refuses non-finite
/// tokens, so this is a guard against anything that slips past it.
fn not_a_number(time: &str, name: &str) -> String {
    format!(
        "the saved results at {time} s hold a value that is not a number in the field {name}; \
         the run may have diverged"
    )
}

/// The largest inflow speed the case's recorded setup
/// ([`crate::external_volume::CASE_RECORD`]) names, m/s. `None` when the
/// case has no readable record, or the record names no velocity inflow.
fn recorded_inflow_speed(case: &Path) -> Option<f64> {
    let bytes = crate::external_volume::read_case_record(case)?;
    let mut value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    // As the External volume's own reader: an older record's outlet
    // pressure may need migrating before the setup parses.
    crate::pressure::migrate_setup(&mut value, crate::pressure::DEFAULT_PROPERTIES_DENSITY).ok()?;
    let setup: Setup = serde_json::from_value(value).ok()?;
    largest_inflow_speed(&setup)
}

#[cfg(test)]
#[path = "plausibility_tests.rs"]
mod tests;
