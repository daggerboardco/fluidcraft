//! Opt-in check of the wall-layer criteria M1–M3 (#152): a circular pipe,
//! a square duct and an imported STEP part, each meshed through the app's
//! writer with ADR 0012's layer defaults (3 layers, Layer factor 0.45,
//! Layer gradation Auto 1.2), then measured per wall patch from the
//! mesher's own layer fields (`writeFlags (layerFields)`). The pipe and
//! the STEP part must pass every measure; the coarse square duct must be
//! flagged for the full layers it loses in its four corners, as
//! docs/boundary-layers.md records and M2 is there to flag. Needs the
//! OpenFOAM Foundation 14 environment; the STEP part also needs the STEP
//! converter:
//!
//! `cargo test --release --test wall_layers_openfoam -- --ignored --nocapture`
//!
//! `FLUIDCRAFT_KEEP_CASE=<dir>` keeps the cases there, for
//! `scripts/measure_layers.py` and `scripts/layer_criteria.py`.
mod common;
#[path = "../src/test_dirs.rs"]
mod test_dirs;

use fluidcraft::{
    domain::Setup,
    example::Definition,
    internal_flow::{fixtures, InternalFlow},
    of::{self, GeometryProfile},
    step_faces,
    wall_layers::{self, COVERED_AREA_MIN, FULL_AREA_MIN, THICKNESS_MEDIAN_MIN},
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const MILLIMETRE: f64 = 0.001;

/// Where this test's cases live: `FLUIDCRAFT_KEEP_CASE/<name>` when set,
/// else a temporary folder.
fn case_dir(name: &str) -> PathBuf {
    let dir = std::env::var_os("FLUIDCRAFT_KEEP_CASE")
        .map(PathBuf::from)
        .unwrap_or_else(|| test_dirs::tempdir().unwrap().keep());
    let dir = dir.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Create the case in `case` from the named-region STL `stl` (in
/// millimetres) with the app's writer, and mesh it: blockMesh,
/// snappyHexMesh and the checkMesh gate.
async fn mesh(case: &Path, stl: &Path, flow: InternalFlow) {
    let setup = Setup {
        internal: Some(flow),
        ..Default::default()
    };
    of::create_case_with_setup(
        case,
        false,
        Some(GeometryProfile {
            input: stl.to_path_buf(),
            scale: MILLIMETRE as f32,
            solidcraft: None,
            add_layers: false,
        }),
        Some(&setup),
        &Default::default(),
    )
    .await
    .unwrap();
    of::mesh(case).await.unwrap();
}

/// Every wall patch of the meshed case passes M1–M3 (docs/verification.md,
/// "Mesh acceptance: wall layers"), each measure asserted on the measured
/// values themselves.
fn assert_m1_to_m3(case: &Path) {
    let verdicts = wall_layers::verdicts(case).unwrap();
    assert!(
        !verdicts.is_empty(),
        "no wall patch was checked: {}",
        case.display()
    );
    for verdict in &verdicts {
        assert!(
            verdict.passed,
            "patch {}: {}",
            verdict.patch,
            verdict.reasons.join("; ")
        );
    }
    // The same three measures, on the numbers, per patch (#152's comments).
    let requested: BTreeMap<String, usize> = wall_layers::requested_layers(case)
        .unwrap()
        .into_iter()
        .collect();
    let measured = wall_layers::measure(case, &requested).unwrap();
    for (patch, count) in requested {
        let report = &measured[&patch];
        // M1: covered area — the share of the wall's area with at least one
        // layer, at least 95 %.
        let covered = report.covered_area / report.area;
        assert!(
            covered >= COVERED_AREA_MIN,
            "{patch}: M1 covered area {:.1} % < {:.0} %",
            covered * 100.,
            COVERED_AREA_MIN * 100.
        );
        // M2: full-layer area — the share with every requested layer, at
        // least 80 %.
        let full = report.area_by_count.get(&count).copied().unwrap_or(0.) / report.area;
        assert!(
            full >= FULL_AREA_MIN,
            "{patch}: M2 full-layer area {:.1} % < {:.0} %",
            full * 100.,
            FULL_AREA_MIN * 100.
        );
        // M3: thickness — the median, over covered faces, of the actual /
        // requested stack height, at least 0.75.
        let mut fractions = report.thickness_fractions.clone();
        assert!(!fractions.is_empty(), "{patch}: no covered face");
        fractions.sort_by(|a, b| a.total_cmp(b));
        let median = fractions[(fractions.len() - 1) / 2];
        assert!(
            median >= THICKNESS_MEDIAN_MIN,
            "{patch}: M3 thickness median {median:.2} < {THICKNESS_MEDIAN_MIN:.2}"
        );
        println!(
            "{patch}: {} faces, M1 {:.1} %, M2 {:.1} %, M3 {:.2}",
            report.faces,
            covered * 100.,
            full * 100.,
            median
        );
    }
}

/// A straight circular pipe (the app's generated fixture), 10 mm across
/// and 30 mm long, meshed at the default 0.5 mm cells with three wall
/// layers.
#[tokio::test]
#[ignore = "requires OpenFOAM 14 tools on PATH"]
async fn a_circular_pipe_meets_m1_to_m3() {
    let _lock = common::openfoam_lock::openfoam_lock();
    let dir = case_dir("pipe");
    let surface = fixtures::cylinder(5., 30., 64);
    let stl = dir.join("fluid.stl");
    std::fs::write(&stl, surface.to_ascii()).unwrap();
    mesh(&dir.join("case"), &stl, InternalFlow::default()).await;
    assert_m1_to_m3(&dir.join("case"));
}

/// A square duct (the app's generated fixture), 20 × 10 × 10 mm, meshed at
/// the default 0.5 mm cells with three wall layers. The coarse duct loses
/// full layers in its four corners (docs/boundary-layers.md): M2 flags
/// that, which is the intent, so the check must name the shortfall with
/// its measured values instead of passing it.
#[tokio::test]
#[ignore = "requires OpenFOAM 14 tools on PATH"]
async fn a_coarse_square_duct_is_flagged_for_its_corner_shortfall() {
    let _lock = common::openfoam_lock::openfoam_lock();
    let dir = case_dir("duct");
    let surface = fixtures::cuboid([0., 0., 0.], [20., 10., 10.]);
    let stl = dir.join("fluid.stl");
    std::fs::write(&stl, surface.to_ascii()).unwrap();
    mesh(&dir.join("case"), &stl, InternalFlow::default()).await;
    let case = dir.join("case");
    let verdicts = wall_layers::verdicts(&case).unwrap();
    assert!(
        !verdicts.is_empty(),
        "no wall patch was checked: {}",
        case.display()
    );
    let requested: BTreeMap<String, usize> = wall_layers::requested_layers(&case)
        .unwrap()
        .into_iter()
        .collect();
    let measured = wall_layers::measure(&case, &requested).unwrap();
    for (patch, count) in &requested {
        let report = &measured[patch];
        let covered = report.covered_area / report.area;
        let full = report.area_by_count.get(count).copied().unwrap_or(0.) / report.area;
        let mut fractions = report.thickness_fractions.clone();
        fractions.sort_by(|a, b| a.total_cmp(b));
        let median = fractions[(fractions.len() - 1) / 2];
        println!(
            "{patch}: {} faces, M1 {:.1} %, M2 {:.1} %, M3 {:.2}",
            report.faces,
            covered * 100.,
            full * 100.,
            median
        );
    }
    for verdict in &verdicts {
        assert!(
            !verdict.passed,
            "patch {} passed, but the coarse duct loses full layers in its corners",
            verdict.patch
        );
        assert!(
            verdict.reasons.iter().any(|r| r.contains("full depth")),
            "patch {}: M2 must name the corner shortfall: {:?}",
            verdict.patch,
            verdict.reasons
        );
    }
}

/// The pipe example's imported STEP part, meshed through the app's writer
/// with Autosize and three wall layers.
#[tokio::test]
#[ignore = "requires OpenFOAM 14 tools and the STEP converter on PATH"]
async fn an_imported_step_part_meets_m1_to_m3() {
    let _lock = common::openfoam_lock::openfoam_lock();
    let dir = case_dir("step");
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/pipe");
    let definition = Definition::read(&example).unwrap();
    let solidcraft = fluidcraft::geometry::locate_solidcraft(None).unwrap();
    let faces = step_faces::step_to_faces(&example.join(&definition.fluid_region), &solidcraft)
        .await
        .unwrap();
    let surface = step_faces::named_region(&faces, &definition.face_names()).unwrap();
    let stl = dir.join("fluid.stl");
    std::fs::write(&stl, surface.to_ascii()).unwrap();
    let flow = InternalFlow::default()
        .autosized(&surface, MILLIMETRE)
        .unwrap();
    mesh(&dir.join("case"), &stl, flow).await;
    assert_m1_to_m3(&dir.join("case"));
}
