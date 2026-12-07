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
//! ([`fluidcraft::meshing::generated_box`]).
use super::face_picking::{self, Bounds, Hint};
use super::*;
use fluidcraft::domain::Face;
use fluidcraft::meshing::BoundingBox;
use fluidcraft::step_faces::FaceGroup;
use std::sync::Arc;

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
    pub(super) fn view_frame(&self) -> Option<Bounds> {
        let volume = self.volume_bounds()?;
        let (mut lo, mut hi) = (volume.min, volume.max);
        if let Some(model) = self.preview_bounds() {
            for i in 0..3 {
                lo[i] = lo[i].min(model.min[i]);
                hi[i] = hi[i].max(model.max[i]);
            }
        }
        Some((lo, hi))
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
        // Pick again only when the pointer moved or the drawing changed.
        let pointer = response.hover_pos().filter(|p| !compass.contains(*p));
        if pointer != cache.hover_at || redrawn {
            cache.hover_at = pointer;
            self.volume_hover = (pointer.and_then(|p| cache.face_at(p))).map(|i| Face::ALL[i]);
        }
        let click_at = (response.interact_pointer_pos()).filter(|p| !compass.contains(*p));
        let pick = (click_at.and_then(|p| cache.face_at(p))).map(|i| Face::ALL[i]);
        if response.clicked_by(egui::PointerButton::Primary) && click_at.is_some() {
            self.select_volume_face(pick);
        }
        // Right-click on a face selects it first; over the compass it does
        // nothing.
        let mut open = None;
        if response.secondary_clicked() && click_at.is_some() {
            if pick.is_some() {
                self.select_volume_face(pick);
            }
            self.face_menu_at = click_at;
            open = Some(true);
        }
        let keyboard = response.has_focus()
            && ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Menu)
                    || i.consume_key(egui::Modifiers::SHIFT, egui::Key::F10)
            });
        if keyboard {
            self.face_menu_at = Some(rect.center());
            self.face_menu_focus_first = true;
            open = Some(true);
        }
        if response.clicked_by(egui::PointerButton::Primary) {
            open = Some(false);
        }
        let (colours, stripes): (Vec<Color32>, Vec<bool>) = Face::ALL
            .into_iter()
            .map(|face| {
                let (mut colour, striped) =
                    boundary_conditions::face_colour(self.domain.setup.faces.get(face));
                if self.selected_face == Some(face) {
                    colour = face_picking::mix(colour, face_picking::SELECTED, 0.55);
                }
                if self.volume_hover == Some(face) {
                    colour = face_picking::mix(colour, Color32::WHITE, 0.4);
                }
                (colour, striped)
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
}
