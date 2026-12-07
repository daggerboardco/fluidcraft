//! A Plane's handle in the Results view (#195), as the External volume's
//! faces have theirs (#169): a click on a drawn Plane selects it, in step
//! with its row under Results and the Selected plane combo; the selected
//! Plane shows one handle at its centre with an arrow along its normal, and
//! dragging the handle moves the Plane along it, snapping to round values in
//! the study's length unit and staying within the fluid's extent, with its
//! offset shown as a dimension. A drag gives the offset the Plane offset
//! slider gives for the same value, and like the slider it is not a Setup
//! command: Planes are saved with the document's view, not its setup. The
//! slider and its arrow keys are the keyboard route.
use super::picture::{local, Projection};
use super::*;
use crate::drag_handle::{self, snap_step, snapped_within, AxisDrag, Dimension};

/// A Plane's handle being dragged: the Plane, its offset at the start, and
/// the drag along its normal on screen.
#[derive(Clone, Copy, Debug)]
pub(super) struct PlaneDrag {
    pub(super) id: u32,
    start: f64,
    drag: AxisDrag,
}

/// The selected Plane's handle as drawn: where, and how `reach` metres
/// along its normal draw on screen.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Handle {
    pub(crate) id: u32,
    pub(crate) at: egui::Pos2,
    pub(crate) along: egui::Vec2,
    reach: f64,
}

/// How long the handle's arrow is each way, in points.
const ARROW: f32 = 26.0;

impl View {
    /// The selected Plane's handle in the view `rect`, when it is shown: at
    /// the centre of the fluid's extent on the Plane.
    pub(super) fn plane_handle(&self, mesh: &Mesh, rect: Rect) -> Option<Handle> {
        let slice = self.slices.selected_slice().filter(|s| s.visible)?;
        let camera = Projection::new(rect, self.yaw, self.pitch, self.zoom, self.pan);
        let [lo, hi] = mesh.bounds;
        let mut centre: [f64; 3] = std::array::from_fn(|i| 0.5 * (lo[i] + hi[i]));
        centre[slice.axis.index()] = slice.offset;
        let extent = (0..3).map(|i| hi[i] - lo[i]).fold(0.0, f64::max);
        let reach = extent.max(f64::EPSILON) * 0.1;
        let normal = slice.axis.normal();
        let beyond: [f64; 3] = std::array::from_fn(|i| centre[i] + normal[i] * reach);
        let at = camera.screen(&local(&mesh.bounds, &centre));
        let along = camera.screen(&local(&mesh.bounds, &beyond)) - at;
        Some(Handle {
            id: slice.id,
            at,
            along,
            reach,
        })
    }

    /// Start dragging `handle`, grabbed at `at`. A Plane whose normal
    /// points at the view can't be dragged along it: that is said instead.
    pub(super) fn start_plane_drag(&mut self, handle: &Handle, at: egui::Pos2) {
        let Some(slice) = self.slices.get(handle.id).cloned() else {
            return;
        };
        match AxisDrag::new(at, handle.along, handle.reach) {
            Some(drag) => {
                self.plane_drag = Some(PlaneDrag {
                    id: handle.id,
                    start: slice.offset,
                    drag,
                });
                self.adjusting = true;
            }
            None => self.say(format!(
                "{} faces the view: turn the view to drag it, or use the Plane offset slider.",
                slice.name
            )),
        }
    }

    /// Move the dragged Plane to where the pointer `now` puts it along its
    /// normal: snapped to a round value in the study's length unit, within
    /// the fluid's extent, and stored as the slider stores the same value.
    pub(super) fn drag_plane(&mut self, drag: PlaneDrag, now: egui::Pos2, mesh: &Mesh) {
        let Some(axis) = self.slices.get(drag.id).map(|s| s.axis) else {
            return;
        };
        let length = self.length;
        let i = axis.index();
        let [lo, hi] = mesh.bounds;
        let diagonal = (0..3).map(|k| (hi[k] - lo[k]).powi(2)).sum::<f64>().sqrt();
        let step = snap_step(length.from_metres(diagonal));
        let wanted = length.from_metres(drag.start + drag.drag.moved(now));
        let range = (length.from_metres(lo[i]), length.from_metres(hi[i]));
        let shown = snapped_within(wanted, step, range);
        if let Some(slice) = self.slices.get_mut(drag.id) {
            slice.offset = length.to_metres(shown);
        }
    }

    /// The drag ended: the Plane's summary is said once it is cut, as after
    /// the slider's release.
    pub(super) fn end_plane_drag(&mut self) {
        if self.plane_drag.take().is_some() {
            self.adjusting = false;
            self.announce_section = true;
        }
    }

    /// The drawn Plane under `at`: the nearest the viewer of those drawn
    /// there.
    pub(super) fn plane_at(&self, at: egui::Pos2) -> Option<u32> {
        let scene = self.scene.as_ref()?;
        let (_, mesh) = self.projected.as_ref()?;
        let end = scene.slice_vertices.last()?.1;
        let vertices = &mesh.vertices;
        // Triangles are drawn far to near: the last one under the pointer
        // is the nearest.
        let hit = mesh.indices.as_chunks::<3>().0.iter().rev().find(|t| {
            t[0] < end && {
                let [a, b, c] = t.map(|v| vertices[v as usize].pos);
                inside(at, a, b, c)
            }
        })?;
        (scene.slice_vertices.iter())
            .find(|(_, end)| hit[0] < *end)
            .map(|(id, _)| *id)
    }

    /// The dragged Plane's offset as its dimension says it, in the study's
    /// length unit: "Plane 1: Y = 500 mm".
    pub(super) fn plane_dimension(&self, mesh: &Mesh) -> Option<String> {
        let drag = self.plane_drag?;
        let slice = self.slices.get(drag.id)?;
        let [lo, hi] = mesh.bounds;
        let diagonal = (0..3).map(|k| (hi[k] - lo[k]).powi(2)).sum::<f64>().sqrt();
        let step = snap_step(self.length.from_metres(diagonal));
        Some(format!(
            "{}: {} = {} {}",
            slice.name,
            slice.axis.name(),
            drag_handle::round_text(self.length.from_metres(slice.offset), step),
            self.length.symbol()
        ))
    }

    /// The handle, its arrow along the normal and, while it is dragged, the
    /// offset as a dimension beside it, clear of the compass and `legend`.
    pub(super) fn paint_plane_handle(
        &self,
        painter: &egui::Painter,
        handle: &Handle,
        hovered: bool,
        legend: Option<Rect>,
        mesh: &Mesh,
    ) {
        let active = hovered || self.plane_drag.is_some();
        drag_handle::paint_arrow(painter, handle.at, handle.along, ARROW, active);
        drag_handle::paint_handle(painter, handle.at, active);
        if let Some(text) = self.plane_dimension(mesh) {
            let items = [Dimension {
                line: [handle.at, handle.at],
                text,
            }];
            // Clear of the handle and its arrow, and of the legend.
            let tip = handle.along.normalized() * ARROW;
            let mut avoid = vec![
                drag_handle::hit_area(handle.at),
                drag_handle::hit_area(handle.at + tip),
                drag_handle::hit_area(handle.at - tip),
            ];
            avoid.extend(legend);
            let view = painter.clip_rect();
            if let Some(rects) = drag_handle::place_labels(painter, view, &avoid, &items, true) {
                #[cfg(test)]
                self.dimension_drawn.set(rects.first().copied());
                drag_handle::paint_labels(painter, &items, rects);
            }
        }
    }

    /// What the view's description says of the selected Plane's handle and
    /// its keyboard route.
    pub(super) fn handle_description(&self) -> String {
        match self.slices.selected_slice() {
            Some(s) if s.visible => format!(
                "{} is selected, with a handle at its centre: drag it to move the plane along its normal ({}), snapping to round values in {}. By keyboard, use the Plane offset slider beside the view; its arrow keys step it. Click a plane to select it. ",
                s.name,
                s.axis.name(),
                self.length.symbol()
            ),
            _ => String::new(),
        }
    }
}

/// Whether `p` is inside the triangle `a b c`, either way round.
fn inside(p: egui::Pos2, a: egui::Pos2, b: egui::Pos2, c: egui::Pos2) -> bool {
    let side = |u: egui::Pos2, v: egui::Pos2| (v - u).x * (p - u).y - (v - u).y * (p - u).x;
    let (d1, d2, d3) = (side(a, b), side(b, c), side(c, a));
    let negative = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let positive = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(negative && positive)
}

/// Tests and screenshot scenes: the handle as last drawn, the drag in
/// progress, and where a point of the fluid is drawn.
#[cfg(test)]
impl View {
    pub(crate) fn handle_drawn(&self) -> Option<Handle> {
        let (rect, _) = self.layout?;
        self.plane_handle(self.mesh.as_ref()?, rect)
    }
    pub(crate) fn plane_dragging(&self) -> Option<u32> {
        self.plane_drag.map(|d| d.id)
    }
    /// Where the point `p` (metres) is drawn in the view as last laid out.
    pub(crate) fn screen_point(&self, p: [f64; 3]) -> Option<egui::Pos2> {
        let (rect, _) = self.layout?;
        let camera = Projection::new(rect, self.yaw, self.pitch, self.zoom, self.pan);
        Some(camera.screen(&local(&self.mesh.as_ref()?.bounds, &p)))
    }
    /// How many points along the handle's normal move its Plane `metres`.
    pub(crate) fn handle_points(&self, metres: f64) -> Option<f32> {
        let handle = self.handle_drawn()?;
        Some(handle.along.length() * (metres / handle.reach) as f32)
    }
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "plane_handle_tests.rs"]
mod tests;
