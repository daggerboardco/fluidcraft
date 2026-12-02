//! Integral flow quantities from a saved case: patch means, patch fluxes and
//! section statistics. Used for reference values and numerical verification
//! (docs/internal-flow.md#verification); reads files only, never runs tools.
use crate::fields::Mesh;
use crate::section::{self, Plane};
use anyhow::{Context, Result};
use std::sync::atomic::AtomicBool;

/// Area vector of face `face`, along its owner-to-outside normal: half the
/// sum of the cross products of consecutive vertices (exact for planar faces).
pub fn face_area_vector(mesh: &Mesh, face: usize) -> [f64; 3] {
    let labels = mesh.faces.face(face);
    let mut s = [0.0; 3];
    for (i, &a) in labels.iter().enumerate() {
        let p = mesh.points[a as usize];
        let q = mesh.points[labels[(i + 1) % labels.len()] as usize];
        s[0] += 0.5 * (p[1] * q[2] - p[2] * q[1]);
        s[1] += 0.5 * (p[2] * q[0] - p[0] * q[2]);
        s[2] += 0.5 * (p[0] * q[1] - p[1] * q[0]);
    }
    s
}

fn norm(v: [f64; 3]) -> f64 {
    v[0].hypot(v[1]).hypot(v[2])
}

fn patch_faces(mesh: &Mesh, patch: &str) -> Result<std::ops::Range<usize>> {
    let p = mesh
        .patches
        .iter()
        .find(|p| p.name == patch)
        .with_context(|| format!("the mesh has no patch `{patch}`"))?;
    anyhow::ensure!(p.len > 0, "patch `{patch}` has no faces");
    Ok(p.start..p.start + p.len)
}

/// Area of patch `patch`.
pub fn patch_area(mesh: &Mesh, patch: &str) -> Result<f64> {
    Ok(patch_faces(mesh, patch)?
        .map(|f| norm(face_area_vector(mesh, f)))
        .sum())
}

/// Area-weighted mean over patch `patch` of the cell values next to it: the
/// patch value for a zeroGradient condition, such as p at a velocity inlet.
pub fn patch_mean(mesh: &Mesh, values: &[f64], patch: &str) -> Result<f64> {
    let (mut sum, mut area) = (0.0, 0.0);
    for f in patch_faces(mesh, patch)? {
        let a = norm(face_area_vector(mesh, f));
        sum += a * values[mesh.owner[f] as usize];
        area += a;
    }
    Ok(sum / area)
}

/// Mean velocity through patch `patch` along its outward normal, Q / A, from
/// the cell velocities next to it: positive for outflow. For a zeroGradient
/// outflow (inletOutlet) this is the patch flux.
pub fn patch_normal_velocity(mesh: &Mesh, u: &[[f64; 3]], patch: &str) -> Result<f64> {
    let (mut flux, mut area) = (0.0, 0.0);
    for f in patch_faces(mesh, patch)? {
        let s = face_area_vector(mesh, f);
        let v = u[mesh.owner[f] as usize];
        flux += v[0] * s[0] + v[1] * s[1] + v[2] * s[2];
        area += norm(s);
    }
    Ok(flux / area)
}

/// Section statistics of `values` on `plane`: minimum, maximum and
/// area-weighted mean over the cut cells.
pub fn section_stats(
    mesh: &Mesh,
    field: &crate::fields::Field,
    plane: Plane,
) -> Result<section::Stats> {
    let cut = section::cut(mesh, plane, &AtomicBool::new(false))?;
    cut.stats(field)
        .with_context(|| "the plane does not cut the mesh".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::section::Axis;
    use crate::test_mesh;

    /// A 2 × 1 × 1 duct of 4 × 2 × 2 cells: inlet at x = 0, outlet at x = 2.
    fn duct() -> Mesh {
        test_mesh::grid([4, 2, 2], [0., 0., 0.], [2., 1., 1.])
    }
    fn centres(mesh: &Mesh) -> Vec<[f64; 3]> {
        (0..mesh.cells)
            .map(|c| {
                let (i, j, k) = (c % 4, (c / 4) % 2, c / 8);
                [
                    0.25 + 0.5 * i as f64,
                    0.25 + 0.5 * j as f64,
                    0.25 + 0.5 * k as f64,
                ]
            })
            .collect()
    }

    #[test]
    fn patch_areas_and_outward_normals() {
        let mesh = duct();
        assert!((patch_area(&mesh, "inlet").unwrap() - 1.).abs() < 1e-12);
        assert!((patch_area(&mesh, "outlet").unwrap() - 1.).abs() < 1e-12);
        let u = vec![[2., 0.5, 0.]; mesh.cells];
        let out = patch_normal_velocity(&mesh, &u, "outlet").unwrap();
        let inn = patch_normal_velocity(&mesh, &u, "inlet").unwrap();
        assert!((out - 2.).abs() < 1e-12, "{out}");
        assert!((inn + 2.).abs() < 1e-12, "{inn}");
        assert!(patch_area(&mesh, "missing").is_err());
    }

    #[test]
    fn patch_mean_weights_the_adjacent_cells_by_area() {
        let mesh = duct();
        let p: Vec<f64> = centres(&mesh).iter().map(|c| 10. - c[0] + c[1]).collect();
        // Inlet cells: x = 0.25, y = 0.25 or 0.75 with equal areas.
        let mean = patch_mean(&mesh, &p, "inlet").unwrap();
        assert!((mean - 10.25).abs() < 1e-12, "{mean}");
    }

    #[test]
    fn section_stats_on_an_axis_plane() {
        let mesh = duct();
        let values: Vec<f64> = centres(&mesh).iter().map(|c| c[1]).collect();
        let field = crate::fields::Field {
            source: mesh.source.clone(),
            time: "1".into(),
            name: "p".into(),
            vector: false,
            dimensions: [0.; 7],
            values,
            range: [0.25, 0.75],
            density_kg_m3: None,
            density_error: None,
            gravity: None,
        };
        let s = section_stats(&mesh, &field, Plane::axis(Axis::X, 1.1)).unwrap();
        assert!(
            (s.max - 0.75).abs() < 1e-12 && (s.mean - 0.5).abs() < 1e-12,
            "{s:?}"
        );
    }

    #[test]
    fn vectors_load_with_their_components() {
        let dir = tempfile::tempdir().unwrap();
        let mesh = duct();
        test_mesh::write_mesh(dir.path(), &mesh, test_mesh::Style::Ascii, false);
        let u: Vec<[f64; 3]> = (0..mesh.cells).map(|c| [c as f64, -1., 0.5]).collect();
        test_mesh::write_field(
            dir.path(),
            "1",
            "U",
            test_mesh::Style::Ascii,
            false,
            &[],
            &u,
        );
        let limits = crate::fields::Limits::default();
        let progress = crate::fields::Progress::default();
        let loaded = crate::fields::load_mesh(dir.path(), &limits, &progress).unwrap();
        let back = crate::fields::load_vectors(&loaded, "1", "U", &limits, &progress).unwrap();
        assert_eq!(back, u);
        assert!(crate::fields::load_vectors(&loaded, "1", "p", &limits, &progress).is_err());
    }

    /// The duct graded in y (nodes at y = 0, 0.25, 1), so the outlet faces
    /// next to j = 0 cells have a third of the area of those next to j = 1.
    fn graded() -> Mesh {
        let mut mesh = duct();
        for p in &mut mesh.points {
            p[1] *= p[1];
        }
        mesh
    }
    fn row(c: usize) -> usize {
        (c / 4) % 2
    }

    #[test]
    fn graded_outlet_flux_weights_oblique_velocities_by_face_area() {
        let mesh = graded();
        assert!((patch_area(&mesh, "outlet").unwrap() - 1.).abs() < 1e-12);
        let faces = patch_faces(&mesh, "outlet").unwrap();
        let areas: Vec<f64> = faces.map(|f| norm(face_area_vector(&mesh, f))).collect();
        assert!(areas.iter().any(|a| (a - 0.125).abs() < 1e-12), "{areas:?}");
        assert!(areas.iter().any(|a| (a - 0.375).abs() < 1e-12), "{areas:?}");
        // Normal components 1 and 3 m/s, with large tangential components.
        let u: Vec<[f64; 3]> = (0..mesh.cells)
            .map(|c| [if row(c) == 0 { 1. } else { 3. }, 0.7, -0.3])
            .collect();
        // Q = 2 (0.125 × 1 + 0.375 × 3) = 2.5 over 1 m².
        let out = patch_normal_velocity(&mesh, &u, "outlet").unwrap();
        assert!((out - 2.5).abs() < 1e-12, "{out}");
        let inn = patch_normal_velocity(&mesh, &u, "inlet").unwrap();
        assert!((inn + 2.5).abs() < 1e-12, "{inn}");
    }

    #[test]
    fn graded_patch_mean_weights_by_face_area() {
        let mesh = graded();
        let p: Vec<f64> = (0..mesh.cells)
            .map(|c| if row(c) == 0 { 10. } else { 20. })
            .collect();
        // 0.25 × 10 + 0.75 × 20.
        let mean = patch_mean(&mesh, &p, "inlet").unwrap();
        assert!((mean - 17.5).abs() < 1e-12, "{mean}");
    }
}
