//! Results stage: colour-mapped slices through the saved mesh, with the
//! boundary patches for context, read natively and off the UI thread.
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

/// How far past the mesh extent, as a fraction of it, a slice's offset
/// slider reaches on each side.
const OFFSET_MARGIN: f64 = 0.05;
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
/// mode and the section the range comes from (none: every drawn one).
#[derive(Clone, Debug, PartialEq)]
struct SceneKey {
    sections: Vec<usize>,
    field: usize,
    boundary: Boundary,
    range: Option<usize>,
}

/// World-space triangles, centred on the mesh and scaled to unit extent.
struct Scene {
    key: SceneKey,
    positions: Vec<[f32; 3]>,
    colors: Vec<Color32>,
    triangles: Vec<[u32; 3]>,
    /// Polygons drawn per slice, in draw order.
    slice_polygons: Vec<(u32, usize)>,
    boundary_thinned: bool,
    range: [f64; 2],
    range_label: String,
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
    /// The document's slices; kept when the loaded results are dropped.
    pub(super) slices: Slices,
    cuts: BTreeMap<u32, Cut>,
    show_boundary: bool,
    // Colour the boundary by the field instead of by patch kind.
    pub(super) boundary_by_field: bool,
    // The offset slider is being dragged: announce when it is released.
    adjusting: bool,
    // Announce the selected slice's summary once it settles.
    announce_section: bool,
    // Polite live-region announcement of the last outcome.
    pub(super) status: String,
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
    /// A drag on the compass, between frames (#131).
    compass_drag: solidcraft_ui_kit::view_compass::Drag,
    /// The unsnapped orientation while a compass drag holds Shift.
    compass_free: Option<(f64, f64)>,
    /// Whether the view's focus came from the pointer: no focus ring then.
    view_focus: super::accessibility::ViewFocus,
    scene: Option<Scene>,
    projected: Option<([u32; 8], Arc<egui::Mesh>)>,
    /// Animate on the View toolbar: its dialog, reading and frames (#139).
    pub(super) animation: super::animation::Animation,
    /// Export video… while Animation is active (#143).
    pub(super) export: super::video_export::Export,
    /// The 3D view's size in pixels, as last drawn.
    pub(super) view_pixels: Option<[u32; 2]>,
    /// The Reduce motion preference: a new Animation waits for Play
    /// (#141). Set by the Workspace every frame.
    pub(super) reduce_motion: bool,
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
                ..Default::default()
            };
        }
        if busy {
            // An operation may change the saved case: drop the in-memory copy.
            self.drop_results();
            if self.status.starts_with("Loaded") || self.status.starts_with("Slice") {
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
            // An export stops with the study; its Save chooser stays.
            export: self.export.fresh(),
            ..Default::default()
        };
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
        // Frees the frames and cancels a read and an export.
        self.animation = Default::default();
        self.export.close();
        self.export.cancel();
        self.loading = None;
        self.cuts.clear();
        self.data = None;
        self.mesh = None;
        self.scene = None;
        self.projected = None;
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
        if let Some(text) = self.animation.poll(ctx, &mut self.data, self.reduce_motion) {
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
                    (self.yaw, self.pitch) = orientation(axis);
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
                    self.say(loaded);
                }
                self.mesh = Some(mesh);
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
                            self.say(summary);
                        }
                    }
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
                self.say(summary);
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
                    "Removed {}. No slices left; Slice on the toolbar adds one",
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
        if !self.time.is_empty() && self.fields.contains(&self.field) {
            self.load(ctx, case);
        }
    }
    pub(super) fn load(&mut self, ctx: &egui::Context, case: &str) {
        // Another result replaces the Animation's frames.
        self.animation = Default::default();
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

    /// A saved-field read is in flight. Case operations that take the case
    /// lock (such as a recovery capture) wait for it, or the read fails.
    pub(super) fn reading(&self) -> bool {
        self.loading.is_some() || self.animation.reading()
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

    /// Animate pressed: open its dialog, or end the Animation (cancelling a
    /// read, or freeing the frames and showing the result loaded before).
    pub(super) fn toggle_animation(&mut self) {
        if self.animation.active() {
            if let Some(text) = self.animation.end(&mut self.data) {
                self.shown_changed();
                self.say(text);
            }
            return;
        }
        let (Some(mesh), Some(field)) = (self.mesh.clone(), self.data.clone()) else {
            return;
        };
        self.animation.configure(
            super::animation::Source {
                case: std::path::PathBuf::from(&self.case),
                mesh,
                name: field.name.clone(),
                label: field.label(),
            },
            self.times.clone(),
        );
    }

    /// Play or Pause the Animation, and say so.
    pub(super) fn play_pause(&mut self, now: f64) {
        if let Some((text, moved)) = self.animation.play_pause(now, &mut self.data) {
            if moved {
                self.shown_changed();
            }
            self.say(text);
        }
    }

    /// Step back (`by` = -1) or forward (1) one frame while the Animation
    /// is Ready or Playing (it pauses first), and say the frame and its
    /// time.
    pub(super) fn step_animation(&mut self, by: isize) {
        if let Some((text, moved)) = self.animation.step(by, &mut self.data) {
            if moved {
                self.shown_changed();
            }
            self.say(text);
        }
    }

    /// Results is no longer shown: an Animation ends (its dialog closes, a
    /// read is cancelled, the frames are freed) and the result shown before
    /// it comes back for when Results is shown again.
    pub(super) fn leave_results(&mut self) {
        if self.animation.active() {
            self.animation.end(&mut self.data);
            self.shown_changed();
            self.say("Animation ended: Results was left.");
        }
    }

    /// Ends an active Animation because the user chose something else,
    /// freeing its frames and showing the result loaded before; the note
    /// to say, if it was active.
    fn end_animation_because(&mut self, why: &str) -> Option<String> {
        if !self.animation.active() {
            return None;
        }
        self.animation.end(&mut self.data);
        self.shown_changed();
        Some(format!("Animation ended: {why}."))
    }
    /// Says `note` before whatever the status says now.
    fn say_after(&mut self, note: Option<String>) {
        if let Some(note) = note {
            let now = std::mem::take(&mut self.status);
            self.say(if now.is_empty() {
                note
            } else {
                format!("{note} {now}")
            });
        }
    }

    /// The Animate dialog, while it is open, and Export video's.
    pub(super) fn animation_dialog(&mut self, ctx: &egui::Context) {
        if let Some(text) = self.animation.dialog(ctx) {
            self.say(text);
        }
        let suggested = format!("{} animation", self.field);
        if let Some(text) = self.export.dialog(ctx, &suggested) {
            self.say(text);
        }
    }

    /// An export is being chosen or written.
    #[cfg(test)]
    pub(super) fn exporting(&self) -> bool {
        !self.export.idle()
    }

    /// Export video… pressed: its dialog, for the view's size and the
    /// frames the Animation gives in the Loop button's order.
    pub(super) fn open_export(&mut self) {
        let Some((frames, fps, repeat)) = self.animation.export_frames() else {
            return;
        };
        let view = self.view_pixels.unwrap_or([1280, 720]);
        self.export.open(view, (frames.len(), fps, repeat));
    }

    /// What the view draws now, for an export.
    fn still(&self) -> Option<Still> {
        let (mesh, data, scene) = (
            self.mesh.clone()?,
            self.data.as_ref()?,
            self.scene.as_ref()?,
        );
        Some(Still {
            mesh,
            sections: self.drawn(),
            boundary: match (self.show_boundary, self.boundary_by_field) {
                (false, _) => Boundary::Off,
                (true, false) => Boundary::Kind,
                (true, true) => Boundary::Field,
            },
            range: (scene.range, scene.range_label.clone()),
            legend: Legend {
                title: format!("{} [{}]", data.label(), self.shown_symbol(data)),
                range: scene.range.map(|v| self.shown(data, v)),
                label: scene.range_label.clone(),
            },
            camera: (self.yaw, self.pitch, self.zoom, self.pan),
        })
    }

    /// Export video's Save chooser answer and its running job.
    fn poll_export(&mut self, ctx: &egui::Context) {
        use super::animation::State;
        // The dialog goes when the Animation ends; a running export has
        // its own frames and carries on.
        if !matches!(self.animation.state(), State::Ready | State::Playing) && self.export.close() {
            self.say("Export video closed: the Animation ended");
        }
        if let Some(picked) = self.export.picked() {
            let started = picked.and_then(|(choices, path)| {
                let (frames, _, _) = self
                    .animation
                    .export_frames()
                    .ok_or_else(|| "Export video stopped: the Animation ended".to_owned())?;
                let still = self
                    .still()
                    .ok_or_else(|| "Export video stopped: nothing is shown".to_owned())?;
                let paint: super::video_export::Paint =
                    Box::new(move |painter, rect, field, time| {
                        still.paint(painter, rect, field, time)
                    });
                self.export.start(ctx, &choices, path, frames, paint)
            });
            match started {
                Ok(text) | Err(text) => self.say(text),
            }
        }
        if let Some(text) = self.export.poll(ctx) {
            self.say(text);
        }
    }

    /// Animate at the right end of the View toolbar, and while frames are
    /// read their progress and Cancel to its left. `ui` lays out from the
    /// right.
    pub(super) fn animate_tool(&mut self, ui: &mut egui::Ui, locked: bool, size: f32) {
        use super::animation as a;
        // Pressed once OK starts the Animation: while reading and after.
        let pressed = matches!(
            self.animation.state(),
            a::State::Reading | a::State::Ready | a::State::Playing
        );
        let unavailable = self.animate_unavailable(locked);
        if a::animate_button(ui, pressed, unavailable, size).clicked() {
            self.toggle_animation();
            return;
        }
        // Laid out from the right: Step forward, Play or Pause, Step back,
        // then Loop.
        if matches!(self.animation.state(), a::State::Ready | a::State::Playing) {
            if a::step_button(ui, &self.animation, 1, size).clicked() {
                self.step_animation(1);
            }
            if a::play_button(ui, &self.animation, size).clicked() {
                self.play_pause(ui.input(|i| i.time));
            }
            if a::step_button(ui, &self.animation, -1, size).clicked() {
                self.step_animation(-1);
            }
            if a::loop_button(ui, &self.animation, size).clicked() {
                if let Some(text) = self.animation.cycle_repeat() {
                    self.say(text);
                }
            }
            // Export video…, left of Loop (#143).
            if a::export_button(ui, self.export.idle(), size).clicked() {
                self.open_export();
            }
        }
        if let Some((fraction, written, total)) = self.export.progress() {
            let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
            if kit::icon_button_at(ui, rect, "stop", super::video_export::CANCEL_EXPORT).clicked() {
                if let Some(text) = self.export.cancel() {
                    self.say(text);
                }
            }
            let bar = ui.add(
                egui::ProgressBar::new(fraction)
                    .desired_width(120.0)
                    .show_percentage(),
            );
            ui.ctx().accesskit_node_builder(bar.id, |node| {
                node.set_label(super::video_export::EXPORT_PROGRESS);
                node.set_numeric_value((fraction * 100.0).round() as f64);
            });
            ui.label(format!("Exporting video… {written} of {total}"));
        }
        if let Some((fraction, read, total)) = self.animation.progress() {
            let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
            if kit::icon_button_at(ui, rect, "stop", a::CANCEL_READING).clicked() {
                self.toggle_animation();
            }
            let bar = ui.add(
                egui::ProgressBar::new(fraction)
                    .desired_width(120.0)
                    .show_percentage(),
            );
            ui.ctx().accesskit_node_builder(bar.id, |node| {
                node.set_label(a::READING_PROGRESS);
                node.set_numeric_value((fraction * 100.0).round() as f64);
            });
            // Not a live region: the Results status says when it starts
            // and ends.
            ui.label(format!("Reading frames… {read} of {total}"));
            ui.add(egui::Spinner::new());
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
                self.say_after(note);
            }
            if super::accessibility::combo(ui, "Saved time", &mut self.time, &self.times) {
                let note = self.end_animation_because("another saved time was chosen");
                self.data = None;
                self.status.clear();
                self.discover_fields(case);
                self.say_after(note);
            }
            let items = self.fields.clone();
            if super::accessibility::combo(ui, "Field", &mut self.field, &items) {
                let note = self.end_animation_because("another result was chosen");
                self.data = None;
                self.status.clear();
                self.say_after(note);
            }
            let ready = !self.time.is_empty() && !self.field.is_empty();
            if ui
                .add_enabled(ready, egui::Button::new("Load saved field"))
                .clicked()
            {
                let note = self.end_animation_because("a saved field was loaded");
                self.load(ui.ctx(), case);
                self.say_after(note);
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
        if let Some(mesh) = self.mesh.clone() {
            ui.separator();
            ui.add_enabled_ui(!locked, |ui| {
                self.slice_controls(ui, &mesh);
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
        if locked {
            ui.label("Inspection unavailable during case operations.");
        }
        ui.colored_label(Color32::LIGHT_RED, &self.error);
    }

    /// The slice chooser and the selected slice's own controls.
    fn slice_controls(&mut self, ui: &mut egui::Ui, mesh: &Mesh) {
        ui.strong("Slices");
        if self.slices.items().is_empty() {
            ui.label("No slices. Slice on the toolbar adds one.");
            return;
        }
        let names: Vec<String> = self.slices.items().iter().map(|s| s.name.clone()).collect();
        let selected = self.slices.selected_slice().map(|s| s.id);
        let mut name = selected
            .and_then(|id| self.slices.get(id))
            .map(|s| s.name.clone())
            .unwrap_or_default();
        let (changed, chooser) =
            super::accessibility::combo_with_id(ui, "Selected slice", &mut name, &names);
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
        if ui
            .checkbox(&mut visible, format!("Show {}", slice.name))
            .changed()
        {
            self.set_slice_visible(id, visible);
        }
        let (mut axis, mut offset) = (slice.axis, slice.offset);
        let mut axis_name = axis.name().to_owned();
        let axes = Axis::ALL.map(|a| a.name().to_owned());
        let (changed, normal) =
            super::accessibility::combo_with_id(ui, "Slice normal", &mut axis_name, &axes);
        if self.focus == Some(Focus::Normal) {
            self.focus = None;
            ui.memory_mut(|m| m.request_focus(normal));
        }
        if changed {
            axis = Axis::ALL[axes.iter().position(|a| *a == axis_name).unwrap_or(1)];
            offset = section::centre(&mesh.bounds, axis);
            (self.yaw, self.pitch) = orientation(axis);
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
            let label = ui.label(length.label("Slice offset"));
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
            self.adjusting = slider.dragged();
            if slider.drag_stopped() || (slider.changed() && !slider.dragged()) {
                self.announce_section = true;
            }
        });
        // Unchanged, the offset keeps its exact value in metres.
        if shown.to_bits() != exact.to_bits() {
            offset = length.to_metres(shown);
        }
        if ui.button("Default slice plane").clicked() {
            (axis, offset) = section::default_plane(&mesh.bounds);
            (self.yaw, self.pitch) = orientation(axis);
            self.announce_section = true;
        }
        if let Some(s) = self.slices.get_mut(id) {
            (s.axis, s.offset) = (axis, offset);
        }
        if self.misses(id) {
            ui.label(MISSES);
        }
        let summary = self.summary(id);
        if !summary.is_empty() {
            ui.label(summary);
        }
        if ui.button(format!("Remove {}", slice.name)).clicked() {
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
    /// Shift+arrows pan, plus/minus zoom, Home fits (facing the selected
    /// slice). The same keys as the Geometry view; View → Camera and surface
    /// uses them too.
    pub(super) fn camera_key(&mut self, key: egui::Key, shift: bool) {
        use egui::Key::*;
        match (key, shift) {
            (ArrowLeft, true) => self.pan.x -= 10.0,
            (ArrowRight, true) => self.pan.x += 10.0,
            (ArrowUp, true) => self.pan.y -= 10.0,
            (ArrowDown, true) => self.pan.y += 10.0,
            (ArrowLeft, false) => self.yaw -= 0.1,
            (ArrowRight, false) => self.yaw += 0.1,
            (ArrowUp, false) => self.pitch = (self.pitch + 0.1).clamp(-1.55, 1.55),
            (ArrowDown, false) => self.pitch = (self.pitch - 0.1).clamp(-1.55, 1.55),
            (Plus | Equals, _) => self.zoom = (self.zoom * 1.25).min(50.0),
            (Minus, _) => self.zoom = (self.zoom / 1.25).max(0.1),
            // As Fit view on Geometry: orientation, zoom and pan, here
            // facing the selected slice.
            (Home, _) => {
                let axis = self.slices.selected_slice().map_or(Axis::Y, |s| s.axis);
                (self.yaw, self.pitch) = orientation(axis);
                self.zoom = 1.0;
                self.pan = egui::Vec2::ZERO;
            }
            _ => {}
        }
    }

    /// Look from a world direction (View → Camera and surface's axis views).
    pub(super) fn look_from(&mut self, direction: [f64; 3]) {
        self.yaw = (-direction[0]).atan2(-direction[1]);
        self.pitch = direction[2].asin();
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
        (self.yaw, self.pitch) = orientation(axis);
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
                "No slices".into()
            } else {
                "No visible slices".into()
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
                if let Some(text) = pressure_note(&d, &self.units) {
                    ui.label(text);
                }
                ui.label(if self.show_boundary && self.boundary_by_field {
                    "Cell values, flat per cell (not interpolated). Boundary: translucent, each face coloured by its owner cell's value."
                } else {
                    "Cell values, flat per cell (not interpolated). Boundary: inlet blue, outlet orange, walls translucent grey."
                });
            });
        ui.label("Drag to orbit · scroll to zoom · middle-drag to pan.");
        // A named image described by every visible slice's summary. It is a
        // Tab stop: with focus, its keys orbit, pan, zoom and fit (#131).
        let (rect, response) = ui.allocate_exact_size(
            ui.available_size().max(vec2(0.0, 0.0)),
            Sense::click_and_drag(),
        );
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
        let description = format!(
            "{animation}{} {legend}{FIELD_VIEW_KEYS}",
            self.canvas_description()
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
            (&mut self.yaw, &mut self.pitch),
        );
        let on_compass = self.compass_drag.at.is_some()
            || ui
                .input(|i| i.pointer.press_origin())
                .is_some_and(|p| compass.contains(p) && response.rect.contains(p));
        let over_compass = response.hover_pos().is_some_and(|p| compass.contains(p));
        if on_compass {
            // The compass's drag, or a click on its tips and fit chip.
        } else if response.dragged_by(egui::PointerButton::Middle) {
            self.pan += ui.input(|i| i.pointer.delta());
        } else if response.dragged() {
            let delta = ui.input(|i| i.pointer.delta());
            self.yaw += delta.x as f64 * 0.01;
            self.pitch = (self.pitch + delta.y as f64 * 0.01).clamp(-1.55, 1.55);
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
            self.zoom,
            self.pan.x + self.pan.y * 7919.0,
        ]
        .map(f32::to_bits);
        if self.projected.as_ref().is_none_or(|(k, _)| *k != view) {
            let mesh = project(scene, rect, self.yaw, self.pitch, self.zoom, self.pan);
            self.projected = Some((view, Arc::new(mesh)));
        }
        // The picture, painted as Export video paints each frame (#143).
        let legend = paint_picture(
            &painter,
            rect,
            self.projected.as_ref().unwrap().1.clone(),
            &Legend {
                title: format!("{} [{}]", d.label(), self.shown_symbol(&d)),
                range: scene.range.map(|v| self.shown(&d, v)),
                label: scene.range_label.clone(),
            },
            self.animation.time_label().as_deref(),
            scene.boundary_thinned,
        );
        // A slice that misses the fluid says so in its row and the task
        // pane, not over the view.
        if self.cuts.values().any(|c| c.cutting.is_some()) {
            painter.text(
                rect.left_top() + vec2(10.0, 10.0),
                egui::Align2::LEFT_TOP,
                "Computing slices…",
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
        let axes = super::view_axes(self.yaw, self.pitch);
        if let Some(action) = super::compass_show(ui, rect, axes, orbiting) {
            match action {
                // As Home on the focused view: facing the selected slice.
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
        if let Some(legend) = legend_response {
            legend.context_menu(|ui| self.legend_menu(ui));
        }
    }

    /// The legend's Units menu: the units its quantity offers, the current
    /// one checked.
    pub(super) fn legend_menu(&mut self, ui: &mut egui::Ui) {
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
        };
        if self.scene.as_ref().is_none_or(|s| s.key != key) {
            let sections: Vec<(u32, &Section)> =
                drawn.iter().map(|(id, s)| (*id, s.as_ref())).collect();
            let from = range_from.as_ref().map(|(n, s)| (n.as_str(), s.as_ref()));
            // An Animation's range is over all its frames, computed again
            // only when the Planes drawn or the choice change, never per
            // frame.
            let mut over = key.sections.clone();
            over.extend([key.boundary as usize, key.range.unwrap_or(0)]);
            let range = self
                .animation
                .range_over_frames(over, |frames| {
                    frames_range(mesh, &sections, from, frames, boundary)
                })
                .unwrap_or_else(|| scene_range(mesh, &sections, from, field, boundary));
            self.scene = Some(build_scene(mesh, &sections, range, field, boundary, key));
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

/// Viridis (CC0; Smith, van der Walt and Firing), sampled at 9 stops.
pub(super) fn color(t: f64) -> Color32 {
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

/// The colour range: from `range_from` (the selected slice), or over every
/// drawn section; the field's own range when none has values.
fn slice_range(
    sections: &[(u32, &Section)],
    range_from: Option<(&str, &Section)>,
    field: &Field,
) -> ([f64; 2], Option<String>) {
    let stats: Vec<_> = match range_from {
        Some((name, s)) => {
            return match s.stats(field) {
                Some(s) => ([s.min, s.max], Some(format!("{name} range"))),
                None => (field.range, Some(FIELD_RANGE.into())),
            };
        }
        None => sections
            .iter()
            .filter_map(|(_, s)| s.stats(field))
            .collect(),
    };
    if stats.is_empty() {
        // Nothing drawn to scale by: the whole field's range.
        return (field.range, Some(FIELD_RANGE.into()));
    }
    let range = stats
        .iter()
        .fold([f64::INFINITY, f64::NEG_INFINITY], |r, s| {
            [r[0].min(s.min), r[1].max(s.max)]
        });
    (range, None)
}

/// The scene's colour range and its legend label: the slices' range (as
/// the colour range choice says), with the boundary's owner cells when the
/// boundary is coloured by the field.
fn scene_range(
    mesh: &Mesh,
    sections: &[(u32, &Section)],
    range_from: Option<(&str, &Section)>,
    field: &Field,
    boundary: Boundary,
) -> ([f64; 2], String) {
    let (mut range, named) = slice_range(sections, range_from, field);
    let has_values = named.as_deref() != Some(FIELD_RANGE);
    let mut range_label = named.unwrap_or_else(|| "visible slices range".into());
    if boundary == Boundary::Field {
        // One scale for the slices and the boundary faces' owner cells.
        if !has_values {
            range = [f64::INFINITY, f64::NEG_INFINITY];
        }
        for (f, _) in boundary_faces(mesh) {
            let v = field.values[mesh.owner[f] as usize];
            range = [range[0].min(v), range[1].max(v)];
        }
        range_label = if !has_values {
            "boundary range".into()
        } else if range_from.is_some() {
            format!("{range_label} and boundary")
        } else {
            "slices and boundary range".into()
        };
    }
    (range, range_label)
}

/// [`scene_range`] over every frame of an Animation: one range for all of
/// them, so a colour means the same value on each (#140).
fn frames_range(
    mesh: &Mesh,
    sections: &[(u32, &Section)],
    range_from: Option<(&str, &Section)>,
    frames: &[Arc<Field>],
    boundary: Boundary,
) -> ([f64; 2], String) {
    let mut label = String::new();
    let range = frames
        .iter()
        .fold([f64::INFINITY, f64::NEG_INFINITY], |r, field| {
            let (range, named) = scene_range(mesh, sections, range_from, field, boundary);
            if label.is_empty() {
                label = named;
            }
            [r[0].min(range[0]), r[1].max(range[1])]
        });
    (range, format!("{label} over all frames"))
}

fn build_scene(
    mesh: &Mesh,
    sections: &[(u32, &Section)],
    (range, range_label): ([f64; 2], String),
    field: &Field,
    boundary: Boundary,
    key: SceneKey,
) -> Scene {
    let [lo, hi] = mesh.bounds;
    let centre: [f64; 3] = std::array::from_fn(|i| 0.5 * (lo[i] + hi[i]));
    let extent = (0..3).map(|i| hi[i] - lo[i]).fold(0.0, f64::max).max(1e-30);
    let local = |p: &[f64; 3]| -> [f32; 3] {
        std::array::from_fn(|i| ((p[i] - centre[i]) / extent) as f32)
    };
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
        slice_polygons: Vec::new(),
        boundary_thinned: false,
        range,
        range_label,
        #[cfg(test)]
        values: Vec::new(),
    };
    for (id, section) in sections {
        scene.slice_polygons.push((*id, section.len()));
        for k in 0..section.len() {
            let poly = section.polygon(k);
            let value = field.values[section.cells[k] as usize];
            #[cfg(test)]
            scene.values.push(value);
            let c = color(t_of(value));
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

/// The colour legend's texts and range, in the unit it shows.
pub(super) struct Legend {
    title: String,
    range: [f64; 2],
    label: String,
}

/// The view's picture: background, the projected slices and boundary, the
/// colour bar, an Animation's time and the thinned-boundary note. The screen
/// and Export video (#143) both paint it, so a file shows what the view
/// shows. Returns the legend's bounds.
fn paint_picture(
    painter: &egui::Painter,
    rect: Rect,
    mesh: Arc<egui::Mesh>,
    legend: &Legend,
    time: Option<&str>,
    thinned: bool,
) -> Option<Rect> {
    painter.rect_filled(rect, 0, Color32::from_gray(24));
    painter.add(egui::Shape::mesh(mesh));
    let bounds = color_bar(painter, rect, legend.range, &legend.label, &legend.title);
    if let Some(time) = time {
        super::animation::paint_time(painter, rect, time);
    }
    if thinned {
        painter.text(
            rect.left_bottom() + vec2(10.0, -10.0),
            egui::Align2::LEFT_BOTTOM,
            "Boundary drawn thinned for speed",
            egui::FontId::proportional(12.0),
            Color32::LIGHT_GRAY,
        );
    }
    bounds
}

/// What the view draws, kept when an export starts (#143): the Planes'
/// cuts, the boundary, the colour range over all frames, the legend and
/// the camera. Each frame is painted from it with that frame's values, so
/// moving a Plane or turning the view meanwhile never changes the file.
pub(super) struct Still {
    mesh: Arc<Mesh>,
    sections: Vec<(u32, Arc<Section>)>,
    boundary: Boundary,
    range: super::animation::ColourRange,
    legend: Legend,
    camera: (f64, f64, f32, egui::Vec2),
}

impl Still {
    /// Paints one frame into `rect`, as the view would at that size.
    pub(super) fn paint(&self, painter: &egui::Painter, rect: Rect, field: &Field, time: &str) {
        let sections: Vec<(u32, &Section)> = self
            .sections
            .iter()
            .map(|(id, s)| (*id, s.as_ref()))
            .collect();
        let key = SceneKey {
            sections: Vec::new(),
            field: 0,
            boundary: self.boundary,
            range: None,
        };
        let scene = build_scene(
            &self.mesh,
            &sections,
            self.range.clone(),
            field,
            self.boundary,
            key,
        );
        let (yaw, pitch, zoom, pan) = self.camera;
        let mesh = project(&scene, rect, yaw, pitch, zoom, pan);
        paint_picture(
            painter,
            rect,
            Arc::new(mesh),
            &self.legend,
            Some(time),
            scene.boundary_thinned,
        );
    }
}

/// The colour legend, top left of the view: the compass holds the top right
/// (#131). Returns its bounds (bar and labels), if it fits.
fn color_bar(
    painter: &egui::Painter,
    rect: Rect,
    range: [f64; 2],
    range_label: &str,
    title: &str,
) -> Option<Rect> {
    // Below the "Computing slices…" note; clear of the bottom-left note.
    let height = (rect.height() * 0.5)
        .min(rect.height() - 120.0)
        .clamp(40.0, 260.0);
    let bar = Rect::from_min_size(
        pos2(rect.left() + 16.0, rect.top() + 48.0),
        vec2(16.0, height),
    );
    if !rect.contains_rect(bar) {
        return None;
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
    let mut bounds = bar;
    bounds = bounds.union(painter.text(
        bar.left_top() - vec2(0.0, 6.0),
        egui::Align2::LEFT_BOTTOM,
        title,
        font.clone(),
        Color32::WHITE,
    ));
    bounds = bounds.union(painter.text(
        bar.right_top() + vec2(4.0, 0.0),
        egui::Align2::LEFT_TOP,
        number(range[1]),
        font.clone(),
        Color32::WHITE,
    ));
    bounds = bounds.union(painter.text(
        bar.right_bottom() + vec2(4.0, 0.0),
        egui::Align2::LEFT_BOTTOM,
        number(range[0]),
        font.clone(),
        Color32::WHITE,
    ));
    bounds = bounds.union(painter.text(
        bar.left_bottom() + vec2(0.0, 6.0),
        egui::Align2::LEFT_TOP,
        range_label,
        font,
        Color32::LIGHT_GRAY,
    ));
    Some(bounds)
}

#[cfg(test)]
#[path = "fields_tests.rs"]
mod tests;
