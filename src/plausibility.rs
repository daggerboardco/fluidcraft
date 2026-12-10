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
//! converged, not that the results are plausible. A case whose inflow speed
//! cannot be named or estimated says so, in the dialog and the run summary:
//! the speed check is then not run, and never passes silently.
use crate::domain::{Face, Setup};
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

/// The margin the estimated stable time step allows for faster local
/// flows: local speeds near the model can run several times the inflow
/// (the #241 owner's diverged case reached about four times the inflow in
/// the cells near the plate), so a suggested time step computed from the
/// inflow alone would be too large. A suggested step is an estimate, not a
/// guarantee; the warning says so.
pub const SPEED_MARGIN: f64 = 4.0;

/// The inflow speed the plausibility checks compare with, and how it was
/// found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InflowSpeed {
    /// A Velocity inlet names it, m/s.
    Named(f64),
    /// Estimated as a Volume flow rate inlet's flow over its inlet area,
    /// m/s: the area is the External volume face's cross-section of the
    /// setup's envelope. An estimate, not a speed the case names.
    Estimated(f64),
}

impl InflowSpeed {
    /// The speed, m/s.
    pub fn value(self) -> f64 {
        match self {
            Self::Named(speed) | Self::Estimated(speed) => speed,
        }
    }
    /// Whether the speed is estimated from a flow rate over an area.
    pub fn is_estimated(self) -> bool {
        matches!(self, Self::Estimated(_))
    }
}

/// The largest inflow speed the setup gives, m/s: a Velocity inlet names
/// it ([`largest_inflow_speed`]); a Volume flow rate inlet's speed is
/// estimated as the flow over the inlet face's area, the face's
/// cross-section of the setup's envelope ([`face_area`]). An Internal flow
/// region's area is not in the setup, and a mass flow rate needs the
/// fluid's density, which the setup does not name: neither is estimated.
/// `None` when the setup names no inflow speed at all; see
/// [`inflow_speed_unavailable`] for the plain reason.
pub fn inflow_speed(setup: &Setup) -> Option<InflowSpeed> {
    if let Some(speed) = largest_inflow_speed(setup) {
        return Some(InflowSpeed::Named(speed));
    }
    if setup.internal.is_some() {
        return None;
    }
    let mut largest = None;
    for (face, boundary) in setup.faces.iter() {
        let Boundary::VolumeFlowRate {
            volume_flow_m3_s,
            reverse,
            ..
        } = boundary
        else {
            continue;
        };
        if *reverse || *volume_flow_m3_s <= 0. {
            continue;
        }
        let area = face_area(setup, face);
        if area > 0. {
            let speed = *volume_flow_m3_s / area;
            largest = Some(largest.map_or(speed, |m: f64| m.max(speed)));
        }
    }
    largest.map(InflowSpeed::Estimated)
}

/// Why [`inflow_speed`] found no inflow speed for `setup`, in the plain
/// words the Solve dialog and the run summary say when the speed
/// plausibility check was not run.
pub fn inflow_speed_unavailable(setup: &Setup) -> String {
    let flows: Vec<&Boundary> = match &setup.internal {
        Some(internal) => internal
            .boundaries
            .values()
            .filter(|b| b.is_flow() && b.is_inflow())
            .collect(),
        None => setup
            .faces
            .iter()
            .filter(|(_, b)| (*b).is_flow() && (*b).is_inflow())
            .map(|(_, b)| b)
            .collect(),
    };
    if flows.is_empty() {
        return "the setup names no inflow: only pressure, wall or slip conditions".to_owned();
    }
    if setup.internal.is_some() {
        return "the setup's inflow is a flow rate over an Internal flow region, whose area is not in the case record, so no speed can be estimated".to_owned();
    }
    if flows
        .iter()
        .any(|b| matches!(b, Boundary::VelocityInlet { speed, .. } if *speed <= 0.))
    {
        return "the setup's velocity inflow names no positive speed".to_owned();
    }
    if flows
        .iter()
        .any(|b| matches!(b, Boundary::MassFlowRate { .. }))
    {
        return "the setup's inflow includes a mass flow rate, which needs the fluid's density the case record does not name".to_owned();
    }
    "the setup's envelope has no area on its inflow face, so the flow rate names no speed"
        .to_owned()
}

/// The area of one External volume face of the setup's envelope, m²: the
/// envelope's cross-section perpendicular to the face's axis.
fn face_area(setup: &Setup, face: Face) -> f64 {
    let axis = face.axis();
    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
    (setup.envelope_max[u] - setup.envelope_min[u])
        * (setup.envelope_max[v] - setup.envelope_min[v])
}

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
/// setup names no cell size or the Courant number is at or below the
/// limit. When the setup names no inflow speed at all, one note says the
/// speed plausibility check will not run and why (#241's M2): a silent
/// silence would read as a pass.
pub fn courant_warning(run: &RunControl, setup: &Setup, unit: Unit) -> Vec<String> {
    let Some(inflow) = inflow_speed(setup) else {
        return vec![format!(
            "Note: the speed plausibility check will not run: {}. A run that diverges cannot be \
             caught by it.",
            inflow_speed_unavailable(setup)
        )];
    };
    let speed = inflow.value();
    let Some(cell) = smallest_cell(setup) else {
        return Vec::new();
    };
    let co = courant_number(speed, cell, run.time_step);
    // A rounding's worth above the limit is at the limit.
    if co <= MAX_COURANT * (1. + 1e-9) {
        return Vec::new();
    }
    // Both are positive here: the inflow speed passed the > 0 filter and
    // the smallest cell is filtered positive. The suggested step allows
    // [`SPEED_MARGIN`] for faster local flows, and says it is an estimate.
    // It keeps enough decimals that rounding never says a step larger than
    // the estimate (three decimals would say 0.001 s for 0.0005 s).
    let stable = crate::units::trim_zeros(format!(
        "{:.6}",
        cell * MAX_COURANT / (SPEED_MARGIN * speed)
    ));
    let speed_phrase = if inflow.is_estimated() {
        format!("estimated {} m/s inflow", num(speed))
    } else {
        format!("{} m/s inflow", num(speed))
    };
    vec![format!(
        "Warning: the time step of {} s gives a Courant number of {} ({speed_phrase} over {} \
         cells; the limit is {}). The run may diverge: a time step of {} s or smaller is \
         estimated to keep the Courant number at or below {} at the inflow speed, allowing {} \
         times the inflow for faster local flows. Local speeds can be higher than the inflow \
         and cells smaller than the sizes named, so an even smaller step may be needed.",
        num(run.time_step),
        num(co),
        crate::external_volume::length_text(unit, cell),
        num(MAX_COURANT),
        stable,
        num(MAX_COURANT),
        num(SPEED_MARGIN),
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
    /// The largest inflow speed the case's recorded setup names or
    /// estimates, and how it was found; `None` when the record is missing
    /// or names no inflow speed.
    pub inflow_speed: Option<InflowSpeed>,
    /// Why the speed comparison was not run, when the run saved speeds to
    /// check but no inflow speed could be found: the plain words the run
    /// summary says (#241's M2), so a diverged run is never a silent pass.
    /// `None` when the comparison ran, or there were no speeds to check.
    pub speed_check_skipped: Option<String>,
}

/// Why a run's saved results were not checked or not accepted.
#[derive(Debug)]
pub enum PlausibilityError {
    /// The saved results cannot be read: the case is incomplete or a file
    /// is damaged. A file that holds a value that is not a number is not
    /// this: the reader's refusal of non-finite tokens is a diverged run's
    /// fingerprint, and is reported as [`PlausibilityError::Implausible`]
    /// (#241's m1).
    Unreadable(anyhow::Error),
    /// The run finished, but the saved results are not plausible; the text
    /// says what was found and at which saved time.
    Implausible(String),
}

/// Checks the case's last saved time for plausibility: every saved field's
/// values, and the largest speed against the inflow the case's recorded
/// setup names or estimates ([`crate::external_volume::CASE_RECORD`],
/// [`inflow_speed`]). A speed more than [`SPEED_RATIO`] times the inflow
/// is a run that may have diverged: the solver's residuals alone cannot
/// say the results are right. When no inflow speed can be found, the
/// result says so ([`Plausibility::speed_check_skipped`]) and the speed
/// comparison is not run: the run summary and the Solve dialog then say
/// plainly that it was not, never passing silently (#241's M2).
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
            speed_check_skipped: None,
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
        // The readers refuse non-finite tokens with "invalid number" or
        // "nonfinite" errors: such a value in the saved results is a
        // diverged run's fingerprint, so it fails the run rather than
        // skipping the check (#241's m1). Other read failures stay
        // Unreadable.
        let refused = |error: anyhow::Error| {
            if is_a_number_error(&error) {
                PlausibilityError::Implausible(not_a_number(&time, name))
            } else {
                PlausibilityError::Unreadable(error)
            }
        };
        if *vector {
            let values = if lock_held {
                crate::fields::load_vectors_held(&mesh, &time, name, &limits, &progress)
            } else {
                crate::fields::load_vectors(&mesh, &time, name, &limits, &progress)
            }
            .map_err(refused)?;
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
            .map_err(refused)?;
            if !field.values.iter().all(|value| value.is_finite()) {
                return Err(PlausibilityError::Implausible(not_a_number(&time, name)));
            }
        }
    }
    let (inflow, why_not) = match recorded_inflow(case) {
        RecordedInflow::Found(speed) => (Some(speed), None),
        RecordedInflow::NoRecord => (
            None,
            Some("the case has no readable setup record".to_owned()),
        ),
        RecordedInflow::NoSpeed(setup) => (None, Some(inflow_speed_unavailable(&setup))),
    };
    if let (Some(max), Some(inflow)) = (max_speed, inflow) {
        if max > SPEED_RATIO * inflow.value() * (1. + 1e-9) {
            let what = if inflow.is_estimated() {
                format!("the estimated {} m/s inflow", num(inflow.value()))
            } else {
                format!("the {} m/s inflow", num(inflow.value()))
            };
            return Err(PlausibilityError::Implausible(format!(
                "the saved results at {time} s reach {} m/s, more than {} times {what} the case \
                 was set up with; the run may have diverged",
                num(max),
                num(SPEED_RATIO)
            )));
        }
    }
    Ok(Plausibility {
        time: Some(time),
        max_speed,
        inflow_speed: inflow,
        // The run summary says the check was not run only when there were
        // speeds to compare (#241's M2).
        speed_check_skipped: (max_speed.is_some() && inflow.is_none())
            .then(|| why_not.unwrap_or_default()),
    })
}

/// Whether a field read failed because the file holds a value that is not
/// a number: the reader refuses non-finite and malformed tokens with
/// "invalid number" or "nonfinite" errors (#241's m1).
fn is_a_number_error(error: &anyhow::Error) -> bool {
    error.chain().any(|e| {
        let text = e.to_string();
        text.contains("invalid number") || text.contains("nonfinite")
    })
}

/// Why a field's values were not accepted: the reader refuses non-finite
/// tokens, and its own refusal is classified as implausibility (#241's
/// m1); this is the guard against anything that slips past it.
fn not_a_number(time: &str, name: &str) -> String {
    format!(
        "the saved results at {time} s hold a value that is not a number in the field {name}; \
         the run may have diverged"
    )
}

/// What the case's recorded setup ([`crate::external_volume::CASE_RECORD`])
/// gives the speed comparison.
enum RecordedInflow {
    /// An inflow speed the record names or estimates.
    Found(InflowSpeed),
    /// The case has no readable record.
    NoRecord,
    /// The record parses, but names no inflow speed the check can use.
    NoSpeed(Box<Setup>),
}

/// The largest inflow speed the case's recorded setup names or estimates
/// (#241's M2: a flow-rate inlet's speed is estimated over the recorded
/// envelope's face area where the area is knowable).
fn recorded_inflow(case: &Path) -> RecordedInflow {
    let Some(bytes) = crate::external_volume::read_case_record(case) else {
        return RecordedInflow::NoRecord;
    };
    let Ok(mut value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return RecordedInflow::NoRecord;
    };
    // As the External volume's own reader: an older record's outlet
    // pressure may need migrating before the setup parses.
    if crate::pressure::migrate_setup(&mut value, crate::pressure::DEFAULT_PROPERTIES_DENSITY)
        .is_err()
    {
        return RecordedInflow::NoRecord;
    }
    let Ok(setup) = serde_json::from_value::<Setup>(value) else {
        return RecordedInflow::NoRecord;
    };
    match inflow_speed(&setup) {
        Some(speed) => RecordedInflow::Found(speed),
        None => RecordedInflow::NoSpeed(Box::new(setup)),
    }
}

#[cfg(test)]
#[path = "plausibility_tests.rs"]
mod tests;
