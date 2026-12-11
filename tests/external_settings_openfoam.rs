//! Opt-in numerical check of the External volume's faces with
//! Slip/Symmetry or a No-slip wall, set face by face (#182), and of
//! second-order advection (#161, #185,
//! docs/validation.md#slip-sides-and-advection). These are verification
//! runs of the settings' physical effect, not validation against
//! experiment: they assert only #161's criteria (speed along a Slip face,
//! none through it, none on a wall; second order sharper than first) and
//! no docs/verification.md threshold. The Courant number and the speed on
//! the faces are printed and recorded in docs/validation.md, not asserted.
//! Needs the OpenFOAM Foundation 14 environment:
//!
//! `cargo test --release --test external_settings_openfoam -- --ignored --nocapture --test-threads 1`
//!
//! `FLUIDCRAFT_VERIFY_RANKS` (default 4) sets the rank count. Both tests mesh
//! the same small case through the app's External flow writer: a square
//! cylinder (10 mm side, 20 mm span) in a 160 × 60 × 30 mm External volume
//! at Re ≈ 200, with a wake refinement region. Run control and advection
//! are the Scenario's `solve_settings` as the Solve dialog saves them
//! (#183): a fixed 0.5 ms time step, the flow saved every 0.05 s, and
//! every saved time kept.
mod common;
#[path = "../src/test_dirs.rs"]
mod test_dirs;

use fluidcraft::{
    domain::{ExternalFaces, Face, RefinementRegion, Setup},
    fields::{self, Limits, Progress},
    flow_metrics,
    internal_flow::Boundary,
    of::{self, GeometryProfile},
    section::{Axis, Plane},
    solve_settings::{Advection, SolveSettings},
};
use std::path::{Path, PathBuf};

/// Inlet speed, m/s; with the default fluid's ν = 1.4e-5 m²/s and D this
/// gives Re = U D / ν ≈ 214.
const SPEED: f64 = 0.3;
/// The square cylinder's side, m; it spans z = 5…25 mm, centred at the origin in x and y.
const SIDE: f64 = 0.010;
/// The fixed time step, s: about 0.45 m/s at most over the smallest
/// cells (0.5 mm, the body's surface refinement) gives a Courant number
/// near 0.45. Each run prints the largest at its final time
/// (docs/validation.md records it).
const TIME_STEP: f64 = 0.0005;

fn ranks() -> usize {
    std::env::var("FLUIDCRAFT_VERIFY_RANKS")
        .map(|r| r.parse().expect("FLUIDCRAFT_VERIFY_RANKS"))
        .unwrap_or(4)
}

/// An ASCII STL of the axis-aligned box `min`…`max` (mm), facets outward.
fn box_stl(min: [f64; 3], max: [f64; 3]) -> String {
    let c = |i: usize| {
        [
            if i & 1 == 0 { min[0] } else { max[0] },
            if i & 2 == 0 { min[1] } else { max[1] },
            if i & 4 == 0 { min[2] } else { max[2] },
        ]
    };
    // Each face as four corners counter-clockwise seen from outside.
    let faces: [([f64; 3], [usize; 4]); 6] = [
        ([-1., 0., 0.], [0, 4, 6, 2]),
        ([1., 0., 0.], [1, 3, 7, 5]),
        ([0., -1., 0.], [0, 1, 5, 4]),
        ([0., 1., 0.], [2, 6, 7, 3]),
        ([0., 0., -1.], [0, 2, 3, 1]),
        ([0., 0., 1.], [4, 5, 7, 6]),
    ];
    let mut s = String::from("solid body\n");
    for (n, q) in faces {
        for tri in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
            s.push_str(&format!(
                "  facet normal {} {} {}\n    outer loop\n",
                n[0], n[1], n[2]
            ));
            for v in tri.map(c) {
                s.push_str(&format!("      vertex {} {} {}\n", v[0], v[1], v[2]));
            }
            s.push_str("    endloop\n  endfacet\n");
        }
    }
    s.push_str("endsolid body\n");
    s
}

/// The case: lengths in metres. 4 mm background cells, the app's surface
/// refinement (levels 2–3) on the body and 1 mm cells in the wake region.
/// The faces are a new External flow study's (a Pressure outlet on x-max,
/// Slip/Symmetry on the four along the flow) with a Velocity inlet of
/// [`SPEED`] on x-min and a No-slip wall on each face in `walls`.
fn setup(walls: &[Face]) -> Setup {
    let mut faces = ExternalFaces::default();
    faces.set(Face::XMin, Boundary::velocity(SPEED));
    for &face in walls {
        faces.set(face, Boundary::Wall {});
    }
    Setup {
        envelope_min: [-0.04, -0.03, 0.],
        envelope_max: [0.12, 0.03, 0.03],
        fluid_point: [-0.03, -0.02, 0.002],
        cell_size: 0.004,
        internal: None,
        refinement_regions: vec![RefinementRegion::Box {
            name: "wake".into(),
            min: [-0.01, -0.015, 0.],
            max: [0.09, 0.015, 0.03],
            cell_size: 0.001,
        }],
        refine_near_model: true,
        faces,
    }
}

/// The four faces along the flow.
const SIDES: [Face; 4] = [Face::YMin, Face::YMax, Face::ZMin, Face::ZMax];

struct Solved {
    case: PathBuf,
    mesh: fields::Mesh,
    time: String,
}

/// The Scenario's `solve_settings` as the Solve dialog saves them in the
/// document (#183): Control's Time step size, Stop time and Save interval
/// in seconds (Time steps to run left empty), and Solution control →
/// Advection. Second order is the default, so the dialog saves no
/// `advection` for it.
fn solve_settings(advection: Advection, end: f64) -> SolveSettings {
    let mut saved = serde_json::json!({
        "run_control": {
            "time_step": TIME_STEP,
            "stop_time": end,
            "save_interval": {"seconds": 0.05},
        },
    });
    if advection == Advection::FirstOrder {
        saved["advection"] = "first_order".into();
    }
    let settings: SolveSettings = serde_json::from_value(saved.clone()).unwrap();
    // The dialog's saved form of these settings is this entry.
    assert_eq!(serde_json::to_value(settings).unwrap(), saved);
    assert_eq!(settings.advection, advection);
    settings
}

/// Create, mesh and solve the case to `end` seconds, saving every 0.05 s
/// and keeping every saved time.
async fn solve(dir: &Path, walls: &[Face], advection: Advection, end: f64) -> Solved {
    let mm = SIDE * 1e3 / 2.;
    let stl = dir.join("body.stl");
    std::fs::write(&stl, box_stl([-mm, -mm, 5.], [mm, mm, 25.])).unwrap();
    let case = dir.join("case");
    of::create_case_with_setup(
        &case,
        false,
        Some(GeometryProfile {
            input: stl,
            scale: 0.001,
            solidcraft: None,
            add_layers: false,
        }),
        Some(&setup(walls)),
        &of::CaseOptions {
            solve: solve_settings(advection, end),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    of::mesh(&case).await.unwrap();
    fluidcraft::reports::execute(&case, "foamRun", ranks())
        .await
        .unwrap();
    let (limits, progress) = (Limits::default(), Progress::default());
    let mesh = fields::load_mesh(&case, &limits, &progress).unwrap();
    let time = latest(&case);
    let solved = Solved { case, mesh, time };
    // The Courant number U Δt / Δx at the final time, from OpenFOAM's
    // CourantNo function object: recorded, not asserted (#185).
    post_process(&solved, &solved.time, &["-func", "CourantNo"]);
    let co = largest_cell_value(&solved.case.join(&solved.time).join("Co"));
    println!(
        "{advection:?}, walls on {walls:?}: {} cells, final time {} s, Δt {TIME_STEP} s, largest Courant number {co:.3}",
        solved.mesh.cells, solved.time
    );
    solved
}

/// The largest cell value of an ASCII scalar field file. Read here rather
/// than with `fields::load_field`, which needs a field's dimensions and
/// CourantNo writes `Co` with none (`dimensions [];`).
fn largest_cell_value(path: &Path) -> f64 {
    let text = std::fs::read_to_string(path).unwrap();
    let field = &text[text.find("internalField").expect("internalField")..];
    let field = &field[..field.find(';').unwrap()];
    let values = match field.find('(') {
        Some(open) => &field[open + 1..field.rfind(')').unwrap()],
        None => field
            .trim_start_matches("internalField")
            .trim()
            .trim_start_matches("uniform"),
    };
    values
        .split_whitespace()
        .map(|v| v.parse::<f64>().unwrap())
        .fold(f64::MIN, f64::max)
}

fn latest(case: &Path) -> String {
    fields::times(case)
        .unwrap()
        .into_iter()
        .max_by(|a, b| a.parse::<f64>().unwrap().total_cmp(&b.parse().unwrap()))
        .unwrap()
}

/// Run OpenFOAM's `foamPostProcess` on the solved case's saved times
/// `time` (one time or a range `a:b`).
fn post_process(s: &Solved, time: &str, args: &[&str]) -> String {
    let out = std::process::Command::new("foamPostProcess")
        .args(["-time", time])
        .args(args)
        .current_dir(&s.case)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "foamPostProcess {args:?}: {text}");
    text
}

/// `operation` (`areaAverage`, `max`, `min`) over `patch` of the scalar
/// `field`, from the face values the solver's boundary conditions give
/// (OpenFOAM's `patchAverage` function object): `slip` writes no face
/// values, so they can't be read from the saved field.
fn patch_value(s: &Solved, patch: &str, field: &str, operation: &str) -> f64 {
    let text = post_process(
        s,
        &s.time,
        &[
            "-func",
            &format!("patchAverage(patch={patch}, fields=({field}), operation={operation})"),
        ],
    );
    let key = format!("{operation}({patch}) of {field} = ");
    let line = text
        .lines()
        .find_map(|l| l.trim().strip_prefix(key.as_str()))
        .unwrap_or_else(|| panic!("no `{key}` in:\n{text}"));
    line.trim().parse().unwrap()
}

/// Area-weighted mean and largest speed on `patch`, and its largest speed
/// through the patch (the velocity component along its normal).
fn face_speeds(s: &Solved, patch: &str) -> [f64; 3] {
    let normal = if patch.starts_with('z') { "Uz" } else { "Uy" };
    let through = (patch_value(s, patch, normal, "max").abs())
        .max(patch_value(s, patch, normal, "min").abs());
    [
        patch_value(s, patch, "mag(U)", "areaAverage"),
        patch_value(s, patch, "mag(U)", "max"),
        through,
    ]
}

/// The largest speed through a Slip/Symmetry face that still counts as
/// none, m/s. OpenFOAM's `slip` removes the velocity's normal component face
/// by face (U − n (n · U)), with the unit normal n computed in double
/// precision, so what is left is round-off: about 2.2e-16 (machine
/// epsilon) × the face speed, near 1e-16 m/s here. 1e-12 m/s is that
/// round-off with four orders of margin, not a physical bound (#185).
const ROUND_OFF: f64 = 1e-12;

/// Check the four faces along the flow after a solve with No-slip walls on
/// `walls` and Slip/Symmetry on the others (#161's first criterion): a
/// Slip face has non-zero speed along it and none through it; a wall has
/// zero velocity on its faces.
fn check_faces(label: &str, s: &Solved, walls: &[Face]) {
    post_process(s, &s.time, &["-funcs", "(mag(U) components(U))"]);
    for face in SIDES {
        let patch = face.patch();
        let [mean_t, max_t, max_n] = face_speeds(s, patch);
        println!(
            "{label} {patch} ({}): face speed mean {mean_t:.5} m/s ({:.1} % of inlet), max {max_t:.5} m/s; through the face max {max_n:.2e} m/s",
            if walls.contains(&face) { "wall" } else { "slip" },
            100. * mean_t / SPEED
        );
        if walls.contains(&face) {
            // noSlip fixes the face velocity at exactly zero.
            assert_eq!([max_t, max_n], [0., 0.], "{label} {patch}");
        } else {
            assert!(mean_t > 0., "{label} {patch}: no speed along the face");
            assert!(max_n < ROUND_OFF, "{label} {patch}: {max_n} m/s through");
        }
    }
}

/// Slip/Symmetry on the four faces along the flow carries the flow along
/// them; a No-slip wall on the same four faces holds it. Same case, 0.2 s
/// (0.4 flow-through times of the box), second order.
#[tokio::test]
#[ignore = "requires OpenFOAM 14 tools on PATH"]
async fn slip_faces_carry_the_flow_and_walls_hold_it() {
    let _lock = common::openfoam_lock::openfoam_lock();
    for (label, walls) in [("slip", &[][..]), ("wall", &SIDES[..])] {
        let dir = test_dirs::tempdir().unwrap();
        let s = solve(dir.path(), walls, Advection::SecondOrder, 0.2).await;
        check_faces(label, &s, walls);
    }
}

/// The ground plane: a No-slip wall on z-min alone, Slip/Symmetry on the
/// other three faces along the flow (#157's amendment). The wall holds the
/// flow on z-min only. Same case and run as above.
#[tokio::test]
#[ignore = "requires OpenFOAM 14 tools on PATH"]
async fn a_wall_on_z_min_alone_is_a_ground_plane() {
    let _lock = common::openfoam_lock::openfoam_lock();
    let dir = test_dirs::tempdir().unwrap();
    let walls = [Face::ZMin];
    let s = solve(dir.path(), &walls, Advection::SecondOrder, 0.2).await;
    check_faces("ground", &s, &walls);
}

/// The saved times from `from` seconds on, in order.
fn times_from(case: &Path, from: f64) -> Vec<String> {
    let mut times: Vec<String> = fields::times(case)
        .unwrap()
        .into_iter()
        .filter(|t| t.parse::<f64>().unwrap() >= from - 1e-9)
        .collect();
    times.sort_by(|a, b| a.parse::<f64>().unwrap().total_cmp(&b.parse().unwrap()));
    times
}

/// The largest vorticity magnitude and cross-stream speed |Uy| on the
/// section `x` metres downstream of the body's centre at `time`.
fn wake(s: &Solved, time: &str, x: f64) -> [f64; 2] {
    let (limits, progress) = (Limits::default(), Progress::default());
    let omega = fields::load_field(&s.mesh, time, "vorticity", &limits, &progress).unwrap();
    let u = fields::load_vectors(&s.mesh, time, "U", &limits, &progress).unwrap();
    let mut uy = fields::load_field(&s.mesh, time, "U", &limits, &progress).unwrap();
    uy.values = u.iter().map(|v| v[1].abs()).collect();
    let at = |f| {
        flow_metrics::section_stats(&s.mesh, f, Plane::axis(Axis::X, x))
            .unwrap()
            .max
    };
    [at(&omega), at(&uy)]
}

/// The same transient case with first- and with second-order advection:
/// second order smears the wake less, so its peak vorticity on sections
/// 1, 3 and 5 D behind the body is higher. 1.5 s (about 3 flow-through
/// times of the box); the peaks are the largest over the 11 saved times
/// from 1.0 s on, so one phase of an unsteady wake does not decide them.
#[tokio::test]
#[ignore = "requires OpenFOAM 14 tools on PATH"]
async fn second_order_keeps_the_wake_sharper_than_first_order() {
    let _lock = common::openfoam_lock::openfoam_lock();
    let sections = [1., 3., 5.].map(|d| SIDE / 2. + d * SIDE);
    let mut peaks = Vec::new();
    for advection in [Advection::FirstOrder, Advection::SecondOrder] {
        let dir = test_dirs::tempdir().unwrap();
        let s = solve(dir.path(), &[], advection, 1.5).await;
        // The solve reconstructs every saved time from the ranks (#291);
        // this re-runs reconstruction over the times from 1.0 s on as a
        // safeguard — reconstructPar overwrites existing times in place.
        let out = std::process::Command::new("reconstructPar")
            .args(["-time", "1:"])
            .current_dir(&s.case)
            .output()
            .unwrap();
        assert!(out.status.success(), "reconstructPar: {out:?}");
        let times = times_from(&s.case, 1.0);
        assert_eq!(times.len(), 11, "{times:?}");
        let range = format!("{}:{}", times[0], s.time);
        post_process(&s, &range, &["-func", "vorticity"]);
        let at: Vec<[f64; 2]> = sections
            .iter()
            .map(|&x| {
                times
                    .iter()
                    .map(|t| wake(&s, t, x))
                    .fold([0f64; 2], |m, v| [m[0].max(v[0]), m[1].max(v[1])])
            })
            .collect();
        for (x, [w, uy]) in sections.iter().zip(&at) {
            println!(
                "{advection:?}, x = {:.0} mm, {range} s: peak |vorticity| {w:.2} 1/s, peak |Uy| {uy:.4} m/s",
                x * 1e3
            );
        }
        peaks.push(at);
    }
    for (i, x) in sections.iter().enumerate() {
        let (first, second) = (peaks[0][i][0], peaks[1][i][0]);
        println!(
            "x = {:.0} mm: second / first order peak vorticity {:.3}",
            x * 1e3,
            second / first
        );
        assert!(second > first, "x = {x}: {second} vs {first}");
    }
}
