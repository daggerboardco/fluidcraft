//! Opt-in real saved-output contracts; set the case directory in an environment
//! variable. Nothing here writes to the case.
use fluidcraft::{
    fields::{self, Limits, Mesh, PatchKind, Progress},
    section,
};
use std::sync::atomic::AtomicBool;

fn case(var: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os(var).expect("case required"))
}

#[test]
#[ignore = "requires FLUIDCRAFT_SAVED_FIELD_CASE with real reconstructed saved output"]
fn inspect_real_saved_scalar_and_vector_without_tools() {
    let case = case("FLUIDCRAFT_SAVED_FIELD_CASE");
    let times: Vec<_> = fields::times(&case)
        .unwrap()
        .into_iter()
        .filter(|time| time.parse::<f64>().is_ok_and(|value| value > 0.0))
        .collect();
    assert!(!times.is_empty(), "completed nonzero output required");
    let mesh = fields::load_mesh(&case, &Limits::default(), &Progress::default()).unwrap();
    assert_eq!(mesh.source, case.canonicalize().unwrap());
    for time in &times {
        for name in ["p", "U"] {
            let data =
                fields::load_field(&mesh, time, name, &Limits::default(), &Progress::default())
                    .unwrap();
            assert_eq!(data.time, *time);
            assert_eq!(data.name, name);
            assert_eq!(data.vector, name == "U");
            assert_eq!(data.values.len(), mesh.cells);
            assert!(data.range.iter().all(|value| value.is_finite()));
        }
    }
}

fn face_area(mesh: &Mesh, f: usize) -> f64 {
    let face = mesh.faces.face(f);
    let mut n = [0.0; 3];
    for (k, &a) in face.iter().enumerate() {
        let (pa, pb) = (
            mesh.points[a as usize],
            mesh.points[face[(k + 1) % face.len()] as usize],
        );
        n[0] += (pa[1] - pb[1]) * (pa[2] + pb[2]);
        n[1] += (pa[2] - pb[2]) * (pa[0] + pb[0]);
        n[2] += (pa[0] - pb[0]) * (pa[1] + pb[1]);
    }
    0.5 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt()
}
/// Area-weighted mean of the owner-cell values over one kind of patch.
fn patch_mean(mesh: &Mesh, values: &[f64], kind: PatchKind) -> f64 {
    let (mut sum, mut area) = (0.0, 0.0);
    for p in mesh.patches.iter().filter(|p| p.kind == kind) {
        for f in p.start..p.start + p.len {
            let a = face_area(mesh, f);
            sum += values[mesh.owner[f] as usize] * a;
            area += a;
        }
    }
    sum / area
}
fn peak_rss_kib() -> Option<u64> {
    std::fs::read_to_string("/proc/self/status")
        .ok()?
        .lines()
        .find_map(|l| l.strip_prefix("VmHWM:"))?
        .trim()
        .trim_end_matches("kB")
        .trim()
        .parse()
        .ok()
}

/// Laminar internal-flow sanity check on a solved pipe case: inlet 0.1 m/s.
/// Values next to the inlet and outlet are cell-centred, so they differ a
/// little from the patch values.
#[test]
#[ignore = "requires FLUIDCRAFT_SECTION_CASE with a solved internal-flow pipe case"]
fn section_through_a_solved_pipe() {
    let case = case("FLUIDCRAFT_SECTION_CASE");
    let started = std::time::Instant::now();
    let mesh = fields::load_mesh(&case, &Limits::default(), &Progress::default()).unwrap();
    let mesh_time = started.elapsed();
    let time = fields::times(&case).unwrap().pop().unwrap();
    let names = fields::field_names(&case, &time).unwrap();
    assert!(names.contains(&("U".into(), true)) && names.contains(&("p".into(), false)));
    let t = std::time::Instant::now();
    let u =
        fields::load_field(&mesh, &time, "U", &Limits::default(), &Progress::default()).unwrap();
    let u_time = t.elapsed();
    let p =
        fields::load_field(&mesh, &time, "p", &Limits::default(), &Progress::default()).unwrap();
    let (axis, offset) = section::default_plane(&mesh.bounds);
    let t = std::time::Instant::now();
    let cut = section::cut(
        &mesh,
        section::Plane::axis(axis, offset),
        &AtomicBool::new(false),
    )
    .unwrap();
    let cut_time = t.elapsed();
    let su = cut.stats(&u).unwrap();
    let sp = cut.stats(&p).unwrap();
    let inlet = patch_mean(&mesh, &u.values, PatchKind::Inlet);
    let outlet = patch_mean(&mesh, &u.values, PatchKind::Outlet);
    let dp = patch_mean(&mesh, &p.values, PatchKind::Inlet)
        - patch_mean(&mesh, &p.values, PatchKind::Outlet);
    println!(
        "cells {} faces {} points {} patches {:?}\n\
         mesh load {:.2?}, U load {:.2?}, cut {:.2?}; mesh arrays {:.1} MB; peak RSS {:?} KiB\n\
         bounds {:?}\nplane {} = {offset:.6} m: {} polygons in {} cells, area {:.4e} m², open cells {}\n\
         |U| on plane: min {:.4e} max {:.4} mean {:.4} m/s\n\
         p on plane: min {:.4e} max {:.4e} mean {:.4e} {}\n\
         inlet-adjacent mean |U| {inlet:.4}, outlet-adjacent mean |U| {outlet:.4}, Δp (cell-adjacent) {dp:.4e}",
        mesh.cells,
        mesh.faces.len(),
        mesh.points.len(),
        mesh.patches.iter().map(|p| (&p.name, p.kind, p.len)).collect::<Vec<_>>(),
        mesh_time,
        u_time,
        cut_time,
        mesh.memory_bytes() as f64 / 1e6,
        peak_rss_kib(),
        mesh.bounds,
        axis.name(),
        cut.len(),
        su.cells,
        su.area,
        cut.open_cells,
        su.min,
        su.max,
        su.mean,
        sp.min,
        sp.max,
        sp.mean,
        p.units(),
    );
    assert_eq!(cut.open_cells, 0);
    assert!((0.095..0.105).contains(&inlet), "inlet {inlet}");
    assert!((0.095..0.106).contains(&outlet), "outlet {outlet}");
    assert!((0.15..0.2).contains(&su.max), "peak {}", su.max);
    assert!((0.015..0.024).contains(&dp), "Δp {dp}");
}
