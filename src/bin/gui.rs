#[path = "gui/accessibility.rs"]
mod accessibility;
#[path = "gui/commands.rs"]
mod commands;
#[path = "gui/documents.rs"]
mod documents;
#[path = "gui/domain_editor.rs"]
mod domain_editor;
#[path = "gui/examples.rs"]
mod examples;
#[path = "gui/face_picking.rs"]
mod face_picking;
#[path = "gui/fields.rs"]
mod fields;
#[path = "gui/geometry_import.rs"]
mod geometry_import;
#[path = "gui/geometry_tree.rs"]
mod geometry_tree;
#[path = "gui/home.rs"]
mod home;
#[path = "gui/menu_bar.rs"]
mod menu_bar;
#[path = "gui/physics.rs"]
mod physics;
#[path = "gui/preferences.rs"]
mod preferences;
#[path = "gui/simulations.rs"]
mod simulations;
#[cfg(all(test, feature = "gui-tests"))]
#[path = "gui/stage_layout_tests.rs"]
mod stage_layout_tests;
#[path = "gui/stage_tree.rs"]
mod stage_tree;
#[path = "gui/stages.rs"]
mod stages;
#[path = "gui/start_summary.rs"]
mod start_summary;
#[path = "gui/toolbar.rs"]
mod toolbar;
use eframe::egui::{self, pos2, vec2, Color32, Rect, Sense};
use fluidcraft::{
    cli::Command,
    workspace::{Job, JobFailure},
};
use solidcraft_theme::Tokens;
use solidcraft_ui_kit as kit;
/// The setup stages in study order (#100).
const STAGES: [&str; 6] = [
    "Geometry",
    "Physics",
    "Boundary conditions",
    "Mesh",
    "Solve",
    "Results",
];
const GEOMETRY: usize = 0;
const PHYSICS: usize = 1;
const BOUNDARY_CONDITIONS: usize = 2;
const MESH: usize = 3;
const SOLVE: usize = 4;
const RESULTS: usize = 5;
/// Size of the state word at the end of each Stage list row.
/// The compass circle's radius, as the kit draws it: a press inside drags.
const COMPASS_RADIUS: f32 = 49.5;

/// Where the compass sits in a 3D view: top right, the same on every view
/// (Geometry and Results, #131). A press in it never picks or orbits the view.
fn compass_rect(view: Rect) -> Rect {
    Rect::from_min_size(
        pos2(view.right() - 120.0, view.top() + 8.0),
        vec2(112.0, 130.0),
    )
}

/// The compass's centre in a 3D view.
fn compass_centre(view: Rect) -> egui::Pos2 {
    compass_rect(view).center_top() + vec2(0.0, 55.0)
}

/// The compass's axes for a camera's yaw and pitch.
fn view_axes(yaw: f64, pitch: f64) -> kit::view_compass::ViewAxes {
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    kit::view_compass::ViewAxes {
        right: [cy, -sy, 0.0],
        up: [sy * sp, cy * sp, cp],
        back: [-sy * cp, -cy * cp, sp],
    }
}

/// A drag on the compass orbits a camera (#131), as the right-drag does;
/// with Shift it snaps to the nearest axis view. A press that does not
/// move stays a click: the compass snaps to a tip or fits on Home.
/// `free` keeps the unsnapped orientation while Shift is held.
/// Returns whether the drag is turning the view this frame.
fn compass_orbit(
    ui: &egui::Ui,
    response: &egui::Response,
    centre: egui::Pos2,
    drag: &mut kit::view_compass::Drag,
    free: &mut Option<(f64, f64)>,
    (yaw, pitch): (&mut f64, &mut f64),
) -> bool {
    let may_start = ui.is_enabled() && response.hovered();
    let orbit = kit::view_compass::orbit(ui, drag, may_start, |p| {
        p.distance(centre) <= COMPASS_RADIUS
    });
    if orbit.grabbed || orbit.released {
        *free = None;
    }
    if let Some(step) = orbit.step {
        let (y, p) = free.unwrap_or((*yaw, *pitch));
        let turned = (y + step.dx * 0.01, (p + step.dy * 0.01).clamp(-1.55, 1.55));
        (*yaw, *pitch) = if step.snap {
            *free = Some(turned);
            snapped_orientation(turned)
        } else {
            *free = None;
            turned
        };
    }
    orbit.orbiting
}

/// Draws the compass in `view` and names its fit chip; returns a tip or
/// Home clicked this frame.
fn compass_show(
    ui: &mut egui::Ui,
    view: Rect,
    axes: kit::view_compass::ViewAxes,
    orbiting: bool,
) -> Option<kit::view_compass::ViewAction> {
    let action = kit::view_compass::show(
        ui,
        &kit::view_compass::Compass {
            clip: view,
            centre: compass_centre(view),
            axes,
            hover: ui.input(|i| i.pointer.hover_pos()),
            orbiting,
            snap_hint: true,
            home_label: "Fit".into(),
        },
    );
    ui.ctx()
        .accesskit_node_builder(ui.scope_id().with("axis_view_home"), |node| {
            node.set_role(egui::accesskit::Role::Button);
            // The kit's compass draws its own fit chip; name it apart
            // from View → Camera and surface → Fit view.
            node.set_label("Fit view (compass)");
        });
    action
}

/// The axis view nearest to an orientation, as the compass's tips snap.
fn snapped_orientation((yaw, pitch): (f64, f64)) -> (f64, f64) {
    let back = [
        -yaw.sin() * pitch.cos(),
        -yaw.cos() * pitch.cos(),
        pitch.sin(),
    ];
    let (_, direction) = kit::view_compass::AXES
        .into_iter()
        .max_by(|a, b| {
            let dot = |d: [f64; 3]| d[0] * back[0] + d[1] * back[1] + d[2] * back[2];
            dot(a.1).total_cmp(&dot(b.1))
        })
        .expect("six axes");
    ((-direction[0]).atan2(-direction[1]), direction[2].asin())
}

const STATE_FONT: f32 = 11.0;
/// Room in a Stage list row besides its name and state word: the row's
/// indent before the name, a gap, and the margin after the word.
const STAGE_ROW_ROOM: f32 = 52.0;

/// WCAG relative luminance of an sRGB colour.
fn luminance(c: Color32) -> f64 {
    let lin = |v: u8| {
        let v = v as f64 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

/// WCAG contrast ratio of two colours.
fn contrast(a: Color32, b: Color32) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// `weak`, moved toward `strong` only as far as small text needs to be
/// readable on `background` (4.5:1).
fn readable(weak: Color32, strong: Color32, background: Color32) -> Color32 {
    (0..=20)
        .map(|step| weak.lerp_to_gamma(strong, step as f32 / 20.0))
        .find(|c| contrast(*c, background) >= 4.5)
        .unwrap_or(strong)
}

/// The colour of the state word in each Stage list row: the theme's faint
/// text, made readable on the panel.
fn stage_state_color(visuals: &egui::Visuals) -> Color32 {
    readable(
        visuals.weak_text_color(),
        visuals.text_color(),
        visuals.panel_fill,
    )
}

/// The state word's colour on the selected row, which is drawn on the
/// accent's tint: the faint text, moved toward the accent's ink (the
/// selected name's colour) as far as that tint needs.
fn selected_stage_state_color(
    visuals: &egui::Visuals,
    accent: solidcraft_theme::TabAccent,
) -> Color32 {
    readable(
        visuals.weak_text_color(),
        accent.ink,
        over(accent.soft, visuals.panel_fill),
    )
}

/// `top` painted over the opaque `bottom` (premultiplied alpha).
fn over(top: Color32, bottom: Color32) -> Color32 {
    let a = top.a() as f32 / 255.0;
    let mix = |t: u8, b: u8| (t as f32 + b as f32 * (1.0 - a)).round().min(255.0) as u8;
    Color32::from_rgb(
        mix(top.r(), bottom.r()),
        mix(top.g(), bottom.g()),
        mix(top.b(), bottom.b()),
    )
}

/// The narrowest Stage list in which every stage name (semibold, as the
/// selected row draws it) and every state word fit side by side.
fn stage_list_min_width(ctx: &egui::Context) -> f32 {
    let label = Tokens::get().font_label;
    let width = |text: &str, font: egui::FontId| {
        ctx.fonts_mut(|f| {
            f.layout_no_wrap(text.to_owned(), font, Color32::WHITE)
                .size()
                .x
        })
    };
    let name = STAGES
        .iter()
        .map(|s| width(s, kit::type_face::semibold(label)))
        .fold(0.0, f32::max);
    let word = ["Complete", "Incomplete", "Review", "Rerun", "Stale"]
        .iter()
        .map(|w| width(w, egui::FontId::proportional(STATE_FONT)))
        .fold(0.0, f32::max);
    (name + word + STAGE_ROW_ROOM).ceil()
}
fn main() -> eframe::Result {
    let (mut prefs, notice, store) = preferences::startup();
    let notice = preferences::guard_card(&mut prefs, &store).or(notice);
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };
    preferences::native_options(&prefs, &mut options);
    // Leftovers of example downloads interrupted by a crash or power loss.
    if let Some(dir) = fluidcraft::example_pack::examples_dir() {
        fluidcraft::example_pack::sweep(&dir);
    }
    eframe::run_native(
        "Fluidcraft",
        options,
        Box::new(|cc| {
            solidcraft_look::install(&cc.egui_ctx);
            solidcraft_theme::apply(&cc.egui_ctx);
            let mut app = Workspace::with_preferences(
                prefs,
                store,
                notice,
                rfd::AsyncFileDialog::new().set_parent(cc),
            );
            (app.prefs_dialog.cards, app.prefs_dialog.active_card) = preferences::cards(cc);
            Ok(Box::new(app))
        }),
    )
}
/// How long opening a case waits for its stale-lock check; a slow or hung
/// mount answers later, or never, without holding the app.
const STALE_LOCK_WAIT: std::time::Duration = std::time::Duration::from_millis(250);
#[cfg(test)]
thread_local! {
    static STALE_LOCK_CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
/// Clear the stale lock of the case being opened (see
/// [`fluidcraft::reports::clear_stale_lock`]) and say so. The check runs on
/// its own thread and is waited for at most [`STALE_LOCK_WAIT`].
fn stale_lock_notice(case: &str) -> Option<String> {
    if case.is_empty() {
        return None;
    }
    // One check per case: a case whose check still runs (a hung mount) is
    // not checked again.
    static CHECKING: std::sync::Mutex<std::collections::BTreeSet<String>> =
        std::sync::Mutex::new(std::collections::BTreeSet::new());
    if !CHECKING.lock().ok()?.insert(case.to_owned()) {
        return None;
    }
    let (sender, receiver) = std::sync::mpsc::channel();
    let path = std::path::PathBuf::from(case);
    let key = case.to_owned();
    let spawned = std::thread::Builder::new()
        .name("stale-lock-check".into())
        .spawn(move || {
            let found = fluidcraft::reports::clear_stale_lock(&path);
            if let Ok(mut checking) = CHECKING.lock() {
                checking.remove(&key);
            }
            let _ = sender.send(found);
        });
    if spawned.is_err() {
        if let Ok(mut checking) = CHECKING.lock() {
            checking.remove(case);
        }
        return None;
    }
    #[cfg(test)]
    STALE_LOCK_CHECKS.with(|n| n.set(n.get() + 1));
    match receiver.recv_timeout(STALE_LOCK_WAIT) {
        Ok(Ok(fluidcraft::reports::StaleLock::Cleared)) => Some(format!(
            "Cleared a case lock left by an interrupted Fluidcraft: {case}."
        )),
        _ => None,
    }
}
/// The operation a job runs, for what its success brings up to date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operation {
    Create,
    Mesh,
    Solve,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum HomeAction {
    Start,
    New,
    Open,
    Templates,
    Box,
    Recent(usize),
    Resume,
    Blank,
    /// The start page's Examples section.
    Examples,
    /// One example's dialog.
    Example(usize),
}

// Store views only, never commands, native pickers or setup snapshots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Route {
    Home,
    New,
    Templates,
    Examples,
    Setup(usize),
}
struct Workspace {
    fields: fields::View,
    examples: examples::Examples,
    // An example document is opening: open it as an unsaved copy.
    opening_example: Option<std::path::PathBuf>,
    // Load the saved field and default section once Results shows (examples).
    auto_results: bool,
    // Preview the opened example's geometry once its results are loaded.
    auto_preview: bool,
    domain: domain_editor::Editor,
    home_page: bool,
    home_section: HomeAction,
    confirmation_focus: Option<Option<egui::Id>>,
    // Last focused control of the New case dialog, held during the chooser.
    selection_focus: Option<egui::Id>,
    commands_focus: Option<egui::Id>,
    restore_commands_focus: u8,
    // Menu bar: whether a menu was open last frame and which trigger opened
    // it, so keyboard focus returns there once a chosen item or Escape closes it.
    commands_open: bool,
    menu_trigger: Option<egui::Id>,
    menu_bar: menu_bar::State,
    // The toolbar over the viewport: Solve's readiness list.
    toolbar: toolbar::State,
    // Last focused task-pane control, so only newly focused ones scroll into view.
    task_focus: Option<egui::Id>,
    // Frames left, the control focused when it was scheduled, and the target.
    commands_return: Option<(u8, Option<egui::Id>, Option<egui::Id>)>,
    // Control to refocus after a worker lock disables it; see operation_focus().
    operation_focus: Option<egui::Id>,
    operation_focus_captured: bool,
    // Escape or a pointer press during a lock ends the focus hold.
    operation_hold_released: bool,
    // Keyboard-activated Cancel operation disappears with its job.
    cancel_return: Option<egui::Id>,
    // A start proposal awaiting the New case dialog: a template or a new case,
    // and the optional model, the study's name and the location typed or
    // picked there. The Study folder is `location/name`.
    pending_box: bool,
    pending_blank: bool,
    pending_model: String,
    pending_name: String,
    pending_location: String,
    // The last check of the New case dialog's model, name and location
    // (they touch the disk), redone when one changes or Start is pressed.
    pending_problem: std::cell::RefCell<Option<(home::PendingKey, Option<&'static str>)>>,
    // The New case dialog's flow type: Internal (true) or External flow.
    pending_internal: bool,
    stage_rows: Vec<(Rect, String)>,
    // The slice rows nested under Results: rect, slice id and name.
    slice_rows: Vec<(Rect, u32, String)>,
    // The geometry pieces under Geometry: hidden set, selection, rows.
    geometry_tree: geometry_tree::GeometryTree,
    /// Undo and Redo of setup commands (docs/adr/0015).
    history: commands::History,
    reading_preview: bool,
    preview_file: Option<std::path::PathBuf>,
    preview_read: Option<std::sync::mpsc::Receiver<Result<home::ReadSurface, String>>>,
    // Named boundary regions of the previewed geometry; empty when it has none.
    regions: Option<Vec<String>>,
    // The faces of a previewed STEP model; each is named a boundary region.
    step_faces: Option<home::StepFaces>,
    // One region name per STEP face, saved with the setup.
    face_names: Vec<String>,
    // Area and centre of each named face, saved with the names: names apply
    // to a model only when its faces still match.
    face_fingerprints: Vec<fluidcraft::step_faces::FaceFingerprint>,
    // Region names added on the Geometry stage, offered for every face.
    face_name_choices: Vec<String>,
    new_face_name: String,
    // Focus the new region name field again after Add region name.
    focus_new_face_name: bool,
    // Faces picked in the 3D view or ticked in the face list.
    face_selection: fluidcraft::step_faces::FaceSelection,
    // The face under the pointer in the 3D view, and the face whose list
    // row is hovered or focused: both are highlighted.
    face_hover: Option<usize>,
    face_list_focus: Option<usize>,
    // Custom region name typed in the viewport toolbar or menu.
    face_custom_name: String,
    // The faces as last drawn, for picking and redrawing.
    face_cache: Option<face_picking::FaceCache>,
    // The assignment menu over the view: where it opens, whether it is open
    // and held focus, and whether a keyboard opening focuses its first item.
    face_menu_at: Option<egui::Pos2>,
    face_menu_open: bool,
    face_menu_had_focus: bool,
    face_menu_focus_first: bool,
    geometry_pick: Option<std::sync::mpsc::Receiver<Result<Option<std::path::PathBuf>, String>>>,
    // The running operation's current tool, announced when it changes.
    progress_step: Option<String>,
    // Paces those announcements so each stays long enough to be spoken.
    announcer: fluidcraft::progress::Announcer,
    // The status as published, spaced so a screen reader drops none.
    status_pacer: fluidcraft::progress::StatusPacer,
    // The geometry and scale whose last preview failed: F7 does not preview
    // it again on its own.
    preview_failed: Option<(String, u32)>,
    // Whether the running operation is a solve, for its completion hint.
    solving: bool,
    // Drop the job before the snapshot it may still be converting.
    job: Option<Job>,
    documents: documents::Documents,
    simulations: simulations::Simulations,
    preview_reader: Option<home::PreviewReader>,
    preview_source: Option<home::PreviewSource>,
    preview_mesh: Option<fluidcraft::geometry::StlMesh>,
    // The preview is small enough to draw in the viewport.
    preview_drawn: bool,
    recent: Vec<String>,
    creating_case: Option<String>,
    stage: usize,
    browser: kit::browser::BrowserState,
    case: String,
    geometry: String,
    scale: f32,
    layers: bool,
    fluid: String,
    temperature: f64,
    ranks: usize,
    status: String,
    detail: String,
    mesh: Option<fluidcraft::geometry::StlMesh>,
    visible: bool,
    yaw: f64,
    pitch: f64,
    zoom: f32,
    pan: egui::Vec2,
    /// A drag on the compass, between frames (#131).
    compass_drag: kit::view_compass::Drag,
    /// The unsnapped orientation while a compass drag holds Shift.
    compass_free: Option<(f64, f64)>,
    closing: bool,
    recovery: Option<String>,
    folder_dialog: rfd::AsyncFileDialog,
    folder_pick: Option<std::sync::mpsc::Receiver<Result<Option<std::path::PathBuf>, String>>>,
    prefs: preferences::Preferences,
    prefs_store: preferences::Store,
    prefs_dialog: preferences::Dialog,
    prefs_scale_pending: bool,
    openfoam: preferences::InstallCache,
    // Stage marks (review, stale mesh and results), the case directory as
    // last looked at, and setting edits on their way to the case files.
    marks: stages::Marks,
    disk: stages::Disk,
    sync: stages::CaseSync,
    operation: Option<Operation>,
}
impl Default for Workspace {
    fn default() -> Self {
        Self {
            fields: Default::default(),
            examples: Default::default(),
            opening_example: None,
            auto_results: false,
            auto_preview: false,
            documents: Default::default(),
            simulations: Default::default(),
            domain: Default::default(),
            home_page: true,
            home_section: HomeAction::Start,
            confirmation_focus: None,
            selection_focus: None,
            commands_focus: None,
            restore_commands_focus: 0,
            commands_open: false,
            menu_trigger: None,
            menu_bar: Default::default(),
            toolbar: Default::default(),
            task_focus: None,
            commands_return: None,
            operation_focus: None,
            operation_focus_captured: false,
            operation_hold_released: false,
            cancel_return: None,
            pending_box: false,
            pending_blank: false,
            pending_model: String::new(),
            pending_name: home::DEFAULT_STUDY_NAME.into(),
            pending_location: String::new(),
            pending_problem: Default::default(),
            pending_internal: false,
            stage_rows: Vec::new(),
            slice_rows: Vec::new(),
            geometry_tree: Default::default(),
            history: Default::default(),
            reading_preview: true,
            preview_file: None,
            preview_read: None,
            regions: None,
            step_faces: None,
            face_names: Vec::new(),
            face_fingerprints: Vec::new(),
            face_name_choices: Vec::new(),
            new_face_name: String::new(),
            focus_new_face_name: false,
            face_selection: Default::default(),
            face_hover: None,
            face_list_focus: None,
            face_custom_name: String::new(),
            face_cache: None,
            face_menu_at: None,
            face_menu_open: false,
            face_menu_had_focus: false,
            face_menu_focus_first: false,
            geometry_pick: None,
            progress_step: None,
            announcer: Default::default(),
            status_pacer: Default::default(),
            preview_failed: None,
            solving: false,
            preview_source: None,
            preview_mesh: None,
            preview_drawn: true,
            preview_reader: None,
            recent: Vec::new(),
            creating_case: None,
            stage: 0,
            browser: Default::default(),
            case: String::new(),
            geometry: String::new(),
            scale: 1.0,
            layers: false,
            fluid: "water".into(),
            temperature: 293.15,
            ranks: 1,
            job: None,
            status: "Choose geometry or a template to begin".into(),
            detail: String::new(),
            mesh: None,
            visible: true,
            yaw: 0.65,
            pitch: 0.45,
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
            compass_drag: Default::default(),
            compass_free: None,
            closing: false,
            recovery: None,
            folder_dialog: rfd::AsyncFileDialog::new(),
            folder_pick: None,
            prefs: Default::default(),
            prefs_store: preferences::Store::Memory,
            prefs_dialog: Default::default(),
            prefs_scale_pending: false,
            openfoam: Default::default(),
            marks: Default::default(),
            disk: Default::default(),
            sync: Default::default(),
            operation: None,
        }
    }
}
impl Workspace {
    fn with_preferences(
        prefs: preferences::Preferences,
        prefs_store: preferences::Store,
        notice: Option<String>,
        folder_dialog: rfd::AsyncFileDialog,
    ) -> Self {
        let mut app = Self {
            recent: prefs.recent.clone(),
            ranks: prefs.solver_cores(),
            prefs: prefs.sanitized(),
            prefs_store,
            prefs_scale_pending: true,
            folder_dialog,
            ..Default::default()
        };
        // Start-up reads no case: a stale lock is cleared when its case is
        // opened, so a slow mount among the recent cases never delays it.
        app.status = notice.unwrap_or_default();
        app
    }
    fn route(&self) -> Route {
        if !self.home_page {
            return Route::Setup(self.stage);
        }
        match self.home_section {
            HomeAction::New => Route::New,
            HomeAction::Templates => Route::Templates,
            HomeAction::Examples => Route::Examples,
            _ => Route::Home,
        }
    }
    fn selection_pending(&self) -> bool {
        self.pending_box || self.pending_blank
    }
    fn navigation_enabled(&self) -> bool {
        self.case_editable() && !self.selection_pending()
    }
    fn apply_route(&mut self, route: Route) {
        // A value being typed is applied before its field goes away.
        self.commit_drafts();
        // Leaving a stage marked for review means it has been seen.
        if let Route::Setup(stage) = self.route() {
            if route != Route::Setup(stage) {
                self.marks.review.remove(&stage);
                if self.marks.review.is_empty() {
                    // Both stages seen: the current flow type is the new baseline.
                    self.marks.flow_before_review = None;
                }
            }
        }
        self.home_page = !matches!(route, Route::Setup(_));
        match route {
            Route::Home => self.home_section = HomeAction::Start,
            Route::New => self.home_section = HomeAction::New,
            Route::Templates => self.home_section = HomeAction::Templates,
            Route::Examples => self.home_section = HomeAction::Examples,
            Route::Setup(stage) => self.stage = stage,
        }
    }
    // Views only: there is no route history. Home, the menu bar, the page-local
    // Back to Home link and the stage controls each name their destination.
    fn navigate(&mut self, route: Route) {
        if self.navigation_enabled() && self.route() != route {
            self.apply_route(route);
        }
    }
    /// A Stage list row's click or eye: a stage row changes stage; a slice
    /// row opens Results with that slice selected; its eye shows or hides it.
    fn stage_list_event(&mut self, event: kit::browser::Event) {
        use geometry_tree::GeometryEvent;
        use kit::browser::Event;
        use stage_tree::Target;
        match event {
            Event::Click(row) => match stage_tree::target(row) {
                Target::Stage(stage) => self.navigate(Route::Setup(stage)),
                Target::Child { stage, id } => {
                    self.navigate(Route::Setup(stage));
                    if stage == RESULTS && self.stage == RESULTS {
                        self.fields.select_slice(id);
                    }
                    if stage == GEOMETRY && self.stage == GEOMETRY {
                        self.geometry_row_event(id, GeometryEvent::Select);
                    }
                }
            },
            Event::Eye { id: row, visible } => match stage_tree::target(row) {
                Target::Child { stage: RESULTS, id } => self.fields.set_slice_visible(id, visible),
                Target::Child {
                    stage: GEOMETRY,
                    id,
                } => self.geometry_row_event(id, GeometryEvent::Visible(visible)),
                _ => {}
            },
            Event::Action {
                id: row,
                action,
                params,
            } => {
                if let Target::Child {
                    stage: GEOMETRY,
                    id,
                } = stage_tree::target(row)
                {
                    self.geometry_row_event(id, GeometryEvent::Menu { action, params });
                }
            }
            _ => {}
        }
    }
    /// An opened example shows its base run at once: once Results is the
    /// page and nothing holds the case, load the saved field and section.
    fn auto_load_results(&mut self, ctx: &egui::Context) {
        // First the Geometry stage: preview the source with its named regions.
        // A preview locks the case, which drops loaded results, so the saved
        // field loads once it is done.
        if self.auto_preview && self.case_editable() && !self.documents.persisting() {
            self.auto_preview = false;
            if !self.geometry.is_empty() {
                self.preview_geometry();
            }
            return;
        }
        if !self.auto_results {
            return;
        }
        if self.home_page || self.stage != RESULTS {
            self.auto_results = false;
            return;
        }
        if !self.case_editable() {
            return;
        }
        self.auto_results = false;
        let case = self.result_case().to_owned();
        if !case.is_empty() {
            self.fields.auto_load(ctx, &case);
        }
    }
    /// The case's existing volume mesh, with its size once Results has read it.
    fn existing_mesh_summary(&self) -> Option<String> {
        let case = std::path::Path::new(&self.case);
        if !case.join("constant/polyMesh/owner").exists()
            && !case.join("constant/polyMesh/owner.gz").exists()
        {
            return None;
        }
        Some(match self.fields.mesh_for(&self.case) {
            Some(mesh) => format!(
                "Existing mesh: {} cells, {} points, {} faces; patches {}",
                mesh.cells,
                mesh.points.len(),
                mesh.owner.len(),
                mesh.patches
                    .iter()
                    .map(|p| format!("{} ({} faces)", p.name, p.len))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            None => {
                "Existing mesh in this case; Results shows its size once it loads the saved field"
                    .into()
            }
        })
    }
    /// The case's latest saved results, when it has been solved.
    fn solved_summary(&self) -> Option<String> {
        let times = fluidcraft::fields::times(std::path::Path::new(&self.case)).ok()?;
        let last = times
            .last()
            .filter(|t| t.parse::<f64>().is_ok_and(|t| t > 0.))?;
        Some(format!(
            "Solved: saved results at time {last}; Start simulation runs it again"
        ))
    }
    fn navigation_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| self.menu_bar(ui));
    }
    fn case_editable(&self) -> bool {
        self.preview_read.is_none()
            && !self.documents.busy()
            && !self.simulations.busy()
            && self.job.is_none()
            && self.recovery.is_none()
            && self.folder_pick.is_none()
            && self.geometry_pick.is_none()
            && !self.closing
    }
    // Worker locks disable the activating control, so egui drops its focus.
    // Return focus there once the lock clears unless a modal, picker or the
    // user has chosen another control in the meantime.
    fn operation_focus(&mut self, ctx: &egui::Context) {
        // A native STEP/folder chooser also disables its activating control.
        // A saved-field read disables Load saved field until it ends.
        let working = self.job.is_some()
            || self.fields.reading()
            || (self.documents.persisting() && !self.documents.recovering())
            || self.preview_read.is_some()
            || self.folder_pick.is_some()
            || self.geometry_pick.is_some();
        let handed_off = self.confirmation_focus.is_some()
            || self.restore_commands_focus > 0
            || self.documents.prompting()
            || self.simulations.prompting()
            || self.simulations.busy()
            || self.recovery.is_some();
        if working && !self.operation_focus_captured {
            self.operation_focus_captured = true;
            self.operation_hold_released = false;
            if !handed_off {
                self.operation_focus = ctx.memory(|m| m.focused());
            }
        }
        if !working {
            self.operation_focus_captured = false;
            if let Some(cancel) = self.cancel_return.take() {
                if ctx
                    .memory(|m| m.focused())
                    .is_none_or(|current| current == cancel)
                {
                    self.restore_commands_focus = 2;
                    self.operation_focus = None;
                }
            }
        }
        let Some(id) = self.operation_focus else {
            return;
        };
        if handed_off
            || self.selection_pending()
            || ctx
                .memory(|m| m.focused())
                .is_some_and(|current| current != id)
        {
            self.operation_focus = None;
        } else if !working {
            if self.case_editable() {
                self.operation_focus = None;
                ctx.memory_mut(|m| m.request_focus(id));
            } else if ctx.read_response(id).is_none() {
                // The control is gone; nothing to return to.
                self.operation_focus = None;
            }
        }
    }
    /// Switch to `case` and its study together (none for a case outside a
    /// study), keeping the open document: used for a new study and the
    /// first save of a self-contained copy, whose document becomes the
    /// study's. Open Recent never uses it with another study's document: it
    /// opens that study's own document, or a fresh one (`open_recent`).
    fn set_case(
        &mut self,
        case: String,
        study: Option<(fluidcraft::study::Study, std::path::PathBuf)>,
    ) {
        // A recovery snapshot holds the document, and archiving needs it
        // back: the switch waits in the queue, and the UI does not.
        if self.documents.recovering() {
            if self.queued_case() != case {
                self.after_recovery(documents::AfterRecovery::SetCase(case, study));
            }
            return;
        }
        let root = |s: &Option<(fluidcraft::study::Study, std::path::PathBuf)>| {
            s.as_ref()
                .map(|(_, root)| std::fs::canonicalize(root).unwrap_or_else(|_| root.clone()))
        };
        if root(&self.documents.study) != root(&study) {
            self.documents.path = None;
        }
        self.documents.study = study;
        if self.case != case {
            if let Some(doc) = self.documents.document.as_mut() {
                doc.archive_case_attachment();
            }
            self.simulations.clear_results();
            self.marks = Default::default();
            self.case = case;
            self.fields.discard();
            self.mesh = None;
            self.detail.clear();
            self.status = "Case changed; inspect current evidence".into();
            if let Some(cleared) = stale_lock_notice(&self.case) {
                self.status = format!("{} {cleared}", self.status);
            }
        }
    }
    fn remember_case(&mut self, path: String) {
        self.recent.retain(|entry| entry != &path);
        self.recent.insert(0, path);
        self.recent.truncate(self.prefs.recent_limit);
        self.save_recent();
    }
    fn finish_folder_pick(&mut self, result: Result<Option<std::path::PathBuf>, String>) {
        // Closing/recovery always takes precedence over a late native response,
        // and a result that arrives after the New case dialog closed is ignored:
        // the folder chooser only fills that dialog.
        if self.closing
            || self.recovery.is_some()
            || self.job.is_some()
            || !self.selection_pending()
        {
            return;
        }
        match result {
            // Nothing changes until the dialog's Start.
            Ok(Some(path)) => match path.into_os_string().into_string() {
                Ok(path) => self.pending_location = path,
                Err(_) => {
                    self.status = "This path is not valid UTF-8; the case was not changed.".into()
                }
            },
            // rfd returns None for cancellation (and some backend failures).
            Ok(None) => {}
            Err(error) => {
                self.status = format!("Folder chooser unavailable: {error}. Retry selection.")
            }
        }
    }
    // Both pickers start at the current case, else the preferred folder.
    fn browse_start(&self) -> Option<&str> {
        [self.case.as_str(), self.prefs.default_case_folder.as_str()]
            .into_iter()
            .find(|path| !path.is_empty())
    }
    fn browse_case(&mut self, ctx: &egui::Context) {
        if !self.case_editable() {
            return;
        }
        let mut dialog = self
            .folder_dialog
            .clone()
            .set_title("Choose where to create the Study folder");
        if let Some(start) = self.browse_start() {
            dialog = dialog.set_directory(start);
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        match std::thread::Builder::new()
            .name("case-folder-picker".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    // AsyncFileDialog dispatches to the platform's appropriate native thread.
                    tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map(|runtime| {
                            runtime
                                .block_on(dialog.pick_folder())
                                .map(|file| file.path().to_owned())
                        })
                        .map_err(|error| error.to_string())
                }))
                .unwrap_or_else(|_| Err("native chooser failed".into()));
                let _ = sender.send(result);
                ctx.request_repaint();
            }) {
            Ok(_) => self.folder_pick = Some(receiver),
            Err(error) => self.finish_folder_pick(Err(error.to_string())),
        }
    }
    fn poll_folder_pick(&mut self) {
        let result = self
            .folder_pick
            .as_ref()
            .map(|receiver| receiver.try_recv());
        match result {
            Some(Ok(result)) => {
                self.folder_pick = None;
                self.finish_folder_pick(result);
            }
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.folder_pick = None;
                self.finish_folder_pick(Err("worker disconnected".into()));
            }
            _ => {}
        }
    }
    fn start(&mut self, mut command: Command) {
        if !self.case_editable() {
            return;
        }
        // Callers that read a draft setting commit it before building the
        // command; any other draft is committed before the run starts.
        self.commit_drafts();
        // An operation captures the document first; a recovery snapshot
        // holds it for a moment, so the operation starts right after.
        if self.documents.recovering() {
            self.after_recovery(documents::AfterRecovery::Command(command));
            return;
        }
        if let Err(error) = self.require_geometry_review(&command) {
            self.status = error.to_string();
            return;
        }
        // Mesh and solve read the case files: write pending setting edits first.
        if matches!(
            command,
            Command::Mesh { .. } | Command::Solve { .. } | Command::Parallel { .. }
        ) {
            if let Err(error) = self.flush_case_files() {
                self.status = error.to_string();
                return;
            }
        }
        // Solve starts only when every stage is ready, from any entry point.
        if matches!(command, Command::Solve { .. } | Command::Parallel { .. }) {
            let needs = self.all_solve_needs();
            if !needs.is_empty() {
                self.status = toolbar::readiness_announcement(&needs);
                return;
            }
        }
        if let Command::New {
            geometry: Some(input),
            scale,
            ..
        } = &mut command
        {
            if !self.preview_current_at_dispatch() || scale.to_bits() != self.scale.to_bits() {
                self.status = "Source changed or preview missing — preview again".into();
                return;
            }
            *input = self.preview_source.as_ref().unwrap().staged.clone();
            // Internal flow from a STEP model: its named faces, merged by
            // name, are the named-region surface a named-region STL gives.
            if self.domain.internal() {
                if let Some(faces) = &self.step_faces {
                    match self.write_face_regions(&faces.faces.clone(), input) {
                        Ok(regions) => *input = regions,
                        Err(error) => {
                            self.status = format!("Cannot use the named faces: {error}");
                            return;
                        }
                    }
                }
            }
        }
        if !matches!(command, Command::Check | Command::New { .. }) {
            if let Err(error) = self.start_capture(documents::CaptureNext::Dispatch(command)) {
                self.status = format!("Cannot freeze document before operation: {error}");
            }
            return;
        }
        self.dispatch_command(command);
    }
    // History integration: start records here, after pre-dispatch capture returns.
    fn dispatch_command(&mut self, command: Command) {
        if let Err(error) = self.require_geometry_review(&command) {
            self.simulations.captured = None;
            self.status = error.to_string();
            return;
        }
        if matches!(command, Command::Solve { .. } | Command::Parallel { .. }) {
            if let Err(error) = self.history_start() {
                self.simulations.captured = None;
                self.status = error.to_string();
                return;
            }
        }
        if matches!(command, Command::Solve { .. } | Command::Parallel { .. }) {
            let snapshot = self.history_snapshot();
            // The run's Scenario is recorded by its Case folder, not copied.
            let case_folders = self.case_folder_references();
            match snapshot.and_then(|(history, selection)| {
                self.start_history_work(move |doc| {
                    simulations::persist(doc, &history, selection, &case_folders)?;
                    Ok(simulations::HistoryCompletion::Dispatch(command))
                })
            }) {
                Ok(()) => self.documents.validating_dispatch = true,
                Err(error) => {
                    self.simulations.captured = None;
                    self.status = error.to_string();
                }
            }
            return;
        }
        self.launch_command(command);
    }
    fn launch_command(&mut self, command: Command) {
        // Preferences → Security: a new or changed OpenFOAM environment file
        // waits for the user to allow it.
        let Some(command) = self.allow_openfoam_for(command) else {
            return;
        };
        self.detail.clear();
        self.fields.discard();
        self.mesh = None;
        let creating_case = match &command {
            Command::New { path, .. } => Some(path.to_string_lossy().into_owned()),
            _ => None,
        };
        // Tools of OpenFOAM operations run in the OpenFOAM chosen in Preferences,
        // looked up afresh for each operation.
        self.openfoam.refresh();
        let bashrc = self.openfoam_install().bashrc().map(Into::into);
        let launch = fluidcraft::workspace::Launch::for_command(&command, bashrc);
        let solving = matches!(command, Command::Solve { .. } | Command::Parallel { .. });
        let operation = match &command {
            Command::New { .. } => Some(Operation::Create),
            Command::Mesh { .. } => Some(Operation::Mesh),
            Command::Solve { .. } | Command::Parallel { .. } => Some(Operation::Solve),
            _ => None,
        };
        match Job::start_with(command, launch) {
            Ok(job) => {
                self.solving = solving;
                self.operation = operation;
                self.progress_step = None;
                self.announcer = Default::default();
                self.creating_case = creating_case;
                self.job = Some(job);
                self.status = "Running…".into();
            }
            Err(error) => {
                self.simulations.captured = None;
                self.status = format!("Cannot start: {error}");
            }
        }
    }
    /// The OpenFOAM operations use: Preferences → OpenFOAM, else an already
    /// sourced one, else a common install location.
    fn openfoam_install(&self) -> fluidcraft::launch::Install {
        self.openfoam.get(&self.prefs.openfoam_bashrc).0
    }
    /// Each new step of a running operation becomes the (polite) status.
    /// Each announcement stays at least [`fluidcraft::progress::MIN_ANNOUNCEMENT`]
    /// so a screen reader speaks it; the operation itself never waits.
    /// Returns when the next waiting announcement is due.
    fn announce_progress(&mut self) -> Option<std::time::Instant> {
        let now = std::time::Instant::now();
        let progress = self.job.as_ref().map(Job::progress)?;
        if let (Some(step), Some(announcement)) = (progress.step.clone(), progress.announcement()) {
            if self.progress_step.as_ref() != Some(&step) {
                self.progress_step = Some(step);
                if let Some(text) = self.announcer.step(announcement, now) {
                    self.status = text;
                }
            }
        }
        if let Some(text) = self.announcer.due_over(&self.status, now) {
            self.status = text;
        }
        self.announcer.next_due_over(&self.status)
    }
    /// Geometry stage → Create independent case.
    fn create_command(&self) -> Command {
        Command::New {
            domain: self.domain.selected().map(Box::new),
            internal_flow: None,
            path: self.case.clone().into(),
            fluid: Some(self.fluid.clone()),
            fluid_file: None,
            temperature_k: Some(self.temperature),
            fluid_overrides: None,
            overwrite: false,
            geometry: (!self.geometry.trim().is_empty()).then(|| self.geometry.clone().into()),
            scale: self.scale,
            // Internal flow sets its own wall layers.
            layers: self.layers && !self.domain.internal(),
            solidcraft: None,
        }
    }
    /// Solve stage → Start simulation, on the case's rank count.
    fn solve_command(&self) -> Command {
        Command::Solve {
            path: self.case.clone().into(),
            solver: "foamRun".into(),
            backend: fluidcraft::of::Backend::Cpu,
            parallel: self.ranks,
        }
    }
    /// A drag on the compass orbits the view (#131); see [`compass_orbit`].
    fn compass_orbit(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        centre: egui::Pos2,
    ) -> bool {
        compass_orbit(
            ui,
            response,
            centre,
            &mut self.compass_drag,
            &mut self.compass_free,
            (&mut self.yaw, &mut self.pitch),
        )
    }
    fn fit(&mut self) {
        self.yaw = 0.65;
        self.pitch = 0.45;
        self.zoom = 1.0;
        self.pan = egui::Vec2::ZERO;
    }
    fn load_surface(&mut self) {
        if !self.case_editable() {
            return;
        }
        self.fields.discard();
        self.mesh = None;
        self.status = "Reading generated surface…".into();
        self.read_surface_background(
            std::path::Path::new(&self.case).join("constant/geometry"),
            false,
            1.0,
        );
    }
    fn inspect(&mut self) {
        if self.result_case().is_empty() || !self.case_editable() {
            self.detail.clear();
            self.status = "Results source unavailable".into();
            return;
        }
        match fluidcraft::reports::inspect(std::path::Path::new(self.result_case()), None) {
            Ok(run) => {
                self.detail = serde_json::to_string_pretty(&run).unwrap_or_default();
                self.status = format!("Saved execution completed; residual diagnostic: {} at 1e-5 (not accuracy validation)", if run.converged(1e-5) { "PASS" } else { "FAIL" });
            }
            Err(e) => {
                self.detail.clear();
                self.status = format!("Inspection failed: {e:#}");
            }
        }
    }
    fn preview_bounds(&self) -> Option<fluidcraft::meshing::BoundingBox> {
        if self.geometry.is_empty() || !self.preview_ready() {
            return None;
        }
        self.preview_mesh.as_ref().map(|mesh| {
            let (min, max) = mesh.bounding_box();
            fluidcraft::meshing::BoundingBox {
                min: min.map(f64::from),
                max: max.map(f64::from),
            }
        })
    }
    // What still blocks case creation, as one line of guidance; None when ready.
    fn creation_blocker(&self) -> Option<String> {
        self.creation_blocker_text().map(|cow| cow.into_owned())
    }
    fn creation_blocker_text(&self) -> Option<std::borrow::Cow<'static, str>> {
        let internal = self
            .domain
            .internal()
            .then(|| self.internal_flow_blocker())
            .flatten();
        if self.case.trim().is_empty() {
            Some("Start a study with File → New.".into())
        } else if let Some(blocker) = internal {
            Some(blocker.into())
        } else if !self.geometry.is_empty() && !self.preview_ready() {
            Some("Preview the geometry before creating the case.".into())
        } else if !self.domain.valid(self.preview_bounds()) {
            Some("Fix the flow box on the Geometry stage.".into())
        } else if !(self.scale.is_finite() && self.scale > 0.0) {
            Some("This document's geometry scale is invalid.".into())
        } else if fluidcraft::materials::builtin(&self.fluid)
            .and_then(|d| d.evaluate(self.temperature, None))
            .is_err()
        {
            Some("Choose a fluid and a temperature in its valid range on the Physics stage.".into())
        } else {
            None
        }
    }
    // The current stage's controls under its heading. Stages are chosen in the
    // stage list or Case → stage; the case directory is set by File → New.
    fn editor(&mut self, ui: &mut egui::Ui) {
        ui.heading(STAGES[self.stage]);
        ui.separator();
        self.geometry_review_ui(ui);
        self.stage_notice(ui);
        match self.stage {
            GEOMETRY => {
                self.geometry_stage(ui);
                if !self.domain.internal() {
                    ui.separator();
                    let bounds = self.preview_bounds();
                    self.domain.flow_box(ui, bounds);
                }
                ui.separator();
                let blocker = self.creation_blocker();
                let created = self.case_created();
                ui.label(match (&blocker, created) {
                    (_, true) => "The case files exist. Changes on any stage update them at once.",
                    (Some(blocker), false) => blocker.as_str(),
                    (None, false) => {
                        "Ready to create the case. Existing directories are never overwritten."
                    }
                });
                if ui
                    .add_enabled(
                        blocker.is_none() && !created,
                        egui::Button::new("Create independent case"),
                    )
                    .clicked()
                {
                    self.start(self.create_command());
                }
                if ui.button("Load generated surface").clicked() {
                    self.load_surface();
                }
            }
            PHYSICS => self.physics_stage(ui),
            BOUNDARY_CONDITIONS => {
                let bounds = self.preview_bounds();
                self.domain.boundary_conditions(ui, bounds);
            }
            MESH => {
                self.domain
                    .mesh_settings(ui, &mut self.layers, !self.geometry.is_empty());
                ui.separator();
                let ready = self.mesh_ready();
                ui.label(if ready {
                    "The surface preview is not the volume mesh."
                } else {
                    toolbar::MESH_FIRST
                });
                if let Some(summary) = self.existing_mesh_summary() {
                    accessibility::status(ui, &summary);
                }
                if ui
                    .add_enabled(ready, egui::Button::new("Generate mesh"))
                    .clicked()
                {
                    self.start(self.mesh_command());
                }
            }
            SOLVE => {
                self.ranks_field(ui);
                let ready = std::path::Path::new(&self.case)
                    .join("constant/polyMesh/boundary")
                    .is_file()
                    && std::path::Path::new(&self.case)
                        .join("system/controlDict")
                        .is_file();
                ui.label(format!(
                    "foamRun on CPU (OpenFOAM Foundation 14) · {} ranks",
                    self.ranks
                ));
                ui.label(format!("OpenFOAM: {}", self.openfoam_install().describe()));
                if let Some(solved) = self.solved_summary() {
                    accessibility::status(ui, &solved);
                }
                let summary_available = self.start_summary_ui(ui);
                // The toolbar's needs: both ways to start agree.
                let needs = self.solve_needs();
                for need in &needs {
                    ui.label(&need.text);
                }
                ui.label(if ready {
                    "A completed run is not verified or validated; mesh quality is not certified."
                } else {
                    "Generate the mesh on the Mesh stage first."
                });
                if ui
                    .add_enabled(
                        ready && summary_available && needs.is_empty(),
                        egui::Button::new("Start simulation"),
                    )
                    .clicked()
                {
                    self.commit_drafts();
                    self.start(self.solve_command());
                }
            }
            _ => {
                if ui
                    .add_enabled(
                        !self.result_case().is_empty() && self.case_editable(),
                        egui::Button::new("Inspect saved results"),
                    )
                    .clicked()
                {
                    self.inspect();
                }
                // Which results this pane shows, as polite status text so a
                // change of source is announced; switching is in the Case menu.
                accessibility::status(ui, &self.results_source_label());
                let case = self.result_case().to_owned();
                let locked = !self.case_editable() || case.is_empty();
                if case.is_empty() {
                    ui.label("Results source unavailable. Select retained results again or use current case results.");
                }
                let discard = self.discard_saved_field(&case);
                self.fields.controls(ui, &case, locked, discard);
            }
        }
    }
    // A loaded saved field is an in-memory copy. Drop it for operations that may
    // change the saved case, but not for a document write alone (such as an
    // automatic recovery snapshot), which only reads it.
    fn discard_saved_field(&self, case: &str) -> bool {
        let document_write_only = self.documents.writing()
            && self.job.is_none()
            && self.preview_read.is_none()
            && self.folder_pick.is_none()
            && self.recovery.is_none()
            && !self.closing;
        case.is_empty() || (!self.case_editable() && !document_write_only)
    }
    // The Study folder, shown once on setup pages; File → New creates it.
    // A self-contained document (an example or template copy) gets one
    // when it is first saved.
    fn study_folder_label(&self) -> String {
        match &self.documents.study {
            Some((_, root)) => format!("Study folder: {}", root.display()),
            None if self.case.is_empty() => "Study folder: none — start one with File → New".into(),
            None => "Study folder: none yet — Save creates one beside the document".into(),
        }
    }
    fn viewport(&mut self, ui: &mut egui::Ui) {
        if self.stage == RESULTS {
            self.viewport_toolbar(ui);
            let case = self.result_case().to_owned();
            let discard = self.discard_saved_field(&case);
            self.fields.synchronize(ui.ctx(), &case, discard);
            if !self.simulations.source.is_empty() {
                ui.label(&self.simulations.source);
            }
            self.fields.show(ui, &case);
            return;
        }
        self.viewport_toolbar(ui);
        self.face_toolbar(ui);
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let t = Tokens::get();
        ui.painter().rect_filled(rect, 0, t.viewport_bottom);
        let compass_rect = compass_rect(rect);
        let compass_centre = compass_centre(rect);
        let over_compass = response
            .hover_pos()
            .is_some_and(|p| compass_rect.contains(p));
        let compass_orbiting = self.compass_orbit(ui, &response, compass_centre);
        if !over_compass {
            if response.dragged_by(egui::PointerButton::Secondary) {
                let delta = ui.input(|i| i.pointer.delta());
                self.yaw += delta.x as f64 * 0.01;
                self.pitch = (self.pitch + delta.y as f64 * 0.01).clamp(-1.55, 1.55);
            }
            if response.dragged_by(egui::PointerButton::Middle) {
                self.pan += ui.input(|i| i.pointer.delta());
            }
            if response.hovered() {
                self.zoom = (self.zoom * (ui.input(|i| i.smooth_scroll_delta.y) * 0.002).exp())
                    .clamp(0.05, 30.0);
            }
        }
        let axes = view_axes(self.yaw, self.pitch);
        if let Some(reason) = self.preview_left_out() {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                reason,
                egui::FontId::proportional(14.0),
                t.text_dim,
            );
        }
        let picking = self.visible && self.pickable_faces().is_some();
        if picking {
            self.faces_viewport(ui, rect, &response, axes, compass_rect);
        } else {
            self.face_cache = None;
            self.face_hover = None;
        }
        // A hidden body (#107) leaves the wireframe out too.
        let body_shown =
            self.stage != GEOMETRY || self.piece_visible(&fluidcraft::geometry_tree::Key::Body);
        if self.visible && !picking && body_shown {
            if let Some(mesh) = self.display_mesh() {
                let mut lo = [f32::INFINITY; 3];
                let mut hi = [f32::NEG_INFINITY; 3];
                for triangle in &mesh.triangles {
                    for vertex in [triangle.v0, triangle.v1, triangle.v2] {
                        for i in 0..3 {
                            lo[i] = lo[i].min(vertex[i]);
                            hi[i] = hi[i].max(vertex[i]);
                        }
                    }
                }
                let extent = (0..3)
                    .map(|i| hi[i] - lo[i])
                    .fold(0.0_f32, f32::max)
                    .max(f32::EPSILON);
                let factor = rect.width().min(rect.height()) * 0.65 * self.zoom / extent;
                for triangle in mesh.triangles.iter().take(100_000) {
                    let points: Vec<_> = [triangle.v0, triangle.v1, triangle.v2]
                        .iter()
                        .map(|v| {
                            let d = std::array::from_fn(|i| (v[i] - (lo[i] + hi[i]) * 0.5) as f64);
                            let (p, _) = axes.pose(d);
                            rect.center()
                                + self.pan
                                + vec2(p[0] as f32 * factor, p[1] as f32 * factor)
                        })
                        .collect();
                    for i in 0..3 {
                        ui.painter().line_segment(
                            [points[i], points[(i + 1) % 3]],
                            egui::Stroke::new(0.6, t.accent),
                        );
                    }
                }
            } else {
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "Create or open a case, then load its generated surface",
                    egui::FontId::proportional(16.0),
                    t.text_dim,
                );
            }
        }
        if let Some(action) = compass_show(ui, rect, axes, compass_orbiting) {
            match action {
                kit::view_compass::ViewAction::Home => self.fit(),
                kit::view_compass::ViewAction::Snap { direction, .. } => {
                    self.yaw = (-direction[0]).atan2(-direction[1]);
                    self.pitch = direction[2].asin();
                }
            }
        }
        self.viewport_accessibility(ui, &response);
        let hint = face_picking::viewport_hint(ui, rect, picking);
        ui.painter().with_clip_rect(rect).galley(
            rect.left_bottom() + vec2(12.0, -12.0 - hint.size().y),
            hint,
            t.text_dim,
        );
    }
}
impl Workspace {
    fn lifecycle(&mut self, ctx: &egui::Context, outcome: Option<Result<(), JobFailure>>) {
        let recovery_arrived = outcome
            .as_ref()
            .is_some_and(|r| r.as_ref().err().is_some_and(JobFailure::cleanup_uncertain));
        if let Some(result) = outcome {
            self.job = None;
            if recovery_arrived || (self.case.is_empty() && self.geometry.is_empty()) {
                self.finish_terminal(ctx, result);
            } else if let Err(error) = self.start_capture(documents::CaptureNext::Terminal(result))
            {
                self.documents.capture_failed = true;
                self.detail = format!("Document capture could not start: {error}");
                self.recovery = Some(self.detail.clone());
            }
        }
        // Do not let a close event in the completion frame hide new recovery instructions.
        if recovery_arrived {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        } else if ctx.input(|i| i.viewport().close_requested())
            && (self.job.is_some() || self.preview_read.is_some() || self.documents.persisting())
        {
            self.closing = true;
            self.cancel_pending_dispatch();
            if let Some(job) = &self.job {
                job.cancel();
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        if self.closing
            && self.job.is_none()
            && self.preview_read.is_none()
            && !self.documents.persisting()
            && self.recovery.is_none()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
    // History integration: finish records here, after terminal capture returns.
    fn finish_terminal(&mut self, ctx: &egui::Context, result: Result<(), JobFailure>) {
        if self.documents.capture_failed
            || result
                .as_ref()
                .err()
                .is_some_and(JobFailure::cleanup_uncertain)
        {
            self.simulations.captured = None;
            self.detail =
                "Terminal evidence unavailable; previous completed evidence was not relabelled"
                    .into();
        }
        if let Err(error) = self.history_finish(match &result {
            Ok(()) if !self.documents.capture_failed => fluidcraft::history::Status::Completed,
            Err(JobFailure::Cancelled) => fluidcraft::history::Status::Interrupted,
            _ => fluidcraft::history::Status::Failed,
        }) {
            self.detail = error.to_string();
        }

        if let Some(path) = self.creating_case.take() {
            if result.is_ok() {
                self.remember_case(path);
            }
        }
        let operation = self.operation.take();
        if result.is_ok() && !self.documents.capture_failed {
            self.operation_succeeded(operation);
        } else {
            self.recheck_disk();
        }
        self.job = None;
        self.finish_preview(result.is_ok());
        self.job = None;
        if let Err(error) = &result {
            if error.cleanup_uncertain() {
                self.preserve_uncertain_cases();
                if let Some(working) = self.documents.working.take() {
                    let _ = working.keep();
                }
                self.closing = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.recovery = Some(format!("{error}. Preserve the case lock and partial files. Inspect and stop remaining owned processes, then confirm cleanup before manually recovering the case. Close the window again explicitly to exit; closing does not perform recovery."));
            }
        }
        let solved = std::mem::take(&mut self.solving);
        self.progress_step = None;
        // Steps too quick to have their own announcement are named here.
        let unannounced = self.announcer.finish();
        self.status = match result {
            Ok(()) if solved => "Solve completed — choose Results in the stage list to inspect it (a completed run is not verified)".into(),
            Ok(()) => "Operation completed — inspect diagnostics separately".into(),
            Err(JobFailure::Cancelled) => "Operation cancelled; cleanup completed".into(),
            Err(e) => format!("Operation failed: {e}"),
        };
        if let Some(steps) = unannounced {
            self.status = format!("{} ({steps})", self.status);
        }
    }
    fn render(&mut self, root: &mut egui::Ui) {
        self.render_panels(root);
        self.hold_operation_focus(root.ctx());
    }
    // A worker lock disables the control that started it (or the one the user
    // is on), and egui drops focus from disabled widgets, so the next Tab would
    // restart at the top of the window. Keep focus on that control for the
    // lock's duration; Tab and Shift+Tab still move on from it normally.
    fn hold_operation_focus(&mut self, ctx: &egui::Context) {
        let Some(id) = self.operation_focus else {
            return;
        };
        // Escape or a pointer press means the user let go of that control:
        // stop holding it for the rest of this lock.
        if ctx.input(|i| i.key_pressed(egui::Key::Escape) || i.pointer.any_pressed()) {
            self.operation_hold_released = true;
        }
        let moving = ctx.input(|i| i.key_pressed(egui::Key::Tab));
        if self.operation_focus_captured
            && !self.operation_hold_released
            && !moving
            && ctx.read_response(id).is_some()
            && ctx.memory(|m| m.focused()).is_none()
        {
            ctx.memory_mut(|m| m.request_focus(id));
        }
    }
    fn render_panels(&mut self, root: &mut egui::Ui) {
        // Set again by the face list when one of its rows is hovered or focused.
        self.face_list_focus = None;
        let context = root.ctx().clone();
        let ctx = &context;
        self.apply_preferences(ctx);
        solidcraft_theme::apply(ctx);
        // Every length is shown and typed in the model's unit (#148).
        let length = self.length_unit();
        self.domain.length = length;
        self.fields.set_length(length);
        // Defer completion capture until the persistence owner returns the document.
        let outcome = if self.documents.persisting() {
            None
        } else {
            self.job.as_mut().and_then(Job::poll)
        };
        self.lifecycle(ctx, outcome);
        self.poll_case_files(ctx);
        // Collect a finished saved-field read on any stage, so it never keeps
        // recovery (or anything else waiting on it) blocked off Results.
        self.fields.collect(ctx);
        self.history_worker_focus(ctx);
        self.document_frame(ctx);
        self.history_worker_focus(ctx);
        self.poll_preview();
        self.operation_focus(ctx);
        self.refresh_preview();
        if self.preview_mesh.is_some() {
            root.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        }
        self.poll_folder_pick();
        self.poll_geometry_pick();
        if let Some(due) = self.announce_progress() {
            ctx.request_repaint_after(due.saturating_duration_since(std::time::Instant::now()));
        }
        self.accessibility_shortcuts(ctx);
        self.poll_examples(ctx);
        self.auto_load_results(ctx);
        self.confirm_selection(ctx);
        self.example_dialog(ctx);
        egui::Panel::top("navigation").show(root, |ui| self.navigation_bar(ui));
        // Status only: the document and history commands are menu items.
        if self.document_status_visible() {
            egui::Panel::top("documents").show(root, |ui| self.document_status(ui));
        }
        self.recovery_window(ctx);
        self.history_windows(ctx);
        if self.home_page {
            egui::CentralPanel::default().show(root, |ui| {
                self.back_link(ui);
                self.start_page(ui);
            });
            if self.preview_read.is_some()
                || self.folder_pick.is_some()
                || self.geometry_pick.is_some()
                || self.job.is_some()
            {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            }
            return;
        }
        // Setup pages: the stage list on the left, the current stage's task pane
        // on the right, the viewport between and a status area below. Stages
        // are chosen from the stage list or Case → stage; the menus hold every
        // command, so there is no app bar, ribbon or stage tab row.
        egui::Panel::bottom("run")
            .resizable(true)
            .default_size(150.0)
            .show(root, |ui| {
                if let Some(recovery) = &self.recovery {
                    ui.colored_label(Color32::LIGHT_RED, recovery);
                }
                ui.label(self.study_folder_label());
                ui.horizontal_wrapped(|ui| {
                    let (shown, again) = self
                        .status_pacer
                        .publish(&self.status, std::time::Instant::now());
                    accessibility::status(ui, shown);
                    if let Some(again) = again {
                        ui.ctx().request_repaint_after(
                            again.saturating_duration_since(std::time::Instant::now()),
                        );
                    }
                    if let Some(job) = &self.job {
                        let cancel = ui.button("Cancel operation");
                        if cancel.clicked() {
                            job.cancel();
                            self.status = "Cancellation requested; waiting for cleanup".into();
                            if cancel.has_focus() {
                                self.cancel_return = Some(cancel.id);
                            }
                        }
                    }
                });
                let progress = self.job.as_ref().map(Job::progress);
                if let Some(summary) = progress.as_ref().and_then(|p| p.summary()) {
                    // Not a live region: the status above announces each step.
                    ui.label(summary);
                }
                egui::ScrollArea::vertical()
                    .id_salt("pane-content")
                    .stick_to_bottom(progress.is_some())
                    .show(ui, |ui| {
                        ui.push_id("diagnostics", |ui| match &progress {
                            Some(p) if !p.tail.is_empty() => {
                                let tail: Vec<&str> = p.tail.iter().map(String::as_str).collect();
                                ui.monospace(tail.join("\n"));
                            }
                            _ => {
                                ui.monospace(&self.detail);
                            }
                        });
                    });
            });
        if self.menu_bar.stage_list {
            let states: Vec<stages::State> =
                (0..STAGES.len()).map(|i| self.stage_state(i)).collect();
            let descriptions: Vec<String> = states.iter().map(stages::State::description).collect();
            let min_width = stage_list_min_width(root.ctx());
            let slices = self.fields.slice_rows();
            let slice_keys: Vec<String> =
                slices.iter().map(|s| format!("slice-{}", s.id)).collect();
            let pieces = self.geometry_pieces();
            let piece_keys: Vec<String> = pieces
                .iter()
                .map(|p| format!("geometry-{}", p.key.text()))
                .collect();
            let piece_menus: Vec<Vec<kit::menu::Item>> = pieces
                .iter()
                .map(|p| {
                    geometry_tree::menu_items(
                        p,
                        self.piece_visible(&p.key),
                        self.piece_material(p).as_deref(),
                    )
                })
                .collect();
            let piece_menu_fns: Vec<Box<dyn Fn() -> Vec<kit::menu::Item>>> = piece_menus
                .into_iter()
                .map(|items| Box::new(move || items.clone()) as Box<dyn Fn() -> _>)
                .collect();
            let piece_descriptions: Vec<String> =
                pieces.iter().map(|p| self.piece_description(p)).collect();
            let piece_visible: Vec<bool> =
                pieces.iter().map(|p| self.piece_visible(&p.key)).collect();
            let piece_selected = self.geometry_tree.selected.clone();
            egui::Panel::left("browser")
                .default_size(210.0_f32.max(min_width))
                .min_size(min_width)
                .show(root, |ui| {
                    let output = kit::browser::Browser::new(
                        &mut self.browser,
                        kit::browser::Style::default(),
                        0,
                    )
                    .keyboard(true)
                    .header(kit::browser::Header {
                        title: "Stages",
                        ..Default::default()
                    })
                    .show(ui, |rows| {
                        for (i, label) in STAGES.iter().enumerate() {
                            rows.row(kit::browser::Node {
                                id: i as u64,
                                key: label,
                                // No icon: the stage names are the rows.
                                row: kit::Row {
                                    label,
                                    icon: "",
                                    selected: self.stage == i,
                                    ..Default::default()
                                },
                                ..Default::default()
                            });
                            if i == GEOMETRY {
                                for (index, piece) in pieces.iter().enumerate() {
                                    rows.row(stage_tree::node(
                                        &stage_tree::Child {
                                            stage: GEOMETRY,
                                            id: index as u32,
                                            depth: usize::from(piece.depth),
                                            label: &piece.label,
                                            visible: piece_visible[index],
                                            selected: self.stage == GEOMETRY
                                                && piece_selected.as_ref() == Some(&piece.key),
                                            warning: None,
                                            menu: kit::browser::NodeMenu::Items(
                                                &*piece_menu_fns[index],
                                            ),
                                        },
                                        &piece_keys[index],
                                    ));
                                }
                            }
                            if i == RESULTS {
                                for (slice, key) in slices.iter().zip(&slice_keys) {
                                    rows.row(stage_tree::node(
                                        &stage_tree::Child {
                                            stage: RESULTS,
                                            id: slice.id,
                                            depth: 1,
                                            label: &slice.name,
                                            visible: slice.visible,
                                            selected: self.stage == RESULTS && slice.selected,
                                            warning: slice.misses.then_some(fields::MISSES),
                                            menu: kit::browser::NodeMenu::None,
                                        },
                                        key,
                                    ));
                                }
                            }
                        }
                    });
                    self.stage_rows.clear();
                    self.slice_rows.clear();
                    self.geometry_tree.rows.clear();
                    for d in &output.drawn {
                        match stage_tree::target(d.id) {
                            stage_tree::Target::Stage(_) => {
                                self.stage_rows.push((d.rect, d.label.clone()))
                            }
                            stage_tree::Target::Child {
                                stage: GEOMETRY,
                                id,
                            } => self.geometry_tree.rows.push((d.rect, id, d.label.clone())),
                            stage_tree::Target::Child { id, .. } => {
                                self.slice_rows.push((d.rect, id, d.label.clone()))
                            }
                        }
                    }
                    // Shift+F10 or the Menu key on a focused geometry row:
                    // select it and go to its controls in the task pane.
                    let focused = ui
                        .ctx()
                        .memory(|m| m.focused())
                        .and_then(|id| ui.ctx().read_response(id))
                        .map(|r| r.rect);
                    let on_row = focused.and_then(|f| {
                        self.geometry_tree
                            .rows
                            .iter()
                            .find(|(row, _, _)| {
                                row.contains(f.center()) && f.height() <= row.height() + 1.0
                            })
                            .map(|(_, id, _)| *id)
                    });
                    if let Some(index) = on_row {
                        let menu = ui.input_mut(|i| {
                            i.consume_key(egui::Modifiers::NONE, egui::Key::Menu)
                                || i.consume_key(egui::Modifiers::SHIFT, egui::Key::F10)
                        });
                        if menu {
                            self.navigate(Route::Setup(GEOMETRY));
                            if self.stage == GEOMETRY {
                                self.geometry_row_event(
                                    index,
                                    geometry_tree::GeometryEvent::Keyboard,
                                );
                            }
                        }
                    }
                    // Each row's completion state, right-aligned in the row.
                    let weak = stage_state_color(ui.visuals());
                    let on_selected = selected_stage_state_color(
                        ui.visuals(),
                        solidcraft_theme::TabAccent::current(ui.ctx()),
                    );
                    for (rect, label) in &self.stage_rows {
                        if let Some(index) = STAGES.iter().position(|s| s == label) {
                            // The same test as the row's own `selected`.
                            let color = if self.stage == index {
                                on_selected
                            } else {
                                weak
                            };
                            ui.painter().text(
                                pos2(rect.right() - 6.0, rect.center().y),
                                egui::Align2::RIGHT_CENTER,
                                states[index].word(),
                                egui::FontId::proportional(STATE_FONT),
                                color,
                            );
                        }
                    }
                    let rows = &self.stage_rows;
                    // Every row says its state (not only the focused one).
                    accessibility::describe_rows(ui, rows, |label| {
                        let index = STAGES.iter().position(|s| *s == label)?;
                        Some(descriptions[index].clone())
                    });
                    // A slice row says whether it is shown and its summary
                    // (or that it misses the fluid).
                    let slice_rows: Vec<(Rect, String)> = self
                        .slice_rows
                        .iter()
                        .map(|(rect, _, label)| (*rect, label.clone()))
                        .collect();
                    // By id: two slices may share a name.
                    let ids: Vec<u32> = self.slice_rows.iter().map(|(_, id, _)| *id).collect();
                    accessibility::describe_named_rows(ui, &slice_rows, |index| {
                        slices
                            .iter()
                            .find(|s| s.id == ids[index])
                            .map(|s| s.description.clone())
                    });
                    // A geometry row says whether it is shown, its kind
                    // and its material.
                    let piece_rows: Vec<(Rect, String)> = self
                        .geometry_tree
                        .rows
                        .iter()
                        .map(|(rect, _, label)| (*rect, label.clone()))
                        .collect();
                    let piece_ids: Vec<u32> = self
                        .geometry_tree
                        .rows
                        .iter()
                        .map(|(_, id, _)| *id)
                        .collect();
                    accessibility::describe_named_rows(ui, &piece_rows, |index| {
                        piece_descriptions.get(piece_ids[index] as usize).cloned()
                    });
                    for event in output.events {
                        self.stage_list_event(event);
                    }
                });
        }
        if self.menu_bar.task_pane {
            egui::Panel::right("task")
                .default_size(290.0)
                .show(root, |ui| {
                    // Reveal keyboard focus at once rather than animating towards it.
                    egui::ScrollArea::vertical().animated(false).show(ui, |ui| {
                        ui.add_enabled_ui(self.case_editable(), |ui| self.editor(ui));
                        self.task_focus = accessibility::reveal_new_focus(ui, self.task_focus);
                    });
                });
        }
        egui::CentralPanel::default().show(root, |ui| self.viewport(ui));
        if self.preview_read.is_some()
            || self.job.is_some()
            || self.folder_pick.is_some()
            || self.geometry_pick.is_some()
        {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }
}

impl eframe::App for Workspace {
    fn ui(&mut self, root: &mut egui::Ui, _: &mut eframe::Frame) {
        self.render(root);
    }
}
#[cfg(all(test, feature = "gui-tests"))]
mod tests {
    use super::*;
    /// A case lock left by a Fluidcraft killed during a recovery write is
    /// cleared when the app starts or opens the case, and the status says
    /// so; a lock without an owner record (older versions) is kept.
    /// A lock record of this machine's PID namespace, written before a
    /// restart: its owner is gone.
    fn write_stale_lock(case: &std::path::Path) {
        use std::os::unix::fs::MetadataExt;
        let read = |path: &str| std::fs::read_to_string(path).unwrap().trim().to_owned();
        std::fs::create_dir_all(case).unwrap();
        let record = serde_json::json!({
            "version": 2, "pid": 1, "start": 1, "boot": "an-earlier-boot",
            "purpose": "capture",
            "host": read("/proc/sys/kernel/hostname"),
            "machine": read("/etc/machine-id"),
            "pidns": std::fs::metadata("/proc/self/ns/pid").unwrap().ino(),
            "nonce": 7,
        });
        std::fs::write(case.join(".fluidcraft-run.lock"), record.to_string()).unwrap();
    }
    /// A case lock left by a Fluidcraft killed during a write is cleared when
    /// its case is opened, and the status says so. Start-up reads no case,
    /// and a lock without an owner record (older versions) is kept.
    #[test]
    fn a_stale_case_lock_is_cleared_when_its_case_is_opened() {
        let root = tempfile::tempdir().unwrap();
        let (a, b) = (root.path().join("a"), root.path().join("b"));
        write_stale_lock(&a);
        write_stale_lock(&b);
        let prefs = preferences::Preferences {
            recent: vec![a.to_string_lossy().into_owned()],
            ..Default::default()
        };
        let store = preferences::Store::File(root.path().join("prefs.json"));
        let app = Workspace::with_preferences(prefs, store, None, Default::default());
        assert!(
            a.join(".fluidcraft-run.lock").exists(),
            "start-up cleared a recent case"
        );
        assert!(!app.status.contains("Cleared"), "{}", app.status);
        let mut app = Workspace::default();
        app.set_case(b.to_string_lossy().into_owned(), None);
        assert!(!b.join(".fluidcraft-run.lock").exists());
        assert!(app.status.contains("Cleared a case lock"), "{}", app.status);
        // An empty (older) lock names no owner and stays.
        let c = root.path().join("c");
        std::fs::create_dir_all(&c).unwrap();
        std::fs::write(c.join(".fluidcraft-run.lock"), "").unwrap();
        app.set_case(c.to_string_lossy().into_owned(), None);
        assert!(c.join(".fluidcraft-run.lock").exists());
        assert!(!app.status.contains("Cleared"), "{}", app.status);
    }
    /// A case whose lock never answers (a hung mount; here a FIFO nobody
    /// writes) opens without waiting for it.
    #[test]
    fn opening_a_case_never_waits_on_a_hung_lock_check() {
        use std::os::unix::ffi::OsStrExt;
        let root = tempfile::tempdir().unwrap();
        let lock = root.path().join(".fluidcraft-run.lock");
        let name = std::ffi::CString::new(lock.as_os_str().as_bytes()).unwrap();
        // SAFETY: name is a valid NUL-terminated path; mkfifo retains no pointer.
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        let mut app = Workspace::default();
        let started = std::time::Instant::now();
        app.set_case(root.path().to_string_lossy().into_owned(), None);
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        assert_eq!(app.case, root.path().to_string_lossy());
        // Opening it again while that check still hangs starts no second one.
        let before = STALE_LOCK_CHECKS.with(|n| n.get());
        assert_eq!(stale_lock_notice(&app.case), None);
        assert_eq!(
            STALE_LOCK_CHECKS.with(|n| n.get()),
            before,
            "a second checker"
        );
        // Let the waiting check finish.
        drop(std::fs::OpenOptions::new().write(true).open(&lock).unwrap());
    }
    fn case_with_evidence() -> Workspace {
        Workspace {
            case: "old-case".into(),
            detail: "saved diagnostics".into(),
            status: "saved status".into(),
            mesh: Some(fluidcraft::geometry::StlMesh {
                triangles: Vec::new(),
            }),
            ..Default::default()
        }
    }
    #[test]
    fn picked_and_typed_directories_share_invalidation() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let mut picked = case_with_evidence();
        picked.pending_blank = true;
        picked.finish_folder_pick(Ok(Some(a.path().into())));
        picked.accept_selection();
        let mut typed = case_with_evidence();
        typed.pending_blank = true;
        typed.pending_location = b.path().to_string_lossy().into_owned();
        typed.accept_selection();
        let first = std::path::Path::new("Study 1/Design 1/Scenario 1");
        assert_eq!(picked.case, a.path().join(first).to_string_lossy());
        assert_eq!(typed.case, b.path().join(first).to_string_lossy());
        assert_eq!(picked.status, typed.status);
        assert!(picked.detail.is_empty() && typed.detail.is_empty());
        assert!(picked.mesh.is_none() && typed.mesh.is_none());
    }
    #[test]
    fn cancelled_failed_and_unchanged_selection_preserve_evidence() {
        for response in [
            Ok(None),
            Err("fixture failure".into()),
            Ok(Some("old-case".into())),
        ] {
            let mut app = case_with_evidence();
            app.finish_folder_pick(response);
            assert_eq!(app.case, "old-case");
            assert_eq!(app.detail, "saved diagnostics");
            assert_eq!(app.status, "saved status");
            assert!(app.mesh.is_some());
        }
    }
    #[test]
    fn pending_picker_prevents_overlap_and_operations_and_releases_on_disconnect() {
        let mut app = case_with_evidence();
        app.pending_blank = true;
        let (sender, receiver) = std::sync::mpsc::channel();
        app.folder_pick = Some(receiver);
        assert!(!app.case_editable());
        app.browse_case(&egui::Context::default());
        app.start(Command::Check);
        assert!(app.job.is_none());
        sender.send(Ok(Some("picked-case".into()))).unwrap();
        app.poll_folder_pick();
        assert_eq!(app.pending_location, "picked-case");
        assert_eq!(app.case, "old-case", "nothing changes until Start");
        assert!(app.case_editable());
        let (sender, receiver) = std::sync::mpsc::channel();
        app.folder_pick = Some(receiver);
        drop(sender);
        app.poll_folder_pick();
        assert!(app.case_editable());
        assert!(app.status.contains("disconnected"), "{}", app.status);
    }
    #[test]
    fn picker_does_not_hold_close_or_overwrite_recovery() {
        let mut app = case_with_evidence();
        let (_sender, receiver) = std::sync::mpsc::channel();
        app.folder_pick = Some(receiver);
        app.closing = true;
        let commands = close_frame(&mut app, &kit::test_support::context(), None, false);
        assert!(commands.contains(&egui::ViewportCommand::Close));
        app.finish_folder_pick(Ok(Some("late-case".into())));
        assert_eq!(app.case, "old-case");
        app.closing = false;
        app.recovery = Some("preserve lock".into());
        assert!(!app.case_editable());
        app.finish_folder_pick(Ok(Some("late-case".into())));
        assert_eq!(app.case, "old-case");
        assert_eq!(app.detail, "saved diagnostics");
    }
    #[cfg(unix)]
    #[test]
    fn non_utf8_folder_is_rejected_without_lossy_path_change() {
        use std::os::unix::ffi::OsStringExt;
        let mut app = case_with_evidence();
        app.pending_blank = true;
        app.finish_folder_pick(Ok(Some(std::ffi::OsString::from_vec(vec![0xff]).into())));
        assert_eq!(app.case, "old-case");
        assert!(app.pending_location.is_empty());
        assert_eq!(app.detail, "saved diagnostics");
        assert!(app.status.contains("UTF-8"));
    }
    #[test]
    fn actual_workspace_frames_and_navigation() {
        let ctx = kit::test_support::context();
        solidcraft_look::install(&ctx);
        let mut app = Workspace::default();
        let mut textures = std::collections::HashMap::new();
        for size in [vec2(1280.0, 800.0), vec2(900.0, 600.0)] {
            let bounds = Rect::from_min_size(egui::Pos2::ZERO, size);
            for stage in 0..STAGES.len() + 1 {
                app.home_page = stage == 0;
                app.stage = stage.saturating_sub(1);
                for _ in 0..3 {
                    let mut output = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(bounds),
                            ..Default::default()
                        },
                        |ui| app.render(ui),
                    );
                    kit::test_support::textures_update(&mut textures, &output.textures_delta);
                    output.textures_delta.clear();
                    assert!(!output.shapes.is_empty());
                    assert!(output.shapes.iter().all(|s| s.clip_rect.is_finite()));
                    if stage <= 1 {
                        if let Ok(path) = std::env::var("FLUIDCRAFT_GUI_SCREENSHOT") {
                            kit::test_support::raster(
                                &ctx,
                                output.shapes,
                                output.pixels_per_point,
                                bounds,
                                &textures,
                            )
                            .save(format!("{path}-{}-{stage}.png", size.x))
                            .unwrap();
                        }
                    }
                }
            }
        }
    }
    fn click(app: &mut Workspace, ctx: &egui::Context, bounds: Rect, at: egui::Pos2) {
        for pressed in [true, false] {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events: vec![
                        egui::Event::PointerMoved(at),
                        egui::Event::PointerButton {
                            pos: at,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    ..Default::default()
                },
                |ui| app.render(ui),
            );
            output.textures_delta.clear();
        }
    }
    fn settle(app: &mut Workspace, ctx: &egui::Context, bounds: Rect) -> egui::FullOutput {
        let mut last = None;
        for _ in 0..3 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    ..Default::default()
                },
                |ui| app.render(ui),
            );
            output.textures_delta.clear();
            last = Some(output);
        }
        last.unwrap()
    }
    #[test]
    fn home_icon_is_named_visible_and_clickable_at_supported_sizes() {
        for size in [vec2(1280.0, 800.0), vec2(900.0, 600.0)] {
            let ctx = kit::test_support::context();
            ctx.enable_accesskit();
            solidcraft_look::install(&ctx);
            let bounds = Rect::from_min_size(egui::Pos2::ZERO, size);
            let mut app = Workspace::default();
            for route in [
                Route::Home,
                Route::New,
                Route::Templates,
                Route::Setup(0),
                Route::Setup(5),
            ] {
                app.navigate(route);
                let output = settle(&mut app, &ctx, bounds);
                let tree = output.platform_output.accesskit_update.unwrap();
                let home = app.menu_bar.home.unwrap();
                let rect = ctx.read_response(home).unwrap().rect;
                assert!(
                    bounds.contains_rect(rect),
                    "Home off-screen at {size:?} on {route:?}"
                );
                // Exactly the house icon: named "Home", a button, at the menu bar.
                let (_, node) = tree
                    .nodes
                    .iter()
                    .find(|(id, _)| *id == home.accesskit_id())
                    .expect("Home publishes a node");
                assert_eq!(node.label(), Some("Home"));
                assert_eq!(node.role(), egui::accesskit::Role::Button);
                assert!(rect.top() < 40.0, "Home sits in the menu bar row");
                click(&mut app, &ctx, bounds, rect.center());
                assert_eq!(
                    app.route(),
                    Route::Home,
                    "Home must respond at {size:?} from {route:?}"
                );
            }
        }
    }
    #[test]
    fn no_global_back_and_back_link_only_on_new_and_templates() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let bounds = Rect::from_min_size(egui::Pos2::ZERO, vec2(1280.0, 800.0));
        for route in [
            Route::Home,
            Route::New,
            Route::Templates,
            Route::Setup(0),
            Route::Setup(3),
        ] {
            let mut app = Workspace::default();
            app.navigate(route);
            let tree = settle(&mut app, &ctx, bounds)
                .platform_output
                .accesskit_update
                .unwrap();
            let labels: Vec<_> = tree.nodes.iter().filter_map(|(_, n)| n.label()).collect();
            assert!(
                !labels.iter().any(|l| l.contains("← Back") || *l == "Back"),
                "{route:?}: {labels:?}"
            );
            let link = tree
                .nodes
                .iter()
                .find(|(_, n)| n.label() == Some("Back to Home"));
            assert_eq!(
                link.is_some(),
                matches!(route, Route::New | Route::Templates),
                "{route:?}"
            );
            if let Some((_, node)) = link {
                assert_eq!(node.role(), egui::accesskit::Role::Link);
            }
        }
        // Alt+Left is no longer a shortcut: it leaves the route alone.
        let mut app = Workspace::default();
        app.navigate(Route::New);
        app.navigate(Route::Setup(2));
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events: vec![egui::Event::Key {
                    key: egui::Key::ArrowLeft,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::ALT,
                }],
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        output.textures_delta.clear();
        assert_eq!(app.route(), Route::Setup(2));
    }
    #[test]
    fn fit_resets_camera_not_case() {
        let mut app = Workspace {
            case: "example".into(),
            zoom: 5.0,
            pan: vec2(12.0, 3.0),
            ..Default::default()
        };
        app.fit();
        assert_eq!(app.case, "example");
        assert_eq!(app.zoom, 1.0);
        assert_eq!(app.pan, egui::Vec2::ZERO);
    }
    #[test]
    fn home_and_new_preserve_setup_and_camera_until_confirmation() {
        let mut app = case_with_evidence();
        app.geometry = "part.step".into();
        app.zoom = 4.0;
        let ctx = egui::Context::default();
        app.choose_home(HomeAction::New, &ctx);
        app.choose_home(HomeAction::Box, &ctx);
        app.pending_location = "next-case".into();
        assert_eq!(app.case, "old-case");
        assert_eq!(app.geometry, "part.step");
        assert_eq!(app.zoom, 4.0);
        assert!(app.mesh.is_some());
        app.pending_box = false;
        app.navigate(Route::Home);
        assert_eq!(app.route(), Route::Home);
        assert_eq!(app.zoom, 4.0);
    }
    #[test]
    fn creation_completion_remembers_only_success_once() {
        let ctx = egui::Context::default();
        let mut app = Workspace::default();
        for result in [
            Err(JobFailure::Cancelled),
            Err(JobFailure::Operation("failed".into())),
            Ok(()),
            Ok(()),
        ] {
            let success = result.is_ok();
            app.creating_case = Some("created-case".into());
            app.lifecycle(&ctx, Some(result));
            assert_eq!(app.recent.len(), usize::from(success));
            assert!(app.creating_case.is_none());
        }
        for i in 0..20 {
            app.remember_case(format!("case-{i}"));
        }
        assert_eq!(app.recent.len(), 12);
        app.remember_case("case-19".into());
        assert_eq!(app.recent.len(), 12);
        assert_eq!(app.recent[0], "case-19");
    }

    #[test]
    fn both_picker_cancellations_are_neutral() {
        for proposing in [false, true] {
            let mut app = case_with_evidence();
            app.pending_box = proposing;
            let route = app.route();
            app.finish_folder_pick(Ok(None));
            assert_eq!(app.status, "saved status");
            assert_eq!(app.route(), route);
            assert_eq!(app.case, "old-case");
            assert!(app.pending_location.is_empty());
        }
    }

    #[test]
    fn dialog_picker_cancel_and_selection_are_non_destructive() {
        let mut app = case_with_evidence();
        app.pending_blank = true;
        app.finish_folder_pick(Ok(None));
        assert!(app.pending_location.is_empty());
        app.finish_folder_pick(Ok(Some("new-case".into())));
        assert_eq!(app.pending_location, "new-case");
        assert_eq!(app.case, "old-case");
        assert!(app.mesh.is_some());
        app.cancel_selection();
        assert_eq!(app.case, "old-case");
        assert!(app.pending_location.is_empty());
    }
    #[test]
    fn missing_recent_is_non_destructive() {
        let mut app = case_with_evidence();
        app.recent.push("missing-fixture-directory".into());
        app.choose_home(HomeAction::Recent(0), &egui::Context::default());
        assert_eq!(app.case, "old-case");
        assert!(app.mesh.is_some());
    }
    pub(super) fn close_frame(
        app: &mut Workspace,
        ctx: &egui::Context,
        outcome: Option<Result<(), JobFailure>>,
        close: bool,
    ) -> Vec<egui::ViewportCommand> {
        let mut input = egui::RawInput::default();
        if close {
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .events
                .push(egui::ViewportEvent::Close);
        }
        let mut outcome = outcome;
        let mut output = ctx.run_ui(input, |ui| {
            app.lifecycle(ui.ctx(), outcome.take());
        });
        output.textures_delta.clear();
        output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .clone()
    }
    #[test]
    fn uncertain_cleanup_blocks_automatic_close_until_later_explicit_close() {
        let ctx = kit::test_support::context();
        let mut app = Workspace {
            closing: true,
            ..Default::default()
        };
        let commands = close_frame(
            &mut app,
            &ctx,
            Some(Err(JobFailure::CleanupIncomplete("fixture".into()))),
            true,
        );
        assert!(commands.contains(&egui::ViewportCommand::CancelClose));
        assert!(!commands.contains(&egui::ViewportCommand::Close));
        assert!(!app.closing);
        assert!(app
            .recovery
            .as_ref()
            .unwrap()
            .contains("Preserve the case lock"));
        let commands = close_frame(&mut app, &ctx, None, false);
        assert!(!commands.contains(&egui::ViewportCommand::Close));
        let commands = close_frame(&mut app, &ctx, None, true);
        assert!(!commands.contains(&egui::ViewportCommand::CancelClose));
        assert!(app.recovery.is_some());
        app.start(Command::Check);
        assert!(app.job.is_none(), "recovery must not launch more processes");
    }
    #[test]
    fn confirmed_cancellation_allows_pending_close() {
        let ctx = kit::test_support::context();
        let mut app = Workspace {
            closing: true,
            ..Default::default()
        };
        let commands = close_frame(&mut app, &ctx, Some(Err(JobFailure::Cancelled)), false);
        assert!(commands.contains(&egui::ViewportCommand::Close));
        assert!(app.recovery.is_none());
    }
}
