//! Table tests for the #241 plausibility work: the Courant estimate the
//! Solve dialog shows, the check of a run's saved results, the estimate
//! and the not-run note of a case with no Velocity inlet, and the wiring
//! from a diverged saved case to a failed run and a refusing inspection.
use super::*;
use crate::domain::{Face, RefinementRegion, Setup};
use crate::internal_flow::{Boundary, InternalFlow, Profile};
use crate::run_control::{RunControl, SaveInterval};
use crate::test_mesh::{self, Style};
use crate::units::Unit;
use std::collections::BTreeMap;
use std::path::Path;

fn run(time_step: f64) -> RunControl {
    RunControl {
        time_step,
        stop_time: 1.0,
        time_steps: None,
        save_interval: SaveInterval::Seconds(0.1),
    }
}

/// The owner's diverged case's setup: a 1 m/s Velocity inlet over 2 mm
/// cells (issue #241).
fn plate_setup() -> Setup {
    let mut setup = Setup {
        cell_size: 0.002,
        ..Default::default()
    };
    setup.faces.set(Face::XMin, Boundary::velocity(1.0));
    setup
}

/// The Courant number is the flow's cells crossed per time step, and the
/// stable time step is the cell over the speed at the limit.
#[test]
fn the_courant_number_and_the_stable_time_step() {
    assert_eq!(courant_number(1.0, 0.002, 0.01), 5.0);
    assert_eq!(courant_number(0.1, 0.1, 0.001), 0.001);
    assert_eq!(courant_number(0.0, 0.002, 0.01), 0.0);
    assert_eq!(stable_time_step(1.0, 0.002, MAX_COURANT), Some(0.002));
    assert_eq!(stable_time_step(1.0, 0.002, 2.0), Some(0.004));
    assert_eq!(stable_time_step(0.0, 0.002, MAX_COURANT), None);
    assert_eq!(stable_time_step(1.0, 0.0, MAX_COURANT), None);
    assert_eq!(stable_time_step(1.0, 0.002, 0.0), None);
}

/// The inflow speed: an External volume face or an Internal flow region
/// set to a Velocity inlet. Flow rates, pressures, walls and slip name no
/// speed.
#[test]
fn the_largest_inflow_speed() {
    assert_eq!(largest_inflow_speed(&plate_setup()), Some(1.0));
    // A new study's default faces: the legacy 0.1 m/s inlet counts.
    assert_eq!(largest_inflow_speed(&Setup::default()), Some(0.1));
    // No velocity inlet: nothing to estimate from.
    let mut quiet = Setup::default();
    for face in Face::ALL {
        quiet.faces.set(face, Boundary::pressure(0.));
    }
    assert_eq!(largest_inflow_speed(&quiet), None);
    // The largest of several inlets.
    let mut two = plate_setup();
    two.faces.set(Face::XMax, Boundary::velocity(3.0));
    assert_eq!(largest_inflow_speed(&two), Some(3.0));
    // Internal flow reads its region conditions, not the faces.
    let internal = Setup {
        internal: Some(InternalFlow {
            cell_size: 0.005,
            sizes: BTreeMap::from([("walls".to_owned(), 0.002)]),
            boundaries: BTreeMap::from([
                ("inlet".to_owned(), Boundary::velocity(2.0)),
                ("outlet".to_owned(), Boundary::pressure(0.)),
            ]),
            ..InternalFlow::default()
        }),
        ..Default::default()
    };
    assert_eq!(largest_inflow_speed(&internal), Some(2.0));
}

/// The smallest cell: the base cell size, the meshed refinement regions'
/// cells (halving steps of the base), and Internal flow's surface sizes.
#[test]
fn the_smallest_cell() {
    assert_eq!(smallest_cell(&Setup::default()), Some(0.1));
    assert_eq!(smallest_cell(&plate_setup()), Some(0.002));
    // A 0.01 region on a 0.1 base is three halvings: 0.0125, the smallest.
    let refined = Setup {
        refinement_regions: vec![RefinementRegion::Box {
            name: "region".to_owned(),
            min: [0.; 3],
            max: [0.1; 3],
            cell_size: 0.01,
        }],
        ..Default::default()
    };
    assert_eq!(smallest_cell(&refined), Some(0.0125));
    // Internal flow: the smallest surface size, or the base size.
    let internal = Setup {
        internal: Some(InternalFlow {
            cell_size: 0.02,
            sizes: BTreeMap::from([("a".to_owned(), 0.005), ("b".to_owned(), 0.01)]),
            ..InternalFlow::default()
        }),
        ..Default::default()
    };
    assert_eq!(smallest_cell(&internal), Some(0.005));
    let internal = Setup {
        internal: Some(InternalFlow {
            cell_size: 0.02,
            ..InternalFlow::default()
        }),
        ..Default::default()
    };
    assert_eq!(smallest_cell(&internal), Some(0.02));
}

/// The Solve dialog's warning: the owner's diverged case (0.01 s steps,
/// 2 mm cells, 1 m/s inflow) says the Courant number, the limit and an
/// estimated time step with the margin for faster local flows; at or below
/// the limit, nothing is said, and a case with no inflow speed at all gets
/// the plain not-run note instead.
#[test]
fn the_courant_warning_names_the_time_step_the_limit_and_a_safe_step() {
    let lines = courant_warning(&run(0.01), &plate_setup(), Unit::Millimetre);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].starts_with(
            "Warning: the time step of 0.01 s gives a Courant number of 5 (1 m/s inflow over \
             2 mm cells; the limit is 1)."
        ),
        "{lines:?}"
    );
    // The suggested step carries the documented margin: 0.002 / 4, and it
    // says it is an estimate for the inflow speed, not a guarantee.
    assert!(
        lines[0].contains(
            "a time step of 0.0005 s or smaller is estimated to keep the Courant number at or \
             below 1 at the inflow speed, allowing 4 times the inflow for faster local flows."
        ),
        "{lines:?}"
    );
    assert!(
        lines[0].contains("Local speeds can be higher than the inflow"),
        "{lines:?}"
    );
    // In metres the cell is said in metres.
    let metres = courant_warning(&run(0.01), &plate_setup(), Unit::Metre);
    assert!(metres[0].contains("0.002 m cells"), "{metres:?}");
    // At the limit: nothing.
    assert!(courant_warning(&run(0.002), &plate_setup(), Unit::Millimetre).is_empty());
    // Over the limit by rounding only (Co = 1 + 1e-12): nothing.
    assert!(courant_warning(&run(0.002 + 1e-15), &plate_setup(), Unit::Millimetre).is_empty());
    // No inflow speed at all: the plain not-run note, never silence.
    let mut quiet = plate_setup();
    quiet.faces.set(Face::XMin, Boundary::pressure(0.));
    let lines = courant_warning(&run(0.01), &quiet, Unit::Millimetre);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].starts_with(
            "Note: the speed plausibility check will not run: the setup names no inflow: only \
             pressure, wall or slip conditions."
        ),
        "{lines:?}"
    );
    // No cell size: nothing (the speed check after the run still runs).
    let mut no_cell = plate_setup();
    no_cell.cell_size = 0.0;
    assert!(courant_warning(&run(0.01), &no_cell, Unit::Millimetre).is_empty());
}

/// A setup with no Velocity inlet (#241's M2): an External volume's Volume
/// flow rate inlet gets its speed estimated over the inlet face's area
/// (the envelope's cross-section), used by both checks; a mass flow rate,
/// an Internal flow region or no inflow at all cannot be estimated, and
/// the dialog says the speed check will not run and why.
#[test]
fn a_flow_rate_inlet_is_estimated_or_said_not_run() {
    // External volume: a 0.001 m³/s inlet over the 0.1 × 0.1 m x-min face
    // of the envelope is estimated as 0.1 m/s.
    let mut setup = Setup {
        envelope_max: [0.1; 3],
        cell_size: 0.002,
        ..Default::default()
    };
    setup.faces.set(
        Face::XMin,
        Boundary::VolumeFlowRate {
            volume_flow_m3_s: 0.001,
            profile: Profile::Constant,
            reverse: false,
        },
    );
    match inflow_speed(&setup) {
        Some(InflowSpeed::Estimated(speed)) => assert!((speed - 0.1).abs() < 1e-12, "{speed}"),
        other => panic!("{other:?}"),
    }
    // The estimate drives the pre-run warning too: Co = 0.1 × 0.05 / 0.002
    // = 2.5, above the limit; the suggested step is 0.002 / (4 × 0.1).
    let lines = courant_warning(&run(0.05), &setup, Unit::Millimetre);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("estimated 0.1 m/s inflow"), "{lines:?}");
    assert!(
        lines[0].contains("a time step of 0.005 s or smaller"),
        "{lines:?}"
    );
    // A mass flow rate names no speed the record can use: its density is
    // not in the record.
    let mut mass = setup.clone();
    mass.faces.set(
        Face::XMin,
        Boundary::MassFlowRate {
            mass_flow_kg_s: 1.0,
            reverse: false,
        },
    );
    assert_eq!(inflow_speed(&mass), None);
    let lines = courant_warning(&run(0.05), &mass, Unit::Millimetre);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].starts_with("Note: the speed plausibility check will not run:"),
        "{lines:?}"
    );
    assert!(
        lines[0].contains("mass flow rate") && lines[0].contains("density"),
        "{lines:?}"
    );
    // An Internal flow region's area is not in the record.
    let internal = Setup {
        internal: Some(InternalFlow {
            cell_size: 0.005,
            boundaries: BTreeMap::from([(
                "inlet".to_owned(),
                Boundary::VolumeFlowRate {
                    volume_flow_m3_s: 0.001,
                    profile: Profile::Constant,
                    reverse: false,
                },
            )]),
            ..InternalFlow::default()
        }),
        ..Default::default()
    };
    assert_eq!(inflow_speed(&internal), None);
    let lines = courant_warning(&run(0.05), &internal, Unit::Millimetre);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("Internal flow region"), "{lines:?}");
    // Only pressures: no inflow at all.
    let mut quiet = Setup::default();
    for face in Face::ALL {
        quiet.faces.set(face, Boundary::pressure(0.));
    }
    assert_eq!(inflow_speed(&quiet), None);
    let lines = courant_warning(&run(0.05), &quiet, Unit::Millimetre);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("names no inflow"), "{lines:?}");
}

/// A saved value that is not a number fails the run (#241's m1): the
/// reader refuses non-finite tokens, and that refusal is the check's
/// Implausible, not a skipped Unreadable.
#[test]
fn a_nonfinite_saved_value_fails_the_run() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = fake_case(dir.path(), "nan", 1.0, true);
    // Rewrite p with a NaN value: the ASCII reader refuses it.
    let mesh = test_mesh::grid([3, 3, 3], [0.; 3], [0.006; 3]);
    test_mesh::write_field(
        &case,
        "0.5",
        "p",
        Style::Ascii,
        false,
        &vec![f64::NAN; mesh.cells],
        &[],
    );
    let error = check_saved_run(&case, false).unwrap_err();
    let PlausibilityError::Implausible(why) = error else {
        panic!("{error:?}");
    };
    assert!(why.contains("not a number"), "{why}");
    assert!(why.contains('p'), "{why}");
}

/// A fake case of the check's shape: a small grid mesh, `U` and `p` saved
/// at 0.5 s, and optionally the External volume's recorded setup with the
/// plate's 1 m/s inlet.
fn fake_case(dir: &Path, name: &str, speed: f64, record: bool) -> std::path::PathBuf {
    let case = dir.join(name);
    std::fs::create_dir_all(&case).unwrap();
    let mesh = test_mesh::grid([3, 3, 3], [0.; 3], [0.006; 3]);
    test_mesh::write_mesh(&case, &mesh, Style::Ascii, false);
    let cells = mesh.cells;
    let vectors = vec![[speed, 0.0, 0.0]; cells];
    test_mesh::write_field(&case, "0.5", "U", Style::Ascii, false, &[], &vectors);
    test_mesh::write_field(
        &case,
        "0.5",
        "p",
        Style::Ascii,
        false,
        &vec![0.; cells],
        &[],
    );
    if record {
        std::fs::write(
            case.join(crate::external_volume::CASE_RECORD),
            serde_json::to_vec(&plate_setup()).unwrap(),
        )
        .unwrap();
    }
    case
}

/// The check reads the last saved time: a plausible run passes and says
/// what it found; a speed more than ten times the recorded inflow is
/// implausible, at any multiple above it.
#[test]
fn a_plausible_run_passes_and_a_diverged_one_is_implausible() {
    let dir = crate::test_dirs::tempdir().unwrap();
    // The owner's #241 run: 6320 m/s in a 1 m/s case.
    let case = fake_case(dir.path(), "diverged", 6320.0, true);
    let error = check_saved_run(&case, false).unwrap_err();
    let PlausibilityError::Implausible(why) = error else {
        panic!("{error:?}");
    };
    assert!(why.contains("6320"), "{why}");
    assert!(why.contains("1 m/s"), "{why}");
    assert!(why.contains("0.5"), "{why}");
    // Plausible: the saved speed is the inflow speed.
    let case = fake_case(dir.path(), "plausible", 1.0, true);
    let found = check_saved_run(&case, false).unwrap();
    assert_eq!(found.time.as_deref(), Some("0.5"));
    assert_eq!(found.max_speed, Some(1.0));
    assert_eq!(found.inflow_speed, Some(InflowSpeed::Named(1.0)));
    assert_eq!(found.speed_check_skipped, None);
    // At exactly ten times the inflow: still plausible.
    let case = fake_case(dir.path(), "ten", 10.0, true);
    assert!(check_saved_run(&case, false).is_ok());
    // Above it: implausible.
    let case = fake_case(dir.path(), "eleven", 11.0, true);
    assert!(matches!(
        check_saved_run(&case, false),
        Err(PlausibilityError::Implausible(_))
    ));
    // No recorded setup: the speed cannot be compared, but the fields are
    // still read, and the run summary says the speed check was not run.
    let case = fake_case(dir.path(), "no-record", 6320.0, false);
    let found = check_saved_run(&case, false).unwrap();
    assert_eq!(found.inflow_speed, None);
    assert_eq!(found.max_speed, Some(6320.0));
    assert_eq!(
        found.speed_check_skipped.as_deref(),
        Some("the case has no readable setup record")
    );
    // No saved time above 0 s: nothing to check.
    let case = dir.path().join("empty");
    std::fs::create_dir_all(&case).unwrap();
    let found = check_saved_run(&case, false).unwrap();
    assert_eq!(
        found,
        Plausibility {
            time: None,
            max_speed: None,
            inflow_speed: None,
            speed_check_skipped: None
        }
    );
}

/// The wiring loop (#241): a diverged saved case makes `execute` report
/// the run failed (never completed), and `inspect` refuse it; a completed
/// report over the same fields is refused by the plausibility check
/// itself. The fake solver exits cleanly with valid residuals: the saved
/// results, not the residuals, decide the verdict.
#[tokio::test]
async fn a_diverged_saved_case_fails_the_run_and_inspection() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = fake_case(dir.path(), "diverged-run", 6320.0, true);
    let solver = dir.path().join("fake-solver.sh");
    crate::test_scripts::write(
        &solver,
        "#!/bin/sh\nprintf 'Ux\\n{\\n    initial-residual 1.0,\\n    final-residual 4.5e-08,\\n}\\n'\nexit 0\n",
    );
    let error = crate::reports::execute(&case, solver.to_str().unwrap(), 1)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("not plausible"), "{error:#}");
    // The saved report says failed, never completed.
    let saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(case.join("fluidcraft-run.json")).unwrap()).unwrap();
    assert_eq!(saved["state"], "failed");
    // Inspection of the same case refuses to report it as passing.
    let error = crate::reports::inspect(&case, None).unwrap_err();
    assert!(
        error.to_string().contains("not plausible") || error.to_string().contains("not completed"),
        "{error:#}"
    );
    // A completed report over the same diverged fields is refused by the
    // plausibility check itself.
    let completed = serde_json::json!({
        "version": 1,
        "state": "completed",
        "ranks": 1,
        "result": {
            "residuals": [{
                "field": "Ux",
                "initial_residual": 1.0,
                "final_residual": 4.5e-08,
            }]
        }
    });
    std::fs::write(
        case.join("fluidcraft-run.json"),
        serde_json::to_vec(&completed).unwrap(),
    )
    .unwrap();
    let error = crate::reports::inspect(&case, None).unwrap_err();
    assert!(error.to_string().contains("not plausible"), "{error:#}");
}

/// The check under a run's own lock (`lock_held`, as `reports::execute`
/// calls it) reads the case the run just wrote; without it, the locked
/// case is refused as an unfinished inspection.
#[test]
fn the_check_reads_under_its_own_lock() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = fake_case(dir.path(), "locked", 1.0, true);
    let lock = crate::reports::RunLock::acquire(&case).unwrap();
    let found = check_saved_run(&case, true).unwrap();
    assert_eq!(found.max_speed, Some(1.0));
    let error = check_saved_run(&case, false).unwrap_err();
    assert!(
        matches!(error, PlausibilityError::Unreadable(_)),
        "{error:?}"
    );
    drop(lock);
    assert!(check_saved_run(&case, false).is_ok());
}
