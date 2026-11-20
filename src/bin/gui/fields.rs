//! Results stage: a colour-mapped section plane through the saved mesh, with
//! the boundary patches for context, read natively and off the UI thread.
use eframe::egui::{self, pos2, vec2, Color32, Rect, Sense};
use fluidcraft::{
    fields::{self, Field, Limits, Mesh, PatchKind, Progress},
    section::{self, Axis, Plane, Section},
};
use std::sync::{atomic::AtomicBool, mpsc, Arc};

type Loaded = anyhow::Result<(Arc<Mesh>, Arc<Field>)>;

/// A mesh/field load on a worker thread; dropping it cancels the load.
struct Loading {
    progress: Arc<Progress>,
    receiver: mpsc::Receiver<Loaded>,
    what: String,
}
impl Drop for Loading {
    fn drop(&mut self) {
        self.progress.cancel();
    }
}
/// A section cut on a worker thread; dropping it cancels the cut.
struct Cutting {
    cancel: Arc<AtomicBool>,
    receiver: mpsc::Receiver<anyhow::Result<Section>>,
    plane: Plane,
}
impl Drop for Cutting {
    fn drop(&mut self) {
        self.cancel
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Faces below this count are cut on the UI thread (a few milliseconds).
const INLINE_CUT_FACES: usize = 200_000;
/// Least time a status stands before the live region shows the next one.
/// Orca drops a second event of a kind from the same app within 0.1 s, so
/// an outcome that follows "Loading …" at once would go unheard.
const STATUS_GAP: std::time::Duration = std::time::Duration::from_millis(300);
/// Boundary triangles drawn for context; larger boundaries are thinned evenly.
const MAX_BOUNDARY_TRIANGLES: usize = 400_000;

/// How boundary patches are drawn around the section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Boundary {
    Off,
    /// Context colours by kind: inlet blue, outlet orange, walls grey.
    Kind,
    /// Each face coloured by its owner cell's field value.
    Field,
}

/// World-space triangles, centred on the mesh and scaled to unit extent.
struct Scene {
    key: (usize, usize, Boundary),
    positions: Vec<[f32; 3]>,
    colors: Vec<Color32>,
    triangles: Vec<[u32; 3]>,
    boundary_thinned: bool,
    range: [f64; 2],
    range_label: &'static str,
}

#[derive(Default)]
pub struct View {
    case: String,
    time: String,
    field: String,
    times: Vec<String>,
    fields: Vec<String>,
    mesh: Option<Arc<Mesh>>,
    pub(super) data: Option<Arc<Field>>,
    loading: Option<Loading>,
    plane: Option<(Axis, f64)>,
    section: Option<Arc<Section>>,
    cutting: Option<Cutting>,
    show_boundary: bool,
    // Colour the boundary by the field instead of by patch kind.
    pub(super) boundary_by_field: bool,
    // The offset slider is being dragged: announce when it is released.
    adjusting: bool,
    announce_section: bool,
    summary: String,
    // Polite live-region announcement of the last outcome.
    status: String,
    // Outcomes said so far; a repeat of the same text counts as new.
    said: u64,
    // What the live region shows, which outcome, and since when (STATUS_GAP).
    shown: String,
    shown_said: u64,
    shown_at: Option<std::time::Instant>,
    error: String,
    // The Slice tool asked for the section's controls to take focus.
    focus_section: bool,
    pub(super) yaw: f64,
    pub(super) pitch: f64,
    pub(super) zoom: f32,
    pan: egui::Vec2,
    scene: Option<Scene>,
    projected: Option<([u32; 8], Arc<egui::Mesh>)>,
    #[cfg(test)]
    pub(super) layout: Option<(Rect, Rect)>,
}

fn orientation(axis: Axis) -> (f64, f64) {
    match axis {
        Axis::X => (0.25 - std::f64::consts::FRAC_PI_2, 0.2),
        Axis::Y => (0.25, 0.2),
        Axis::Z => (0.25, 1.3),
    }
}

impl View {
    pub fn synchronize(&mut self, ctx: &egui::Context, case: &str, busy: bool) {
        if self.case != case {
            *self = Self {
                case: case.into(),
                field: "U".into(),
                show_boundary: true,
                yaw: 0.25,
                pitch: 0.2,
                zoom: 1.0,
                ..Default::default()
            };
        }
        if busy {
            // An operation may change the saved case: drop the in-memory copy.
            self.drop_results();
            if self.status.starts_with("Loaded") || self.status.starts_with("Section") {
                self.status.clear();
            }
        }
        self.poll(ctx);
    }
    /// Announces `text` in the live region, even if it repeats the last one.
    fn say(&mut self, text: impl Into<String>) {
        self.status = text.into();
        self.said += 1;
    }
    /// Collects a finished load or cut. Runs every frame on any stage.
    pub(super) fn collect(&mut self, ctx: &egui::Context) {
        self.poll(ctx);
    }
    fn drop_results(&mut self) {
        self.loading = None;
        self.cutting = None;
        self.data = None;
        self.mesh = None;
        self.section = None;
        self.scene = None;
        self.projected = None;
        self.plane = None;
        self.summary.clear();
    }
    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(loading) = &self.loading {
            match loading.receiver.try_recv() {
                Ok(result) => {
                    self.loading = None;
                    self.loaded(result);
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.loading = None;
                    self.error = "Loading stopped unexpectedly".into();
                    self.say("Saved field unavailable — see error");
                }
            }
        }
        if let Some(cutting) = &self.cutting {
            match cutting.receiver.try_recv() {
                Ok(Ok(section)) => {
                    self.cutting = None;
                    // A cut for a plane that has since moved is dropped; the
                    // current plane is cut next.
                    if section.plane == self.current_plane() {
                        self.set_section(section);
                    }
                }
                Ok(Err(e)) => {
                    self.cutting = None;
                    if !e.is::<fields::Cancelled>() {
                        self.error = format!("{e:#}");
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(30));
                }
                Err(mpsc::TryRecvError::Disconnected) => self.cutting = None,
            }
        }
        self.update_section(ctx);
    }
    fn loaded(&mut self, result: Loaded) {
        match result {
            Ok((mesh, field)) => {
                if self.mesh.as_ref().is_none_or(|m| !Arc::ptr_eq(m, &mesh)) {
                    let (axis, offset) = section::default_plane(&mesh.bounds);
                    self.plane = Some((axis, offset));
                    (self.yaw, self.pitch) = orientation(axis);
                    self.zoom = 1.0;
                    self.pan = egui::Vec2::ZERO;
                    self.section = None;
                }
                // A section always follows (inline or on a worker) and its
                // summary is the announced outcome; an interim "Loaded …" a
                // frame earlier would be the only update screen readers say.
                let loaded = format!(
                    "Loaded {} at time {}: {} cells",
                    field.label(),
                    field.time,
                    mesh.cells
                );
                if !self.status.starts_with("Loading") {
                    self.say(loaded);
                }
                self.mesh = Some(mesh);
                self.data = Some(field);
                self.error.clear();
                self.scene = None;
                self.announce_section = true;
                if let Some(section) = &self.section {
                    self.summary = self.summary_for(section);
                }
            }
            Err(e) if e.is::<fields::Cancelled>() => {
                self.say("Loading cancelled");
            }
            Err(e) => {
                self.error = format!("{e:#}");
                self.say("Saved field unavailable — see error");
            }
        }
    }
    fn current_plane(&self) -> Option<Plane> {
        self.plane.map(|(axis, offset)| Plane::axis(axis, offset))
    }
    /// Starts a cut when the plane differs from the shown section.
    fn update_section(&mut self, ctx: &egui::Context) {
        let (Some(mesh), Some(plane)) = (self.mesh.clone(), self.current_plane()) else {
            return;
        };
        if self
            .section
            .as_ref()
            .is_some_and(|s| s.plane == Some(plane))
            || self.cutting.as_ref().is_some_and(|c| c.plane == plane)
        {
            return;
        }
        if mesh.faces.len() < INLINE_CUT_FACES {
            self.cutting = None;
            match section::cut(&mesh, plane, &AtomicBool::new(false)) {
                Ok(s) => self.set_section(s),
                Err(e) => self.error = format!("{e:#}"),
            }
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let (sender, receiver) = mpsc::channel();
        let flag = cancel.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = sender.send(section::cut(&mesh, plane, &flag));
            ctx.request_repaint();
        });
        // Replacing an older cut cancels it.
        self.cutting = Some(Cutting {
            cancel,
            receiver,
            plane,
        });
    }
    fn set_section(&mut self, section: Section) {
        let section = Arc::new(section);
        self.summary = self.summary_for(&section);
        self.section = Some(section);
        self.scene = None;
        if !self.adjusting && (self.announce_section || self.data.is_some()) {
            self.announce_section = false;
            if self.data.is_some() {
                self.say(self.summary.clone());
            }
        }
    }
    /// The summary of `section`, naming the plane it was cut at.
    fn summary_for(&self, section: &Section) -> String {
        let plane = section.plane.and_then(|p| {
            Axis::ALL
                .into_iter()
                .find(|a| a.normal() == p.normal)
                .map(|a| (a, p.offset))
        });
        let (Some(field), Some((axis, offset))) = (&self.data, plane.or(self.plane)) else {
            return String::new();
        };
        let units = field.units();
        match section.stats(field) {
            Some(s) => format!(
                "Section {} = {} m, {} at time {}: min {} {units}, max {} {units}, area-weighted mean {} {units}, over {} cells",
                axis.name(),
                number(offset),
                field.label(),
                field.time,
                number(s.min),
                number(s.max),
                number(s.mean),
                s.cells
            ),
            None => format!(
                "Section {} = {} m does not cut the fluid region",
                axis.name(),
                number(offset)
            ),
        }
    }

    fn discover(&mut self, case: &str) {
        self.drop_results();
        self.times.clear();
        self.time.clear();
        match fields::times(std::path::Path::new(case)) {
            Ok(v) => {
                self.times = v;
                self.time = self.times.last().cloned().unwrap_or_default();
                self.error.clear();
                self.discover_fields(case);
                let found: String = match self.times.len() {
                    0 => "No saved times found".into(),
                    n => format!(
                        "Found {n} saved time{}; selected {}",
                        if n == 1 { "" } else { "s" },
                        self.time
                    ),
                };
                self.say(found);
            }
            Err(e) => {
                self.error = e.to_string();
                self.say("Saved times unavailable — see error");
            }
        }
    }
    fn discover_fields(&mut self, case: &str) {
        self.fields = fields::field_names(std::path::Path::new(case), &self.time)
            .map(|v| v.into_iter().map(|(name, _)| name).collect())
            .unwrap_or_default();
        if !self.fields.contains(&self.field) {
            self.field = ["U", "p"]
                .into_iter()
                .find(|n| self.fields.iter().any(|f| f == n))
                .map(String::from)
                .or_else(|| self.fields.first().cloned())
                .unwrap_or_else(|| self.field.clone());
        }
    }
    pub(super) fn load(&mut self, ctx: &egui::Context, case: &str) {
        self.data = None;
        self.scene = None;
        let progress = Arc::new(Progress::default());
        let (sender, receiver) = mpsc::channel();
        let mesh = self.mesh.clone().filter(|m| {
            m.source
                == std::path::Path::new(case)
                    .canonicalize()
                    .unwrap_or_default()
        });
        let (case_path, time, name) = (
            std::path::PathBuf::from(case),
            self.time.clone(),
            self.field.clone(),
        );
        let worker = progress.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let limits = Limits::default();
            let result = (|| {
                // The whole total first, so the bar never goes back.
                fields::presize(&worker, &case_path, &time, &name, mesh.is_none())?;
                let mesh = match mesh {
                    Some(m) => m,
                    None => Arc::new(fields::load_mesh(&case_path, &limits, &worker)?),
                };
                let field = fields::load_field(&mesh, &time, &name, &limits, &worker)?;
                Ok((mesh, Arc::new(field)))
            })();
            let _ = sender.send(result);
            ctx.request_repaint();
        });
        self.say(format!("Loading {} at time {}…", self.field, self.time));
        self.loading = Some(Loading {
            progress,
            receiver,
            what: self.status.clone(),
        });
    }

    /// A saved-field read is in flight. Case operations that take the case
    /// lock (such as a recovery capture) wait for it, or the read fails.
    pub(super) fn reading(&self) -> bool {
        self.loading.is_some()
    }
    /// An in-flight read whose result never arrives while the sender lives.
    #[cfg(all(test, feature = "gui-tests"))]
    pub(super) fn start_test_reading(&mut self) -> mpsc::Sender<Loaded> {
        let (sender, receiver) = mpsc::channel();
        self.loading = Some(Loading {
            progress: Arc::new(Progress::default()),
            receiver,
            what: "Loading U at time 1…".into(),
        });
        sender
    }
    /// Dropping the load cancels its worker.
    pub(super) fn cancel_loading(&mut self) {
        self.loading = None;
        self.say("Loading cancelled");
    }

    /// `locked` disables the controls; `discard` also drops the loaded results
    /// (an operation that may change the saved case is running).
    pub fn controls(&mut self, ui: &mut egui::Ui, case: &str, locked: bool, discard: bool) {
        self.synchronize(ui.ctx(), case, discard);
        ui.label("Read-only saved results; no solver is launched.");
        let loading = self.loading.is_some();
        ui.add_enabled_ui(!locked && !loading, |ui| {
            if ui.button("Discover saved times").clicked() {
                self.discover(case);
            }
            if super::accessibility::combo(ui, "Saved time", &mut self.time, &self.times) {
                self.data = None;
                self.status.clear();
                self.discover_fields(case);
            }
            let items = self.fields.clone();
            if super::accessibility::combo(ui, "Field", &mut self.field, &items) {
                self.data = None;
                self.status.clear();
            }
            let ready = !self.time.is_empty() && !self.field.is_empty();
            if ui
                .add_enabled(ready, egui::Button::new("Load saved field"))
                .clicked()
            {
                self.load(ui.ctx(), case);
            }
        });
        if let Some(l) = &self.loading {
            ui.label(&l.what);
            let bar = ui.add(egui::ProgressBar::new(l.progress.fraction()).show_percentage());
            let fraction = l.progress.fraction();
            ui.ctx().accesskit_node_builder(bar.id, |node| {
                node.set_label("Loading progress");
                node.set_numeric_value((fraction * 100.0).round() as f64);
            });
            if ui.button("Cancel loading").clicked() {
                self.cancel_loading();
            }
        }
        if let (Some(mesh), Some((mut axis, mut offset))) = (self.mesh.clone(), self.plane) {
            ui.separator();
            ui.add_enabled_ui(!locked, |ui| {
                let mut name = axis.name().to_owned();
                let axes = Axis::ALL.map(|a| a.name().to_owned());
                let (changed, normal) =
                    super::accessibility::combo_with_id(ui, "Section normal", &mut name, &axes);
                if std::mem::take(&mut self.focus_section) {
                    ui.memory_mut(|m| m.request_focus(normal));
                }
                if changed {
                    axis = Axis::ALL[axes.iter().position(|a| *a == name).unwrap_or(1)];
                    offset = section::centre(&mesh.bounds, axis);
                    (self.yaw, self.pitch) = orientation(axis);
                    self.announce_section = true;
                }
                let i = axis.index();
                let (lo, hi) = (mesh.bounds[0][i], mesh.bounds[1][i]);
                ui.horizontal(|ui| {
                    let label = ui.label("Section offset [m]");
                    let slider = ui
                        .add(
                            egui::Slider::new(&mut offset, lo..=hi)
                                .custom_formatter(|v, _| number(v))
                                .clamping(egui::SliderClamping::Always),
                        )
                        .labelled_by(label.id);
                    self.adjusting = slider.dragged();
                    if slider.drag_stopped() || (slider.changed() && !slider.dragged()) {
                        self.announce_section = true;
                    }
                });
                if ui.button("Default section").clicked() {
                    (axis, offset) = section::default_plane(&mesh.bounds);
                    (self.yaw, self.pitch) = orientation(axis);
                    self.announce_section = true;
                }
                if ui
                    .checkbox(&mut self.show_boundary, "Show boundary surfaces")
                    .changed()
                {
                    self.scene = None;
                }
                ui.add_enabled_ui(self.show_boundary, |ui| {
                    if ui
                        .checkbox(&mut self.boundary_by_field, "Colour boundary by field")
                        .changed()
                    {
                        self.scene = None;
                    }
                });
            });
            self.plane = Some((axis, offset));
            if self.announce_section && !self.adjusting {
                // Announce once the section for the settled plane is shown.
                if let Some(s) = self.section.clone() {
                    if s.plane == self.current_plane() {
                        self.announce_section = false;
                        self.summary = self.summary_for(&s);
                        if !self.summary.is_empty() {
                            self.say(self.summary.clone());
                        }
                    }
                }
            }
            if !self.summary.is_empty() {
                ui.label(&self.summary);
            }
        }
        // An explicit scope keeps the live region the same node while the
        // loading block and notices come and go before it. A re-added node is
        // announced again, and Orca then drops the real update that follows
        // as a repeat.
        if self.shown != self.status || self.shown_said != self.said {
            let now = std::time::Instant::now();
            match self.shown_at.map(|t| now.duration_since(t)) {
                Some(stood) if stood < STATUS_GAP => {
                    ui.ctx().request_repaint_after(STATUS_GAP - stood);
                }
                _ => {
                    if self.shown == self.status && !self.shown.is_empty() {
                        // The same outcome again: empty the region first, so
                        // refilling it is a change that is announced.
                        self.shown.clear();
                        ui.ctx().request_repaint_after(STATUS_GAP);
                    } else {
                        self.shown = self.status.clone();
                        self.shown_said = self.said;
                    }
                    self.shown_at = Some(now);
                }
            }
        }
        ui.scope_builder(
            egui::UiBuilder::new().scope_id(egui::Id::unique("fluidcraft-results-status")),
            // Always present, empty when there is nothing to say: removing
            // and re-adding the node would announce it again.
            |ui| super::accessibility::status(ui, &self.shown),
        );
        if locked {
            ui.label("Inspection unavailable during case operations.");
        }
        ui.colored_label(Color32::LIGHT_RED, &self.error);
    }

    /// The toolbar's view tools, on the field view's camera.
    pub(super) fn view_tool(&mut self, tool: super::toolbar::ViewTool) {
        use super::toolbar::ViewTool;
        match tool {
            ViewTool::OrbitLeft => self.yaw -= 0.1,
            ViewTool::OrbitRight => self.yaw += 0.1,
            ViewTool::OrbitUp => self.pitch = (self.pitch + 0.1).clamp(-1.55, 1.55),
            ViewTool::OrbitDown => self.pitch = (self.pitch - 0.1).clamp(-1.55, 1.55),
            ViewTool::ZoomIn => self.zoom = (self.zoom * 1.25).min(50.0),
            ViewTool::ZoomOut => self.zoom = (self.zoom / 1.25).max(0.1),
            // As Fit view on Geometry: orientation, zoom and pan, here
            // facing the section plane.
            ViewTool::Fit => {
                let axis = self.plane.map_or(Axis::Y, |(axis, _)| axis);
                (self.yaw, self.pitch) = orientation(axis);
                self.zoom = 1.0;
                self.pan = egui::Vec2::ZERO;
            }
        }
    }

    /// The Slice tool: the one section plane, created at its default if
    /// there is none, and its controls focused. The hook for #106, which
    /// adds a slice to a list here instead.
    pub(super) fn slice(&mut self) -> super::toolbar::Slice {
        use super::toolbar::Slice;
        let Some(mesh) = self.mesh.clone() else {
            return Slice::NothingLoaded;
        };
        self.focus_section = true;
        self.announce_section = true;
        if self.plane.is_some() {
            return Slice::Focused;
        }
        let (axis, offset) = section::default_plane(&mesh.bounds);
        self.plane = Some((axis, offset));
        (self.yaw, self.pitch) = orientation(axis);
        Slice::Created
    }

    pub fn show(&mut self, ui: &mut egui::Ui, case: &str) {
        if self.case != case {
            self.data = None;
        }
        let (Some(d), Some(mesh)) = (self.data.clone(), self.mesh.clone()) else {
            ui.label(if self.loading.is_some() {
                "Loading saved results…"
            } else {
                "Choose a saved time and field, then Load saved field."
            });
            return;
        };
        // Metadata must not consume the canvas at narrow sizes or with long paths.
        let metadata_height = (ui.available_height() - 200.0).clamp(0.0, 90.0);
        egui::ScrollArea::vertical()
            .id_salt("saved-field-metadata")
            .max_height(metadata_height)
            .show(ui, |ui| {
                ui.label(format!(
                    "Source simulation: saved case {} | time {} | {} | {} cells, {} points, {}{}",
                    d.source.display(),
                    d.time,
                    d.label(),
                    mesh.cells,
                    mesh.points.len(),
                    if mesh.binary { "binary" } else { "ASCII" },
                    if mesh.compressed { ", compressed" } else { "" }
                ));
                ui.label(if self.show_boundary && self.boundary_by_field {
                    "Cell values, flat per cell (not interpolated). Boundary: translucent, each face coloured by its owner cell's value."
                } else {
                    "Cell values, flat per cell (not interpolated). Boundary: inlet blue, outlet orange, walls translucent grey."
                });
            });
        ui.label("Drag to orbit · scroll to zoom · middle-drag to pan.");
        // Pointer only: the toolbar's view tools orbit, zoom and fit by
        // keyboard, so the canvas is not a Tab stop. It is a named image described by the
        // section summary.
        let (rect, response) =
            ui.allocate_exact_size(ui.available_size().max(vec2(0.0, 0.0)), Sense::DRAG);
        let summary = self.summary.clone();
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_role(egui::accesskit::Role::Image);
            node.set_label("Field section view");
            if !summary.is_empty() {
                node.set_description(summary);
            }
        });
        #[cfg(test)]
        {
            self.layout = Some((rect, ui.clip_rect()));
        }
        if response.dragged_by(egui::PointerButton::Middle) {
            self.pan += ui.input(|i| i.pointer.delta());
        } else if response.dragged() {
            let delta = ui.input(|i| i.pointer.delta());
            self.yaw += delta.x as f64 * 0.01;
            self.pitch = (self.pitch + delta.y as f64 * 0.01).clamp(-1.55, 1.55);
        }
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.zoom = (self.zoom * (scroll * 0.002).exp()).clamp(0.1, 50.0);
            }
        }
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0, Color32::from_gray(24));
        let Some(section) = self.section.clone() else {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Computing section…",
                egui::FontId::proportional(16.0),
                Color32::LIGHT_GRAY,
            );
            return;
        };
        let boundary = match (self.show_boundary, self.boundary_by_field) {
            (false, _) => Boundary::Off,
            (true, false) => Boundary::Kind,
            (true, true) => Boundary::Field,
        };
        let key = (
            Arc::as_ptr(&section) as usize,
            Arc::as_ptr(&d) as usize,
            boundary,
        );
        if self.scene.as_ref().is_none_or(|s| s.key != key) {
            self.scene = Some(build_scene(&mesh, &section, &d, boundary, key));
            self.projected = None;
        }
        let scene = self.scene.as_ref().unwrap();
        let view = [
            rect.min.x,
            rect.min.y,
            rect.max.x,
            rect.max.y,
            self.yaw as f32,
            self.pitch as f32,
            self.zoom,
            self.pan.x + self.pan.y * 7919.0,
        ]
        .map(f32::to_bits);
        if self.projected.as_ref().is_none_or(|(k, _)| *k != view) {
            let mesh = project(scene, rect, self.yaw, self.pitch, self.zoom, self.pan);
            self.projected = Some((view, Arc::new(mesh)));
        }
        painter.add(egui::Shape::mesh(
            self.projected.as_ref().unwrap().1.clone(),
        ));
        if section.is_empty() {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "The section does not cut the fluid region",
                egui::FontId::proportional(16.0),
                Color32::LIGHT_GRAY,
            );
        }
        color_bar(&painter, rect, scene.range, scene.range_label, &d);
        if scene.boundary_thinned {
            painter.text(
                rect.left_bottom() + vec2(10.0, -10.0),
                egui::Align2::LEFT_BOTTOM,
                "Boundary drawn thinned for speed",
                egui::FontId::proportional(12.0),
                Color32::LIGHT_GRAY,
            );
        }
    }
}

/// Four significant figures, scientific outside 0.001–100000.
fn number(v: f64) -> String {
    if v == 0.0 {
        "0".into()
    } else if (1e-3..1e5).contains(&v.abs()) {
        let digits = (3 - v.abs().log10().floor() as i32).max(0) as usize;
        format!("{v:.digits$}")
    } else {
        format!("{v:.3e}")
    }
}

/// Viridis (CC0; Smith, van der Walt and Firing), sampled at 9 stops.
fn color(t: f64) -> Color32 {
    const STOPS: [[u8; 3]; 9] = [
        [68, 1, 84],
        [71, 44, 122],
        [59, 81, 139],
        [44, 113, 142],
        [33, 144, 141],
        [39, 173, 129],
        [92, 200, 99],
        [170, 220, 50],
        [253, 231, 37],
    ];
    let x = t.clamp(0.0, 1.0) * 8.0;
    let i = (x.floor() as usize).min(7);
    let f = x - i as f64;
    let c: [u8; 3] = std::array::from_fn(|k| {
        (STOPS[i][k] as f64 + (STOPS[i + 1][k] as f64 - STOPS[i][k] as f64) * f).round() as u8
    });
    Color32::from_rgb(c[0], c[1], c[2])
}
fn patch_color(kind: PatchKind) -> Color32 {
    match kind {
        PatchKind::Inlet => Color32::from_rgba_unmultiplied(70, 130, 255, 120),
        PatchKind::Outlet => Color32::from_rgba_unmultiplied(255, 140, 0, 120),
        PatchKind::Wall | PatchKind::Other => Color32::from_rgba_unmultiplied(170, 170, 170, 26),
    }
}

/// A boundary face coloured by the field, translucent so the section inside
/// stays visible.
fn boundary_tint(c: Color32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 110)
}

fn boundary_faces(mesh: &Mesh) -> impl Iterator<Item = (usize, PatchKind)> + '_ {
    mesh.patches
        .iter()
        .flat_map(|p| (p.start..p.start + p.len).map(move |f| (f, p.kind)))
}

fn build_scene(
    mesh: &Mesh,
    section: &Section,
    field: &Field,
    boundary: Boundary,
    key: (usize, usize, Boundary),
) -> Scene {
    let [lo, hi] = mesh.bounds;
    let centre: [f64; 3] = std::array::from_fn(|i| 0.5 * (lo[i] + hi[i]));
    let extent = (0..3).map(|i| hi[i] - lo[i]).fold(0.0, f64::max).max(1e-30);
    let local = |p: &[f64; 3]| -> [f32; 3] {
        std::array::from_fn(|i| ((p[i] - centre[i]) / extent) as f32)
    };
    let mut range = section.stats(field).map_or(field.range, |s| [s.min, s.max]);
    let mut range_label = "section range";
    if boundary == Boundary::Field {
        // One scale for the section and the boundary faces' owner cells.
        if section.is_empty() {
            range = [f64::INFINITY, f64::NEG_INFINITY];
        }
        for (f, _) in boundary_faces(mesh) {
            let v = field.values[mesh.owner[f] as usize];
            range = [range[0].min(v), range[1].max(v)];
        }
        range_label = "section and boundary range";
    }
    let t_of = |value: f64| {
        if range[1] > range[0] {
            (value - range[0]) / (range[1] - range[0])
        } else {
            0.5
        }
    };
    let mut scene = Scene {
        key,
        positions: Vec::new(),
        colors: Vec::new(),
        triangles: Vec::new(),
        boundary_thinned: false,
        range,
        range_label,
    };
    for k in 0..section.len() {
        let poly = section.polygon(k);
        let c = color(t_of(field.values[section.cells[k] as usize]));
        let mut centroid = [0.0; 3];
        for p in poly {
            for i in 0..3 {
                centroid[i] += p[i] / poly.len() as f64;
            }
        }
        let base = scene.positions.len() as u32;
        scene.positions.push(local(&centroid));
        scene.colors.push(c);
        for p in poly {
            scene.positions.push(local(p));
            scene.colors.push(c);
        }
        let n = poly.len() as u32;
        for j in 0..n {
            scene
                .triangles
                .push([base, base + 1 + j, base + 1 + (j + 1) % n]);
        }
    }
    if boundary != Boundary::Off {
        let total: usize = boundary_faces(mesh)
            .map(|(f, _)| mesh.faces.face(f).len() - 2)
            .sum();
        let stride = total.div_ceil(MAX_BOUNDARY_TRIANGLES).max(1);
        scene.boundary_thinned = stride > 1;
        for patch in &mesh.patches {
            for f in (patch.start..patch.start + patch.len).step_by(stride) {
                let c = match boundary {
                    Boundary::Field => {
                        boundary_tint(color(t_of(field.values[mesh.owner[f] as usize])))
                    }
                    _ => patch_color(patch.kind),
                };
                let face = mesh.faces.face(f);
                let base = scene.positions.len() as u32;
                for &v in face {
                    scene.positions.push(local(&mesh.points[v as usize]));
                    scene.colors.push(c);
                }
                for j in 1..face.len() as u32 - 1 {
                    scene.triangles.push([base, base + j, base + j + 1]);
                }
            }
        }
    }
    scene
}

/// Orthographic projection, triangles drawn far to near (painter's order).
fn project(
    scene: &Scene,
    rect: Rect,
    yaw: f64,
    pitch: f64,
    zoom: f32,
    pan: egui::Vec2,
) -> egui::Mesh {
    let (sy, cy) = (yaw as f32).sin_cos();
    let (sp, cp) = (pitch as f32).sin_cos();
    let right = [cy, -sy, 0.0];
    let up = [sy * sp, cy * sp, cp];
    let back = [-sy * cp, -cy * cp, sp];
    let dot = |a: &[f32; 3], b: &[f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let scale = rect.width().min(rect.height()) * 0.8 * zoom;
    let centre = rect.center() + pan;
    let depth: Vec<f32> = scene.positions.iter().map(|p| dot(p, &back)).collect();
    let mut order: Vec<u32> = (0..scene.triangles.len() as u32).collect();
    order.sort_unstable_by(|a, b| {
        let d = |t: u32| {
            let t = scene.triangles[t as usize];
            depth[t[0] as usize] + depth[t[1] as usize] + depth[t[2] as usize]
        };
        d(*a).total_cmp(&d(*b))
    });
    let mut out = egui::Mesh::default();
    out.vertices.reserve(scene.positions.len());
    for (p, c) in scene.positions.iter().zip(&scene.colors) {
        out.colored_vertex(
            centre + vec2(dot(p, &right) * scale, -dot(p, &up) * scale),
            *c,
        );
    }
    out.indices.reserve(order.len() * 3);
    for t in order {
        out.indices.extend_from_slice(&scene.triangles[t as usize]);
    }
    out
}

fn color_bar(
    painter: &egui::Painter,
    rect: Rect,
    range: [f64; 2],
    range_label: &str,
    field: &Field,
) {
    let height = (rect.height() * 0.5).clamp(40.0, 260.0);
    let bar = Rect::from_min_size(
        pos2(rect.right() - 90.0, rect.top() + 36.0),
        vec2(16.0, height),
    );
    if !rect.contains_rect(bar) {
        return;
    }
    let mut mesh = egui::Mesh::default();
    const STEPS: usize = 32;
    for s in 0..=STEPS {
        let t = s as f64 / STEPS as f64;
        let y = bar.bottom() - bar.height() * t as f32;
        let c = color(t);
        mesh.colored_vertex(pos2(bar.left(), y), c);
        mesh.colored_vertex(pos2(bar.right(), y), c);
        if s > 0 {
            let i = (2 * s) as u32;
            mesh.add_triangle(i - 2, i - 1, i);
            mesh.add_triangle(i - 1, i + 1, i);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
    let font = egui::FontId::proportional(12.0);
    let units = field.units();
    painter.text(
        bar.center_top() - vec2(0.0, 6.0),
        egui::Align2::CENTER_BOTTOM,
        format!("{} [{units}]", field.label()),
        font.clone(),
        Color32::WHITE,
    );
    painter.text(
        bar.right_top() + vec2(4.0, 0.0),
        egui::Align2::LEFT_TOP,
        number(range[1]),
        font.clone(),
        Color32::WHITE,
    );
    painter.text(
        bar.right_bottom() + vec2(4.0, 0.0),
        egui::Align2::LEFT_BOTTOM,
        number(range[0]),
        font.clone(),
        Color32::WHITE,
    );
    painter.text(
        bar.center_bottom() + vec2(0.0, 6.0),
        egui::Align2::CENTER_TOP,
        range_label,
        font,
        Color32::LIGHT_GRAY,
    );
}

#[cfg(test)]
#[path = "fields_tests.rs"]
mod tests;
