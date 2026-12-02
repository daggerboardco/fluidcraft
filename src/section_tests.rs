use super::*;
use crate::fields::{Patch, PatchKind};
use crate::test_mesh;

fn no_cancel() -> AtomicBool {
    AtomicBool::new(false)
}
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9 * a.abs().max(1.0)
}
fn unit_plane(n: [f64; 3], through: [f64; 3]) -> Plane {
    let len = dot(&n, &n).sqrt();
    let normal = n.map(|v| v / len);
    Plane {
        normal,
        offset: dot(&normal, &through),
    }
}
/// One closed polyhedral cell from faces (all boundary).
fn single_cell(points: Vec<[f64; 3]>, faces: Vec<Vec<u32>>) -> Mesh {
    let n = faces.len();
    test_mesh::from_parts(
        points,
        faces,
        vec![0; n],
        vec![],
        vec![Patch {
            name: "walls".into(),
            kind: PatchKind::Wall,
            start: 0,
            len: n,
        }],
    )
}

#[test]
fn unit_cube_axis_cut_is_a_unit_square() {
    let mesh = test_mesh::grid([1, 1, 1], [0.0; 3], [1.0; 3]);
    let s = cut(&mesh, Plane::axis(Axis::Z, 0.3), &no_cancel()).unwrap();
    assert_eq!(s.len(), 1);
    assert_eq!(s.polygon(0).len(), 4);
    assert!(close(s.area(), 1.0));
    assert!(s.polygon(0).iter().all(|p| close(p[2], 0.3)));
    assert_eq!(s.open_cells, 0);
}

#[test]
fn unit_cube_diagonal_cut_is_a_regular_hexagon() {
    let mesh = test_mesh::grid([1, 1, 1], [0.0; 3], [1.0; 3]);
    let plane = unit_plane([1.0, 1.0, 1.0], [0.5; 3]);
    let s = cut(&mesh, plane, &no_cancel()).unwrap();
    assert_eq!(s.len(), 1);
    assert_eq!(s.polygon(0).len(), 6);
    assert!(close(s.area(), 3.0 * 3f64.sqrt() / 4.0), "{}", s.area());
    // Every vertex is an edge midpoint of the cube.
    for p in s.polygon(0) {
        let halves = p.iter().filter(|v| close(**v, 0.5)).count();
        assert_eq!(halves, 1, "{p:?}");
    }
}

#[test]
fn tetrahedron_cut_is_a_triangle() {
    let mesh = single_cell(
        vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        vec![vec![0, 2, 1], vec![0, 1, 3], vec![1, 2, 3], vec![2, 0, 3]],
    );
    let s = cut(&mesh, Plane::axis(Axis::Z, 0.5), &no_cancel()).unwrap();
    assert_eq!(s.len(), 1);
    assert_eq!(s.polygon(0).len(), 3);
    assert!(close(s.area(), 0.125));
}

#[test]
fn concave_cell_cut_gives_two_loops() {
    // An L-shaped prism; the plane x + y = 2.5 crosses both arms.
    let base = [
        [0.0, 0.0],
        [2.0, 0.0],
        [2.0, 1.0],
        [1.0, 1.0],
        [1.0, 2.0],
        [0.0, 2.0],
    ];
    let mut points = Vec::new();
    for z in [0.0, 1.0] {
        for b in base {
            points.push([b[0], b[1], z]);
        }
    }
    let mut faces = vec![(0..6).rev().collect::<Vec<u32>>(), (6..12).collect()];
    for k in 0..6u32 {
        let next = (k + 1) % 6;
        faces.push(vec![k, next, next + 6, k + 6]);
    }
    // Every starting vertex of the non-convex caps, so the pairing along the
    // cut line (not the order the face lists its vertices) is what matters.
    for start in 0..6 {
        let mut faces = faces.clone();
        faces[0].rotate_left(start);
        faces[1].rotate_left(start);
        let mesh = single_cell(points.clone(), faces);
        let plane = unit_plane([1.0, 1.0, 0.0], [1.25, 1.25, 0.0]);
        let s = cut(&mesh, plane, &no_cancel()).unwrap();
        assert_eq!(s.len(), 2, "start {start}: {s:?}");
        assert_eq!(s.cells, vec![0, 0]);
        assert_eq!(s.cell_count(), 1);
        assert!(close(s.area(), 2f64.sqrt()), "start {start}: {}", s.area());
        assert_eq!(s.open_cells, 0);
    }
}

#[test]
fn cells_that_only_touch_the_plane_are_not_counted() {
    // The plane x + y + z = 3 touches the unit cube only at (1, 1, 1).
    let mesh = test_mesh::grid([1, 1, 1], [0.0; 3], [1.0; 3]);
    let s = cut(&mesh, unit_plane([1.0; 3], [1.0; 3]), &no_cancel()).unwrap();
    assert!(s.is_empty(), "{s:?}");
    assert_eq!(s.open_cells, 0);
    // x + y = 1 in a 2×2×1 grid cuts the corner cell diagonally and only
    // touches its neighbours along edges: one cell, no zero-area polygons.
    let mesh = test_mesh::grid([2, 2, 1], [0.0; 3], [2.0, 2.0, 1.0]);
    let plane = unit_plane([1.0, 1.0, 0.0], [1.0, 0.0, 0.0]);
    let s = cut(&mesh, plane, &no_cancel()).unwrap();
    assert!(s.areas.iter().all(|a| *a > 1e-9), "{:?}", s.areas);
    assert_eq!(s.cell_count(), 1, "{:?}", s.cells);
    // x + y = 2 cuts two cells and touches the first one along its far
    // vertical edge, which used to add a zero-area polygon.
    let plane = unit_plane([1.0, 1.0, 0.0], [1.0, 1.0, 0.0]);
    let s = cut(&mesh, plane, &no_cancel()).unwrap();
    assert!(s.areas.iter().all(|a| *a > 1e-9), "{:?}", s.areas);
    assert_eq!(s.cell_count(), 2, "{:?}", s.cells);
}

#[test]
fn grid_axis_cut_area_and_cells() {
    let mesh = test_mesh::grid([4, 3, 2], [0.0; 3], [2.0, 1.5, 1.0]);
    let s = cut(&mesh, Plane::axis(Axis::Y, 0.6), &no_cancel()).unwrap();
    assert_eq!(s.len(), 4 * 2);
    assert_eq!(s.cell_count(), 8);
    assert!(close(s.area(), 2.0));
    assert_eq!(s.open_cells, 0);
}

#[test]
fn plane_through_grid_nodes_is_counted_once() {
    // y = 0.5 is a layer of nodes and faces: exactly one cell layer reports it.
    let mesh = test_mesh::grid([4, 2, 2], [0.0; 3], [2.0, 1.0, 1.0]);
    let s = cut(&mesh, Plane::axis(Axis::Y, 0.5), &no_cancel()).unwrap();
    assert_eq!(s.cell_count(), 8);
    assert!(close(s.area(), 2.0), "{}", s.area());
}

#[test]
fn grid_oblique_cut_matches_the_cube_hexagon() {
    let mesh = test_mesh::grid([3, 3, 3], [0.0; 3], [1.0; 3]);
    let s = cut(&mesh, unit_plane([1.0, 1.0, 1.0], [0.5; 3]), &no_cancel()).unwrap();
    assert!(close(s.area(), 3.0 * 3f64.sqrt() / 4.0), "{}", s.area());
    assert_eq!(s.open_cells, 0);
}

#[test]
fn plane_outside_the_mesh_is_empty() {
    let mesh = test_mesh::grid([2, 2, 2], [0.0; 3], [1.0; 3]);
    let s = cut(&mesh, Plane::axis(Axis::X, 3.0), &no_cancel()).unwrap();
    assert!(s.is_empty());
    let field = crate::fields::Field {
        source: Default::default(),
        time: "1".into(),
        name: "p".into(),
        vector: false,
        dimensions: [0.0; 7],
        values: vec![0.0; 8],
        range: [0.0, 0.0],
        density_kg_m3: None,
        density_error: None,
        gravity: None,
    };
    assert_eq!(s.stats(&field), None);
}

#[test]
fn stats_are_area_weighted() {
    // Cells 1 unit wide in x, the last twice as wide: value = cell index.
    let mut mesh = test_mesh::grid([3, 1, 1], [0.0; 3], [3.0, 1.0, 1.0]);
    for p in &mut mesh.points {
        if p[0] > 2.5 {
            p[0] = 4.0;
        }
    }
    let field = crate::fields::Field {
        source: Default::default(),
        time: "1".into(),
        name: "p".into(),
        vector: false,
        dimensions: [0.0; 7],
        values: vec![1.0, 2.0, 3.0],
        range: [1.0, 3.0],
        density_kg_m3: None,
        density_error: None,
        gravity: None,
    };
    let s = cut(&mesh, Plane::axis(Axis::Z, 0.5), &no_cancel()).unwrap();
    let st = s.stats(&field).unwrap();
    assert_eq!((st.min, st.max, st.cells), (1.0, 3.0, 3));
    assert!(close(st.area, 4.0));
    assert!(close(st.mean, (1.0 + 2.0 + 3.0 * 2.0) / 4.0));
}

#[test]
fn default_plane_is_normal_to_the_smallest_extent_through_the_centre() {
    assert_eq!(
        default_plane(&[[0.0, 0.0, 0.0], [2.0, 0.5, 1.0]]),
        (Axis::Y, 0.25)
    );
    assert_eq!(
        default_plane(&[[-1.0, -1.0, 4.0], [1.0, 1.0, 5.0]]),
        (Axis::Z, 4.5)
    );
    assert_eq!(
        default_plane(&[[-0.25, -3.0, -2.0], [0.75, 3.0, 2.0]]),
        (Axis::X, 0.25)
    );
    // Ties take the first axis.
    assert_eq!(default_plane(&[[0.0; 3], [1.0; 3]]), (Axis::X, 0.5));
    // A bent pipe in the x–z plane: the y-normal midplane shows both bends.
    let (axis, offset) = default_plane(&[[-0.06, -0.0125, -0.01], [0.06, 0.0125, 0.19]]);
    assert_eq!(axis, Axis::Y);
    assert!(offset.abs() < 1e-12);
    // Rounding residue of a symmetric region (the meshed pipe example) reads 0.
    let pipe = [
        [-0.0050005070250132, -0.00500050702503468, 0.0],
        [0.0726773734615547, 0.00500050702605491, 0.2127],
    ];
    assert_eq!(default_plane(&pipe), (Axis::Y, 0.0));
    assert_eq!(centre(&pipe, Axis::Y), 0.0);
    assert_eq!(centre(&pipe, Axis::X), 0.5 * (pipe[0][0] + pipe[1][0]));
}

#[test]
fn cancelled_cut_returns_cancelled() {
    let mesh = test_mesh::grid([2, 2, 2], [0.0; 3], [1.0; 3]);
    let cancel = AtomicBool::new(true);
    let e = cut(&mesh, Plane::axis(Axis::X, 0.5), &cancel).unwrap_err();
    assert!(e.is::<crate::fields::Cancelled>());
}
