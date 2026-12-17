//! Results stage: colour-mapped slices through the saved mesh, with the
//! boundary patches for context, read natively and off the UI thread.
use super::drag_handle;
use eframe::egui::{self, pos2, vec2, Color32, Rect, Sense};
use fluidcraft::{
    fields::{self, Field, Limits, Mesh, PatchKind, Progress},
    section::{self, Axis, Plane, Section},
    slices::{Range, Slices},
    units::LengthUnit,
};
use solidcraft_ui_kit as kit;
use std::collections::BTreeMap;
use std::sync::{atomic::AtomicBool, mpsc, Arc};

type Loaded = anyhow::Result<(Arc<Mesh>, Arc<Field>)>;
/// #334: a vector quantity's component read: the mesh and its cell vectors.
type LoadedVectors = anyhow::Result<(Arc<Mesh>, Vec<[f64; 3]>)>;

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
/// #334: a vector quantity's component read on a worker thread; dropping
/// it cancels the read.
struct VectorLoading {
    receiver: mpsc::Receiver<LoadedVectors>,
}
/// #334: the "Vector quantity" combo's entry that draws no arrows.
pub(super) const NO_VECTOR: &str = "None";
/// An arrow in the scene's frame: its shaft's ends, and the magnitude
/// fraction it was drawn at.
type SceneArrow = (([f32; 3], [f32; 3]), f32);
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

/// One slice's cut through the loaded mesh, and what it says.
#[derive(Default)]
struct Cut {
    section: Option<Arc<Section>>,
    cutting: Option<Cutting>,
    summary: String,
}

/// What a slice row in the Design study tree shows and says.
pub(super) struct SliceRow {
    pub id: u32,
    pub name: String,
    pub visible: bool,
    pub selected: bool,
    /// Its plane misses the fluid at its offset.
    pub misses: bool,
    /// Shown or hidden, then the slice's summary.
    pub description: String,
}

/// What the row says when a slice's plane misses the fluid.
pub(super) const MISSES: &str = "Doesn't cut the fluid at this offset";

/// While the Global panel (#326) is open, the saved results cannot be
/// modified: the status says so, and the Plane tool is greyed out with it.
pub(super) const GLOBAL_MODE_ON: &str = "Global mode active; saved results cannot be modified";
/// What the status says when the Global panel closes (#326).
pub(super) const GLOBAL_MODE_OFF: &str = "Global mode ended; saved results can be modified";

/// How far past the mesh extent, as a fraction of it, a slice's offset
/// slider reaches on each side.
const OFFSET_MARGIN: f64 = 0.05;
/// The colour bar's label when a user-specified range sets the scale (#309).
const USER_RANGE_LABEL: &str = "user-specified range";
/// Why the Options dialog rejects a range (#309).
const RANGE_ERROR: &str = "The range must be two numbers with a maximum greater than its minimum.";
/// The colour bar's label when no drawn slice has values to scale by.
const FIELD_RANGE: &str = "field range";
/// Slices cut on worker threads at once; the others wait their turn.
const MAX_WORKER_CUTS: usize = 4;
/// Faces below this count are cut on the UI thread (a few milliseconds).
const INLINE_CUT_FACES: usize = 200_000;
/// Least time a status stands before the live region shows the next one.
/// Orca drops a second event of a kind from the same app within 0.1 s, so
/// an outcome that follows "Loading …" at once would go unheard.
const STATUS_GAP: std::time::Duration = std::time::Duration::from_millis(300);
/// Boundary triangles drawn for context; larger boundaries are thinned evenly.
const MAX_BOUNDARY_TRIANGLES: usize = 400_000;

/// How boundary patches are drawn around the slices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Boundary {
    Off,
    /// Context colours by kind: inlet blue, outlet orange, walls grey.
    Kind,
    /// Each face coloured by its owner cell's field value.
    Field,
}

/// What a scene was built from: the drawn sections, the field, the boundary
/// mode, the section the range comes from (none: every drawn one) and the
/// user-specified colour range's bits (none: the automatic one, #309).
#[derive(Clone, Debug, PartialEq)]
struct SceneKey {
    sections: Vec<usize>,
    field: usize,
    boundary: Boundary,
    range: Option<usize>,
    user_range: Option<[f64; 2]>,
    /// The colouring and label settings (#328, #329): a change rebuilds
    /// the scene and its contour lines.
    colouring: Colouring,
}

/// World-space triangles, centred on the mesh and scaled to unit extent.
struct Scene {
    key: SceneKey,
    positions: Vec<[f32; 3]>,
    colors: Vec<Color32>,
    triangles: Vec<[u32; 3]>,
    /// Polygons drawn per slice, in draw order.
    slice_polygons: Vec<(u32, usize)>,
    /// Each drawn Plane's id and the end of its vertices (#195): the
    /// Planes' vertices come first, in draw order, then the boundary's.
    plane_vertices: Vec<(u32, u32)>,
    boundary_thinned: bool,
    range: [f64; 2],
    range_label: String,
    /// The contour lines (#328): pairs of scene positions, in local space.
    contours: Vec<[[f32; 3]; 2]>,
    /// Tests: the value drawn on each slice polygon, in draw order.
    #[cfg(test)]
    values: Vec<f64>,
}

/// Where the Results controls put keyboard focus next frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focus {
    /// The selected slice's normal (the Slice tool).
    Normal,
    /// The slice chooser, after a removal that left slices.
    Chooser,
    /// The first shared control, after the last slice was removed.
    Shared,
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
    /// #334: the vector quantities discovery found, the chosen vector
    /// quantity (`NO_VECTOR` when no arrows are drawn), its loaded
    /// components, and the arrows drawn over the whole model from them.
    vector_fields: Vec<String>,
    pub(super) vector_field: String,
    pub(super) vectors: Option<Arc<Vec<[f64; 3]>>>,
    pub(super) arrows: Vec<fields::VectorStroke>,
    vector_loading: Option<VectorLoading>,
    /// #345: the grid spacing control: the chosen lattice spacing in
    /// metres (`None` = the readable default for the loaded model), the
    /// entry's text in the display unit, and a rejected entry's message.
    pub(super) vector_spacing: Option<f64>,
    pub(super) vector_spacing_text: String,
    pub(super) vector_spacing_error: Option<String>,
    /// #347: the vector arrows' size scalers: the uniform scale factor on
    /// their drawn lengths (`None` = 1), whether the arrowheads show
    /// (`None` = shown), and the arrowhead size (`None` = 1, the
    /// proportional VTK-proportion head).
    pub(super) vector_scale: Option<f64>,
    pub(super) arrowheads_visible: Option<bool>,
    pub(super) arrowhead_size: Option<f64>,
    /// #346: the density clamp's warning, naming the requested and the
    /// adjusted spacings, while the clamped spacing stands.
    pub(super) vector_spacing_warning: Option<String>,
    /// #348: the vector arrows' magnitude filter: the applied inclusive
    /// range `[min, max]` of vector magnitudes in SI (metres per second
    /// for velocity) — `None` = filtering off — the Min and Max entries'
    /// text in the active quantity's display unit, and a rejected
    /// entry's message. The range hides strokes only: the arrows' length
    /// normalisation still uses the whole field, and the colour range
    /// and legend are untouched.
    pub(super) vector_filter: Option<[f64; 2]>,
    pub(super) vector_filter_min_text: String,
    pub(super) vector_filter_max_text: String,
    pub(super) vector_filter_error: Option<String>,
    /// #349: the entries of the view's `vector_display` this build could
    /// not read (a key or a value from a later build), kept as saved so a
    /// save gives them back; every setting the controls set lives in the
    /// fields above.
    pub(super) vector_display_unread: serde_json::Map<String, serde_json::Value>,
    /// The document's slices; kept when the loaded results are dropped.
    pub(super) slices: Slices,
    cuts: BTreeMap<u32, Cut>,
    show_boundary: bool,
    // Colour the boundary by the field instead of by patch kind.
    pub(super) boundary_by_field: bool,
    // The offset slider is being dragged: announce when it is released.
    adjusting: bool,
    // The Planes strip's controls-row height, measured while the controls
    // are shown: the empty strip reserves the same space, so the view below
    // never resizes as planes come and go (#195).
    strip_row_height: Option<f32>,
    // Announce the selected slice's summary once it settles.
    announce_section: bool,
    // Polite live-region announcement of the last outcome.
    pub(super) status: String,
    // A note that preceded a load (an ended Animation, #326/#327): the
    // load's announcements follow it until the sequence's last one keeps it.
    pending_note: Option<String>,
    // Outcomes said so far; a repeat of the same text counts as new.
    said: u64,
    // What the live region shows, which outcome, and since when (STATUS_GAP).
    shown: String,
    shown_said: u64,
    shown_at: Option<std::time::Instant>,
    error: String,
    focus: Option<Focus>,
    pub(super) yaw: f64,
    pub(super) pitch: f64,
    /// How far the view is turned clockwise on screen, in radians (#258).
    pub(super) roll: f64,
    pub(super) zoom: f32,
    pan: egui::Vec2,
    /// The unit slice offsets are shown and typed in (the study's length
    /// unit).
    length: LengthUnit,
    /// The study's units: what a result is first shown in (#148).
    units: fluidcraft::units::Units,
    /// The unit each legend shows, chosen with right-click → Units, by
    /// quantity: one unit per legend, and every result of a quantity (all
    /// velocity components) follows it. Saved with the document view.
    pub(super) legend_units: BTreeMap<fluidcraft::units::Quantity, fluidcraft::units::Unit>,
    /// Shift+F10 on the view: focus the Legend unit selector next frame.
    focus_legend_unit: bool,
    /// A user-specified colour range (#309), in SI values of the loaded
    /// result: while set it replaces the automatic range of the colour
    /// scale and of the legend's labels. Dropped when a new result, time
    /// or field is loaded.
    user_range: Option<[f64; 2]>,
    /// The legend's Options dialog (#309), opened from the legend's
    /// right-click menu or its keyboard route in the task pane.
    legend_options: options::LegendOptions,
    /// The Global panel (#326, #327): the whole-model result quantity and
    /// saved time, opened from the Results tab's Global tool. While it is
    /// open the saved results cannot be modified and the mode is announced.
    pub global: global::Global,
    /// #336: the custom result quantities defined for this study and the
    /// dialog that defines one, from the Global tool's strip or the task
    /// pane. The definitions are saved with the document's view.
    pub(super) custom: custom_quantity::CustomQuantities,
    /// A drag on the compass, between frames (#131).
    compass_drag: solidcraft_ui_kit::view_compass::Drag,
    /// The unsnapped orientation while a compass drag holds Shift.
    compass_free: Option<(f64, f64, f64)>,
    /// Whether the view's focus came from the pointer: no focus ring then.
    view_focus: super::accessibility::ViewFocus,
    scene: Option<Scene>,
    projected: Option<([u32; 9], Arc<egui::Mesh>)>,
    /// Animate on the View toolbar: its dialog, reading and frames (#139).
    pub(super) animation: super::animation::Animation,
    /// Export video… while Animation is active (#143).
    pub(super) export: super::video_export::Export,
    /// The 3D view's size in pixels, as last drawn.
    pub(super) view_pixels: Option<[u32; 2]>,
    /// Tests: cut on worker threads whatever the mesh's size.
    #[cfg(test)]
    pub(super) cuts_on_workers: bool,
    /// Tests: the next worker cut waits for this before it cuts.
    #[cfg(test)]
    pub(super) cut_gate: Option<mpsc::Receiver<()>>,
    #[cfg(test)]
    pub(super) layout: Option<(Rect, Rect)>,
    /// The colour legend's bounds as last drawn (bar and labels).
    #[cfg(test)]
    pub(super) legend: Option<Rect>,
    /// The selected Plane's handle being dragged (#195).
    plane_drag: Option<plane_handle::PlaneDrag>,
    /// Tests: where the dragged Plane's dimension was last drawn.
    #[cfg(test)]
    pub(super) dimension_drawn: std::cell::Cell<Option<Rect>>,
}

/// What the solver's pressure p is shown as (#171): static gage pressure,
/// relative to the Environment pressure, from the case's fluid density (in
/// the study's density unit); or, in a case without a fluid snapshot or
/// with one that cannot be read (the note says why), the kinematic
/// pressure in m²/s². None for other results.
pub(super) fn pressure_note(field: &Field, units: &fluidcraft::units::Units) -> Option<String> {
    if let Some(rho) = field.density_kg_m3 {
        let density = units.result(fluidcraft::units::Quantity::Density);
        Some(format!(
            "{} is the static gage pressure, relative to the Environment pressure: the solver's kinematic pressure × the fluid's density, {}.",
            field.label(),
            density.format(rho, 5)
        ))
    } else if let Some(error) = field
        .density_error
        .as_deref()
        .filter(|_| field.is_kinematic_pressure())
    {
        Some(format!(
            "{} is the solver's kinematic pressure (static pressure divided by density, m²/s²): the case's fluid density could not be read to convert it to a pressure ({error}).",
            field.label()
        ))
    } else if field.is_kinematic_pressure() {
        Some(format!(
            "{} is the solver's kinematic pressure (static pressure divided by density, m²/s²): this case has no fluid to convert it to a pressure.",
            field.label()
        ))
    } else {
        None
    }
}

/// What the field view's keys do, as its description says.
pub(super) const FIELD_VIEW_KEYS: &str = "Focus the view: arrows orbit, Shift+arrows pan, plus/minus zoom, Home fits. Named controls also in View → Camera and surface.";

/// The hint line over the field view (#195).
pub(super) const FIELD_VIEW_HINT: &str =
    "Click a plane to select it · drag its handle to move it · drag to orbit";

/// The keys a focused 3D view takes for its camera.
pub(super) const CAMERA_KEYS: [egui::Key; 8] = [
    egui::Key::ArrowLeft,
    egui::Key::ArrowRight,
    egui::Key::ArrowUp,
    egui::Key::ArrowDown,
    egui::Key::Plus,
    egui::Key::Equals,
    egui::Key::Minus,
    egui::Key::Home,
];

fn orientation(axis: Axis) -> (f64, f64) {
    match axis {
        Axis::X => (0.25 - std::f64::consts::FRAC_PI_2, 0.2),
        Axis::Y => (0.25, 0.2),
        Axis::Z => (0.25, 1.3),
    }
}

/// #347: the arrowhead triangle for a projected shaft from `a` to `b`: a
/// filled triangle with its tip at `b`. At size 1 the head keeps the
/// merged VTK unit-arrow proportions (head length 0.35·L, head width
/// 0.20·L, so the base sits 0.35·L back from the tip and the half-width
/// is 0.10·L); other sizes are a fixed multiplier on the head. A shaft
/// too short to draw, or a size that is not a positive number, draws no
/// head.
fn arrow_head(a: egui::Pos2, b: egui::Pos2, size: f64) -> Option<[egui::Pos2; 3]> {
    if !(size.is_finite() && size > 0.0) {
        return None;
    }
    let dir = b - a;
    let len = dir.length();
    if len <= 1e-3 {
        return None;
    }
    let size = size as f32;
    let u = dir / len;
    let p = vec2(-u.y, u.x);
    let base = b - u * (size * 0.35 * len);
    let hw = size * 0.10 * len; // half of the 0.20·L head width
    Some([b, base + p * hw, base - p * hw])
}

impl View {
    pub fn synchronize(&mut self, ctx: &egui::Context, case: &str, busy: bool) {
        if self.case != case {
            // The slices belong to the document, not the results source.
            let slices = std::mem::take(&mut self.slices);
            *self = Self {
                case: case.into(),
                field: "U".into(),
                show_boundary: true,
                yaw: 0.25,
                pitch: 0.2,
                zoom: 1.0,
                slices,
                length: self.length,
                units: std::mem::take(&mut self.units),
                legend_units: std::mem::take(&mut self.legend_units),
                // The custom quantities belong to the document (#336).
                custom: std::mem::take(&mut self.custom),
                ..Default::default()
            };
        }
        if busy {
            // An operation may change the saved case: drop the in-memory copy.
            self.drop_results();
            if self.status.starts_with("Loaded") || self.status.starts_with("Plane") {
                self.status.clear();
            }
        }
        self.poll(ctx);
    }
    /// Forgets the loaded results and the results source, keeping the
    /// document's slices.
    pub(super) fn discard(&mut self) {
        let slices = std::mem::take(&mut self.slices);
        *self = Self {
            slices,
            length: self.length,
            units: std::mem::take(&mut self.units),
            legend_units: std::mem::take(&mut self.legend_units),
            // The custom quantities belong to the document (#336).
            custom: std::mem::take(&mut self.custom),
            // An export stops with the study; its Save chooser stays.
            export: self.export.idle_keeping_chooser(),
            ..Default::default()
        };
    }
    /// Announces `text` in the live region, even if it repeats the last one.
    fn say(&mut self, text: impl Into<String>) {
        self.status = text.into();
        self.said += 1;
    }
    /// Says `text` while a load's announcements are running: a note that
    /// preceded the load (an ended Animation) leads it, and is kept for the
    /// sequence's last announcement.
    fn say_during_load(&mut self, text: String) {
        let prefix = self
            .pending_note
            .as_deref()
            .map(|note| format!("{note} "))
            .unwrap_or_default();
        self.say(format!("{prefix}{text}"));
    }
    /// Says a load sequence's last announcement: the note that preceded the
    /// load, if any, leads it and is kept no more.
    fn say_after_load(&mut self, text: String) {
        let prefix = self
            .pending_note
            .take()
            .map(|note| format!("{note} "))
            .unwrap_or_default();
        self.say(format!("{prefix}{text}"));
    }
    /// Collects a finished load or cut. Runs every frame on any stage.
    pub(super) fn collect(&mut self, ctx: &egui::Context) {
        self.poll(ctx);
    }
    fn drop_results(&mut self) {
        // Frees the frames and cancels a read and an export.
        self.animation = Default::default();
        self.clear_user_range();
        self.export.close();
        self.export.cancel();
        self.pending_note = None;
        self.loading = None;
        self.cuts.clear();
        self.data = None;
        self.mesh = None;
        self.scene = None;
        self.projected = None;
        // #334: the arrows and their components go with the results; the
        // choice itself survives, and discovery re-checks it.
        self.vector_loading = None;
        self.vectors = None;
        self.arrows = Vec::new();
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
                    self.say_after_load("Saved field unavailable — see error".into());
                }
            }
        }
        // #334: the vector quantity's components, when their read lands.
        if let Some(vector_loading) = self.vector_loading.take() {
            let pending = match vector_loading.receiver.try_recv() {
                Ok(Ok((mesh, vectors))) => {
                    // #345: the arrows are sampled on the lattice at the
                    // current grid spacing over the new model, whose bounds
                    // re-derive the spacing limits.
                    self.mesh = Some(mesh.clone());
                    self.clamp_spacing();
                    // #346: a pathological spacing is raised first; its
                    // warning leads the load's announcement.
                    let warning = self
                        .guard_current_spacing()
                        .map(|w| format!("{w} "))
                        .unwrap_or_default();
                    let display = fields::VectorDisplay {
                        lattice_spacing: self.spacing_m(),
                        scale_factor: self.scale_factor(),
                        // #348: the magnitude filter hides the strokes
                        // outside the applied range; None filters nothing.
                        filter: self.vector_filter,
                    };
                    let arrows = fields::vector_arrows(&mesh, &vectors, &display);
                    let drawn = arrows.len();
                    self.arrows = arrows;
                    self.vectors = Some(Arc::new(vectors));
                    self.say(format!(
                        "{warning}Drew {drawn} {} arrow{} at time {}",
                        self.vector_field,
                        if drawn == 1 { "" } else { "s" },
                        self.time
                    ));
                    None
                }
                Ok(Err(e)) => {
                    self.arrows = Vec::new();
                    self.vectors = None;
                    self.error = format!("{e:#}");
                    self.say("Vector quantity unavailable — see error");
                    None
                }
                Err(mpsc::TryRecvError::Empty) => Some(vector_loading),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.error = "Vector load stopped unexpectedly".into();
                    self.say("Vector quantity unavailable — see error");
                    None
                }
            };
            if pending.is_some() {
                self.vector_loading = pending;
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        let mut finished = Vec::new();
        let mut waiting = false;
        for (id, cut) in &mut self.cuts {
            let Some(cutting) = &cut.cutting else {
                continue;
            };
            match cutting.receiver.try_recv() {
                Ok(result) => {
                    cut.cutting = None;
                    finished.push((*id, result));
                }
                Err(mpsc::TryRecvError::Empty) => waiting = true,
                Err(mpsc::TryRecvError::Disconnected) => cut.cutting = None,
            }
        }
        if waiting {
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        }
        if let Some(text) = self.animation.poll(ctx, &mut self.data) {
            self.shown_changed();
            self.say(text);
        }
        self.poll_export(ctx);
        for (id, result) in finished {
            match result {
                // A cut for a plane that has since moved is dropped; the
                // current plane is cut next.
                Ok(section) if section.plane.is_some() && section.plane == self.plane_of(id) => {
                    self.set_section(id, section)
                }
                Ok(_) => {}
                Err(e) if e.is::<fields::Cancelled>() => {}
                Err(e) => self.error = format!("{e:#}"),
            }
        }
        self.update_sections(ctx);
        // Playback's clock, once the cuts for the current Planes are
        // asked for: a frame waits for them, so it never mixes times.
        let ready = self.cuts.values().all(|c| c.cutting.is_none());
        let (moved, text) = self.animation.tick(ctx, ready, &mut self.data);
        if moved {
            self.shown_changed();
        }
        if let Some(text) = text {
            self.say(text);
        }
    }
    fn loaded(&mut self, result: Loaded) {
        match result {
            Ok((mesh, field)) => {
                if self.mesh.as_ref().is_none_or(|m| !Arc::ptr_eq(m, &mesh)) {
                    // A document from before slices showed one default
                    // section: it becomes Slice 1.
                    self.slices.ensure_default(&mesh.bounds);
                    let axis = self.slices.selected_slice().map_or(Axis::Y, |s| s.axis);
                    self.face(axis);
                    self.zoom = 1.0;
                    self.pan = egui::Vec2::ZERO;
                    self.cuts.clear();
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
                    // A note that preceded this load leads the load's
                    // announcements; the section's summary is the last one
                    // and keeps it. With no plane there is no summary to
                    // follow, so this is the last announcement.
                    if self.slices.items().is_empty() {
                        self.say_after_load(loaded);
                    } else {
                        self.say_during_load(loaded);
                    }
                }
                self.mesh = Some(mesh);
                // #345: a new model re-derives the grid spacing bounds.
                self.clamp_spacing();
                self.data = Some(field);
                self.error.clear();
                self.scene = None;
                self.announce_section = true;
                self.refresh_summaries();
                if let Some(id) = self.slices.selected() {
                    if self.cuts.get(&id).is_some_and(|c| c.section.is_some()) {
                        self.announce_section = false;
                        let summary = self.summary(id);
                        if !summary.is_empty() {
                            self.say_after_load(summary);
                        }
                    }
                }
            }
            Err(e) if e.is::<fields::Cancelled>() => {
                self.say_after_load("Loading cancelled".into());
            }
            Err(e) => {
                self.error = format!("{e:#}");
                self.say_after_load("Saved field unavailable — see error".into());
            }
        }
    }
    fn plane_of(&self, id: u32) -> Option<Plane> {
        self.slices.get(id).map(|s| Plane::axis(s.axis, s.offset))
    }
    /// The selected slice's summary, or empty.
    fn summary(&self, id: u32) -> String {
        self.cuts
            .get(&id)
            .map(|c| c.summary.clone())
            .unwrap_or_default()
    }
    /// Shows and takes slice offsets in `unit`; the summaries follow, and so
    /// does a summary already in the status.
    pub(super) fn set_length(&mut self, unit: LengthUnit) {
        if self.length != unit {
            self.length = unit;
            let said: Vec<u32> = self
                .cuts
                .iter()
                .filter(|(_, c)| !c.summary.is_empty() && c.summary == self.status)
                .map(|(id, _)| *id)
                .collect();
            self.refresh_summaries();
            if let Some(id) = said.first() {
                self.status = self.summary(*id);
            }
        }
    }
    /// Shows results in `units` (the study's) where no legend has its own.
    pub(super) fn set_units(&mut self, units: &fluidcraft::units::Units) {
        if self.units != *units {
            self.units = units.clone();
            self.scene = None;
            self.refresh_summaries();
        }
    }
    /// The loaded result's quantity and the unit its legend shows; None
    /// for a result docs/units.md has no unit for (kinematic pressure, in a
    /// case with no material snapshot to convert it with).
    pub(super) fn legend_unit(
        &self,
    ) -> Option<(fluidcraft::units::Quantity, fluidcraft::units::Unit)> {
        let quantity = self.data.as_ref()?.quantity()?;
        let unit = self
            .legend_units
            .get(&quantity)
            .copied()
            .filter(|u| u.measures(quantity))
            .unwrap_or_else(|| self.units.result(quantity));
        Some((quantity, unit))
    }
    /// Right-click → Units on the legend (or its selector): show every
    /// result of `quantity` in `unit`, and say so.
    pub(super) fn set_legend_unit(
        &mut self,
        quantity: fluidcraft::units::Quantity,
        unit: fluidcraft::units::Unit,
    ) {
        if !unit.measures(quantity) || self.legend_unit() == Some((quantity, unit)) {
            return;
        }
        self.legend_units.insert(quantity, unit);
        // The dialog's inputs follow the legend's new units (#309).
        if self.legend_options.open {
            if let (Some(field), Some(range)) = (self.data.clone(), self.current_range()) {
                self.fill_range_inputs(&field, range);
            }
        }
        self.scene = None;
        self.refresh_summaries();
        let name = self.data.as_ref().map(|d| d.label()).unwrap_or_default();
        self.say(format!("Legend unit: {name} in {}", unit.symbol()));
    }
    /// An SI value of the loaded result as its legend shows it, and the
    /// symbol: the legend's unit, or SI for a result with no unit choice.
    fn shown(&self, field: &Field, value: f64) -> f64 {
        match self.legend_unit() {
            Some((_, unit)) => unit.from_si(value),
            None => {
                let _ = field;
                value
            }
        }
    }
    fn shown_symbol(&self, field: &Field) -> String {
        match self.legend_unit() {
            Some((_, unit)) => unit.symbol().to_owned(),
            None => field.units(),
        }
    }
    /// The range the colour scale shows now, in SI values: the scene's,
    /// or the field's when no scene is built yet.
    fn current_range(&self) -> Option<[f64; 2]> {
        self.scene
            .as_ref()
            .map(|s| s.range)
            .or_else(|| Some(self.data.as_ref()?.range))
    }
    /// Opens the legend's Options dialog (#309), filling its inputs from
    /// what is applied now: the user-specified range, or the automatic
    /// range the checkbox would freeze.
    pub(super) fn open_legend_options(&mut self) {
        self.legend_options.open = true;
        self.legend_options.error = None;
        self.legend_options.enabled = self.user_range.is_some();
        if let (Some(field), Some(range)) = (self.data.clone(), self.current_range()) {
            self.fill_range_inputs(&field, range);
        }
    }
    /// Fills the dialog's min and max inputs from `range`, in the
    /// legend's display units (#309).
    fn fill_range_inputs(&mut self, field: &Field, range: [f64; 2]) {
        self.legend_options.min_text = number(self.shown(field, range[0]));
        self.legend_options.max_text = number(self.shown(field, range[1]));
    }
    /// The "User specified range" checkbox ticks on (#309): the range the
    /// scale shows now becomes the user-specified one, exactly, without
    /// the rounding the inputs show.
    fn enable_user_range(&mut self, field: &Field) {
        let Some(range) = self.current_range() else {
            return;
        };
        self.user_range = Some(range);
        self.legend_options.error = None;
        self.fill_range_inputs(field, range);
        self.scene = None;
        let symbol = self.shown_symbol(field);
        self.say(format!(
            "Colour range: {} to {} {symbol}.",
            number(self.shown(field, range[0])),
            number(self.shown(field, range[1]))
        ));
    }
    /// Applies the dialog's min and max (#309), as typed in the legend's
    /// display units: an invalid range is rejected with a visible message
    /// and the last valid one stays applied.
    fn try_apply_user_range(&mut self, field: &Field) {
        let parsed = |text: &str| text.trim().parse::<f64>().ok();
        let (min, max) = match (
            parsed(&self.legend_options.min_text),
            parsed(&self.legend_options.max_text),
        ) {
            (Some(min), Some(max)) if min.is_finite() && max.is_finite() && max > min => (min, max),
            _ => {
                self.legend_options.error = Some(RANGE_ERROR.to_owned());
                return;
            }
        };
        let unit = self.legend_unit().map(|(_, u)| u);
        let si = |v| match unit {
            Some(unit) => unit.to_si(v),
            None => v,
        };
        // The range is kept in SI, so a change of the legend's unit keeps
        // the same physical range.
        let range = [si(min), si(max)];
        if self.user_range == Some(range) {
            // Already applied: leave the scene alone, so a repeated Enter
            // or a focus change neither rebuilds nor clears it.
            self.legend_options.error = None;
            return;
        }
        self.user_range = Some(range);
        self.legend_options.error = None;
        self.scene = None;
        let symbol = self.shown_symbol(field);
        self.say(format!(
            "Colour range: {} to {} {symbol}.",
            self.legend_options.min_text.trim(),
            self.legend_options.max_text.trim()
        ));
    }
    /// Drops a user-specified range (#309): a new result, time or field
    /// restores the automatic range and resets the dialog.
    fn clear_user_range(&mut self) {
        self.user_range = None;
        self.legend_options = options::LegendOptions::default();
    }
    /// Restores the automatic colour range (#309): the checkbox off, the
    /// scene rebuilt from the data, the dialog's inputs refilled from it,
    /// and the outcome said.
    fn reset_user_range(&mut self) {
        self.user_range = None;
        if let (Some(mesh), Some(field)) = (self.mesh.clone(), self.data.clone()) {
            self.ensure_scene(&mesh, &field);
            if let Some(range) = self.scene.as_ref().map(|s| s.range) {
                self.fill_range_inputs(&field, range);
            }
        }
        self.legend_options.enabled = false;
        self.legend_options.error = None;
        self.say("Colour range: automatic");
    }
    fn refresh_summaries(&mut self) {
        let ids: Vec<u32> = self.cuts.keys().copied().collect();
        for id in ids {
            if let Some(section) = self.cuts[&id].section.clone() {
                let summary = self.summary_for(id, &section);
                self.cuts.get_mut(&id).unwrap().summary = summary;
            }
        }
    }
    /// Starts a cut for every slice whose plane differs from its section.
    fn update_sections(&mut self, ctx: &egui::Context) {
        self.cuts.retain(|id, _| self.slices.get(*id).is_some());
        let Some(mesh) = self.mesh.clone() else {
            return;
        };
        let planes: Vec<(u32, Plane)> = self
            .slices
            .items()
            .iter()
            .map(|s| (s.id, Plane::axis(s.axis, s.offset)))
            .collect();
        let mut running = self.cuts.values().filter(|c| c.cutting.is_some()).count();
        for (id, plane) in planes {
            let cut = self.cuts.entry(id).or_default();
            if cut.section.as_ref().is_some_and(|s| s.plane == Some(plane))
                || cut.cutting.as_ref().is_some_and(|c| c.plane == plane)
            {
                continue;
            }
            let inline = mesh.faces.len() < INLINE_CUT_FACES;
            #[cfg(test)]
            let inline = inline && !self.cuts_on_workers;
            if inline {
                cut.cutting = None;
                match section::cut(&mesh, plane, &AtomicBool::new(false)) {
                    Ok(s) => self.set_section(id, s),
                    Err(e) => self.error = format!("{e:#}"),
                }
                continue;
            }
            // A slice whose older cut is running replaces it (cancelling
            // it); a new cut waits while the others fill the workers.
            if cut.cutting.is_none() {
                if running >= MAX_WORKER_CUTS {
                    continue;
                }
                running += 1;
            }
            let cancel = Arc::new(AtomicBool::new(false));
            let (sender, receiver) = mpsc::channel();
            let flag = cancel.clone();
            let ctx = ctx.clone();
            let mesh = mesh.clone();
            #[cfg(test)]
            let gate = self.cut_gate.take();
            std::thread::spawn(move || {
                #[cfg(test)]
                if let Some(gate) = gate {
                    let _ = gate.recv();
                }
                let _ = sender.send(section::cut(&mesh, plane, &flag));
                ctx.request_repaint();
            });
            // Replacing an older cut cancels it.
            cut.cutting = Some(Cutting {
                cancel,
                receiver,
                plane,
            });
        }
    }
    fn set_section(&mut self, id: u32, section: Section) {
        let section = Arc::new(section);
        let summary = self.summary_for(id, &section);
        let cut = self.cuts.entry(id).or_default();
        cut.summary = summary.clone();
        cut.section = Some(section);
        self.scene = None;
        if self.slices.selected() == Some(id)
            && !self.adjusting
            && (self.announce_section || self.data.is_some())
        {
            self.announce_section = false;
            if self.data.is_some() && !summary.is_empty() {
                self.say_after_load(summary);
            }
        }
    }
    /// The summary of slice `id`'s `section`, naming the plane it was cut at.
    fn summary_for(&self, id: u32, section: &Section) -> String {
        let (Some(field), Some(slice)) = (&self.data, self.slices.get(id)) else {
            return String::new();
        };
        let (axis, offset) = section
            .plane
            .and_then(|p| {
                Axis::ALL
                    .into_iter()
                    .find(|a| a.normal() == p.normal)
                    .map(|a| (a, p.offset))
            })
            .unwrap_or((slice.axis, slice.offset));
        let units = self.shown_symbol(field);
        let units = units.as_str();
        let show = |v: f64| number(self.shown(field, v));
        let length = self.length;
        let offset = format!("{} {}", number(length.from_metres(offset)), length.symbol());
        match section.stats(field) {
            Some(s) => format!(
                "{}: {} = {offset}, {} at time {}: min {} {units}, max {} {units}, area-weighted mean {} {units}, over {} cells",
                slice.name,
                axis.name(),
                field.label(),
                field.time,
                show(s.min),
                show(s.max),
                show(s.mean),
                s.cells
            ),
            None => format!("{}: {} = {offset}. {MISSES}", slice.name, axis.name()),
        }
    }
    /// Whether slice `id`'s current plane misses the fluid.
    fn misses(&self, id: u32) -> bool {
        self.cuts.get(&id).is_some_and(|c| {
            c.section
                .as_ref()
                .is_some_and(|s| s.is_empty() && s.plane == self.plane_of(id))
        })
    }

    /// The slice rows the Design study tree nests under Results.
    pub(super) fn slice_rows(&self) -> Vec<SliceRow> {
        self.slices
            .items()
            .iter()
            .map(|s| {
                let summary = self.summary(s.id);
                let state = if s.visible { "Shown" } else { "Hidden" };
                let description = if summary.is_empty() {
                    format!(
                        "{state}. {} = {} m; load a saved field to see it.",
                        s.axis.name(),
                        number(s.offset)
                    )
                } else {
                    format!("{state}. {summary}")
                };
                SliceRow {
                    id: s.id,
                    name: s.name.clone(),
                    visible: s.visible,
                    selected: self.slices.selected() == Some(s.id),
                    misses: self.misses(s.id),
                    description,
                }
            })
            .collect()
    }
    /// Selects slice `id` (its row in the Design study tree) and says its summary.
    pub(super) fn select_slice(&mut self, id: u32) {
        if !self.slices.select(id) {
            return;
        }
        let summary = self.summary(id);
        let name = self
            .slices
            .get(id)
            .map(|s| s.name.clone())
            .unwrap_or_default();
        self.say(if summary.is_empty() {
            format!("{name} selected")
        } else {
            format!("{name} selected. {summary}")
        });
        self.scene = None;
    }
    /// Shows or hides slice `id` and says so.
    pub(super) fn set_slice_visible(&mut self, id: u32, visible: bool) {
        if self.slices.set_visible(id, visible) {
            let name = self
                .slices
                .get(id)
                .map(|s| s.name.clone())
                .unwrap_or_default();
            self.say(format!(
                "{name} {}",
                if visible { "shown" } else { "hidden" }
            ));
            self.scene = None;
        }
    }
    /// Removes slice `id`, says what is selected now and moves focus to
    /// the control that takes its place.
    pub(super) fn remove_slice(&mut self, id: u32) {
        let Some(removed) = self.slices.remove(id) else {
            return;
        };
        self.cuts.remove(&id);
        self.scene = None;
        match self.slices.selected_slice() {
            Some(next) => {
                let text = format!("Removed {}. {} selected", removed.name, next.name);
                self.focus = Some(Focus::Chooser);
                self.say(text);
            }
            None => {
                self.focus = Some(Focus::Shared);
                self.say(format!(
                    "Removed {}. No planes left; Plane on the View toolbar adds one",
                    removed.name
                ));
            }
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
        if let Ok(found) = fields::field_names(std::path::Path::new(case), &self.time) {
            self.fields = found.iter().map(|(name, _)| name.clone()).collect();
            // #334: the vector quantities, for the Vector quantity combo.
            self.vector_fields = found
                .iter()
                .filter(|(_, vector)| *vector)
                .map(|(name, _)| name.clone())
                .collect();
            if self.vector_field != NO_VECTOR && !self.vector_fields.contains(&self.vector_field) {
                // The chosen quantity is gone: the arrows go with it.
                self.vector_field = NO_VECTOR.to_owned();
                self.vectors = None;
                self.arrows = Vec::new();
            }
        } else {
            self.fields = Vec::new();
        }
        if !self.has_quantity(&self.field) {
            self.field = ["U", "p"]
                .into_iter()
                .find(|n| self.fields.iter().any(|f| f == n))
                .map(String::from)
                .or_else(|| self.fields.first().cloned())
                .unwrap_or_else(|| self.field.clone());
        }
    }
    /// The loaded mesh, when it is `case`'s.
    pub(super) fn mesh_for(&self, case: &str) -> Option<&Mesh> {
        let source = std::path::Path::new(case).canonicalize().ok()?;
        self.mesh.as_deref().filter(|m| m.source == source)
    }
    /// Finds the saved times, selects the latest, and loads the default field
    /// (U, else p) with the default section, as Discover then Load would.
    pub(super) fn auto_load(&mut self, ctx: &egui::Context, case: &str) {
        self.synchronize(ctx, case, false);
        if self.loading.is_some() {
            return;
        }
        self.discover(case);
        if !self.time.is_empty() && self.has_quantity(&self.field) {
            self.load(ctx, case);
        }
        // #334: a chosen vector quantity's arrows follow the discovery.
        if !self.vector_field.is_empty() && self.vector_field != NO_VECTOR {
            self.load_vectors(ctx, case);
        }
    }
    pub(super) fn load(&mut self, ctx: &egui::Context, case: &str) {
        // #336: a custom quantity's value is evaluated from its operands,
        // read as the view shows them.
        if let Some(custom) = self.custom_definition(&self.field) {
            self.load_custom(ctx, case, &custom);
            return;
        }
        // Another result replaces the Animation's frames.
        self.animation = Default::default();
        // A new result invalidates a user-specified colour range (#309).
        self.clear_user_range();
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
                let field = read_result(&case_path, &mesh, &time, &name, &limits, &worker)?;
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

    /// #334: loads the vector quantity's components off-thread and draws
    /// them as arrows over the whole model at the current saved time.
    /// `NO_VECTOR` (or no choice) clears the arrows instead.
    pub(super) fn load_vectors(&mut self, ctx: &egui::Context, case: &str) {
        if self.vector_field.is_empty() || self.vector_field == NO_VECTOR {
            self.vectors = None;
            self.arrows = Vec::new();
            return;
        }
        let mesh = self.mesh.clone().filter(|m| {
            m.source
                == std::path::Path::new(case)
                    .canonicalize()
                    .unwrap_or_default()
        });
        let (case_path, time, name) = (
            std::path::PathBuf::from(case),
            self.time.clone(),
            self.vector_field.clone(),
        );
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let limits = Limits::default();
            let result = (|| {
                let mesh = match mesh {
                    Some(m) => m,
                    None => Arc::new(fields::load_mesh(
                        &case_path,
                        &limits,
                        &Progress::default(),
                    )?),
                };
                let vectors =
                    fields::load_vectors(&mesh, &time, &name, &limits, &Progress::default())?;
                Ok((mesh, vectors))
            })();
            let _ = sender.send(result);
            ctx.request_repaint();
        });
        self.say(format!(
            "Loading {} at time {}…",
            self.vector_field, self.time
        ));
        self.vector_loading = Some(VectorLoading { receiver });
    }
    /// A saved-field read is in flight. Case operations that take the case
    /// lock (such as a recovery capture) wait for it, or the read fails.
    pub(super) fn reading(&self) -> bool {
        self.loading.is_some() || self.animation.reading() || self.vector_loading.is_some()
    }

    /// The result shown changed (a frame, or the result before it): the
    /// scene and the summaries follow.
    fn shown_changed(&mut self) {
        self.scene = None;
        self.projected = None;
        self.refresh_summaries();
    }

    /// Why Animate is greyed out, if it is: an operation holds the case,
    /// nothing is loaded, or fewer than two saved times.
    pub(super) fn animate_unavailable(&self, locked: bool) -> Option<&'static str> {
        use super::animation as a;
        if self.animation.active() {
            None
        } else if locked {
            Some(a::BUSY)
        } else if self.times.len() < 2 && self.data.is_some() {
            Some(a::TOO_FEW_TIMES)
        } else if self.data.is_none() || self.mesh.is_none() || self.loading.is_some() {
            Some(a::NOTHING_LOADED)
        } else if self.times.len() < 2 {
            Some(a::TOO_FEW_TIMES)
        } else {
            None
        }
    }

    /// Says `note` before whatever the status says now. A note that
    /// precedes a load (an ended Animation, #326/#327) is kept for the
    /// load's announcements: they follow it, and the sequence's last one
    /// keeps it, so the outcome is not lost under the load's own notices.
    fn say_after(&mut self, note: Option<String>) {
        if let Some(note) = note {
            if self.loading.is_some() {
                self.pending_note = Some(note.clone());
            }
            let now = std::mem::take(&mut self.status);
            self.say(if now.is_empty() {
                note
            } else {
                format!("{note} {now}")
            });
        }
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
            // Another saved time or result ends an Animation, saying why.
            if ui.button("Discover saved times").clicked() {
                let note = self.end_animation_because("the saved times were found again");
                self.discover(case);
                // Choosing a time or field reloads at once, so Discover
                // loads what it found: the latest saved time and the
                // default field. The discovery's outcome leads the load's
                // announcements, after the ended Animation's note.
                let found = std::mem::take(&mut self.status);
                if !self.time.is_empty() && self.has_quantity(&self.field) {
                    let note = match (note, found.is_empty()) {
                        (Some(note), false) => Some(format!("{note} {found}.")),
                        (Some(note), true) => Some(note),
                        (None, false) => Some(format!("{found}.")),
                        (None, true) => None,
                    };
                    self.load(ui.ctx(), case);
                    self.say_after(note);
                } else {
                    self.say(found);
                }
                // #334: a chosen vector quantity's arrows follow the
                // discovery.
                if !self.vector_field.is_empty() && self.vector_field != NO_VECTOR {
                    self.load_vectors(ui.ctx(), case);
                }
            }
            // The saved time (#327), with a "Last" entry that selects the
            // latest saved time: choosing one reloads the results for it
            // at once, as the Global tool's strip does (#326).
            let mut current = self.current_time_entry();
            if super::accessibility::combo(ui, "Saved time", &mut current, &self.time_choices()) {
                let note = self.choose_global_time(ui.ctx(), case, &current);
                self.say_after(note);
            }
            // The result quantity (#326, with the custom quantities of
            // #336): choosing one reloads and recolours it, as in the
            // Global tool's strip.
            let items = self.scalar_choices();
            if super::accessibility::combo(ui, "Field", &mut self.field, &items) {
                let note = self.choose_global_field(ui.ctx(), case);
                self.say_after(note);
            }
            // #336: the route to define a custom result quantity, the
            // same dialog the Global tool's strip opens.
            if ui.button("Custom quantity…").clicked() {
                self.open_custom_dialog();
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
        if self.mesh.is_some() {
            ui.separator();
            // The colour range and boundary settings, shared by every
            // slice. The planes' own controls are in the Planes tool's
            // strip under the Ribbon.
            ui.add_enabled_ui(!locked, |ui| {
                self.shared_controls(ui);
            });
            if self.announce_section && !self.adjusting {
                // Announce once the section for the settled plane is shown.
                if let Some(id) = self.slices.selected() {
                    let current = self.plane_of(id);
                    if let Some(s) = self.cuts.get(&id).and_then(|c| c.section.clone()) {
                        if s.plane == current {
                            self.announce_section = false;
                            let summary = self.summary_for(id, &s);
                            self.cuts.get_mut(&id).unwrap().summary = summary.clone();
                            if !summary.is_empty() {
                                self.say(summary);
                            }
                        }
                    }
                }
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
        // The Global tool's picks (#326, #327) live in the strip under the
        // Ribbon; the task pane's Saved time and Field controls are the
        // same state, reloading at once.
        if locked {
            ui.label("Inspection unavailable during case operations.");
        }
        ui.colored_label(Color32::LIGHT_RED, &self.error);
    }

    /// The Results tools' strip under the Ribbon (#326, #327): the Global
    /// tool's whole-model picks while it is open, else the Planes tool's
    /// slice controls. `locked` disables the controls; `discard` drops the
    /// loaded results when an operation that may change the saved case is
    /// running.
    pub fn results_strip(&mut self, ui: &mut egui::Ui, case: &str, locked: bool, discard: bool) {
        self.synchronize(ui.ctx(), case, discard);
        if self.global.open {
            self.global_strip(ui, case, locked);
        } else {
            self.planes_strip(ui, locked);
        }
        // The custom quantity dialog (#336), wherever it was opened from.
        if self.custom.open {
            self.custom_window(ui, case);
        }
    }

    /// The strip under the Ribbon has something to show: the Global tool is
    /// open, or a saved field is loaded for the Planes tool's controls.
    pub fn strip_active(&self) -> bool {
        self.global.open || self.mesh.is_some()
    }

    /// The Planes tool's strip under the Ribbon: the slice chooser and the
    /// selected slice's controls, out of the task pane. While the Global
    /// tool is open the saved results cannot be modified (#326): the strip
    /// then shows the Global tool, and the Plane tool stays disabled
    /// wherever it is reachable.
    fn planes_strip(&mut self, ui: &mut egui::Ui, locked: bool) {
        let Some(mesh) = self.mesh.clone() else {
            return;
        };
        if self.slices.items().is_empty() {
            // Reserve the controls row's height so the strip — and the
            // view below it — never changes size as planes come and go
            // (#195).
            ui.set_min_height(self.strip_row_height.unwrap_or(24.5));
        }
        ui.add_enabled_ui(!locked, |ui| {
            ui.horizontal_wrapped(|ui| {
                self.slice_controls(ui, &mesh);
            });
        });
        // Remember the controls row's height for the empty strip (#195).
        if !self.slices.items().is_empty() {
            self.strip_row_height = Some(ui.min_rect().height());
        }
    }

    /// The slice chooser and the selected slice's own controls.
    fn slice_controls(&mut self, ui: &mut egui::Ui, mesh: &Mesh) {
        if self.slices.items().is_empty() {
            // The notice stands in the controls row's place; the strip
            // reserves the row's height around it (#195).
            ui.label("No planes. Plane on the View toolbar adds one.");
            return;
        }
        let names: Vec<String> = self.slices.items().iter().map(|s| s.name.clone()).collect();
        let selected = self.slices.selected_slice().map(|s| s.id);
        let mut name = selected
            .and_then(|id| self.slices.get(id))
            .map(|s| s.name.clone())
            .unwrap_or_default();
        let (changed, chooser) =
            super::accessibility::combo_with_id(ui, "Selected plane", &mut name, &names);
        if self.focus == Some(Focus::Chooser) {
            self.focus = None;
            ui.memory_mut(|m| m.request_focus(chooser));
        }
        if changed {
            if let Some(i) = names.iter().position(|n| *n == name) {
                let id = self.slices.items()[i].id;
                self.select_slice(id);
            }
        }
        let Some(id) = self.slices.selected() else {
            return;
        };
        let slice = self.slices.get(id).cloned().unwrap();
        let mut visible = slice.visible;
        let cb = ui.checkbox(&mut visible, format!("Show {}", slice.name));
        if cb.changed() {
            self.set_slice_visible(id, visible);
        }
        let (mut axis, mut offset) = (slice.axis, slice.offset);
        let mut axis_name = axis.name().to_owned();
        let axes = Axis::ALL.map(|a| a.name().to_owned());
        let (changed, normal) =
            super::accessibility::combo_with_id(ui, "Plane normal", &mut axis_name, &axes);
        if self.focus == Some(Focus::Normal) {
            self.focus = None;
            ui.memory_mut(|m| m.request_focus(normal));
        }
        if changed {
            axis = Axis::ALL[axes.iter().position(|a| *a == axis_name).unwrap_or(1)];
            offset = section::centre(&mesh.bounds, axis);
            // #306: the view stays where the user left it; "Look at
            // plane" is the action that faces a plane.
            self.announce_section = true;
        }
        let i = axis.index();
        let (lo, hi) = (mesh.bounds[0][i], mesh.bounds[1][i]);
        // A plane inside the extent of a connected fluid always cuts it: the
        // slider reaches a little past each side so a slice can be moved off
        // the fluid. A saved offset outside that is shown where it is.
        let margin = OFFSET_MARGIN * (hi - lo);
        let (lo, hi) = ((lo - margin).min(offset), (hi + margin).max(offset));
        // The slider shows and takes the model's length unit; the offset
        // stays in metres.
        let length = self.length;
        let (lo, hi) = (length.from_metres(lo), length.from_metres(hi));
        let exact = length.from_metres(offset);
        let mut shown = exact;
        ui.horizontal(|ui| {
            let label = ui.label(length.label("Plane offset"));
            let slider = ui
                .add(
                    egui::Slider::new(&mut shown, lo..=hi)
                        .custom_formatter(|v, _| number(v))
                        // The box shows four significant figures; its own
                        // text, unedited, reads back as the exact offset, so
                        // Tab passing through it does not move the plane.
                        .custom_parser(move |text| {
                            if text.trim() == number(exact) {
                                Some(exact)
                            } else {
                                text.trim().parse().ok()
                            }
                        })
                        .clamping(egui::SliderClamping::Always),
                )
                .labelled_by(label.id);
            // A drag of the Plane's handle in the view adjusts it too.
            self.adjusting = slider.dragged() || self.plane_drag.is_some();
            if slider.drag_stopped() || (slider.changed() && !slider.dragged()) {
                self.announce_section = true;
            }
        });
        // Unchanged, the offset keeps its exact value in metres.
        if shown.to_bits() != exact.to_bits() {
            offset = length.to_metres(shown);
        }
        let dflt = ui.button("Default plane");
        if dflt.clicked() {
            // #306: the view stays where it is, as on any plane change.
            (axis, offset) = section::default_plane(&mesh.bounds);
            self.announce_section = true;
        }
        if let Some(s) = self.slices.get_mut(id) {
            (s.axis, s.offset) = (axis, offset);
        }
        if self.misses(id) {
            ui.label(MISSES);
        }
        // The slice's summary stays out of the strip: it is said in the
        // task pane's live region, and a strip that grows with it would
        // resize the view (#195).
        let rm = ui.button(format!("Remove {}", slice.name));
        if rm.clicked() {
            self.remove_slice(id);
        }
    }

    /// The colour range and boundary settings, shared by every slice.
    fn shared_controls(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        // The legend's unit: the keyboard route to its right-click Units.
        if let Some((quantity, unit)) = self.legend_unit() {
            let units = quantity.units();
            if units.len() > 1 {
                let symbols: Vec<String> = units.iter().map(|u| u.symbol().to_owned()).collect();
                let mut current = unit.symbol().to_owned();
                let (changed, id) =
                    super::accessibility::combo_with_id(ui, "Legend unit", &mut current, &symbols);
                if std::mem::take(&mut self.focus_legend_unit) {
                    ui.memory_mut(|m| m.request_focus(id));
                }
                if changed {
                    if let Some(chosen) = units.into_iter().find(|u| u.symbol() == current) {
                        self.set_legend_unit(quantity, chosen);
                    }
                }
            }
        }
        self.focus_legend_unit = false;
        // The legend's Options dialog (#309): its keyboard route, beside
        // the legend's unit selector that Shift+F10 focuses.
        if ui.button("Legend options…").clicked() {
            self.open_legend_options();
        }
        let labels = Range::ALL.map(|r| r.label().to_owned());
        let mut range = self.slices.range.label().to_owned();
        let (changed, first) =
            super::accessibility::combo_with_id(ui, "Colour range", &mut range, &labels);
        if self.focus == Some(Focus::Shared) {
            self.focus = None;
            ui.memory_mut(|m| m.request_focus(first));
        }
        if changed {
            if let Some(i) = labels.iter().position(|l| *l == range) {
                self.slices.range = Range::ALL[i];
                self.scene = None;
            }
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
    }

    /// The view's keys on the field view's camera: arrows orbit,
    /// Shift+arrows pan, plus/minus zoom, Home fits at the one orientation
    /// every 3D view shares (#240). The same keys as the Geometry view;
    /// View → Camera and surface uses them too.
    pub(super) fn camera_key(&mut self, key: egui::Key, shift: bool) {
        use egui::Key::*;
        match (key, shift) {
            (ArrowLeft, true) => self.pan.x -= 10.0,
            (ArrowRight, true) => self.pan.x += 10.0,
            (ArrowUp, true) => self.pan.y -= 10.0,
            (ArrowDown, true) => self.pan.y += 10.0,
            (ArrowLeft, false) => self.orbit(-0.1, 0.0),
            (ArrowRight, false) => self.orbit(0.1, 0.0),
            (ArrowUp, false) => self.orbit(0.0, 0.1),
            (ArrowDown, false) => self.orbit(0.0, -0.1),
            (Plus | Equals, _) => self.zoom = (self.zoom * 1.25).min(50.0),
            (Minus, _) => self.zoom = (self.zoom / 1.25).max(0.1),
            // As Fit view on Geometry: the one orientation every 3D view
            // shares (#240), whatever plane is selected, with fit zoom and
            // zero pan. Facing the selected plane is "Look at plane".
            (Home, _) => {
                self.yaw = super::HOME_YAW;
                self.pitch = super::HOME_PITCH;
                self.roll = 0.0;
                self.zoom = 1.0;
                self.pan = egui::Vec2::ZERO;
            }
            _ => {}
        }
    }

    /// One motion from the 3D mouse (#210), added to this view's camera
    /// through the same fields the keys and pointer write.
    pub(super) fn spnav_motion(&mut self, motion: &super::spnav::Motion) {
        motion.apply(
            (&mut self.yaw, &mut self.pitch, &mut self.roll),
            &mut self.zoom,
            &mut self.pan,
            0.1..=50.0,
        );
    }

    /// Look from a world direction (View → Camera and surface's axis views).
    pub(super) fn look_from(&mut self, direction: [f64; 3]) {
        self.yaw = (-direction[0]).atan2(-direction[1]);
        self.pitch = direction[2].asin();
        self.roll = 0.0;
    }

    /// Faces a plane of normal `axis`, level.
    fn face(&mut self, axis: Axis) {
        (self.yaw, self.pitch) = orientation(axis);
        self.roll = 0.0;
    }

    /// Faces the selected plane and fits it (#240): the named action
    /// View → Camera and surface offers where Home used to face the
    /// selected plane. Home itself is the one orientation every 3D view
    /// shares ([`super::HOME_YAW`], [`super::HOME_PITCH`]), whatever plane
    /// is selected.
    pub(super) fn look_at_plane(&mut self) {
        let axis = self.slices.selected_slice().map_or(Axis::Y, |s| s.axis);
        self.face(axis);
        self.zoom = 1.0;
        self.pan = egui::Vec2::ZERO;
    }

    /// Orbits by a turn on screen; see [`super::orbit_on_screen`].
    fn orbit(&mut self, right: f64, down: f64) {
        super::orbit_on_screen((&mut self.yaw, &mut self.pitch), self.roll, right, down);
    }

    /// The camera's yaw, pitch and roll.
    /// #334: draws the vector quantity's arrows over the view. Each arrow
    /// is its projected shaft plus a filled arrowhead built in screen space
    /// from that shaft, in vtkArrowSource's proportions (head length
    /// 0.35·L, head width 0.20·L on the unit arrow), so the head never
    /// collapses edge-on the way a world-space perpendicular did. #347:
    /// the head is built at the current arrowhead size (size 1 keeps those
    /// proportions) and draws nothing when the heads are hidden; the shaft
    /// lengths carry the scale factor from the loaded arrows. Every
    /// stroke rides a wider dark halo so it reads on any colour-map region,
    /// and the arrows are painted far-to-near like the mesh itself, so
    /// overlapping arrows stack correctly.
    fn paint_arrows(&self, painter: &egui::Painter, rect: Rect) {
        let camera = Projection::new(rect, self.orientation(), self.zoom, self.pan);
        let bright = Color32::from_rgb(255, 214, 10);
        let halo = Color32::from_black_alpha(190);
        let arrows = self.scene_arrows();
        // Far to near, the mesh's painter's order: nearer arrows paint last.
        let mut order: Vec<usize> = (0..arrows.len()).collect();
        let depth = |i: usize| {
            let (a, b) = arrows[i].0;
            camera.depth(&[
                (a[0] + b[0]) / 2.0,
                (a[1] + b[1]) / 2.0,
                (a[2] + b[2]) / 2.0,
            ])
        };
        order.sort_by(|&i, &j| depth(i).total_cmp(&depth(j)));
        for &i in &order {
            let (start, end) = arrows[i].0;
            let a = camera.screen(&start);
            let b = camera.screen(&end);
            // The shaft on its halo: a wider dark stroke under the bright one.
            painter.line_segment([a, b], egui::Stroke::new(3.0, halo));
            painter.line_segment([a, b], egui::Stroke::new(1.25, bright));
            // The head: a filled triangle in screen space, built from the
            // projected shaft at the current arrowhead size; hidden heads
            // draw nothing (#347).
            if let Some(head) = self.arrow_head_for(a, b) {
                painter.add(egui::Shape::convex_polygon(
                    head.to_vec(),
                    bright,
                    egui::Stroke::new(1.0, halo),
                ));
            }
        }
    }

    /// #347: the arrowhead for the projected shaft `a`→`b` under the
    /// current arrowhead controls: `None` when the heads are hidden, the
    /// size is not a positive number, or the shaft is too short to draw.
    fn arrow_head_for(&self, a: egui::Pos2, b: egui::Pos2) -> Option<[egui::Pos2; 3]> {
        if !self.arrowheads_visible() {
            return None;
        }
        arrow_head(a, b, self.arrowhead_size())
    }

    /// The arrows in the frame the scene is projected in: `Projection`
    /// draws the mesh centred on its bounds and scaled to unit extent
    /// (`picture::local`), so the arrows go through the same transform or
    /// they land off the model — in raw metres they drew as a lattice
    /// spilling outside the boundary.
    /// An arrow in the scene's frame: its shaft's ends, and the magnitude
    /// fraction it was drawn at.
    fn scene_arrows(&self) -> Vec<SceneArrow> {
        let Some(mesh) = self.mesh.as_ref() else {
            return Vec::new();
        };
        self.arrows
            .iter()
            .map(|((a, b), f)| {
                (
                    (
                        picture::local(&mesh.bounds, a),
                        picture::local(&mesh.bounds, b),
                    ),
                    *f as f32,
                )
            })
            .collect()
    }

    pub(super) fn orientation(&self) -> (f64, f64, f64) {
        (self.yaw, self.pitch, self.roll)
    }

    /// The Slice tool: a new slice (the default plane first, then the axes
    /// not used yet), selected, its controls focused and its summary
    /// announced when it is cut.
    pub(super) fn slice(&mut self) -> super::toolbar::Slice {
        use super::toolbar::Slice;
        let Some(mesh) = self.mesh.clone() else {
            return Slice::NothingLoaded;
        };
        let Some(id) = self.slices.add_default(&mesh.bounds) else {
            return Slice::Full;
        };
        let axis = self.slices.get(id).map_or(Axis::Y, |s| s.axis);
        self.face(axis);
        self.focus = Some(Focus::Normal);
        self.announce_section = true;
        self.scene = None;
        Slice::Created
    }

    /// The sections drawn: every visible slice cut at its current plane.
    fn drawn(&self) -> Vec<(u32, Arc<Section>)> {
        self.slices
            .visible()
            .filter_map(|s| {
                // The latest cut, even while a newer one runs.
                Some((s.id, self.cuts.get(&s.id)?.section.clone()?))
            })
            .collect()
    }
    /// What the canvas says: every visible slice's summary.
    fn canvas_description(&self) -> String {
        let visible: Vec<String> = self
            .slices
            .visible()
            .map(|s| self.summary(s.id))
            .filter(|s| !s.is_empty())
            .collect();
        if visible.is_empty() {
            if self.slices.items().is_empty() {
                "No planes".into()
            } else {
                "No visible planes".into()
            }
        } else {
            visible.join("; ")
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, case: &str) {
        if self.case != case {
            self.data = None;
        }
        let (Some(d), Some(mesh)) = (self.data.clone(), self.mesh.clone()) else {
            ui.label(if self.loading.is_some() {
                "Loading saved results…"
            } else {
                "Choose a saved time and field to load it."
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
                if let Some(text) = pressure_note(&d, &self.units) {
                    ui.label(text);
                }
                ui.label(if self.show_boundary && self.boundary_by_field {
                    "Cell values, flat per cell (not interpolated). Boundary: translucent, each face coloured by its owner cell's value."
                } else {
                    "Cell values, flat per cell (not interpolated). Boundary: inlet blue, outlet orange, walls translucent grey."
                });
            });
        // One line at 900×600, whatever is selected or shown, so the view
        // keeps its height (#195); zoom and pan are in its description.
        ui.label(FIELD_VIEW_HINT);
        // A named image described by every visible slice's summary. It is a
        // Tab stop: with focus, its keys orbit, pan, zoom and fit (#131).
        let (allocated, response) = ui.allocate_exact_size(
            ui.available_size().max(vec2(0.0, 0.0)),
            Sense::click_and_drag(),
        );
        // Pixel-aligned: Export video rasterises the view at integer
        // pixels, so a fractional rect would project its vertices to
        // different places than the file that must match it (#143).
        let rect = egui::Rect::from_min_max(allocated.min.round(), allocated.max.round());
        // The legend's unit, and its keyboard route, before the keys.
        let legend = match self.legend_unit() {
            Some((_, unit)) => format!("Legend in {}; Shift+F10 for its Units. ", unit.symbol()),
            None => String::new(),
        };
        let animation = self
            .animation
            .description()
            .map(|d| format!("{d} "))
            .unwrap_or_default();
        let has_handle = self.plane_handle(&mesh, rect).is_some();
        let description = format!(
            "{animation}{} {}{legend}{FIELD_VIEW_KEYS}",
            self.canvas_description(),
            self.handle_description(has_handle)
        );
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_role(egui::accesskit::Role::Image);
            node.set_label("Field section view");
            node.set_description(description);
        });
        let ring = self.view_focus.update(ui, &response);
        if response.has_focus() {
            self.keyboard(ui, &response);
        }
        #[cfg(test)]
        {
            self.layout = Some((rect, ui.clip_rect()));
        }
        // The compass, top right as on Geometry (#131): a drag on it orbits
        // (Shift snaps); a press on it never orbits, pans or zooms the view.
        let compass = super::compass_rect(rect);
        let orbiting = super::compass_orbit(
            ui,
            &response,
            super::compass_centre(rect),
            &mut self.compass_drag,
            &mut self.compass_free,
            (&mut self.yaw, &mut self.pitch, &mut self.roll),
        );
        let on_compass = self.compass_drag.at.is_some()
            || ui
                .input(|i| i.pointer.press_origin())
                .is_some_and(|p| compass.contains(p) && response.rect.contains(p));
        let over_compass = response.hover_pos().is_some_and(|p| compass.contains(p));
        // The selected Plane's handle (#195): a press on it drags the Plane
        // along its normal instead of orbiting.
        let handle = self.plane_handle(&mesh, rect);
        let near_handle = |at: egui::Pos2| {
            handle.is_some_and(|h| drag_handle::nearest(&[(h.id, h.at)], at).is_some())
        };
        let on_handle = !on_compass
            && ui
                .input(|i| i.pointer.press_origin())
                .is_some_and(|p| response.rect.contains(p) && near_handle(p));
        // While the Global panel is open, the saved results cannot be modified
        // (#326): the Plane's handle is not draggable.
        if on_handle && !self.global.open && response.drag_started_by(egui::PointerButton::Primary)
        {
            if let (Some(h), Some(at)) = (handle, ui.input(|i| i.pointer.press_origin())) {
                self.start_plane_drag(&h, at);
            }
        }
        if let Some(drag) = self.plane_drag {
            if response.dragged_by(egui::PointerButton::Primary) {
                if let Some(now) = response.interact_pointer_pos() {
                    self.drag_plane(drag, now, &mesh);
                }
            }
            if !response.dragged() || response.drag_stopped() {
                self.end_plane_drag();
            }
        }
        if on_compass {
            // The compass's drag, or a click on its tips and fit chip.
        } else if response.dragged_by(egui::PointerButton::Middle) {
            self.pan += ui.input(|i| i.pointer.delta());
        } else if response.dragged() && !on_handle && self.plane_drag.is_none() {
            let delta = ui.input(|i| i.pointer.delta());
            self.orbit(f64::from(delta.x) * 0.01, f64::from(delta.y) * 0.01);
        }
        if response.hovered() && !over_compass {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.zoom = (self.zoom * (scroll * 0.002).exp()).clamp(0.1, 50.0);
            }
        }
        let painter = ui.painter_at(rect);
        self.view_pixels = Some(
            [rect.width(), rect.height()].map(|v| (v * ui.ctx().pixels_per_point()).round() as u32),
        );
        self.ensure_scene(&mesh, &d);
        let scene = self.scene.as_ref().unwrap();
        let view = [
            rect.min.x,
            rect.min.y,
            rect.max.x,
            rect.max.y,
            self.yaw as f32,
            self.pitch as f32,
            self.roll as f32,
            self.zoom,
            self.pan.x + self.pan.y * 7919.0,
        ]
        .map(f32::to_bits);
        if self.projected.as_ref().is_none_or(|(k, _)| *k != view) {
            let mesh = project(scene, rect, self.orientation(), self.zoom, self.pan);
            self.projected = Some((view, Arc::new(mesh)));
        }
        // A click on a drawn Plane selects it, as its row does (#195).
        let picked =
            (response.clicked_by(egui::PointerButton::Primary) && !on_compass && !on_handle)
                .then(|| {
                    response
                        .interact_pointer_pos()
                        .and_then(|at| self.plane_at(at))
                })
                .flatten();
        // The picture, painted as Export video paints each frame (#143).
        let contours = project_contours(scene, rect, self.orientation(), self.zoom, self.pan);
        let legend = paint_picture(
            &painter,
            rect,
            self.projected.as_ref().unwrap().1.clone(),
            &Legend {
                title: format!("{} [{}]", d.label(), self.shown_symbol(&d)),
                range: scene.range.map(|v| self.shown(&d, v)),
                label: scene.range_label.clone(),
                colouring: self.legend_options.colouring(),
            },
            self.animation.time_label().as_deref(),
            scene.boundary_thinned,
            &contours,
        );
        // #334: the vector quantity's arrows, over the whole model.
        if !self.arrows.is_empty() {
            self.paint_arrows(&painter, rect);
        }
        // A slice that misses the fluid says so in its row and the task
        // pane, not over the view.
        #[cfg(test)]
        self.dimension_drawn.set(None);
        // Painted from the camera as it is now: the view may have turned.
        self.paint_plane_outline(&painter, &mesh, rect);
        if let Some(handle) = self.plane_handle(&mesh, rect) {
            let hovered = response.hover_pos().is_some_and(near_handle) && !over_compass;
            self.paint_plane_handle(&painter, &handle, hovered, legend, &mesh);
        }
        if self.cuts.values().any(|c| c.cutting.is_some()) {
            painter.text(
                rect.left_top() + vec2(10.0, 10.0),
                egui::Align2::LEFT_TOP,
                "Computing planes…",
                egui::FontId::proportional(12.0),
                Color32::LIGHT_GRAY,
            );
        }
        // Right-click on the legend → Units: one unit for the legend and
        // every result of its quantity. Pointer only, not a Tab stop: the
        // keyboard route is the Legend unit selector (Shift+F10 on the view).
        let legend_response = legend
            .map(|bounds| ui.interact(bounds, ui.scope_id().with("legend-units"), Sense::CLICK));
        #[cfg(test)]
        {
            self.legend = legend;
        }
        let axes = super::view_axes(self.orientation());
        if let Some(action) = super::compass_show(ui, rect, axes, orbiting) {
            match action {
                // As Home on the focused view: the one orientation every
                // 3D view shares (#240).
                solidcraft_ui_kit::view_compass::ViewAction::Home => {
                    self.camera_key(egui::Key::Home, false)
                }
                solidcraft_ui_kit::view_compass::ViewAction::Snap { direction, .. } => {
                    self.look_from(direction)
                }
            }
        }
        if ring {
            super::accessibility::focus_ring(&painter, rect);
        }
        if let Some(id) = picked.filter(|id| self.slices.selected() != Some(*id)) {
            self.select_slice(id);
        }
        if let Some(legend) = legend_response {
            legend.context_menu(|ui| self.legend_menu(ui));
        }
        // The legend's Options dialog (#309), wherever it was opened from.
        self.options_window(&d, ui);
    }

    /// The legend's menu: Options (the range dialog, #309), then Units —
    /// the units its quantity offers, the current one checked.
    pub(super) fn legend_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button("Options").clicked() {
            self.open_legend_options();
            ui.close();
        }
        ui.label("Units");
        let Some((quantity, current)) = self.legend_unit() else {
            ui.label("This result has no other units.");
            return;
        };
        for unit in quantity.units() {
            if ui.radio(unit == current, unit.symbol()).clicked() {
                self.set_legend_unit(quantity, unit);
                ui.close();
            }
        }
    }

    /// The canvas has focus: its keys move the camera; the arrows stay on
    /// it rather than moving focus.
    fn keyboard(&mut self, ui: &egui::Ui, response: &egui::Response) {
        // Shift+F10 or the Menu key: the legend's Units, by keyboard, are
        // its selector in the task pane.
        if ui.input_mut(|i| {
            i.consume_key(egui::Modifiers::NONE, egui::Key::Menu)
                || i.consume_key(egui::Modifiers::SHIFT, egui::Key::F10)
        }) {
            self.focus_legend_unit = true;
        }
        ui.memory_mut(|memory| {
            memory.set_focus_lock_filter(
                response.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    ..Default::default()
                },
            )
        });
        let keys = ui.input(|i| {
            if i.modifiers.alt || i.modifiers.ctrl || i.modifiers.command {
                return Vec::new();
            }
            CAMERA_KEYS
                .into_iter()
                .filter(|key| i.key_pressed(*key))
                .map(|key| (key, i.modifiers.shift))
                .collect::<Vec<_>>()
        });
        for (key, shift) in keys {
            self.camera_key(key, shift);
        }
        // Comma and period step the Animation one frame (#140); Space plays
        // and pauses (#141).
        use super::animation::State;
        if matches!(self.animation.state(), State::Ready | State::Playing) {
            let (back, forward, play) = ui.input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Comma),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Period),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Space),
                )
            });
            if play {
                self.play_pause(ui.input(|i| i.time));
            }
            if back {
                self.step_animation(-1);
            }
            if forward {
                self.step_animation(1);
            }
        }
    }
    /// Builds the scene when what it shows changed.
    fn ensure_scene(&mut self, mesh: &Mesh, field: &Arc<Field>) {
        let drawn = self.drawn();
        let boundary = match (self.show_boundary, self.boundary_by_field) {
            (false, _) => Boundary::Off,
            (true, false) => Boundary::Kind,
            (true, true) => Boundary::Field,
        };
        let range_from = match self.slices.range {
            Range::Visible => None,
            Range::Selected => self
                .slices
                .selected_slice()
                .and_then(|s| self.cuts.get(&s.id)?.section.clone())
                .map(|s| (self.slices.selected_slice().unwrap().name.clone(), s)),
        };
        let key = SceneKey {
            sections: drawn.iter().map(|(_, s)| Arc::as_ptr(s) as usize).collect(),
            field: Arc::as_ptr(field) as usize,
            boundary,
            range: range_from.as_ref().map(|(_, s)| Arc::as_ptr(s) as usize),
            user_range: self.user_range,
            colouring: self.legend_options.colouring(),
        };
        if self.scene.as_ref().is_none_or(|s| s.key != key) {
            let sections: Vec<(u32, &Section)> =
                drawn.iter().map(|(id, s)| (*id, s.as_ref())).collect();
            let from = range_from.as_ref().map(|(n, s)| (n.as_str(), s.as_ref()));
            // A user-specified range (#309) replaces the automatic one:
            // the same scale on every frame of an Animation too.
            let range = match self.user_range {
                Some(user) => (user, USER_RANGE_LABEL.to_owned()),
                None => {
                    // An Animation's range is over all its frames, computed
                    // again only when the Planes drawn or the choice change,
                    // never per frame.
                    let mut over = key.sections.clone();
                    over.extend([key.boundary as usize, key.range.unwrap_or(0)]);
                    self.animation
                        .range_over_frames(over, |frames| {
                            frames_range(mesh, &sections, from, frames, boundary)
                        })
                        .unwrap_or_else(|| scene_range(mesh, &sections, from, field, boundary))
                }
            };
            self.scene = Some(build_scene(
                mesh,
                &sections,
                range,
                field,
                boundary,
                key,
                &self.legend_options.colouring(),
            ));
            self.projected = None;
        }
    }
}

/// The selected slice, as tests read and move it.
#[cfg(test)]
impl View {
    pub(super) fn plane(&self) -> Option<(Axis, f64)> {
        self.slices.selected_slice().map(|s| (s.axis, s.offset))
    }
    pub(super) fn set_plane(&mut self, axis: Axis, offset: f64) {
        let id = self.slices.selected().expect("a selected slice");
        let s = self.slices.get_mut(id).unwrap();
        (s.axis, s.offset) = (axis, offset);
    }
    #[cfg(feature = "gui-tests")]
    pub(super) fn current_plane(&self) -> Option<Plane> {
        self.plane().map(|(a, o)| Plane::axis(a, o))
    }
    pub(super) fn section(&self) -> Option<Arc<Section>> {
        self.cuts.get(&self.slices.selected()?)?.section.clone()
    }
    pub(super) fn summary_text(&self) -> String {
        self.slices
            .selected()
            .map(|id| self.summary(id))
            .unwrap_or_default()
    }
    #[cfg(feature = "gui-tests")]
    pub(super) fn cutting(&self) -> bool {
        self.cuts.values().any(|c| c.cutting.is_some())
    }
    #[cfg(feature = "gui-tests")]
    pub(super) fn selected_summary_for(&self, section: &Section) -> String {
        self.summary_for(self.slices.selected().unwrap(), section)
    }
    /// The colour range of the scene last built, and its legend label.
    #[cfg(feature = "gui-tests")]
    pub(super) fn scene_range(&self) -> Option<([f64; 2], String)> {
        self.scene
            .as_ref()
            .map(|s| (s.range, s.range_label.clone()))
    }
    /// The value drawn on each slice polygon of the scene last built.
    #[cfg(feature = "gui-tests")]
    pub(super) fn scene_values(&self) -> Option<Vec<f64>> {
        self.scene.as_ref().map(|s| s.values.clone())
    }
    #[cfg(feature = "gui-tests")]
    pub(super) fn scene_polygons(&self) -> Option<Vec<(u32, usize)>> {
        self.scene.as_ref().map(|s| s.slice_polygons.clone())
    }
}

/// The result `name` at saved time `time`, for every cell of `mesh`, as the
/// Results view shows it (a vector as its magnitude). The solver's
/// kinematic p is shown as static gage pressure, p × ρ with the density of
/// the case's material snapshot (#171); a case without one shows p in
/// m²/s², and so does one whose snapshot cannot be read, saying why.
pub(super) fn read_result(
    case: &std::path::Path,
    mesh: &Mesh,
    time: &str,
    name: &str,
    limits: &Limits,
    progress: &Progress,
) -> anyhow::Result<Field> {
    let mut field = fields::load_field(mesh, time, name, limits, progress)?;
    if field.is_kinematic_pressure() {
        match fluidcraft::pressure::case_density(case) {
            Ok(Some(rho)) => field = field.as_static_pressure(rho),
            Ok(None) => {}
            Err(e) => field.density_error = Some(format!("{e:#}")),
        }
    }
    Ok(field)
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

#[path = "fields/animation_control.rs"]
mod animation_control;
#[path = "fields/custom_quantity.rs"]
mod custom_quantity;
#[path = "fields/global.rs"]
mod global;
#[path = "fields/options.rs"]
mod options;
#[path = "fields/picture.rs"]
mod picture;
#[path = "fields/plane_handle.rs"]
mod plane_handle;
#[cfg(test)]
pub(super) use picture::color;
#[cfg(test)]
use picture::{boundary_tint, patch_color};
use picture::{
    build_scene, frames_range, paint_picture, project, project_contours, scene_range, ColorOption,
    Colouring, Legend, Projection, Still,
};

#[cfg(test)]
#[path = "fields/custom_quantity_tests.rs"]
mod custom_quantity_tests;
#[cfg(test)]
#[path = "fields_tests.rs"]
mod tests;
