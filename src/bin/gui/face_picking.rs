//! Geometry stage: pick a STEP model's faces in the 3D view and assign them
//! to boundary regions (#98). Faces are drawn in their region's colour with a
//! legend; hover highlights a face, a click selects it, Shift or Ctrl+click
//! adds or removes one, and a click on empty space clears the selection. The
//! selection is shared with the face list of Geometry → Name faces… (#147),
//! which is the keyboard and screen-reader route to the same actions.
//!
//! The faces are drawn through a CPU depth buffer
//! ([`fluidcraft::face_raster`]) that keeps the nearest face per pixel, and a
//! click picks the face stored under the pointer, so the face drawn on top is
//! the face picked; the buffer agrees with the ray cast
//! [`fluidcraft::step_faces::pick_face`]. The buffer is cached per camera and
//! the coloured image per colouring. The selection and the assignment are
//! [`fluidcraft::step_faces::FaceSelection`] and
//! [`fluidcraft::step_faces::assign`], so other surface groups can reuse them.
use super::home::ViewSurface;
use super::*;
use fluidcraft::face_raster::{self, Camera, FaceRaster};
use fluidcraft::step_faces::{self, FaceGroup};
use std::sync::Arc;

/// Most raster pixels drawn for the view; a larger viewport is drawn at
/// a lower resolution and scaled up.
pub(super) const RASTER_PIXEL_LIMIT: usize = 4_000_000;

/// Highlight mixed into a selected face.
const SELECTED: Color32 = Color32::from_rgb(255, 214, 0);

/// What the depth buffer was drawn for: the faces, the viewport and the
/// camera. Another key draws it again.
#[derive(Clone, PartialEq)]
struct RasterKey {
    faces: usize,
    /// The faces drawn (#107: hidden pieces are left out).
    shown: Vec<bool>,
    max_texture_side: usize,
    rect: Rect,
    pixels_per_point: f32,
    yaw: f64,
    pitch: f64,
    zoom: f32,
    pan: egui::Vec2,
}

/// The faces as last drawn: their bounds, the depth buffer and the coloured
/// image, each kept until what it depends on changes.
pub(super) struct FaceCache {
    faces: Arc<Vec<FaceGroup>>,
    centre: [f64; 3],
    extent: f64,
    key: Option<RasterKey>,
    pub(super) raster: FaceRaster,
    /// The viewport the raster covers and its pixels per point.
    pub(super) rect: Rect,
    pixels_per_point: f32,
    pub(super) camera: Camera,
    colours: Vec<Color32>,
    texture: Option<egui::TextureHandle>,
    hover_at: Option<egui::Pos2>,
    /// How many times the depth buffer and the image were made.
    pub(super) rasterized: usize,
    pub(super) coloured: usize,
}

impl FaceCache {
    /// Tests: each face's colour as last painted.
    #[cfg(test)]
    pub(super) fn painted_colours(&self) -> &[Color32] {
        &self.colours
    }

    fn new(faces: Arc<Vec<FaceGroup>>) -> Option<Self> {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for v in faces.iter().flat_map(|f| f.triangles.iter().flatten()) {
            for i in 0..3 {
                lo[i] = lo[i].min(v[i]);
                hi[i] = hi[i].max(v[i]);
            }
        }
        let extent = (0..3).map(|i| hi[i] - lo[i]).fold(0.0, f64::max);
        (extent.is_finite() && extent > 0.).then(|| FaceCache {
            faces,
            centre: std::array::from_fn(|i| (lo[i] + hi[i]) * 0.5),
            extent,
            key: None,
            raster: FaceRaster {
                width: 0,
                height: 0,
                face: Vec::new(),
                shade: Vec::new(),
            },
            rect: Rect::NOTHING,
            pixels_per_point: 1.,
            camera: Camera {
                right: [1., 0., 0.],
                up: [0., 0., 1.],
                back: [0., -1., 0.],
                centre: [0.; 3],
                origin: [0.; 2],
                scale: 1.,
            },
            colours: Vec::new(),
            texture: None,
            hover_at: None,
            rasterized: 0,
            coloured: 0,
        })
    }

    /// Draw the depth buffer again if the camera or viewport changed.
    fn update(&mut self, key: RasterKey, axes: kit::view_compass::ViewAxes) {
        if self.key.as_ref() == Some(&key) {
            return;
        }
        let rect = key.rect;
        let key = &key;
        // Physical pixels, unless that exceeds the pixel limit or the
        // texture side: then fewer, scaled up when painted.
        let mut ppp = key.pixels_per_point;
        let area = rect.width() * rect.height() * ppp * ppp;
        if area > RASTER_PIXEL_LIMIT as f32 {
            ppp *= (RASTER_PIXEL_LIMIT as f32 / area).sqrt() * 0.999;
        }
        let side = key.max_texture_side.max(1) as f32;
        ppp = ppp
            .min(side / rect.width().max(1.))
            .min(side / rect.height().max(1.));
        let width = ((rect.width() * ppp).round() as usize).clamp(1, side as usize);
        let height = ((rect.height() * ppp).round() as usize).clamp(1, side as usize);
        let origin = (rect.center() + key.pan - rect.min) * ppp;
        self.camera = Camera {
            right: axes.right,
            up: axes.up,
            back: axes.back,
            centre: self.centre,
            origin: [f64::from(origin.x), f64::from(origin.y)],
            scale: f64::from(rect.width().min(rect.height()) * 0.65 * key.zoom * ppp) / self.extent,
        };
        self.raster = face_raster::rasterize_shown(
            &self.faces,
            &key.shown,
            &self.camera,
            width,
            height,
            step_faces::PREVIEW_TRIANGLE_LIMIT,
        );
        self.rect = rect;
        self.pixels_per_point = ppp;
        self.key = Some(key.clone());
        self.rasterized += 1;
        // A new raster needs a new image.
        self.colours.clear();
    }

    /// The face image's texture, once painted.
    #[cfg(all(test, feature = "gui-tests"))]
    pub(super) fn texture_id(&self) -> Option<egui::TextureId> {
        self.texture.as_ref().map(egui::TextureHandle::id)
    }

    /// The face drawn under a screen position.
    pub(super) fn face_at(&self, at: egui::Pos2) -> Option<usize> {
        let p = (at - self.rect.min) * self.pixels_per_point;
        self.raster.face_at([f64::from(p.x), f64::from(p.y)])
    }

    /// Paint the faces in `colours`, recolouring only when they changed.
    fn paint(&mut self, ui: &egui::Ui, colours: Vec<Color32>) {
        if self.texture.is_none() || colours != self.colours {
            let pixels = self
                .raster
                .face
                .iter()
                .zip(&self.raster.shade)
                .map(|(&face, &shade)| match colours.get(face as usize) {
                    Some(&colour) if face != face_raster::NONE => {
                        mix(Color32::BLACK, colour, 0.45 + 0.55 * shade)
                    }
                    _ => Color32::TRANSPARENT,
                })
                .collect();
            let image = egui::ColorImage::new([self.raster.width, self.raster.height], pixels);
            match &mut self.texture {
                Some(texture) => texture.set(image, egui::TextureOptions::NEAREST),
                None => {
                    self.texture = Some(ui.ctx().load_texture(
                        "face-picking",
                        image,
                        egui::TextureOptions::NEAREST,
                    ))
                }
            }
            self.colours = colours;
            self.coloured += 1;
        }
        if let Some(texture) = &self.texture {
            ui.painter().with_clip_rect(self.rect).image(
                texture.id(),
                self.rect,
                Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                Color32::WHITE,
            );
        }
    }
}

/// The display colour of region `name` given the custom region order.
pub(super) fn region_colour_in(name: &str, custom: &[String]) -> Color32 {
    let [r, g, b] = step_faces::region_colour(name, custom);
    Color32::from_rgb(r, g, b)
}

/// What the hint line at the bottom of the viewport says.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Hint {
    /// Faces drawn for picking (Geometry).
    Picking,
    /// The model's shaded faces, without picking.
    Faces,
    /// A wireframe.
    Wireframe,
    /// Nothing drawn.
    Camera,
}

/// The hint line at the bottom of the viewport, wrapped to its width.
pub(super) fn viewport_hint(ui: &egui::Ui, rect: Rect, hint: Hint) -> Arc<egui::Galley> {
    let text = match hint {
        Hint::Picking => {
            "Click a face to select · Shift or Ctrl+click adds · right-click or Shift+F10 assigns · right-drag orbit · middle-drag pan · wheel zoom"
        }
        Hint::Faces => "Model faces · right-drag orbit · middle-drag pan · wheel zoom",
        Hint::Wireframe => "Surface wireframe · right-drag orbit · middle-drag pan · wheel zoom",
        Hint::Camera => "Right-drag orbit · middle-drag pan · wheel zoom",
    };
    ui.painter().layout(
        text.into(),
        egui::FontId::proportional(12.0),
        Tokens::get().text_dim,
        (rect.width() - 24.0).max(40.0),
    )
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// "1 face" or "3 faces".
pub(super) fn faces_count(n: usize) -> String {
    if n == 1 {
        "1 face".into()
    } else {
        format!("{n} faces")
    }
}

impl Workspace {
    /// The faces drawn for picking: a STEP model previewed small enough to
    /// draw, on Geometry, with one name per face.
    pub(super) fn pickable_faces(&self) -> Option<Arc<Vec<FaceGroup>>> {
        if self.selected_branch() != super::study_tree::Branch::Geometry {
            return None;
        }
        match self.view_surface() {
            ViewSurface::Faces(faces) if self.face_names.len() == faces.len() => Some(faces),
            _ => None,
        }
    }

    /// Region names offered for faces: inlet, outlet, wall, then the names
    /// in use and those added on the stage.
    pub(super) fn face_choices(&self) -> Vec<String> {
        let mut choices: Vec<String> = geometry_import::FACE_NAMES.map(String::from).into();
        for name in self.face_names.iter().chain(&self.face_name_choices) {
            if !choices.contains(name) {
                choices.push(name.clone());
            }
        }
        choices
    }

    /// Custom region names in the order they were added (saved with the
    /// setup), then any other name in use: the order of their colours.
    pub(super) fn custom_region_order(&self) -> Vec<String> {
        let mut order = self.face_name_choices.clone();
        for name in &self.face_names {
            if !geometry_import::FACE_NAMES.contains(&name.as_str()) && !order.contains(name) {
                order.push(name.clone());
            }
        }
        order
    }

    /// The display colour of region `name` (one name; a frame builds the
    /// order once and uses [`region_colour_in`]).
    #[cfg(all(test, feature = "gui-tests"))]
    pub(super) fn region_colour(&self, name: &str) -> Color32 {
        region_colour_in(name, &self.custom_region_order())
    }

    /// Assign the selected faces to region `name` and announce it.
    pub(super) fn assign_selected_faces(&mut self, name: &str) -> bool {
        let name = name.trim();
        if self.face_selection.is_empty() {
            self.status = "No faces selected: click faces in the 3D view or tick them in the face list, then assign them.".into();
            return false;
        }
        let mut names = self.face_names.clone();
        match step_faces::assign(&mut names, &self.face_selection, name) {
            Ok(count) => {
                let mut choices = self.face_name_choices.clone();
                if !geometry_import::FACE_NAMES.contains(&name)
                    && !choices.iter().any(|c| c == name)
                {
                    choices.push(name.to_string());
                }
                // The named command Name faces; the regions follow.
                self.name_faces(names, choices);
                self.status = format!(
                    "{} assigned to {name}; boundary regions: {}",
                    faces_count(count),
                    self.face_regions().join(", ")
                );
                true
            }
            Err(error) => {
                self.status = error.to_string();
                false
            }
        }
    }

    /// Announce the selection after a click changed it.
    fn announce_selection(&mut self) {
        self.status = match self.face_selection.faces() {
            [] => "Face selection cleared".into(),
            [face] => format!(
                "Face {} selected ({})",
                face + 1,
                self.face_names.get(*face).map_or("", String::as_str)
            ),
            faces => format!("{} selected", faces_count(faces.len())),
        };
    }

    /// The assignment toolbar over the viewport: what is selected, a button
    /// per region name, and a custom name.
    /// The face toolbar over the top left of the 3D view `view`, left of
    /// the compass: added after the view, so its controls take clicks (#132).
    /// The toolbar's frame takes clicks too, under its controls, so a click
    /// on a disabled button, the label or a gap does not pick or clear
    /// faces; drags still reach the view, so a drag from it orbits.
    pub(super) fn face_toolbar_over(&mut self, ui: &mut egui::Ui, view: Rect, compass: Rect) {
        if self.pickable_faces().is_none() {
            return;
        }
        let area = Rect::from_min_max(
            view.min + egui::vec2(8.0, 8.0),
            egui::pos2(
                (compass.left() - 12.0).max(view.left() + 80.0),
                view.bottom() - 8.0,
            ),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("face_toolbar")
                .max_rect(area)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        // The frame's rect from the last frame: interaction is hit-tested
        // against the last frame's rects anyway, and the frame must be
        // added before its controls to lie under them.
        let id = child.scope_id().with("frame");
        if let Some(frame) = ui.ctx().data(|d| d.get_temp::<Rect>(id)) {
            child.interact(frame, id, Sense::click());
        }
        let fill = Tokens::get().viewport_bottom.gamma_multiply(0.85);
        let frame = egui::Frame::NONE
            .fill(fill)
            .corner_radius(4)
            .inner_margin(4)
            .show(&mut child, |ui| self.face_toolbar(ui))
            .response
            .rect;
        ui.ctx().data_mut(|d| d.insert_temp(id, frame));
    }

    fn face_toolbar(&mut self, ui: &mut egui::Ui) {
        if self.pickable_faces().is_none() {
            return;
        }
        let selected = self.face_selection.len();
        let choices = self.face_choices();
        let mut assign = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{selected} selected"))
                .on_hover_text("Click faces to select; Shift or Ctrl+click adds");
            let order = self.custom_region_order();
            for name in &choices {
                let colour = region_colour_in(name, &order);
                let text = egui::RichText::new(name).color(ui.visuals().text_color());
                let button = ui.add_enabled(
                    selected > 0,
                    egui::Button::new(text).fill(mix(
                        ui.visuals().widgets.inactive.weak_bg_fill,
                        colour,
                        0.35,
                    )),
                );
                let label = format!("Assign selection to {name}");
                ui.ctx()
                    .accesskit_node_builder(button.id, |node| node.set_label(label.clone()));
                if button.on_hover_text(&label).clicked() {
                    assign = Some(name.clone());
                }
            }
            let field = ui
                .add(
                    egui::TextEdit::singleline(&mut self.face_custom_name)
                        .hint_text("custom")
                        .desired_width(64.),
                )
                .on_hover_text("Custom region name");
            ui.ctx()
                .accesskit_node_builder(field.id, |node| node.set_label("Custom region name"));
            let custom = self.face_custom_name.trim().to_string();
            let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            // "Assign" on screen; the name says which.
            let button = ui
                .add_enabled(
                    selected > 0 && !custom.is_empty(),
                    egui::Button::new("Assign"),
                )
                .on_hover_text("Assign selection to the custom name");
            ui.ctx()
                .accesskit_node_builder(button.id, |node| node.set_label("Assign custom"));
            if (button.clicked() || entered) && !custom.is_empty() {
                assign = Some(custom);
            }
        });
        if let Some(name) = assign {
            if self.assign_selected_faces(&name) && !choices.contains(&name) {
                self.face_custom_name.clear();
            }
        }
    }

    /// Draw the faces in their regions' colours, pick under the pointer and
    /// offer the assignment menu on right-click, Shift+F10 or the Menu key.
    pub(super) fn faces_viewport(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        response: &egui::Response,
        axes: kit::view_compass::ViewAxes,
        compass: Rect,
    ) {
        let Some(faces) = self.pickable_faces() else {
            self.face_cache = None;
            return;
        };
        self.face_selection.truncate(faces.len());
        let redrawn = self.update_face_cache(ui, rect, axes, &faces);
        let Some(cache) = self.face_cache.as_mut() else {
            return;
        };
        // Pick again only when the pointer moved or the drawing changed.
        let pointer = response.hover_pos().filter(|p| !compass.contains(*p));
        if pointer != cache.hover_at || redrawn {
            cache.hover_at = pointer;
            self.face_hover = pointer.and_then(|p| cache.face_at(p));
        }
        let click_at = response
            .interact_pointer_pos()
            .filter(|p| !compass.contains(*p));
        let pick = click_at.and_then(|p| cache.face_at(p));
        if response.clicked_by(egui::PointerButton::Primary) && click_at.is_some() {
            let extend = ui.input(|i| i.modifiers.shift || i.modifiers.ctrl || i.modifiers.command);
            let before = self.face_selection.clone();
            self.face_selection.click(pick, extend);
            if before != self.face_selection {
                self.announce_selection();
            }
        }
        // Right-click on a face outside the selection selects it first;
        // over the compass it does nothing.
        let mut open = None;
        if response.secondary_clicked() && click_at.is_some() {
            if let Some(face) = pick.filter(|f| !self.face_selection.contains(*f)) {
                self.face_selection.click(Some(face), false);
                self.announce_selection();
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
        let order = self.custom_region_order();
        let colours: Vec<Color32> = self
            .face_names
            .iter()
            .enumerate()
            .map(|(index, name)| {
                let mut colour = region_colour_in(name, &order);
                if self.face_selection.contains(index) {
                    colour = mix(colour, SELECTED, 0.55);
                }
                if self.face_hover == Some(index) || self.face_list_focus == Some(index) {
                    colour = mix(colour, Color32::WHITE, 0.4);
                }
                colour
            })
            .collect();
        if let Some(cache) = self.face_cache.as_mut() {
            cache.paint(ui, colours);
        }
        self.face_legend(ui, rect, Hint::Picking);
        self.face_menu(ui, response, open);
    }

    /// Make the face cache for `faces` if it is for other faces, and draw
    /// its depth buffer again if the camera, the viewport or the hidden set
    /// changed; true when it was drawn again.
    fn update_face_cache(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        axes: kit::view_compass::ViewAxes,
        faces: &Arc<Vec<FaceGroup>>,
    ) -> bool {
        if self
            .face_cache
            .as_ref()
            .is_none_or(|cache| !Arc::ptr_eq(&cache.faces, faces))
        {
            self.face_cache = FaceCache::new(faces.clone());
        }
        let key = RasterKey {
            faces: Arc::as_ptr(faces) as usize,
            shown: self.shown_faces(),
            max_texture_side: ui.input(|i| i.max_texture_side),
            rect,
            pixels_per_point: ui.ctx().pixels_per_point(),
            yaw: self.yaw,
            pitch: self.pitch,
            zoom: self.zoom,
            pan: self.pan,
        };
        let Some(cache) = self.face_cache.as_mut() else {
            return false;
        };
        let before = cache.rasterized;
        cache.update(key, axes);
        cache.rasterized != before
    }

    /// Draw the model's faces shaded in their regions' colours, as Geometry
    /// does, from the same cache, without picking, hover or selection
    /// (#132): the image is made again only when the faces, the hidden set,
    /// the camera or the viewport change.
    pub(super) fn model_viewport(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        axes: kit::view_compass::ViewAxes,
        faces: &Arc<Vec<FaceGroup>>,
    ) {
        // No hover here; forget the pointer too, so Geometry picks again
        // under a pointer that has not moved since.
        self.face_hover = None;
        self.update_face_cache(ui, rect, axes, faces);
        if let Some(cache) = self.face_cache.as_mut() {
            cache.hover_at = None;
        }
        // Each body in its material's colour (#149); on Boundary conditions
        // the faces keep their regions' colours.
        let by_material = self.colours_by_material();
        let order = self.custom_region_order();
        let body = self.body_colour(&fluidcraft::geometry_tree::Key::Body);
        // A face with no name (names from another model) takes a plain
        // grey.
        let colours: Vec<Color32> = (0..faces.len())
            .map(|index| match self.face_names.get(index) {
                _ if by_material => body,
                Some(name) => region_colour_in(name, &order),
                None => Color32::from_gray(170),
            })
            .collect();
        if let Some(cache) = self.face_cache.as_mut() {
            cache.paint(ui, colours);
        }
        if by_material {
            self.paint_material_legend(ui, rect, Hint::Faces);
        } else {
            self.face_legend(ui, rect, Hint::Faces);
        }
    }

    /// The assignment menu over the view.
    fn face_menu(&mut self, ui: &egui::Ui, response: &egui::Response, open: Option<bool>) {
        let mut assign = None;
        let mut clear = false;
        let mut focused = false;
        let selected = self.face_selection.len();
        let choices = self.face_choices();
        let at = self.face_menu_at.unwrap_or(response.rect.center());
        let mut focus_first = std::mem::take(&mut self.face_menu_focus_first);
        let mut first = |ui: &egui::Ui, r: &egui::Response| {
            if std::mem::take(&mut focus_first) {
                ui.memory_mut(|m| m.request_focus(r.id));
            }
        };
        let shown = egui::Popup::context_menu(response)
            .open_memory(open.map(egui::SetOpenCommand::Bool))
            .at_position(at)
            .show(|ui| {
                if selected == 0 {
                    ui.label("No faces selected");
                } else {
                    ui.label(format!("Assign {} to", faces_count(selected)));
                    for name in &choices {
                        let r = ui.button(name);
                        first(ui, &r);
                        focused |= r.has_focus();
                        if r.clicked() {
                            assign = Some(name.clone());
                            ui.close();
                        }
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        let field = ui.add(
                            egui::TextEdit::singleline(&mut self.face_custom_name)
                                .hint_text("custom name")
                                .desired_width(90.),
                        );
                        focused |= field.has_focus();
                        ui.ctx().accesskit_node_builder(field.id, |node| {
                            node.set_label("Custom region name")
                        });
                        let custom = self.face_custom_name.trim().to_string();
                        let entered =
                            field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let r =
                            ui.add_enabled(!custom.is_empty(), egui::Button::new("Assign custom"));
                        focused |= r.has_focus();
                        if (r.clicked() || entered) && !custom.is_empty() {
                            assign = Some(custom);
                            ui.close();
                        }
                    });
                }
                let r = ui.button("Clear selection");
                first(ui, &r);
                focused |= r.has_focus();
                if r.clicked() {
                    clear = true;
                    ui.close();
                }
            });
        let is_open = shown.is_some();
        if let Some(name) = assign {
            if self.assign_selected_faces(&name) && !choices.contains(&name) {
                self.face_custom_name.clear();
            }
        }
        if clear {
            self.face_selection.clear();
            self.announce_selection();
        }
        // A closed menu hands focus back to the view it came from, unless
        // the user moved on to another control.
        let lost = ui.memory(|m| m.focused().is_none());
        if self.face_menu_open && !is_open && (self.face_menu_had_focus || lost) {
            response.request_focus();
        }
        self.face_menu_open = is_open;
        self.face_menu_had_focus = is_open && focused;
    }

    /// Region colours, bottom left above the hint: a swatch, the name and
    /// its face count.
    fn face_legend(&self, ui: &egui::Ui, rect: Rect, hint: Hint) {
        let t = Tokens::get();
        let regions = self.face_regions();
        let row = 18.0;
        let hint = viewport_hint(ui, rect, hint).size().y;
        let top = rect.bottom() - 20.0 - hint - row * regions.len() as f32;
        let painter = ui.painter().with_clip_rect(rect);
        let order = self.custom_region_order();
        for (i, name) in regions.iter().enumerate() {
            let y = top + row * i as f32;
            painter.rect_filled(
                Rect::from_min_size(pos2(rect.left() + 12.0, y + 3.0), vec2(12.0, 12.0)),
                2,
                region_colour_in(name, &order),
            );
            let count = self.face_names.iter().filter(|n| *n == name).count();
            painter.text(
                pos2(rect.left() + 30.0, y + 9.0),
                egui::Align2::LEFT_CENTER,
                format!("{name} · {}", faces_count(count)),
                egui::FontId::proportional(13.0),
                t.text,
            );
        }
    }
}
