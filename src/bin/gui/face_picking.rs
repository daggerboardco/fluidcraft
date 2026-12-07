//! Boundary conditions (#150): pick a STEP model's faces in the 3D view and
//! give them a boundary condition (docs/adr/0010). Each condition's faces
//! are drawn in its colour with stripes and the walls in grey, with a
//! legend; hover highlights a face, a click selects it, Shift or Ctrl+click
//! adds or removes one, and a click on empty space clears the selection.
//! Right-click, Shift+F10 or the Menu key opens Boundary condition… for the
//! selection; the dialog's face list is the keyboard and screen-reader
//! route to the same faces. Other branches draw the faces without picking.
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

use fluidcraft::meshing::BoundingBox;

/// The height of a legend row, in points.
pub(super) const LEGEND_ROW: f32 = 18.0;

/// The room the legend leaves under its last row for the hint line, beside
/// the hint's own height, in points.
const LEGEND_FOOT: f32 = 20.0;

/// The band at the bottom of the view an External flow framing leaves for
/// the legend and the hint line, in points (#184): the External volume's
/// largest legend, a row for each of its six faces when every face has a
/// different type, over two lines of hint (the Boundary conditions view's
/// hint takes one at 1280×800 and two at 900×600), and a margin. It does
/// not depend on the view's width or the conditions, so the model keeps
/// its size and place on every branch (the others' views are narrower)
/// and when a condition changes.
pub(super) fn legend_room(ui: &egui::Ui, rect: Rect) -> f32 {
    let hint = 2.0 * layout_hint(ui, rect, "·".into()).size().y;
    LEGEND_FOOT + hint + LEGEND_ROW * fluidcraft::domain::Face::ALL.len() as f32 + 8.0
}

/// The view's fit before zoom and pan, for a frame of largest size
/// `extent` and diagonal `diagonal`: the screen point its centre is drawn
/// at and the points per unit, both in proportion to the view's smaller
/// side, so a model keeps its size and place relative to the view on
/// every branch. A model is fitted on its largest size, 0.65 of that side,
/// about the view's centre. With the External volume (`room`, the band
/// [`legend_room`] leaves, #184) the box and model are fitted on their
/// diagonal, 0.7 of that side but no more than the height above the band
/// nor than reaches the view compass (#169), about the centre of the view
/// above it: whichever way the view is
/// orbited the box stays inside a circle of that diameter, clear of the
/// legend and the hint line at the bottom.
pub(super) fn fit(rect: Rect, extent: f64, diagonal: f64, room: Option<f32>) -> (egui::Pos2, f64) {
    let side = f64::from(rect.width().min(rect.height()));
    match room {
        Some(room) => {
            let above = Rect::from_min_max(rect.min, pos2(rect.max.x, rect.max.y - room));
            let centre = above.center();
            // Clear of the view compass at the top right too (#169), in the
            // narrowest view a branch has (beside the External volume's
            // settings or a branch's panel): reserved as if the view were
            // only as wide as its smaller side, which depends on its height
            // alone, the same on every Setup branch, so the model keeps its
            // size and place on each (#132).
            let narrowest = Rect::from_min_max(
                pos2(centre.x - side as f32 / 2.0, rect.top()),
                pos2(centre.x + side as f32 / 2.0, rect.bottom()),
            );
            let (compass, radius) = super::compass_area(narrowest);
            let compass = f64::from((compass.distance(centre) - radius).max(0.));
            let across = (side * 0.7)
                .min(f64::from(above.height().max(1.)))
                .min(2. * compass);
            (centre, across.max(1.) / diagonal.max(f64::EPSILON))
        }
        None => (rect.center(), side * 0.65 / extent.max(f64::EPSILON)),
    }
}

/// How opaque the External volume's faces are drawn over the model.
pub(super) const VOLUME_OPACITY: f32 = 0.45;

/// Most raster pixels drawn for the view; a larger viewport is drawn at
/// a lower resolution and scaled up.
pub(super) const RASTER_PIXEL_LIMIT: usize = 4_000_000;

/// The grey the view draws a wall in: faces with no condition, and an
/// External volume face with a No-slip wall (#184).
pub(super) const WALL_GREY: Color32 = Color32::from_gray(170);

/// Highlight mixed into a selected face.
pub(super) const SELECTED: Color32 = Color32::from_rgb(255, 214, 0);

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
    /// The band left for the legend with an External volume frame.
    room: Option<f32>,
}

/// The faces as last drawn: their bounds, the depth buffer and the coloured
/// image, each kept until what it depends on changes.
pub(super) struct FaceCache {
    faces: Arc<Vec<FaceGroup>>,
    /// The bounds the view is framed on (#184: the External volume's too),
    /// when not the faces' own.
    frame: Option<BoundingBox>,
    centre: [f64; 3],
    /// The frame's largest size, and its diagonal.
    extent: f64,
    diagonal: f64,
    /// How opaque the faces are painted (the External volume's are
    /// translucent, #184).
    pub(super) opacity: f32,
    key: Option<RasterKey>,
    pub(super) raster: FaceRaster,
    /// The viewport the raster covers and its pixels per point.
    pub(super) rect: Rect,
    pixels_per_point: f32,
    pub(super) camera: Camera,
    colours: Vec<Color32>,
    /// Which faces are drawn with stripes (a boundary condition's).
    stripes: Vec<bool>,
    texture: Option<egui::TextureHandle>,
    pub(super) hover_at: Option<egui::Pos2>,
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

    /// The cache of `faces`, framed on `frame` (in the faces' units) or,
    /// without one, on the faces' own bounds.
    fn new(faces: Arc<Vec<FaceGroup>>, frame: Option<BoundingBox>) -> Option<Self> {
        let BoundingBox { min: lo, max: hi } = frame.unwrap_or_else(|| {
            let mut lo = [f64::INFINITY; 3];
            let mut hi = [f64::NEG_INFINITY; 3];
            for v in faces.iter().flat_map(|f| f.triangles.iter().flatten()) {
                for i in 0..3 {
                    lo[i] = lo[i].min(v[i]);
                    hi[i] = hi[i].max(v[i]);
                }
            }
            BoundingBox { min: lo, max: hi }
        });
        let extent = (0..3).map(|i| hi[i] - lo[i]).fold(0.0, f64::max);
        let diagonal = (0..3).map(|i| (hi[i] - lo[i]).powi(2)).sum::<f64>().sqrt();
        (extent.is_finite() && extent > 0.).then(|| FaceCache {
            faces,
            frame,
            opacity: 1.,
            centre: std::array::from_fn(|i| (lo[i] + hi[i]) * 0.5),
            extent,
            diagonal,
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
            stripes: Vec::new(),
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
        let (at, points) = fit(rect, self.extent, self.diagonal, key.room);
        let origin = (at + key.pan - rect.min) * ppp;
        self.camera = Camera {
            right: axes.right,
            up: axes.up,
            back: axes.back,
            centre: self.centre,
            origin: [f64::from(origin.x), f64::from(origin.y)],
            scale: points * f64::from(key.zoom * ppp),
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

    /// The screen position a point of the faces is drawn at.
    pub(super) fn to_screen(&self, v: [f64; 3]) -> egui::Pos2 {
        let ([x, y], _) = self.camera.project(v);
        self.rect.min + vec2(x as f32, y as f32) / self.pixels_per_point
    }

    /// Tests: a screen point inside face `face` as drawn, a pixel whose
    /// neighbours all show the same face, nearest the middle of those.
    #[cfg(all(test, feature = "gui-tests"))]
    pub(super) fn point_inside(&self, face: usize) -> egui::Pos2 {
        let r = &self.raster;
        let at = |x: usize, y: usize| {
            self.rect.min + vec2(x as f32 + 0.5, y as f32 + 0.5) / self.pixels_per_point
        };
        let mut points = Vec::new();
        for y in 2..r.height.saturating_sub(2) {
            for x in 2..r.width.saturating_sub(2) {
                let solid = (y - 2..=y + 2)
                    .all(|v| (x - 2..=x + 2).all(|u| r.face[v * r.width + u] == face as u32));
                if solid {
                    points.push(at(x, y));
                }
            }
        }
        assert!(!points.is_empty(), "face {face} is in view");
        let mid =
            points.iter().fold(egui::Vec2::ZERO, |m, p| m + p.to_vec2()) / points.len() as f32;
        let p = *points
            .iter()
            .min_by(|a, b| {
                (a.to_vec2() - mid)
                    .length()
                    .total_cmp(&(b.to_vec2() - mid).length())
            })
            .unwrap();
        assert_eq!(self.face_at(p), Some(face));
        p
    }

    /// Paint the faces in `colours`, recolouring only when they changed.
    /// Faces in `stripes` are drawn with diagonal stripes of a lighter
    /// shade, so a condition reads apart from a plain wall also without
    /// its colour.
    pub(super) fn paint(&mut self, ui: &egui::Ui, colours: Vec<Color32>, stripes: Vec<bool>) {
        if self.texture.is_none() || colours != self.colours || stripes != self.stripes {
            let width = self.raster.width.max(1);
            // Stripes about 6 points wide whatever the resolution.
            let band = (6.0 * self.pixels_per_point).max(2.0) as usize;
            let pixels = self
                .raster
                .face
                .iter()
                .zip(&self.raster.shade)
                .enumerate()
                .map(|(i, (&face, &shade))| match colours.get(face as usize) {
                    Some(&colour) if face != face_raster::NONE => {
                        let shaded = mix(Color32::BLACK, colour, 0.45 + 0.55 * shade);
                        let striped = stripes.get(face as usize) == Some(&true)
                            && ((i % width + i / width) / band).is_multiple_of(2);
                        if striped {
                            mix(shaded, Color32::WHITE, 0.4)
                        } else {
                            shaded
                        }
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
            self.stripes = stripes;
            self.coloured += 1;
        }
        if let Some(texture) = &self.texture {
            ui.painter().with_clip_rect(self.rect).image(
                texture.id(),
                self.rect,
                Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                Color32::WHITE.gamma_multiply(self.opacity),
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
    /// Faces drawn for picking (Boundary conditions).
    Picking,
    /// The External volume's faces drawn for picking (#184).
    Volume,
    /// The External volume not drawn: the model has no current preview.
    PreviewForVolume,
    /// The External volume's outline on Geometry (#169).
    VolumeOutline,
    /// The selected External volume's face handles on Geometry (#169).
    VolumeHandles,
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
            "Click a face to select · Shift or Ctrl+click adds · right-click or Shift+F10 for Boundary condition… · right-drag orbit · middle-drag pan · wheel zoom"
        }
        Hint::Volume => {
            "Click a face of the External volume to select · double-click or Enter for its Boundary condition… · right-drag orbit · middle-drag pan · wheel zoom"
        }
        Hint::PreviewForVolume => {
            return layout_hint(ui, rect, format!(
                "{} · right-drag orbit · middle-drag pan · wheel zoom",
                super::volume_view::PREVIEW_FOR_VOLUME
            ));
        }
        Hint::VolumeOutline => {
            "Click the External volume to select it · right-drag orbit · middle-drag pan · wheel zoom"
        }
        Hint::VolumeHandles => {
            "Drag a handle to move a face · right-drag orbit · middle-drag pan · wheel zoom"
        }
        Hint::Faces => "Model faces · right-drag orbit · middle-drag pan · wheel zoom",
        Hint::Wireframe => "Surface wireframe · right-drag orbit · middle-drag pan · wheel zoom",
        Hint::Camera => "Right-drag orbit · middle-drag pan · wheel zoom",
    };
    layout_hint(ui, rect, text.into())
}

fn layout_hint(ui: &egui::Ui, rect: Rect, text: String) -> Arc<egui::Galley> {
    ui.painter().layout(
        text,
        egui::FontId::proportional(12.0),
        Tokens::get().text_dim,
        (rect.width() - 24.0).max(40.0),
    )
}

/// Make the cache in `slot` for `faces` framed on `frame` if it is for
/// other faces or another frame, and draw its depth buffer again if the
/// camera, the viewport or the faces `shown` changed; true when it was
/// drawn again.
#[allow(clippy::too_many_arguments)]
pub(super) fn refresh_cache(
    slot: &mut Option<FaceCache>,
    ui: &egui::Ui,
    rect: Rect,
    axes: kit::view_compass::ViewAxes,
    faces: &Arc<Vec<FaceGroup>>,
    frame: Option<BoundingBox>,
    shown: Vec<bool>,
    (yaw, pitch, zoom, pan): (f64, f64, f32, egui::Vec2),
) -> bool {
    if slot
        .as_ref()
        .is_none_or(|cache| !Arc::ptr_eq(&cache.faces, faces) || cache.frame != frame)
    {
        *slot = FaceCache::new(faces.clone(), frame);
    }
    let key = RasterKey {
        faces: Arc::as_ptr(faces) as usize,
        shown,
        max_texture_side: ui.input(|i| i.max_texture_side),
        rect,
        pixels_per_point: ui.ctx().pixels_per_point(),
        yaw,
        pitch,
        zoom,
        pan,
        room: frame.map(|_| legend_room(ui, rect)),
    };
    let Some(cache) = slot.as_mut() else {
        return false;
    };
    let before = cache.rasterized;
    cache.update(key, axes);
    cache.rasterized != before
}

pub(super) fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// A face's colour with the selection and hover highlights mixed in, as
/// the model's faces (#150) and the External volume's (#184) are drawn.
pub(super) fn highlighted(colour: Color32, selected: bool, hovered: bool) -> Color32 {
    let colour = if selected {
        mix(colour, SELECTED, 0.55)
    } else {
        colour
    };
    if hovered {
        mix(colour, Color32::WHITE, 0.4)
    } else {
        colour
    }
}

/// What the pointer did over a view of picked faces this frame: the face
/// under it, and the point clicked with the face there; never over the
/// view compass.
pub(super) struct Pointer {
    pub(super) hover: Option<usize>,
    pub(super) at: Option<egui::Pos2>,
    pub(super) pick: Option<usize>,
}

impl FaceCache {
    /// The pointer over `response`, picking the hovered face again only
    /// when the pointer moved or the drawing changed (`redrawn`); else the
    /// face last hovered, `hover`, stays.
    pub(super) fn pointer(
        &mut self,
        response: &egui::Response,
        compass: Rect,
        redrawn: bool,
        hover: Option<usize>,
    ) -> Pointer {
        let outside = |p: &egui::Pos2| !compass.contains(*p);
        let over = response.hover_pos().filter(outside);
        let hover = if over != self.hover_at || redrawn {
            self.hover_at = over;
            over.and_then(|p| self.face_at(p))
        } else {
            hover
        };
        let at = response.interact_pointer_pos().filter(outside);
        let pick = at.and_then(|p| self.face_at(p));
        Pointer { hover, at, pick }
    }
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
    /// draw, on Boundary conditions with Internal flow, with one name per
    /// face (#150).
    pub(super) fn pickable_faces(&self) -> Option<Arc<Vec<FaceGroup>>> {
        if self.selected_branch() != super::study_tree::Branch::BoundaryConditions
            || !self.domain.internal()
        {
            return None;
        }
        match self.view_surface() {
            ViewSurface::Faces(faces) if self.face_names.len() == faces.len() => Some(faces),
            _ => None,
        }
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

    /// Draw the faces in their conditions' colours, pick under the pointer
    /// and offer Boundary condition… on right-click, Shift+F10 or the Menu
    /// key.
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
        let pointer = cache.pointer(response, compass, redrawn, self.face_hover);
        self.face_hover = pointer.hover;
        if response.clicked_by(egui::PointerButton::Primary) && pointer.at.is_some() {
            let extend = ui.input(|i| i.modifiers.shift || i.modifiers.ctrl || i.modifiers.command);
            let before = self.face_selection.clone();
            self.face_selection.click(pointer.pick, extend);
            if before != self.face_selection {
                self.announce_selection();
            }
        }
        // Right-click on a face outside the selection selects it first.
        if response.secondary_clicked() && pointer.at.is_some() {
            if let Some(face) = pointer.pick.filter(|f| !self.face_selection.contains(*f)) {
                self.face_selection.click(Some(face), false);
                self.announce_selection();
            }
        }
        let open = self.view_menu_open(ui, response, rect, pointer.at);
        let (colours, stripes): (Vec<Color32>, Vec<bool>) = self
            .condition_colours()
            .into_iter()
            .enumerate()
            .map(|(index, (colour, striped))| {
                let selected = self.face_selection.contains(index);
                (
                    highlighted(colour, selected, self.face_hover == Some(index)),
                    striped,
                )
            })
            .unzip();
        if let Some(cache) = self.face_cache.as_mut() {
            cache.paint(ui, colours, stripes);
        }
        let _ = self.face_legend(ui, rect, Hint::Picking);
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
        // On External flow the model is framed with its External volume on
        // every Setup branch (#184), in the model's own units.
        let scale = f64::from(self.scale);
        let frame = (self.view_frame())
            .filter(|_| scale > 0.)
            .map(|frame| BoundingBox {
                min: frame.min.map(|v| v / scale),
                max: frame.max.map(|v| v / scale),
            });
        let shown = self.shown_faces();
        let view = (self.yaw, self.pitch, self.zoom, self.pan);
        refresh_cache(
            &mut self.face_cache,
            ui,
            rect,
            axes,
            faces,
            frame,
            shown,
            view,
        )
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
        // the faces take their conditions' colours and stripes (#150).
        let by_material = self.colours_by_material();
        let body = self.body_colour(&fluidcraft::geometry_tree::Key::Body);
        let conditions = self.condition_colours();
        // A face with no name (names from another model) takes a plain
        // grey.
        let (colours, stripes): (Vec<Color32>, Vec<bool>) = (0..faces.len())
            .map(|index| match conditions.get(index) {
                _ if by_material => (body, false),
                Some(&paint) => paint,
                None => (WALL_GREY, false),
            })
            .unzip();
        if let Some(cache) = self.face_cache.as_mut() {
            cache.paint(ui, colours, stripes);
        }
        if by_material {
            self.paint_material_legend(ui, rect, Hint::Faces);
        } else if self.volume_box().is_none() {
            // The External volume draws its own legend (#184).
            let _ = self.face_legend(ui, rect, Hint::Faces);
        }
    }

    /// Whether the view's menu opens (Some(true)), closes (Some(false)) or
    /// stays as it is: a right-click at `at` opens it there (the caller
    /// selects the face first), the Menu key or Shift+F10 with the view
    /// focused opens it at the centre with its first item focused, and a
    /// click closes it.
    pub(super) fn view_menu_open(
        &mut self,
        ui: &mut egui::Ui,
        response: &egui::Response,
        rect: Rect,
        at: Option<egui::Pos2>,
    ) -> Option<bool> {
        let mut open = None;
        if response.secondary_clicked() && at.is_some() {
            self.face_menu_at = at;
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
        open
    }

    /// The view's menu on Boundary conditions: Boundary condition… for the
    /// selected faces, and Clear selection.
    /// On External flow the selection is one face of the External volume
    /// (#184).
    pub(super) fn face_menu(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        open: Option<bool>,
    ) {
        let mut condition = false;
        let mut clear = false;
        let mut focused = false;
        let selected = match self.volume_box() {
            Some(_) => self
                .selected_face
                .map(|face| format!("{} selected", face.key())),
            None => (!self.face_selection.is_empty())
                .then(|| format!("{} selected", faces_count(self.face_selection.len()))),
        };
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
                if let Some(selected) = &selected {
                    ui.label(selected);
                    let r = ui.button(super::boundary_conditions::BOUNDARY_CONDITION_ITEM);
                    first(ui, &r);
                    focused |= r.has_focus();
                    if r.clicked() {
                        condition = true;
                        ui.close();
                    }
                } else {
                    ui.label("No faces selected");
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
        if condition {
            self.open_boundary_dialog(None, Some(response.id));
        }
        if clear && self.volume_box().is_some() {
            self.selected_face = None;
            self.status = "Face selection cleared".into();
        } else if clear {
            self.face_selection.clear();
            self.announce_selection();
        }
        // A closed menu hands focus back to the view it came from, unless
        // the user moved on to another control or a dialog opened.
        let lost = ui.memory(|m| m.focused().is_none());
        if self.face_menu_open && !is_open && !condition && (self.face_menu_had_focus || lost) {
            response.request_focus();
        }
        self.face_menu_open = is_open;
        self.face_menu_had_focus = is_open && focused;
    }

    /// The legend, bottom left above the hint: each condition's swatch,
    /// name, type and faces, then the walls.
    /// Returns the area it covers.
    pub(super) fn face_legend(&self, ui: &egui::Ui, rect: Rect, hint: Hint) -> Rect {
        let t = Tokens::get();
        let mut covered = Rect::NOTHING;
        let entries = self.condition_legend();
        let row = LEGEND_ROW;
        let hint = viewport_hint(ui, rect, hint).size().y;
        let top = rect.bottom() - LEGEND_FOOT - hint - row * entries.len() as f32;
        let painter = ui.painter().with_clip_rect(rect);
        for (i, (colour, text)) in entries.into_iter().enumerate() {
            let y = top + row * i as f32;
            let swatch = Rect::from_min_size(pos2(rect.left() + 12.0, y + 3.0), vec2(12.0, 12.0));
            painter.rect_filled(swatch, 2, colour);
            covered = covered.union(swatch);
            covered = covered.union(painter.text(
                pos2(rect.left() + 30.0, y + 9.0),
                egui::Align2::LEFT_CENTER,
                text,
                egui::FontId::proportional(13.0),
                t.text,
            ));
        }
        covered
    }
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "volume_view_tests.rs"]
mod volume_view_tests;
