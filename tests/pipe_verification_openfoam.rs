//! Opt-in numerical verification of internal flow on straight pipes against
//! theory (docs/internal-flow.md#verification); the thresholds are the
//! verification contract's (docs/verification.md). Needs the OpenFOAM
//! Foundation 14 environment:
//!
//! `cargo test --release --test pipe_verification_openfoam -- --ignored --nocapture --test-threads 1`
//!
//! `FLUIDCRAFT_VERIFY_RANKS` (default 4) sets the rank count. Each test meshes
//! a capped 10 mm pipe through the app's internal-flow engine, solves three
//! flow-through times and measures sections in the developed part.
mod common;
#[path = "../src/test_dirs.rs"]
mod test_dirs;

use fluidcraft::{
    domain::Setup,
    fields::{self, Limits, Progress},
    flow_metrics,
    internal_flow::{fixtures, Boundary, InternalFlow, Momentum},
    of::{self, GeometryProfile},
    section::{Axis, Plane},
};
use std::collections::BTreeMap;
use std::path::Path;

const DIAMETER_MM: f64 = 10.;

struct Solved {
    mesh: fields::Mesh,
    time: String,
    nu: f64,
}

fn ranks() -> usize {
    std::env::var("FLUIDCRAFT_VERIFY_RANKS")
        .map(|r| r.parse().expect("FLUIDCRAFT_VERIFY_RANKS"))
        .unwrap_or(4)
}

/// Create, mesh and solve a straight capped pipe of `length_mm` along z.
async fn solve(dir: &Path, length_mm: f64, flow: InternalFlow) -> Solved {
    let surface = fixtures::cylinder(DIAMETER_MM / 2., length_mm, 64);
    let stl = dir.join("pipe.stl");
    std::fs::write(&stl, surface.to_ascii()).unwrap();
    let case = dir.join("case");
    let setup = Setup {
        internal: Some(flow),
        ..Default::default()
    };
    of::create_case_with_setup(
        &case,
        false,
        Some(GeometryProfile {
            input: stl,
            scale: 0.001,
            solidcraft: None,
            add_layers: false,
        }),
        Some(&setup),
        &Default::default(),
    )
    .await
    .unwrap();
    let water = fluidcraft::materials::builtin("water")
        .unwrap()
        .evaluate(293.15, None)
        .unwrap();
    fluidcraft::materials::write_case(&case, &water).unwrap();
    of::mesh(&case).await.unwrap();
    fluidcraft::reports::execute(&case, "foamRun", ranks())
        .await
        .unwrap();
    let (limits, progress) = (Limits::default(), Progress::default());
    let mesh = fields::load_mesh(&case, &limits, &progress).unwrap();
    let time = fields::times(&case)
        .unwrap()
        .into_iter()
        .max_by(|a, b| a.parse::<f64>().unwrap().total_cmp(&b.parse().unwrap()))
        .unwrap();
    println!("{} cells, final time {time} s", mesh.cells);
    Solved {
        mesh,
        time,
        nu: water.kinematic_viscosity_m2_s,
    }
}

fn pipe(speed: f64, wall_layers: u32, momentum: Momentum) -> InternalFlow {
    InternalFlow {
        cell_size: 0.0005,
        wall_layers,
        momentum,
        boundaries: BTreeMap::from([
            ("inlet".into(), Boundary::velocity(speed)),
            ("outlet".into(), Boundary::pressure(0.)),
            ("wall".into(), Boundary::Wall {}),
        ]),
        ..InternalFlow::default()
    }
}

/// Section means of p at `z0` < `z1` (metres), the section area at z1, the
/// largest |U| there and the bulk velocity Q / A through the outlet.
struct Developed {
    gradient: f64,
    diameter: f64,
    centreline: f64,
    bulk: f64,
}

fn developed(s: &Solved, z0: f64, z1: f64) -> Developed {
    let (limits, progress) = (Limits::default(), Progress::default());
    let p = fields::load_field(&s.mesh, &s.time, "p", &limits, &progress).unwrap();
    let speed = fields::load_field(&s.mesh, &s.time, "U", &limits, &progress).unwrap();
    let u = fields::load_vectors(&s.mesh, &s.time, "U", &limits, &progress).unwrap();
    let at =
        |field, z| flow_metrics::section_stats(&s.mesh, field, Plane::axis(Axis::Z, z)).unwrap();
    let (p0, p1) = (at(&p, z0), at(&p, z1));
    let u1 = at(&speed, z1);
    Developed {
        gradient: (p0.mean - p1.mean) / (z1 - z0),
        diameter: (4. * u1.area / std::f64::consts::PI).sqrt(),
        centreline: u1.max,
        bulk: flow_metrics::patch_normal_velocity(&s.mesh, &u, "outlet").unwrap(),
    }
}

/// Fully developed laminar pipe flow at Re = 100: dp/dx = 32 ν U / D² and a
/// centreline speed of 2 U. The pipe is 150 mm (15 D); the entrance length is
/// about 0.05 Re D = 50 mm, so the sections are at 80 and 130 mm.
#[tokio::test]
#[ignore = "requires OpenFOAM 14 tools on PATH"]
async fn laminar_poiseuille_pipe_matches_theory() {
    let _lock = common::openfoam_lock::openfoam_lock();
    let dir = test_dirs::tempdir().unwrap();
    let speed = 0.01;
    let solved = solve(dir.path(), 150., pipe(speed, 3, Momentum::Laminar {})).await;
    let d = developed(&solved, 0.08, 0.13);
    let re = d.bulk * d.diameter / solved.nu;
    let theory = 32. * solved.nu * d.bulk / d.diameter.powi(2);
    let gradient_error = d.gradient / theory - 1.;
    let centre_error = d.centreline / (2. * d.bulk) - 1.;
    println!(
        "Poiseuille: Re {re:.1}, D {:.4} mm, bulk {:.5} m/s; dp/dx {:.5e} vs {theory:.5e} m/s² ({:+.2} %); centreline {:.5} vs {:.5} m/s ({:+.2} %)",
        d.diameter * 1e3,
        d.bulk,
        d.gradient,
        100. * gradient_error,
        d.centreline,
        2. * d.bulk,
        100. * centre_error
    );
    // Case preconditions, not V thresholds.
    assert!((re - 100.).abs() < 5., "Re {re}");
    // V1 and V2 (docs/verification.md).
    assert!(gradient_error.abs() < 0.03, "dp/dx error {gradient_error}");
    assert!(centre_error.abs() < 0.03, "centreline error {centre_error}");
}

/// Grid sensitivity of the laminar pipe, V3 in docs/verification.md: the
/// Poiseuille test's case on three of the app's own meshes, cell sizes 1.0,
/// 0.707 and 0.5 mm. The quantity is the developed pressure gradient over its
/// Hagen–Poiseuille value, 32 ν U / D², per mesh (1 is exact); the spread
/// between the three must be at most 2 %. The observed order, extrapolated
/// value and fine-mesh GCI (Celik et al. 2008) are printed when the sequence
/// is monotonic and are not an uncertainty otherwise (ADR 0025).
#[tokio::test]
#[ignore = "requires OpenFOAM 14 tools on PATH"]
async fn laminar_pipe_grid_convergence() {
    let _lock = common::openfoam_lock::openfoam_lock();
    use fluidcraft::grid_convergence::{three_meshes, Sample};
    let length = 0.150;
    let volume = std::f64::consts::PI * (DIAMETER_MM * 1e-3 / 2.).powi(2) * length;
    let mut samples = Vec::new();
    for cell in [0.0005, 0.0005 * std::f64::consts::SQRT_2, 0.001] {
        let dir = test_dirs::tempdir().unwrap();
        let mut flow = pipe(0.01, 3, Momentum::Laminar {});
        flow.cell_size = cell;
        let solved = solve(dir.path(), length * 1e3, flow).await;
        let d = developed(&solved, 0.08, 0.13);
        let theory = 32. * solved.nu * d.bulk / d.diameter.powi(2);
        let h = (volume / solved.mesh.cells as f64).cbrt();
        println!(
            "cell size {:.3} mm: {} cells, h {:.4} mm, dp/dx / theory {:.5}",
            cell * 1e3,
            solved.mesh.cells,
            h * 1e3,
            d.gradient / theory
        );
        samples.push(Sample {
            h,
            value: d.gradient / theory,
        });
    }
    assert!(samples.iter().all(|s| s.value.is_finite()), "{samples:?}");
    let values = samples.iter().map(|s| s.value);
    let spread = values.clone().fold(f64::MIN, f64::max) - values.fold(f64::MAX, f64::min);
    println!(
        "V3 spread of dp/dx / theory over three meshes: {:.3} %",
        100. * spread
    );
    match three_meshes(samples[0], samples[1], samples[2]) {
        Some(c) if c.monotonic => println!(
            "Monotonic: observed order {:.2}, extrapolated {:.5} ({:+.2} % from theory), GCI fine {:.3} %",
            c.order,
            c.extrapolated,
            100. * (c.extrapolated - 1.),
            100. * c.gci_fine
        ),
        Some(_) => println!("Not monotonic: no discretisation uncertainty is claimed"),
        None => println!("No grid convergence estimate (see three_meshes)"),
    }
    // V3 (docs/verification.md).
    assert!(spread <= 0.02, "spread over three meshes {spread}");
}

/// Wall y+ from the yPlus function object k-omega SST cases run
/// (`postProcessing/yPlus/<start>/yPlus.dat`): min, max and area-weighted
/// average on `patch` at the last write.
fn y_plus(case: &Path, patch: &str) -> [f64; 3] {
    let dir = case.join("postProcessing/yPlus");
    let start = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .next()
        .unwrap()
        .unwrap()
        .path();
    let text = std::fs::read_to_string(start.join("yPlus.dat")).unwrap();
    let line = text
        .lines()
        .rev()
        .find(|l| !l.starts_with('#') && l.split_whitespace().nth(1) == Some(patch))
        .unwrap_or_else(|| panic!("no y+ for {patch}:\n{text}"));
    let v: Vec<f64> = line
        .split_whitespace()
        .skip(2)
        .map(|x| x.parse().unwrap())
        .collect();
    [v[0], v[1], v[2]]
}

/// The pipe example's turbulent variant's Layer factor
/// (examples/pipe/example.json): with 5 layers grown by 1.2 on 0.5 mm cells
/// the first layer is 80.6 μm, its centre at y+ ≈ 2.5.
const TURBULENT_LAYER_FACTOR: f64 = 1.2;

/// Turbulent pipe flow at Re = 10,000 with k-omega SST and wall functions,
/// the turbulent variant's settings (0.5 mm cells, 5 wall layers, Layer
/// factor 1.2), in a 60 D
/// pipe. The flow is developed when the largest speed changes by less than
/// 1 % between the sections at 35 and 50 D. The friction factor
/// f = 2 D (dp/dx) / U² between them is compared with Blasius,
/// 0.316 Re^-¼, within 10 %, and the smooth-pipe Haaland value is printed
/// alongside. The wall y+ is measured with OpenFOAM's yPlus function object.
#[tokio::test]
#[ignore = "requires OpenFOAM 14 tools on PATH"]
async fn turbulent_pipe_friction_factor_matches_blasius() {
    let _lock = common::openfoam_lock::openfoam_lock();
    let dir = test_dirs::tempdir().unwrap();
    let solved = solve(
        dir.path(),
        600.,
        InternalFlow {
            layer_factor: TURBULENT_LAYER_FACTOR,
            ..pipe(1.0, 5, Momentum::SST_DEFAULT)
        },
    )
    .await;
    let d = developed(&solved, 0.35, 0.50);
    let upstream = developed(&solved, 0.30, 0.35).centreline;
    let development = d.centreline / upstream - 1.;
    let re = d.bulk * d.diameter / solved.nu;
    let f = 2. * d.diameter * d.gradient / d.bulk.powi(2);
    let blasius = 0.316 * re.powf(-0.25);
    let haaland = (-1.8 * (6.9 / re).log10()).powi(-2);
    let error = f / blasius - 1.;
    let [y_min, y_max, y_mean] = y_plus(&dir.path().join("case"), "wall");
    println!(
        "Turbulent: Re {re:.0}, D {:.4} mm, bulk {:.4} m/s; max |U| {:.4} m/s at 50 D vs {upstream:.4} at 35 D ({:+.2} %); f {f:.5} vs Blasius {blasius:.5} ({:+.2} %), Haaland {haaland:.5} ({:+.2} %); wall y+ min {y_min:.2} mean {y_mean:.2} max {y_max:.2}",
        d.diameter * 1e3,
        d.bulk,
        d.centreline,
        100. * development,
        100. * error,
        100. * (f / haaland - 1.)
    );
    // Case preconditions, not V thresholds.
    assert!((re - 10_000.).abs() < 500., "Re {re}");
    assert!(development.abs() < 0.01, "not developed: {development}");
    // V4 (docs/verification.md).
    assert!(error.abs() < 0.10, "friction factor error {error}");
    // V5 (docs/verification.md). Spalding's law holds at any y+; the first cell should sit in the
    // viscous/buffer region the layer settings aim for (nominal ≈ 2.5).
    assert!((1. ..=10.).contains(&y_mean), "mean y+ {y_mean}");
    assert!(y_max < 30., "max y+ {y_max}");
}
