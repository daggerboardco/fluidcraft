//! External flow's External volume in the 3D view (#184, docs/adr/0010): on
//! the Boundary conditions branch its six faces are drawn translucent and
//! outlined over the model, each in its condition's colour (stripes for a
//! condition, grey for a no-slip wall) with a legend. A click on a face
//! selects it, in step with its row under Boundary conditions in the Design
//! study tree; right-click, Shift+F10 or the Menu key offers Boundary
//! condition… for it. The tree's rows stay the keyboard and screen-reader
//! route to the same faces.
//!
//! The faces are drawn and picked by the same depth buffer and face cache
//! as a STEP model's faces ([`super::face_picking`]); a second cache holds
//! the box, framed with the model so both share one camera, and the view's
//! Fit takes in the whole box. The box is the size set under Geometry, or
//! the box the case generates around the model
//! ([`fluidcraft::meshing::generated_box`]) until a document saved without
//! its size is settled (#169).
//!
//! On every other Setup branch (#169) the box is a light outline, so the
//! model and the room around it can be seen, framed the same. A click on the
//! box selects it, as its row under Geometry does, and Geometry shows its
//! settings beside the view. The selected box has a handle on each face:
//! dragging one moves that face along its normal, snapping to round values
//! in the study's length unit, with the clearance shown as a dimension, and
//! each drag is one Move External volume face command. The typed fields in
//! the settings are the keyboard route to the same box.
use super::face_picking::{self, Hint};
use super::*;
use fluidcraft::domain::Face;
use fluidcraft::meshing::BoundingBox;
use fluidcraft::step_faces::FaceGroup;
use std::sync::Arc;

/// How near a handle the pointer must be to grab it, in points.
pub(super) const HANDLE_REACH: f32 = 10.0;
/// A handle's radius, in points.
const HANDLE_RADIUS: f32 = 6.0;

/// A face handle being dragged (#169): the face, where it and the pointer
/// were when the drag started, and how far one metre along the face's
/// outward normal moves on screen.
#[derive(Clone, Copy, Debug)]
pub(super) struct VolumeDrag {
    pub(super) face: Face,
    /// The face's coordinate on its axis at the start.
    start: f64,
    /// The pointer at the start.
    from: egui::Pos2,
    /// The outward normal on screen: unit direction and points per metre.
    direction: egui::Vec2,
    per_metre: f32,
}

/// The round step a dragged face snaps to, in the study's length unit: a
/// power of ten about a fiftieth of `size` (the box's diagonal), in that
/// unit.
pub(super) fn snap_step(size_in_unit: f64) -> f64 {
    10f64.powf((size_in_unit / 50.).max(f64::MIN_POSITIVE).log10().floor())
}

/// `value` rounded to the nearest multiple of `step`.
pub(super) fn snapped(value: f64, step: f64) -> f64 {
    (value / step).round() * step
}

/// What the view says on External flow's Boundary conditions branch while
/// the box can't be drawn: the model it is generated around has no current
/// preview, so its size is not known.
pub(super) const PREVIEW_FOR_VOLUME: &str = "Preview geometry to draw the External volume";

impl Workspace {
    /// The External volume the 3D view draws, in metres: on the Boundary
    /// conditions branch of External flow, its set size, or else the box
    /// the case generates around the previewed model (the baseline box
    /// without a model). None elsewhere, and while the model the generated
    /// box is sized from has no current preview.
    pub(super) fn volume_box(&self) -> Option<BoundingBox> {
        (self.selected_branch() == study_tree::Branch::BoundaryConditions)
            .then(|| self.volume_bounds())
            .flatten()
    }

    /// The External volume drawn as an outline (#169): on every Setup
    /// branch of External flow but Boundary conditions (which draws its
    /// faces), unless hidden from its row.
    pub(super) fn volume_outline_box(&self) -> Option<BoundingBox> {
        if self.selected_branch() == study_tree::Branch::BoundaryConditions
            || !self.piece_visible(&fluidcraft::geometry_tree::Key::FlowBox)
        {
            return None;
        }
        self.volume_bounds()
    }

    /// True on the Boundary conditions branch of External flow while the
    /// box can't be drawn: its size is not set and the model it is
    /// generated around has no current preview (an older document, a
    /// changed model). The view says [`PREVIEW_FOR_VOLUME`]; the faces'
    /// rows stay the way to edit them.
    pub(super) fn volume_needs_preview(&self) -> bool {
        self.selected_branch() == study_tree::Branch::BoundaryConditions
            && self.stage != RESULTS
            && !self.domain.internal()
            && self.volume_box().is_none()
    }

    /// The External volume on every Setup branch of External flow, drawn or
    /// not: the view frames the model with it, so the model has the same
    /// size and place on every branch (#132, #184).
    fn volume_bounds(&self) -> Option<BoundingBox> {
        if self.stage == RESULTS || self.domain.internal() {
            return None;
        }
        if self.domain.enabled {
            return Some(self.domain.setup.envelope());
        }
        if self.geometry.trim().is_empty() {
            return Some(fluidcraft::meshing::BASELINE_BOX);
        }
        (self.preview_bounds()).map(|model| fluidcraft::meshing::generated_box(&model))
    }

    /// The bounds the view is framed on with External flow: the External
    /// volume with the model, in metres, on every Setup branch (#184: Fit
    /// takes in the box, and the model keeps its size and place).
    pub(super) fn view_frame(&self) -> Option<BoundingBox> {
        let mut frame = self.volume_bounds()?;
        if let Some(model) = self.preview_bounds() {
            for i in 0..3 {
                frame.min[i] = frame.min[i].min(model.min[i]);
                frame.max[i] = frame.max[i].max(model.max[i]);
            }
        }
        Some(frame)
    }

    /// The box's faces for `bounds`, kept while the box is unchanged so the
    /// cache is not made again each frame.
    fn volume_faces(&mut self, bounds: BoundingBox) -> Arc<Vec<FaceGroup>> {
        match &self.volume_faces {
            Some((kept, faces)) if *kept == bounds => faces.clone(),
            _ => {
                let faces = Arc::new(fluidcraft::domain::external_volume_faces(&bounds));
                self.volume_faces = Some((bounds, faces.clone()));
                faces
            }
        }
    }

    /// Select face `face` of the External volume (None clears), as its row
    /// in the tree does, bring the row into view, and say so when it
    /// changed.
    fn select_volume_face(&mut self, face: Option<Face>) {
        if self.selected_face == face {
            return;
        }
        self.selected_face = face;
        // Its row comes into view in a tree that scrolls.
        if let Some(face) = face {
            self.browser
                .reveal(study_tree::child_id(BOUNDARY_CONDITIONS, face as u32));
        }
        self.status = match face {
            Some(face) => format!(
                "{} selected ({})",
                face.key(),
                self.domain.setup.faces.get(face).label()
            ),
            None => "Face selection cleared".into(),
        };
    }

    /// Draw the External volume over the model, pick its faces under the
    /// pointer and offer Boundary condition… on right-click, Shift+F10 or
    /// the Menu key. False when no box is drawn.
    pub(super) fn volume_viewport(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        response: &egui::Response,
        axes: kit::view_compass::ViewAxes,
        compass: Rect,
    ) -> bool {
        let Some(bounds) = self.volume_box() else {
            self.volume_cache = None;
            self.volume_hover = None;
            return false;
        };
        let faces = self.volume_faces(bounds);
        let frame = self.view_frame();
        let view = (self.yaw, self.pitch, self.zoom, self.pan);
        let redrawn = face_picking::refresh_cache(
            &mut self.volume_cache,
            ui,
            rect,
            axes,
            &faces,
            frame,
            Vec::new(),
            view,
        );
        let Some(cache) = self.volume_cache.as_mut() else {
            return false;
        };
        cache.opacity = face_picking::VOLUME_OPACITY;
        let hover = self.volume_hover.map(|face| face as usize);
        let pointer = cache.pointer(response, compass, redrawn, hover);
        self.volume_hover = pointer.hover.map(|i| Face::ALL[i]);
        let pick = pointer.pick.map(|i| Face::ALL[i]);
        if response.clicked_by(egui::PointerButton::Primary) && pointer.at.is_some() {
            self.select_volume_face(pick);
        }
        // Right-click on a face selects it first.
        if response.secondary_clicked() && pick.is_some() {
            self.select_volume_face(pick);
        }
        // A double-click on a face, or Enter in the focused view with a face
        // selected, opens its Boundary condition dialog (#169): no
        // right-click needed. A single click only selects.
        let double = response.double_clicked_by(egui::PointerButton::Primary) && pick.is_some();
        let enter = response.has_focus()
            && self.selected_face.is_some()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        if double || enter {
            if double {
                self.select_volume_face(pick);
            }
            self.open_boundary_dialog(None, Some(response.id));
        }
        let open = self.view_menu_open(ui, response, rect, pointer.at);
        let (colours, stripes): (Vec<Color32>, Vec<bool>) = Face::ALL
            .into_iter()
            .map(|face| {
                let (colour, striped) =
                    boundary_conditions::face_colour(self.domain.setup.faces.get(face));
                let (selected, hovered) = (
                    self.selected_face == Some(face),
                    self.volume_hover == Some(face),
                );
                (
                    face_picking::highlighted(colour, selected, hovered),
                    striped,
                )
            })
            .unzip();
        if let Some(cache) = self.volume_cache.as_mut() {
            cache.paint(ui, colours, stripes);
            self.volume_outline(ui, &faces);
        }
        self.volume_overlays.0 = self.face_legend(ui, rect, Hint::Volume);
        self.face_menu(ui, response, open);
        true
    }

    /// The box's edges, and the selected face's edges wider in the
    /// selection colour, so the box reads as a box through its faces.
    fn volume_outline(&self, ui: &egui::Ui, faces: &[FaceGroup]) {
        let Some(cache) = &self.volume_cache else {
            return;
        };
        let painter = ui.painter().with_clip_rect(cache.rect);
        let edge = egui::Stroke::new(1.0, Tokens::get().text_dim);
        let selected = egui::Stroke::new(2.5, face_picking::SELECTED);
        let outline = |face: &FaceGroup, stroke: egui::Stroke| {
            // Two triangles a b c and a c d: the face's corners a b c d.
            let [a, b, c] = face.triangles[0];
            let d = face.triangles[1][2];
            let corners = [a, b, c, d].map(|v| cache.to_screen(v));
            for i in 0..4 {
                painter.line_segment([corners[i], corners[(i + 1) % 4]], stroke);
            }
        };
        for face in faces {
            outline(face, edge);
        }
        if let Some(face) = self.selected_face {
            outline(&faces[face as usize], selected);
        }
    }

    /// The External volume as a light outline on the Setup branches other
    /// than Boundary conditions (#169): a click on it selects it; on
    /// Geometry the selected box has a handle per face to drag. None when
    /// no box is drawn; Some(hint) when the hint line changes.
    pub(super) fn volume_outline_view(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        response: &egui::Response,
        axes: kit::view_compass::ViewAxes,
        compass: Rect,
    ) -> Option<Option<Hint>> {
        let Some(bounds) = self.volume_outline_box() else {
            self.volume_cache = None;
            self.volume_drag = None;
            return None;
        };
        let faces = self.volume_faces(bounds);
        let frame = self.view_frame();
        let view = (self.yaw, self.pitch, self.zoom, self.pan);
        let redrawn = face_picking::refresh_cache(
            &mut self.volume_cache,
            ui,
            rect,
            axes,
            &faces,
            frame,
            Vec::new(),
            view,
        );
        let selected =
            self.volume_selected() && self.selected_branch() == study_tree::Branch::Geometry;
        let handles = selected.then(|| self.volume_handles(&faces)).flatten();
        let cache = self.volume_cache.as_mut()?;
        let pointer = cache.pointer(response, compass, redrawn, None);
        let near = |at: egui::Pos2| {
            (handles.iter().flatten())
                .filter(|(_, p)| p.distance(at) <= HANDLE_REACH)
                .min_by(|a, b| a.1.distance(at).total_cmp(&b.1.distance(at)))
                .map(|(face, _)| *face)
        };
        let hovered = response.hover_pos().and_then(near);
        // A drag on a handle moves its face; one command per drag.
        if response.drag_started_by(egui::PointerButton::Primary) {
            let at = ui.input(|i| i.pointer.press_origin());
            if let Some(face) = at.and_then(near) {
                self.start_volume_drag(face, at.unwrap_or_default(), bounds);
            }
        }
        if let Some(drag) = self.volume_drag {
            if response.dragged_by(egui::PointerButton::Primary) {
                if let Some(now) = response.interact_pointer_pos() {
                    self.drag_volume_face(drag, now);
                }
            }
            if !response.dragged() || response.drag_stopped() {
                self.volume_drag = None;
                self.commit_drafts();
                self.status = format!("{} moved. {}", drag.face.key(), self.volume_size_text());
            }
        }
        // On Geometry, where its row is (#169); elsewhere the outline is
        // only drawn.
        let on_geometry = self.selected_branch() == study_tree::Branch::Geometry;
        if on_geometry
            && response.clicked_by(egui::PointerButton::Primary)
            && self.volume_drag.is_none()
        {
            match pointer.pick {
                // The settings pane opens or closes, which moves the view:
                // it keeps the focus the click gave it.
                Some(_) if !selected => {
                    self.select_volume();
                    self.refocus_view = true;
                }
                None if self.volume_selected() => {
                    self.geometry_tree.selected = None;
                    self.status = "External volume selection cleared".into();
                    self.refocus_view = true;
                }
                _ => {}
            }
        }
        // Draw the outline, then the handles and the dimension over it.
        let painter = ui.painter().with_clip_rect(rect);
        let Some(cache) = self.volume_cache.as_ref() else {
            return Some(None);
        };
        let colour = if selected {
            face_picking::SELECTED
        } else {
            Tokens::get().text_dim.gamma_multiply(0.6)
        };
        let stroke = egui::Stroke::new(if selected { 1.8 } else { 1.0 }, colour);
        for face in faces.iter() {
            let [a, b, c] = face.triangles[0];
            let d = face.triangles[1][2];
            let corners = [a, b, c, d].map(|v| cache.to_screen(v));
            for i in 0..4 {
                painter.line_segment([corners[i], corners[(i + 1) % 4]], stroke);
            }
        }
        if let Some(handles) = &handles {
            for (face, at) in handles {
                let active =
                    self.volume_drag.is_some_and(|d| d.face == *face) || hovered == Some(*face);
                let fill = if active {
                    Color32::WHITE
                } else {
                    face_picking::SELECTED
                };
                painter.circle(
                    *at,
                    HANDLE_RADIUS,
                    fill,
                    egui::Stroke::new(1.5, Color32::from_gray(40)),
                );
            }
        }
        if selected {
            self.paint_volume_dimensions(&painter, self.volume_drag.map(|d| d.face));
        }
        Some(self.volume_outline_hint())
    }

    /// The hint line with the External volume's outline (#169): on
    /// Geometry, how to select it or, selected, drag its handles; elsewhere
    /// the view's own.
    pub(super) fn volume_outline_hint(&self) -> Option<Hint> {
        if !self.visible
            || self.selected_branch() != study_tree::Branch::Geometry
            || self.volume_outline_box().is_none()
        {
            return None;
        }
        Some(if self.volume_selected() {
            Hint::VolumeHandles
        } else {
            Hint::VolumeOutline
        })
    }

    /// Each face handle of the box `faces` and where it is on screen: the
    /// face's centre.
    /// A face seen face-on has its handle at the box's centre on screen,
    /// where it can't be dragged along its normal, and two handles may fall
    /// on one point: such a handle is left out, so the hit areas of those
    /// drawn never overlap (#169). Its face is moved by typing.
    fn volume_handles(&self, faces: &[FaceGroup]) -> Option<Vec<(Face, egui::Pos2)>> {
        let cache = self.volume_cache.as_ref()?;
        let mut box_centre = [0.; 3];
        let mut kept: Vec<(Face, egui::Pos2)> = Vec::new();
        let centres: Vec<(Face, [f64; 3])> = (Face::ALL.into_iter().zip(faces))
            .map(|(face, group)| {
                let [a, _, c] = group.triangles[0];
                (face, std::array::from_fn(|i| (a[i] + c[i]) * 0.5))
            })
            .collect();
        for (_, c) in &centres {
            for i in 0..3 {
                box_centre[i] += c[i] / 6.;
            }
        }
        let middle = cache.to_screen(box_centre);
        for (face, centre) in centres {
            let at = cache.to_screen(centre);
            let clear = at.distance(middle) > 2.0 * HANDLE_REACH
                && kept
                    .iter()
                    .all(|(_, other)| other.distance(at) > 2.0 * HANDLE_REACH);
            if clear {
                kept.push((face, at));
            }
        }
        Some(kept)
    }

    /// Start dragging face `face`'s handle, grabbed at `at`.
    fn start_volume_drag(&mut self, face: Face, at: egui::Pos2, bounds: BoundingBox) {
        let Some(cache) = self.volume_cache.as_ref() else {
            return;
        };
        let axis = face.axis();
        let outward = face.outward();
        let reach = bounds.max_extent().max(f64::EPSILON) * 0.1;
        let mut on_face = bounds.center();
        on_face[axis] = face.coordinate(&bounds);
        let beyond: [f64; 3] = std::array::from_fn(|i| on_face[i] + outward[i] * reach);
        let along = cache.to_screen(beyond) - cache.to_screen(on_face);
        // A face seen edge-on can't be dragged along its normal on screen.
        if along.length() < 4.0 {
            self.status = format!(
                "{}: the face points at the view; turn the view or type its clearance in the External volume settings.",
                face.key()
            );
            return;
        }
        let before = self.volume_state();
        self.begin_volume_edit(super::commands::MOVE_VOLUME_FACE, before);
        self.volume_drag = Some(VolumeDrag {
            face,
            start: on_face[axis],
            from: at,
            direction: along.normalized(),
            per_metre: along.length() / reach as f32,
        });
    }

    /// Move the dragged face to where the pointer `now` puts it, snapped
    /// to a round value in the study's length unit: its clearance from the
    /// model when the model's size is known, else its coordinate. The same
    /// value typed in the settings gives the same box.
    fn drag_volume_face(&mut self, drag: VolumeDrag, now: egui::Pos2) {
        use fluidcraft::external_volume as volume;
        let moved = f64::from((now - drag.from).dot(drag.direction) / drag.per_metre);
        let outward = drag.face.sign();
        let coordinate = drag.start + moved * outward;
        let unit = self.domain.clearance_unit();
        let frame = self.view_frame().unwrap_or(self.domain.setup.envelope());
        let diagonal = (0..3)
            .map(|i| (frame.max[i] - frame.min[i]).powi(2))
            .sum::<f64>()
            .sqrt();
        let step = snap_step(unit.from_si(diagonal));
        let before = self.domain.setup.clone();
        match self.preview_bounds() {
            Some(model) => {
                let mut setup = self.domain.setup.clone();
                volume::set_face(&mut setup, drag.face, coordinate);
                let clearance = volume::clearance(&setup.envelope(), &model, drag.face);
                let shown = snapped(unit.from_si(clearance), step).max(step);
                volume::set_face(
                    &mut self.domain.setup,
                    drag.face,
                    volume::face_at(&model, drag.face, unit.to_si(shown)),
                );
            }
            None => {
                let shown = snapped(unit.from_si(coordinate), step);
                let other = volume::opposite(drag.face).coordinate(&before.envelope());
                // The face never passes its opposite face.
                let value = unit.to_si(shown);
                if (value - other) * outward > 0. {
                    volume::set_face(&mut self.domain.setup, drag.face, value);
                }
            }
        }
        if self.domain.setup != before {
            // The mesher's seed point follows the face (#198).
            let model = self.preview_bounds();
            self.domain.keep_fluid_point_valid(model);
            self.domain.enabled = true;
        }
    }

    /// The box's size in the study's length unit, as the status says it.
    pub(super) fn volume_size_text(&self) -> String {
        let unit = self.domain.clearance_unit();
        let setup = &self.domain.setup;
        let size: Vec<String> = (0..3)
            .map(|i| {
                super::domain_editor::length_text(
                    unit,
                    setup.envelope_max[i] - setup.envelope_min[i],
                )
            })
            .collect();
        format!("External volume: {}.", size.join(" × "))
    }

    /// The selected box's clearances as dimensions (#169): for each face,
    /// a line from the model's face to the box's, through the model's
    /// centre, with its role and length beside it ("Upstream 600 mm"); the
    /// face being dragged first, with its face and multiple of H. Labels go
    /// where they clear the view's edges, the compass and each other:
    /// upstream, downstream and one side always, the others when there is
    /// room. Without the model's size, the dragged face's coordinate only.
    fn paint_volume_dimensions(&self, painter: &egui::Painter, dragging: Option<Face>) {
        use fluidcraft::external_volume as volume;
        let Some(cache) = self.volume_cache.as_ref() else {
            return;
        };
        let unit = self.domain.clearance_unit();
        let length = |metres| super::domain_editor::length_text(unit, metres);
        let envelope = self.domain.setup.envelope();
        let view = painter.clip_rect();
        // The handles' hit areas stay free to grab.
        let handles: Vec<Rect> = (self
            .volume_handles(&fluidcraft::domain::external_volume_faces(&envelope)))
        .unwrap_or_default()
        .into_iter()
        .map(|(_, at)| Rect::from_center_size(at, vec2(2.0, 2.0) * HANDLE_REACH))
        .collect();
        let font = egui::FontId::proportional(12.0);
        let size_of = |text: &str| {
            painter
                .layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE)
                .size()
        };
        // Where each label of `items` goes: each beyond its face, clear of
        // the view's edges, the compass, the handles and the others. With
        // `forced`, a label with no clear place near its face goes to the
        // nearest clear place, else inside the view; without, the layout
        // fails (None).
        let place = |items: &[([egui::Pos2; 2], String)], forced: bool| -> Option<Vec<Rect>> {
            let mut taken = handles.clone();
            let mut placed = Vec::new();
            for (line, text) in items {
                let size = size_of(text);
                let out = (line[1] - line[0]).normalized();
                let anchor = line[1] + out * 10.0;
                let centred =
                    anchor - size / 2.0 + out * (size.x * out.x.abs() + size.y * out.y.abs()) / 2.0;
                let candidates = (0..10).flat_map(|step| {
                    let shift = step as f32 * (size.y + 4.0);
                    [
                        centred + vec2(0.0, -shift),
                        centred + vec2(0.0, shift),
                        centred + vec2(-shift, 0.0),
                        centred + vec2(shift, 0.0),
                    ]
                });
                let fits = |at: &egui::Pos2| {
                    let rect = Rect::from_min_size(*at, size).expand(3.0);
                    view.shrink(2.0).contains_rect(rect)
                        && clear_of_compass(view, rect)
                        && !taken.iter().any(|t: &Rect| t.intersects(rect))
                };
                let near = |at: &egui::Pos2| forced || at.distance(centred) <= 2.0 * size.y + 8.0;
                let at = match candidates.filter(near).find(fits) {
                    Some(at) => at,
                    // The nearest clear place anywhere in the view, else
                    // inside it.
                    None if forced => {
                        let inside = view.shrink(5.0);
                        let grid = (0..=((inside.height() / 6.0) as usize)).flat_map(|row| {
                            (0..=((inside.width() / 6.0) as usize)).map(move |col| {
                                inside.min + vec2(col as f32 * 6.0, row as f32 * 6.0)
                            })
                        });
                        grid.filter(fits)
                            .min_by(|a, b| a.distance(centred).total_cmp(&b.distance(centred)))
                            .unwrap_or_else(|| {
                                egui::pos2(
                                    centred.x.clamp(
                                        inside.left(),
                                        (inside.right() - size.x).max(inside.left()),
                                    ),
                                    centred.y.clamp(
                                        inside.top(),
                                        (inside.bottom() - size.y).max(inside.top()),
                                    ),
                                )
                            })
                    }
                    None => return None,
                };
                let rect = Rect::from_min_size(at, size).expand(3.0);
                taken.push(rect);
                placed.push(rect);
            }
            Some(placed)
        };
        let paint = |items: &[([egui::Pos2; 2], String)], rects: Vec<Rect>| {
            for ((line, text), back) in items.iter().zip(rects) {
                let stroke = egui::Stroke::new(1.3, Color32::WHITE);
                painter.line_segment(*line, stroke);
                for end in line {
                    painter.circle_filled(*end, 2.5, Color32::WHITE);
                }
                // A leader from the face to a label placed away from it.
                let nearest = back.clamp(line[1]);
                if nearest.distance(line[1]) > 4.0 {
                    painter.line_segment(
                        [line[1], nearest],
                        egui::Stroke::new(1.0, Color32::from_white_alpha(150)),
                    );
                }
                painter.rect_filled(back, 3, Color32::from_black_alpha(190));
                let galley = painter.layout_no_wrap(text.clone(), font.clone(), Color32::WHITE);
                painter.galley(back.shrink(3.0).min, galley, Color32::WHITE);
            }
        };
        let Some(model) = self.preview_bounds() else {
            if let Some(face) = dragging {
                let mut at_box = envelope.center();
                at_box[face.axis()] = face.coordinate(&envelope);
                let point = cache.to_screen(at_box);
                let items = [(
                    [point, point],
                    format!("{}: {}", face.key(), length(at_box[face.axis()])),
                )];
                if let Some(rects) = place(&items, true) {
                    paint(&items, rects);
                }
            }
            return;
        };
        let down = volume::downstream(&self.domain.setup.faces);
        let item = |face: Face| {
            let (mut from, mut to) = (model.center(), model.center());
            from[face.axis()] = face.coordinate(&model);
            to[face.axis()] = face.coordinate(&envelope);
            let role = volume::role(face, down);
            let clearance = volume::clearance(&envelope, &model, face);
            let text = if Some(face) == dragging {
                format!(
                    "{} ({}): {} = {:.1} H",
                    role.name(),
                    face.key(),
                    length(clearance),
                    clearance / volume::height(&model)
                )
            } else {
                format!("{} {}", role.name(), length(clearance))
            };
            ([cache.to_screen(from), cache.to_screen(to)], text)
        };
        // The face being dragged first, then by role.
        let rank = |face: &Face| match (Some(*face) == dragging, volume::role(*face, down)) {
            (true, _) => 0,
            (_, volume::Role::Upstream) => 1,
            (_, volume::Role::Downstream) => 2,
            (_, volume::Role::Side) => 3,
            (_, volume::Role::Above) => 4,
            (_, volume::Role::Below) => 5,
        };
        let mut all: Vec<Face> = Face::ALL.to_vec();
        all.sort_by_key(rank);
        let items: Vec<_> = all.iter().map(|f| item(*f)).collect();
        // All six when they fit near their faces; else upstream, downstream
        // and the side facing the viewer (and the face being dragged).
        if let Some(rects) = place(&items, false) {
            return paint(&items, rects);
        }
        let toward = |face: &Face| -> f64 {
            (0..3)
                .map(|i| face.outward()[i] * cache.camera.back[i])
                .sum()
        };
        let facing = (Face::ALL.into_iter())
            .filter(|f| volume::role(*f, down) == volume::Role::Side)
            .max_by(|a, b| toward(a).total_cmp(&toward(b)));
        let few: Vec<Face> = all
            .into_iter()
            .filter(|f| {
                Some(*f) == dragging
                    || Some(*f) == facing
                    || matches!(
                        volume::role(*f, down),
                        volume::Role::Upstream | volume::Role::Downstream
                    )
            })
            .collect();
        let items: Vec<_> = few.iter().map(|f| item(*f)).collect();
        if let Some(rects) = place(&items, true) {
            paint(&items, rects);
        }
    }

    /// What the view's description says of the External volume's outline
    /// (#169): how to select it, and once selected its handles and their
    /// keyboard route, the typed fields of its settings.
    pub(super) fn volume_outline_description(&self) -> String {
        let unit = self.domain.clearance_unit();
        let size = self.volume_size_text();
        if self.selected_branch() != study_tree::Branch::Geometry {
            return format!("{size} Drawn as an outline; select it on Geometry.");
        }
        if self.volume_selected() {
            format!(
                "{size} Selected, with a handle on each face: drag a handle to move that face along its normal, snapping to round values in {}, its clearances from the model shown as dimensions (upstream, downstream, the sides, above and below, where they fit); each drag is one Move External volume face. By keyboard, type the clearances or extents in the External volume settings beside the view (Enter on its row under Geometry opens them as a dialog).",
                unit.symbol()
            )
        } else {
            format!("{size} Drawn as an outline: click it, or its row under Geometry, to select it and show its settings and handles.")
        }
    }

    /// Tests: where the handle of face `face` is drawn.
    #[cfg(all(test, feature = "gui-tests"))]
    pub(super) fn volume_handle(&self, face: Face) -> Option<egui::Pos2> {
        let bounds = self.volume_outline_box()?;
        let faces = fluidcraft::domain::external_volume_faces(&bounds);
        self.volume_handles(&faces)?
            .into_iter()
            .find(|(f, _)| *f == face)
            .map(|(_, p)| p)
    }

    /// Tests: every handle drawn, with where.
    #[cfg(all(test, feature = "gui-tests"))]
    pub(super) fn volume_handles_drawn(&self) -> Vec<(Face, egui::Pos2)> {
        let Some(bounds) = self.volume_outline_box() else {
            return Vec::new();
        };
        let faces = fluidcraft::domain::external_volume_faces(&bounds);
        self.volume_handles(&faces).unwrap_or_default()
    }

    /// Tests: the drag in progress.
    #[cfg(all(test, feature = "gui-tests"))]
    pub(super) fn volume_dragging(&self) -> Option<Face> {
        self.volume_drag.map(|d| d.face)
    }
}
