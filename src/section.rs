//! Plane sections through a polyhedral mesh: the polygon where a plane cuts
//! each cell, with the cell's value (cell-centred, not interpolated).
//!
//! Each face that the plane crosses gives one or more segments whose ends are
//! identified by the mesh edge they lie on; a cell's segments are chained by
//! those edge identities into closed loops, so no floating-point matching is
//! needed. A point lying exactly on the plane counts as being on its positive
//! side, which keeps every loop closed.
use crate::fields::{Field, Mesh};
use anyhow::{ensure, Result};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}
impl Axis {
    pub const ALL: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];
    pub fn index(self) -> usize {
        self as usize
    }
    pub fn name(self) -> &'static str {
        ["X", "Y", "Z"][self.index()]
    }
    pub fn normal(self) -> [f64; 3] {
        let mut n = [0.0; 3];
        n[self.index()] = 1.0;
        n
    }
}

/// The plane `normal · x = offset`, with a unit normal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    pub normal: [f64; 3],
    pub offset: f64,
}
impl Plane {
    pub fn axis(axis: Axis, offset: f64) -> Self {
        Self {
            normal: axis.normal(),
            offset,
        }
    }
    fn distance(&self, p: &[f64; 3]) -> f64 {
        dot(&self.normal, p) - self.offset
    }
}

/// The default section of a region with bounds `[min, max]`: normal to the
/// smallest extent (the first such axis on a tie), through the centre.
pub fn default_plane(bounds: &[[f64; 3]; 2]) -> (Axis, f64) {
    let extent = |a: Axis| bounds[1][a.index()] - bounds[0][a.index()];
    let axis = Axis::ALL.into_iter().fold(
        Axis::X,
        |best, a| if extent(a) < extent(best) { a } else { best },
    );
    (axis, centre(bounds, axis))
}

/// The centre of `bounds` along `axis`. Rounding residue of a symmetric region
/// (below a billionth of its extent) reads exactly 0.
pub fn centre(bounds: &[[f64; 3]; 2], axis: Axis) -> f64 {
    let i = axis.index();
    let (lo, hi) = (bounds[0][i], bounds[1][i]);
    let c = 0.5 * (lo + hi);
    if c.abs() <= 1e-9 * (hi - lo).abs() {
        0.0
    } else {
        c
    }
}

/// Section polygons: polygon `k` has vertices
/// `points[offsets[k]..offsets[k + 1]]` and lies in cell `cells[k]`.
#[derive(Debug, Default, Clone)]
pub struct Section {
    pub plane: Option<Plane>,
    pub points: Vec<[f64; 3]>,
    pub offsets: Vec<u32>,
    pub cells: Vec<u32>,
    pub areas: Vec<f64>,
    /// Cells whose cut did not close into a loop (open or damaged cells).
    pub open_cells: usize,
}
impl Section {
    pub fn len(&self) -> usize {
        self.cells.len()
    }
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }
    pub fn polygon(&self, k: usize) -> &[[f64; 3]] {
        &self.points[self.offsets[k] as usize..self.offsets[k + 1] as usize]
    }
    pub fn area(&self) -> f64 {
        self.areas.iter().sum()
    }
    /// Number of distinct cells cut.
    pub fn cell_count(&self) -> usize {
        let mut c = self.cells.clone();
        c.dedup();
        c.len()
    }
    /// Minimum, maximum and area-weighted mean of `field` over the section.
    pub fn stats(&self, field: &Field) -> Option<Stats> {
        if self.is_empty() {
            return None;
        }
        let mut s = Stats {
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
            mean: 0.0,
            area: 0.0,
            cells: self.cell_count(),
        };
        for (cell, area) in self.cells.iter().zip(&self.areas) {
            let v = *field.values.get(*cell as usize)?;
            s.min = s.min.min(v);
            s.max = s.max.max(v);
            s.mean += v * area;
            s.area += area;
        }
        s.mean = if s.area > 0.0 {
            s.mean / s.area
        } else {
            self.cells
                .iter()
                .map(|c| field.values[*c as usize])
                .sum::<f64>()
                / self.len() as f64
        };
        Some(s)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    pub min: f64,
    pub max: f64,
    /// Area-weighted mean.
    pub mean: f64,
    pub area: f64,
    pub cells: usize,
}

fn dot(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: &[f64; 3], b: &[f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// A crossing point, identified by its mesh edge (lower label first).
#[derive(Clone, Copy)]
struct Crossing {
    edge: (u32, u32),
    point: [f64; 3],
}
struct Segment {
    cell: u32,
    ends: [Crossing; 2],
}

/// Cuts `mesh` with `plane`. `cancel` is polled; a cancelled cut returns an
/// error.
pub fn cut(mesh: &Mesh, plane: Plane, cancel: &AtomicBool) -> Result<Section> {
    let side = |p: u32| plane.distance(&mesh.points[p as usize]) >= 0.0;
    let mut segments = Vec::new();
    let mut crossings: Vec<(f64, Crossing)> = Vec::new();
    for f in 0..mesh.faces.len() {
        if f % 65_536 == 0 {
            ensure!(!cancel.load(Ordering::Relaxed), crate::fields::Cancelled);
        }
        let face = mesh.faces.face(f);
        let first = side(face[0]);
        if face.iter().all(|&p| side(p) == first) {
            continue;
        }
        crossings.clear();
        // Newell normal of the face, for ordering crossings along the cut line.
        let mut normal = [0.0; 3];
        for (k, &a) in face.iter().enumerate() {
            let b = face[(k + 1) % face.len()];
            let (pa, pb) = (&mesh.points[a as usize], &mesh.points[b as usize]);
            normal[0] += (pa[1] - pb[1]) * (pa[2] + pb[2]);
            normal[1] += (pa[2] - pb[2]) * (pa[0] + pb[0]);
            normal[2] += (pa[0] - pb[0]) * (pa[1] + pb[1]);
            if side(a) != side(b) {
                let (lo, hi) = if a < b { (a, b) } else { (b, a) };
                let (pl, ph) = (&mesh.points[lo as usize], &mesh.points[hi as usize]);
                let (dl, dh) = (plane.distance(pl), plane.distance(ph));
                let t = dl / (dl - dh);
                let point = std::array::from_fn(|i| pl[i] + (ph[i] - pl[i]) * t);
                crossings.push((
                    0.0,
                    Crossing {
                        edge: (lo, hi),
                        point,
                    },
                ));
            }
        }
        if crossings.len() > 2 {
            // A non-convex face: pair crossings in order along the cut line.
            let line = cross(&plane.normal, &normal);
            for c in &mut crossings {
                c.0 = dot(&line, &c.1.point);
            }
            crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        for [a, b] in crossings.as_chunks::<2>().0 {
            let ends = [a.1, b.1];
            segments.push(Segment {
                cell: mesh.owner[f],
                ends,
            });
            if let Some(&n) = mesh.neighbour.get(f) {
                segments.push(Segment { cell: n, ends });
            }
        }
    }
    ensure!(!cancel.load(Ordering::Relaxed), crate::fields::Cancelled);
    segments.sort_unstable_by_key(|s| s.cell);
    let mut section = Section {
        plane: Some(plane),
        offsets: vec![0],
        ..Default::default()
    };
    let mut start = 0;
    while start < segments.len() {
        let cell = segments[start].cell;
        let mut end = start;
        while end < segments.len() && segments[end].cell == cell {
            end += 1;
        }
        chain(&segments[start..end], cell, &plane, &mut section);
        start = end;
    }
    Ok(section)
}

/// Loops with area at most this fraction of their squared perimeter are
/// degenerate (zero-area touches), independent of the mesh scale.
const DEGENERATE: f64 = 1e-9;

/// Chains one cell's segments into closed loops and appends them.
fn chain(segments: &[Segment], cell: u32, plane: &Plane, out: &mut Section) {
    let mut used = vec![false; segments.len()];
    for first in 0..segments.len() {
        if used[first] {
            continue;
        }
        used[first] = true;
        let begin = segments[first].ends[0].edge;
        let mut loop_points = vec![segments[first].ends[0].point];
        let mut at = segments[first].ends[1];
        let mut closed = false;
        while loop_points.len() <= segments.len() {
            if at.edge == begin {
                closed = true;
                break;
            }
            loop_points.push(at.point);
            let next = (0..segments.len())
                .find(|&k| !used[k] && segments[k].ends.iter().any(|e| e.edge == at.edge));
            let Some(k) = next else { break };
            used[k] = true;
            let s = &segments[k];
            at = if s.ends[0].edge == at.edge {
                s.ends[1]
            } else {
                s.ends[0]
            };
        }
        if !closed || loop_points.len() < 3 {
            out.open_cells += 1;
            continue;
        }
        // Area from the Newell sum projected on the plane normal.
        let mut sum = [0.0; 3];
        for (k, p) in loop_points.iter().enumerate() {
            let q = &loop_points[(k + 1) % loop_points.len()];
            let c = cross(p, q);
            for i in 0..3 {
                sum[i] += c[i];
            }
        }
        let area = 0.5 * dot(&sum, &plane.normal).abs();
        // A cell that only touches the plane (at a vertex or an edge) gives a
        // degenerate loop; it is not cut and must not count in the statistics.
        let perimeter: f64 = (0..loop_points.len())
            .map(|k| {
                let (p, q) = (&loop_points[k], &loop_points[(k + 1) % loop_points.len()]);
                (0..3).map(|i| (q[i] - p[i]).powi(2)).sum::<f64>().sqrt()
            })
            .sum();
        if area <= DEGENERATE * perimeter * perimeter {
            continue;
        }
        out.points.extend_from_slice(&loop_points);
        out.offsets.push(out.points.len() as u32);
        out.cells.push(cell);
        out.areas.push(area);
    }
}

#[cfg(test)]
#[path = "section_tests.rs"]
mod tests;
