//! #219: the `checkMesh` failure-detail parser, driven by real OpenFOAM 14
//! `checkMesh` output captured from corrupted cases. The fixtures under
//! `tests/fixtures/checkmesh/` are verbatim tool output (banner stripped: it
//! carries the build host and case path), so these tests pin the parser to
//! what a real installation prints, not to hand-written guesses.

use fluidcraft::of::{parse_check_mesh, MeshCheck};
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> String {
    let path: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/checkmesh")
        .join(format!("{name}.txt"));
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("reading fixture {}: {e}", path.display()))
}

/// A corrupted mesh with five distinct failures: high-aspect-ratio cells, zero
/// or negative cell volume, non-orthogonality errors, wrongly-oriented faces
/// (face pyramids) and high skewness. The parser must name each one and keep
/// its measured value and failing cell/face count.
#[test]
fn negative_volume_fixture_names_every_failed_check() {
    let q = parse_check_mesh(&fixture("negative-volume"));
    assert!(!q.valid, "a mesh with failed checks is invalid");
    let checks: Vec<MeshCheck> = q.failures.iter().map(|f| f.check).collect();
    assert_eq!(
        checks,
        vec![
            MeshCheck::HighAspectRatio,
            MeshCheck::NegativeVolume,
            MeshCheck::NonOrthogonality,
            MeshCheck::FacePyramids,
            MeshCheck::Skewness,
        ],
        "each *** line is one failure, in the order checkMesh printed them"
    );

    let neg = &q.failures[1];
    assert_eq!(neg.count, Some(2), "two cells had negative volume");
    assert!((neg.measured.unwrap() - (-0.000875)).abs() < 1e-9);

    let orth = &q.failures[2];
    assert_eq!(orth.count, Some(1), "one non-orthogonality error");

    let pyr = &q.failures[3];
    assert_eq!(pyr.count, Some(8), "eight wrongly-oriented faces");

    let skew = &q.failures[4];
    assert!((skew.measured.unwrap() - 4.96591).abs() < 1e-5);
    assert_eq!(skew.count, Some(4), "four highly-skewed faces");

    // The failure report is plain language, names the problems, gives a next
    // step and points at the Log for the full output.
    let report = q.failure_report();
    assert!(report.contains("5 problems"), "{report}");
    assert!(report.contains("Next:"), "{report}");
    assert!(report.contains("in the Log"), "{report}");
}

/// A mesh that is only badly skewed: one failure, with its measured skewness
/// and face count.
#[test]
fn skewness_fixture_is_a_single_skewness_failure() {
    let q = parse_check_mesh(&fixture("skewness"));
    assert!(!q.valid);
    assert_eq!(q.failures.len(), 1);
    assert_eq!(q.failures[0].check, MeshCheck::Skewness);
    assert!((q.failures[0].measured.unwrap() - 21.8552).abs() < 1e-4);
    assert_eq!(q.failures[0].count, Some(2));
    assert!((q.max_skewness.unwrap() - 21.8552).abs() < 1e-4);
}

/// A mesh with open cells (holes): one failure with its openness and count.
#[test]
fn open_cells_fixture_is_a_single_open_cells_failure() {
    let q = parse_check_mesh(&fixture("open-cells"));
    assert!(!q.valid);
    assert_eq!(q.failures.len(), 1);
    assert_eq!(q.failures[0].check, MeshCheck::OpenCells);
    assert!((q.failures[0].measured.unwrap() - 1.0).abs() < 1e-12);
    assert_eq!(q.failures[0].count, Some(2));
    // Open cells are a geometry problem, so the next step mentions geometry.
    assert!(q.failure_report().contains("geometry"));
}

/// A clean mesh: no failures, and the verdict stays valid.
#[test]
fn valid_fixture_has_no_failures() {
    let q = parse_check_mesh(&fixture("valid"));
    assert!(q.valid);
    assert!(q.failures.is_empty());
}
