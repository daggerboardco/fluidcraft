#[path = "gui/accessibility.rs"]
mod accessibility;
#[path = "gui/animation.rs"]
mod animation;
#[path = "gui/boundary_conditions.rs"]
mod boundary_conditions;
#[path = "gui/commands.rs"]
mod commands;
#[path = "gui/documents.rs"]
mod documents;
#[path = "gui/domain_editor.rs"]
mod domain_editor;
#[path = "gui/drag_handle.rs"]
mod drag_handle;
#[path = "gui/examples.rs"]
mod examples;
#[path = "gui/face_picking.rs"]
mod face_picking;
#[path = "gui/fields.rs"]
mod fields;
#[path = "gui/file_chooser.rs"]
mod file_chooser;
#[path = "gui/geometry_dialogs.rs"]
mod geometry_dialogs;
#[path = "gui/geometry_import.rs"]
mod geometry_import;
#[path = "gui/geometry_tree.rs"]
mod geometry_tree;
#[path = "gui/home.rs"]
mod home;
#[path = "gui/icons.rs"]
mod icons;
#[path = "gui/initial_conditions.rs"]
mod initial_conditions;
#[path = "gui/log_tab.rs"]
mod log_tab;
#[path = "gui/material_dialogs.rs"]
mod material_dialogs;
#[path = "gui/material_editor.rs"]
mod material_editor;
#[path = "gui/menu_bar.rs"]
mod menu_bar;
#[path = "gui/mesh_sizes.rs"]
mod mesh_sizes;
#[cfg(all(test, feature = "gui-tests"))]
#[path = "gui/model_view_tests.rs"]
mod model_view_tests;
// The machine's OpenFOAM lock, shared with the integration tests.
#[cfg(all(test, feature = "gui-tests"))]
#[path = "../../tests/common/openfoam_lock.rs"]
#[allow(dead_code)]
mod openfoam_lock;
#[path = "gui/output_bar.rs"]
mod output_bar;
#[path = "gui/physics.rs"]
mod physics;
#[path = "gui/preferences.rs"]
mod preferences;
#[path = "gui/recovery_folder.rs"]
mod recovery_folder;
#[path = "gui/ribbon.rs"]
mod ribbon;
#[cfg(all(test, feature = "gui-tests"))]
#[path = "gui/screenshot_scenes.rs"]
mod screenshot_scenes;
#[cfg(test)]
#[path = "gui/setup_writes_tests.rs"]
mod setup_writes_tests;
#[path = "gui/simulations.rs"]
mod simulations;
#[path = "gui/solve_dialog.rs"]
mod solve_dialog;
#[path = "gui/solve_settings.rs"]
mod solve_settings;
#[path = "gui/solver_setup.rs"]
mod solver_setup;
#[path = "gui/spin.rs"]
mod spin;
#[cfg(all(test, feature = "gui-tests"))]
#[path = "gui/spin_tests.rs"]
mod spin_tests;
#[path = "gui/spnav.rs"]
mod spnav;
#[path = "gui/spnav_wizard.rs"]
mod spnav_wizard;
#[cfg(all(test, feature = "gui-tests"))]
#[path = "gui/stage_layout_tests.rs"]
mod stage_layout_tests;
#[path = "gui/stages.rs"]
mod stages;
#[path = "gui/start_summary.rs"]
mod start_summary;
#[path = "gui/study_tree.rs"]
mod study_tree;
#[cfg(all(test, feature = "gui-tests"))]
#[path = "gui/template_tests.rs"]
mod template_tests;
#[cfg(test)]
#[path = "../test_dirs.rs"]
mod test_dirs;
#[cfg(all(test, feature = "gui-tests"))]
#[path = "../test_scripts.rs"]
mod test_scripts;
#[path = "gui/text.rs"]
mod text;
#[cfg(all(test, feature = "gui-tests"))]
#[path = "gui/text_tests.rs"]
mod text_tests;
/// The status once a study is closed, and until something else is said.
const NO_STUDY_STATUS: &str = "Choose geometry or a template to begin";
/// The converter a test's Workspace names by default: none is there, as on
/// CI, whatever this machine has installed.
#[cfg(test)]
const NO_CONVERTER: &str = "/nonexistent/solidcraft-cli";
#[path = "gui/toolbar.rs"]
mod toolbar;
#[path = "gui/unit_fields.rs"]
mod unit_fields;
#[path = "gui/update_check.rs"]
mod update_check;
#[path = "gui/user_guide.rs"]
mod user_guide;
#[path = "gui/vector_settings.rs"]
mod vector_settings;
#[path = "gui/video_export.rs"]
mod video_export;
#[path = "gui/video_mp4.rs"]
mod video_mp4;
#[cfg(all(test, feature = "gui-tests"))]
#[path = "gui/view_focus_tests.rs"]
mod view_focus_tests;
#[path = "gui/volume_panel.rs"]
mod volume_panel;
#[path = "gui/volume_view.rs"]
mod volume_view;
use eframe::egui::{self, pos2, vec2, Color32, Rect, Sense};
use fluidcraft::{
    cli::Command,
    workspace::{Job, JobFailure},
};
use solidcraft_theme::Tokens;
use solidcraft_ui_kit as kit;
/// The task-pane panels in study order (#100), each opened from its branch
/// of the Design study tree (#146).
const STAGES: [&str; 6] = [
    "Geometry",
    "Materials",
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
/// What the 3D view shows (and says) while the study has no geometry and
/// no flow box to draw (#132).
const NO_GEOMETRY_HINT: &str =
    "No geometry yet. Import geometry from the Ribbon or by right-clicking Geometry.";
/// What the 3D view shows (and says) while the imported model is read.
const MODEL_LOADING: &str = "Loading the model…";
/// Why the case is not created while an outlet or an initial condition has
/// a pressure but the Scenario has no fluid: 0/p takes the pressure divided
/// by its density.
const NO_FLUID_FOR_PRESSURE: &str =
    "Materials: assign a fluid. Pressures and mass flow rates are written to the case with the fluid's density.";
/// What the 3D view shows (and says) when the imported model has no
/// current preview, for example after its scale changed.
const MODEL_NOT_PREVIEWED: &str =
    "The model is not previewed: right-click Geometry and choose Preview geometry.";
/// What the 3D view shows (and says) when the model's body is hidden.
const MODEL_HIDDEN: &str = "The model is hidden: show it from Geometry in the Design study tree.";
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

/// The compass's own corner of a 3D view: the circles the kit draws, the
/// compass and its Home chip at its top left (centre and radius, with a
/// 3-point margin). The External volume is framed clear of them, and its
/// labels placed clear of them (#169).
fn compass_circles(view: Rect) -> [(egui::Pos2, f32); 2] {
    let centre = compass_centre(view);
    [
        (centre, COMPASS_RADIUS + 3.0),
        (centre - vec2(37.0, 37.0), 12.0 + 3.0),
    ]
}

/// How far `at` is from the compass's corner of `view` (negative inside).
fn compass_distance(view: Rect, at: egui::Pos2) -> f32 {
    (compass_circles(view).into_iter())
        .map(|(centre, radius)| centre.distance(at) - radius)
        .fold(f32::INFINITY, f32::min)
}

/// Whether `rect` is clear of the compass's corner of `view`.
fn clear_of_compass(view: Rect, rect: Rect) -> bool {
    (compass_circles(view).into_iter())
        .all(|(centre, radius)| rect.clamp(centre).distance(centre) > radius)
}

/// The Setup branches' side panel's widest in a window `width` points wide
/// (it starts at 290, or this when narrower): 225 below 1000,
/// which its fields fit and which leaves the 3D view room for the External
/// volume clear of the compass at 900×600, also after the window shrinks
/// (#169); unlimited above.
fn task_pane_max(width: f32) -> f32 {
    if width < 1000.0 {
        225.0
    } else {
        f32::INFINITY
    }
}

/// A camera's axes for its yaw, pitch and roll: the one place they are made,
/// so the drawing, the picking, the handles and the compass agree. Roll
/// turns the picture clockwise on screen (#258).
fn view_axes((yaw, pitch, roll): (f64, f64, f64)) -> kit::view_compass::ViewAxes {
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    let (sr, cr) = roll.sin_cos();
    let right = [cy, -sy, 0.0];
    let up = [sy * sp, cy * sp, cp];
    kit::view_compass::ViewAxes {
        right: std::array::from_fn(|i| cr * right[i] + sr * up[i]),
        up: std::array::from_fn(|i| cr * up[i] - sr * right[i]),
        back: [-sy * cp, -cy * cp, sp],
    }
}

/// Orbits a camera by a turn given on screen, in radians to the right and
/// down, as a drag gives it. It is taken back through the camera's roll
/// first, so a rolled view still follows the pointer, the arrow keys and
/// the 3D mouse the way they move on screen (#258).
fn orbit_on_screen((yaw, pitch): (&mut f64, &mut f64), roll: f64, right: f64, down: f64) {
    let (sr, cr) = roll.sin_cos();
    *yaw += right * cr + down * sr;
    let tilt = down * cr - right * sr;
    // Turning alone leaves a view from straight above as it is, also when
    // the roll's sine is only nearly zero (upside down).
    if tilt.abs() > 1e-12 {
        *pitch = (*pitch + tilt).clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }
}

/// How far a view tilts up or down, in radians: short of straight above or
/// below.
const PITCH_LIMIT: f64 = 1.55;

/// The one Home orientation every 3D view shares (#240): the Geometry
/// view's, level, with fit zoom and zero pan. Home — the compass's fit
/// chip, the Home key and View → Fit view — puts every 3D view here
/// whatever plane is selected; facing the selected plane is the separate
/// "Look at plane" action on Results.
const HOME_YAW: f64 = 0.65;
const HOME_PITCH: f64 = 0.45;

/// A drag on the compass orbits a camera (#131), as the right-drag does;
/// with Shift it snaps to the nearest axis view. A press that does not
/// move stays a click: the compass snaps to a tip or fits on Home.
/// `free` keeps the unsnapped orientation while Shift is held. An axis view
/// has no roll.
/// Returns whether the drag is turning the view this frame.
fn compass_orbit(
    ui: &egui::Ui,
    response: &egui::Response,
    centre: egui::Pos2,
    drag: &mut kit::view_compass::Drag,
    free: &mut Option<(f64, f64, f64)>,
    (yaw, pitch, roll): (&mut f64, &mut f64, &mut f64),
) -> bool {
    let may_start = ui.is_enabled() && response.hovered();
    let orbit = kit::view_compass::orbit(ui, drag, may_start, |p| {
        p.distance(centre) <= COMPASS_RADIUS
    });
    if orbit.grabbed || orbit.released {
        *free = None;
    }
    if let Some(step) = orbit.step {
        let (mut y, mut p, r) = free.unwrap_or((*yaw, *pitch, *roll));
        orbit_on_screen((&mut y, &mut p), r, step.dx * 0.01, step.dy * 0.01);
        let turned = (y, p, r);
        (*yaw, *pitch, *roll) = if step.snap {
            *free = Some(turned);
            let (y, p) = snapped_orientation((y, p));
            (y, p, 0.0)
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

/// The colour of the inline settings, tick and needs line in each Design
/// study tree row: the theme's faint text, made readable on the panel.
fn tree_text_color(visuals: &egui::Visuals) -> Color32 {
    readable(
        visuals.weak_text_color(),
        visuals.text_color(),
        visuals.panel_fill,
    )
}

/// That colour on the selected row, which is drawn on the accent's tint:
/// the faint text, moved toward the accent's ink (the selected name's
/// colour) as far as that tint needs.
fn selected_tree_text_color(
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

fn main() -> eframe::Result {
    // #177: the message catalogs install once per process and the first list wins, so
    // Fluidcraft's go in before anything reads a message — not from the Preferences window.
    text::install();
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
    // Restart now (Help → Check for updates…) leaves the new AppImage here;
    // it starts only once the window has really closed.
    let relaunch = std::sync::Arc::new(std::sync::Mutex::new(None));
    let shared = relaunch.clone();
    let result = eframe::run_native(
        "Fluidcraft",
        options,
        Box::new(move |cc| {
            icons::install(&cc.egui_ctx);
            solidcraft_theme::apply(&cc.egui_ctx);
            let mut app = Workspace::with_preferences(
                prefs,
                store,
                notice,
                file_chooser::Chooser::Native(rfd::AsyncFileDialog::new().set_parent(cc)),
            );
            (app.prefs_dialog.cards, app.prefs_dialog.active_card) = preferences::cards(cc);
            app.update_check.relaunch = shared;
            // First start: offer Set up solver when no supported OpenFOAM
            // is found, or ask before upgrading an older pinned pack.
            app.look_for_solver_at_start();
            app.delete_old_recovery_snapshots();
            Ok(Box::new(app))
        }),
    );
    let image = relaunch.lock().ok().and_then(|mut image| image.take());
    if let (Ok(()), Some(image)) = (&result, image) {
        let error = fluidcraft::update::relaunch(&image);
        eprintln!(
            "Fluidcraft couldn't start the updated copy at {}: {error}. Start it again from the menu.",
            image.display()
        );
    }
    result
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
        .spawn(fluidcraft::run_log::inherit(move || {
            let found = fluidcraft::reports::clear_stale_lock(&path);
            if let Ok(mut checking) = CHECKING.lock() {
                checking.remove(&key);
            }
            let _ = sender.send(found);
        }));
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
    /// A built-in template, by its place in `fluidcraft::template::built_in`.
    Template(usize),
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
    // Help → Check for updates… (docs/adr/0021).
    update_check: update_check::UpdateCheck,
    // Set up solver (docs/adr/0018).
    solver_setup: solver_setup::SolverSetup,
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
    // A start proposal awaiting the New case dialog: a built-in template
    // (its place in `fluidcraft::template::built_in`) or a new case, and the
    // optional model, the study's name and the location typed or picked
    // there. The Study folder is `location/name`.
    pending_template: Option<usize>,
    pending_blank: bool,
    pending_model: String,
    /// A model and a sentence said again after what its first preview
    /// reads (#173): where a new study's Unit system came from, or that an
    /// imported model's size changed.
    after_preview: Option<(String, String)>,
    pending_name: String,
    pending_location: String,
    // The last check of the New case dialog's model, name and location
    // (they touch the disk), redone when one changes or Start is pressed.
    pending_problem: std::cell::RefCell<Option<(home::PendingKey, Option<&'static str>)>>,
    // The New case dialog's flow type: Internal (true) or External flow.
    pending_internal: bool,
    // The Design study tree: folds, a panel-less selection, rows as drawn.
    study_tree: study_tree::State,
    // The Ribbon's tab.
    ribbon: ribbon::State,
    // The slice rows nested under Results: rect, slice id and name.
    slice_rows: Vec<(Rect, u32, String)>,
    // The geometry pieces under Geometry: hidden set, selection, rows.
    geometry_tree: geometry_tree::GeometryTree,
    /// Undo and Redo of setup commands (docs/adr/0015).
    history: commands::History,
    reading_preview: bool,
    /// The preview being read puts back a kept preview (#41).
    restoring_preview: bool,
    /// The model of a study just opened, until it is first read: the view
    /// saved with the study then stays, instead of fitting the model (#258).
    opened_view_of: Option<String>,
    preview_file: Option<std::path::PathBuf>,
    preview_read: Option<std::sync::mpsc::Receiver<Result<home::ReadSurface, String>>>,
    // Named boundary regions of the previewed geometry; empty when it has none.
    regions: Option<Vec<String>>,
    // The faces of a previewed STEP model; each is named a boundary region.
    step_faces: Option<home::StepFaces>,
    // The current STEP model's face-tagged preview, kept in the document so
    // a reopened study lists its faces with no tool run (#147).
    preview_store: Option<home::StoredPreview>,
    // A stored preview read from an opened document, waiting to be shown.
    opened_preview: Option<home::StoredPreview>,
    // The model file the stored preview belongs to and the SHA-256 of the
    // bytes read from it: a preview is kept only while its record names
    // this source and the model is still this file (#147).
    source_digest: Option<(String, String)>,
    // The Import geometry or Model unit dialog, while open (#147).
    unit_dialog: Option<geometry_dialogs::UnitDialog>,
    // External volume… or the geometry review, while open.
    geometry_dialog: Option<geometry_dialogs::OpenDialog>,
    // One region name per STEP face, saved with the setup.
    face_names: Vec<String>,
    // Area and centre of each named face, saved with the names: names apply
    // to a model only when its faces still match.
    face_fingerprints: Vec<fluidcraft::step_faces::FaceFingerprint>,
    // Each body's faces' fingerprints (#165), saved with the body names: a
    // re-read keeps a body's name only when its faces still match.
    body_fingerprints: Vec<Vec<fluidcraft::step_faces::FaceFingerprint>>,
    // Custom region names in the order they were first used: the order of
    // their colours.
    face_name_choices: Vec<String>,
    // Faces picked in the 3D view on Boundary conditions or ticked in the
    // Boundary condition dialog.
    face_selection: fluidcraft::step_faces::FaceSelection,
    // The face under the pointer in the 3D view, highlighted.
    face_hover: Option<usize>,
    // The faces as last drawn, for picking and redrawing.
    face_cache: Option<face_picking::FaceCache>,
    /// The External volume's faces as drawn on Boundary conditions (#184),
    /// the face under the pointer, and the faces kept for the box drawn.
    volume_cache: Option<face_picking::FaceCache>,
    volume_hover: Option<fluidcraft::domain::Face>,
    /// A face handle of the External volume being dragged (#169).
    volume_drag: Option<volume_view::VolumeDrag>,
    /// A document was loaded and its External volume may still be the box
    /// its case generated, or its mesher seed point be outside it or inside
    /// the model: settled once the model's size is known, until the first
    /// command (`settle_legacy_box`, #169, #198).
    legacy_box_pending: bool,
    /// The 3D view takes focus again next frame: a click on it selected the
    /// External volume, whose settings pane changes the view's layout.
    refocus_view: bool,
    /// Where the legend and the hint line were last drawn over the
    /// External volume: the box is framed clear of them.
    volume_overlays: (Rect, Rect),
    volume_faces: Option<(
        fluidcraft::meshing::BoundingBox,
        std::sync::Arc<Vec<fluidcraft::step_faces::FaceGroup>>,
    )>,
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
    // Tests: the time the status pacer sees, so they pace without sleeping.
    #[cfg(test)]
    status_clock: Option<std::time::Instant>,
    // The geometry and scale whose last preview failed: F7 does not preview
    // it again on its own.
    preview_failed: Option<(String, u32)>,
    // Whether the running operation is a solve, for its completion hint.
    solving: bool,
    // Drop the job before the snapshot it may still be converting.
    job: Option<Job>,
    documents: documents::Documents,
    /// Where recovery snapshots are kept. After `documents`, whose writer
    /// ends first when the workspace goes.
    recovery_folder: recovery_folder::RecoveryFolder,
    simulations: simulations::Simulations,
    preview_reader: Option<home::PreviewReader>,
    preview_source: Option<home::PreviewSource>,
    preview_mesh: Option<fluidcraft::geometry::StlMesh>,
    /// The hidden set's bodies are numbered by the file's bodies (#39), not
    /// by faces that touch; saved with the view.
    bodies_from_file: bool,
    /// Said after the preview's own text (#39).
    body_note: Option<String>,
    /// An STL model's shell of each preview triangle (#40): each shell is
    /// a Geometry piece. Empty for a STEP model or no preview.
    stl_shells: Vec<usize>,
    // The preview is small enough to draw in the viewport.
    preview_drawn: bool,
    recent: Vec<String>,
    creating_case: Option<String>,
    /// The Output bar: Messages, the Log (#251) and the convergence plot (#32).
    output: output_bar::State,
    stage: usize,
    browser: kit::browser::BrowserState,
    case: String,
    geometry: String,
    /// The STEP converter, when one is named: None finds it as
    /// `locate_solidcraft` does (`$FLUIDCRAFT_SOLIDCRAFT`, then `PATH`).
    /// In tests it is [`NO_CONVERTER`] unless a test names a stand-in
    /// (`fake_converter`), or None to use the one installed (opt-in tests),
    /// so no test depends on the machine's converter by accident.
    converter: Option<std::path::PathBuf>,
    /// Counts imports of a model, so a command can tell a model imported
    /// since, even the same file again, from the one it resized.
    geometry_imports: u64,
    /// The import (see `geometry_imports`) whose first preview has yet to
    /// settle what it changes in the setup (`settle_import_setup`).
    unsettled_import: Option<u64>,
    scale: f32,
    /// The study's Unit system (#148): changed only by Change length units,
    /// from Preferences → Units (#172). Length only (#315).
    unit_system: fluidcraft::units::UnitSystem,
    /// The study's temperature unit (#315): what the temperature rows and
    /// the inch Btu-versus-Watt rows default to, chosen apart from the
    /// length. Changed only by Change temperature units.
    temperature: fluidcraft::units::TemperatureUnit,
    /// Each value field's own unit, by field key; changed only by Change unit.
    field_units: std::collections::BTreeMap<String, fluidcraft::units::Unit>,
    layers: bool,
    /// The Scenario's materials: its Environment, each body's material and
    /// the study's Local copies (#149). Changed only by Edit material and
    /// Edit scenario environment.
    materials: fluidcraft::material_library::StudyMaterials,
    /// The Edit material dialog, while it is open.
    material_dialog: Option<material_dialogs::MaterialDialog>,
    /// The Edit scenario environment dialog, while it is open.
    environment_dialog: Option<material_dialogs::EnvironmentDialog>,
    /// Each fluid body's starting velocity and pressure (#151), off the
    /// defaults only. Changed only by Edit initial condition.
    initial_conditions: initial_conditions::Conditions,
    /// The Initial condition dialog, while it is open.
    initial_dialog: Option<initial_conditions::InitialDialog>,
    /// The Scenario's Solve settings (#157), as the document saved them.
    solve_settings: solve_settings::SavedSolveSettings,
    /// The Solve dialog, while it is open (#183).
    solve_dialog: Option<solve_dialog::SolveDialog>,
    /// My Materials (#114), the user's library, and where it is written.
    my_materials: fluidcraft::my_materials::MyMaterials,
    my_store: material_editor::MyStore,
    /// The Material Editor, while it is open over Edit material.
    material_editor: Option<material_editor::MaterialEditor>,
    /// The Boundary condition dialog, while open (#150).
    boundary_dialog: Option<boundary_conditions::BoundaryDialog>,
    /// The External volume face whose row was selected last (#182), for
    /// Boundary condition… on the branch and the Ribbon.
    selected_face: Option<fluidcraft::domain::Face>,
    /// The Mesh sizes dialog, while open (#29).
    mesh_dialog: Option<mesh_sizes::MeshDialog>,
    ranks: usize,
    /// Whether the rank count is one the user edited (#296): the automatic
    /// default follows the case's domain size, an edited count stays fixed.
    ranks_chosen: bool,
    status: String,
    detail: String,
    mesh: Option<fluidcraft::geometry::StlMesh>,
    /// The model and scale (in bits) current when the generated surface was
    /// loaded, not what it was generated from: a case does not record its
    /// creation inputs (its `fluidcraft-domain.json` holds the setup only),
    /// so a surface generated from another model or scale and loaded now
    /// counts as current.
    mesh_for: Option<(String, u32)>,
    visible: bool,
    yaw: f64,
    pitch: f64,
    /// How far the view is turned clockwise on screen, in radians (#258).
    roll: f64,
    zoom: f32,
    pan: egui::Vec2,
    /// A drag on the compass, between frames (#131).
    compass_drag: kit::view_compass::Drag,
    /// The unsnapped orientation while a compass drag holds Shift.
    compass_free: Option<(f64, f64, f64)>,
    /// Whether the 3D view's focus came from the pointer: no focus ring then.
    view_focus: accessibility::ViewFocus,
    /// The 3D mouse (#210): its listener while Preferences → 3D mouse is
    /// on; None turns it off.
    spnav: Option<spnav::Listener>,
    /// The 3D mouse's calibration filter (#227): dead zones, rest offsets
    /// and settle filtering on the device's saved profile, if it has one.
    spnav_calibrator: spnav::Calibrator,
    /// The 3D mouse calibration in progress (#228): the guided wizard from
    /// Preferences → 3D mouse, opened over the preferences window while it
    /// records the device.
    spnav_wizard: Option<spnav_wizard::Session>,
    /// Whether the 3D mouse's modifier button is held right now (#229):
    /// while held, the motion mapping swaps (or Fit ran on press, as the
    /// setting says).
    spnav_modifier_held: bool,
    closing: bool,
    recovery: Option<String>,
    /// The platform's file and folder choosers, parented to the app's
    /// window; tests answer them (#171).
    files: file_chooser::Chooser,
    folder_pick: Option<std::sync::mpsc::Receiver<Result<Option<std::path::PathBuf>, String>>>,
    prefs: preferences::Preferences,
    prefs_store: preferences::Store,
    /// What this window last read or chose about old recovery snapshots
    /// (#261): another window's choice in the file is kept until this one
    /// makes its own.
    recovery_choice: (bool, u64),
    prefs_dialog: preferences::Dialog,
    prefs_scale_pending: bool,
    openfoam: preferences::InstallCache,
    // Stage marks (review, stale mesh and results), the case directory as
    // last looked at, and setting edits on their way to the case files.
    marks: stages::Marks,
    disk: stages::Disk,
    sync: stages::CaseSync,
    operation: Option<Operation>,
    /// #48: Solve started a mesh first; when that mesh finishes, the solve
    /// starts by itself.
    solve_after_mesh: bool,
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
            recovery_folder: Default::default(),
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
            update_check: Default::default(),
            solver_setup: Default::default(),
            toolbar: Default::default(),
            task_focus: None,
            commands_return: None,
            operation_focus: None,
            operation_focus_captured: false,
            operation_hold_released: false,
            cancel_return: None,
            pending_template: None,
            pending_blank: false,
            pending_model: String::new(),
            after_preview: None,
            pending_name: home::DEFAULT_STUDY_NAME.into(),
            pending_location: String::new(),
            pending_problem: Default::default(),
            pending_internal: false,
            study_tree: Default::default(),
            ribbon: Default::default(),
            slice_rows: Vec::new(),
            geometry_tree: Default::default(),
            history: Default::default(),
            reading_preview: true,
            restoring_preview: false,
            opened_view_of: None,
            preview_file: None,
            preview_read: None,
            regions: None,
            step_faces: None,
            preview_store: None,
            opened_preview: None,
            source_digest: None,
            unit_dialog: None,
            geometry_dialog: None,
            face_names: Vec::new(),
            face_fingerprints: Vec::new(),
            body_fingerprints: Vec::new(),
            face_name_choices: Vec::new(),
            face_selection: Default::default(),
            face_hover: None,
            face_cache: None,
            volume_cache: None,
            volume_hover: None,
            volume_drag: None,
            refocus_view: false,
            legacy_box_pending: false,
            volume_overlays: (Rect::NOTHING, Rect::NOTHING),
            volume_faces: None,
            face_menu_at: None,
            face_menu_open: false,
            face_menu_had_focus: false,
            face_menu_focus_first: false,
            geometry_pick: None,
            progress_step: None,
            announcer: Default::default(),
            status_pacer: Default::default(),
            #[cfg(test)]
            status_clock: None,
            preview_failed: None,
            solving: false,
            preview_source: None,
            preview_mesh: None,
            bodies_from_file: false,
            body_note: None,
            stl_shells: Vec::new(),
            preview_drawn: true,
            preview_reader: None,
            recent: Vec::new(),
            creating_case: None,
            output: Default::default(),
            stage: 0,
            browser: Default::default(),
            case: String::new(),
            geometry: String::new(),
            #[cfg(not(test))]
            converter: None,
            #[cfg(test)]
            converter: Some(NO_CONVERTER.into()),
            geometry_imports: 0,
            unsettled_import: None,
            scale: 1.0,
            unit_system: Default::default(),
            temperature: Default::default(),
            field_units: Default::default(),
            layers: false,
            materials: Default::default(),
            material_dialog: None,
            environment_dialog: None,
            initial_conditions: Default::default(),
            initial_dialog: None,
            solve_settings: Default::default(),
            solve_dialog: None,
            my_materials: Default::default(),
            my_store: Default::default(),
            material_editor: None,
            boundary_dialog: None,
            selected_face: None,
            mesh_dialog: None,
            ranks: 1,
            ranks_chosen: false,
            job: None,
            status: NO_STUDY_STATUS.into(),
            detail: String::new(),
            mesh: None,
            mesh_for: None,
            visible: true,
            yaw: HOME_YAW,
            pitch: HOME_PITCH,
            roll: 0.0,
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
            compass_drag: Default::default(),
            compass_free: None,
            view_focus: Default::default(),
            spnav: None,
            spnav_calibrator: spnav::Calibrator::new(None),
            spnav_wizard: None,
            spnav_modifier_held: false,
            closing: false,
            recovery: None,
            // Tests never open a native window: their chooser is cancelled
            // unless a test gives its own answer.
            files: Default::default(),
            folder_pick: None,
            prefs: Default::default(),
            prefs_store: preferences::Store::Memory,
            recovery_choice: preferences::Preferences::default().recovery_choice(),
            prefs_dialog: Default::default(),
            prefs_scale_pending: false,
            openfoam: Default::default(),
            marks: Default::default(),
            disk: Default::default(),
            sync: Default::default(),
            operation: None,
            solve_after_mesh: false,
        }
    }
}
impl Workspace {
    fn with_preferences(
        prefs: preferences::Preferences,
        prefs_store: preferences::Store,
        notice: Option<String>,
        files: file_chooser::Chooser,
    ) -> Self {
        let mut app = Self {
            recent: prefs.recent.clone(),
            ranks: prefs.solver_cores(),
            recovery_choice: prefs.recovery_choice(),
            prefs: prefs.sanitized(),
            prefs_store,
            prefs_scale_pending: true,
            files,
            ..Default::default()
        };
        // Export video's Save window, parented to the app's window (#143).
        app.fields.export.chooser = app.files.clone();
        // Start-up reads no case: a stale lock is cleared when its case is
        // opened, so a slow mount among the recent cases never delays it.
        let my_notice = app.load_my_materials();
        app.status = [notice, my_notice]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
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
        self.pending_template.is_some() || self.pending_blank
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
            Route::Setup(stage) => self.set_stage(stage),
        }
    }
    /// Show `stage`'s panel. Every change of panel goes through here, so a
    /// branch with no panel (the Note, Design, Scenario or Initial
    /// conditions) never stays selected over another panel.
    fn set_stage(&mut self, stage: usize) {
        self.stage = stage;
        self.study_tree.selected = None;
    }
    // Views only: there is no route history. Home, the menu bar, the page-local
    // Back to Home link and the stage controls each name their destination.
    fn navigate(&mut self, route: Route) {
        if !self.navigation_enabled() {
            return;
        }
        if self.route() != route {
            self.apply_route(route);
        }
        if matches!(route, Route::Setup(_)) {
            // A panel's branch is selected in the Design study tree.
            self.study_tree.selected = None;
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
            if let Some(stored) = self.opened_preview.take() {
                self.restore_preview(stored);
            } else if !self.geometry.is_empty() {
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
    pub(crate) fn existing_mesh_summary(&self) -> Option<String> {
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
            "Solved: saved results at time {last}; Solve runs it again"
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
        // A saved-field read disables the results controls until it ends.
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
            self.place_log();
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
        let ask = file_chooser::Ask::new(file_chooser::Kind::Folder)
            .title("Choose where to create the Study folder")
            .directory(self.browse_start());
        let pick = self
            .files
            .ask(ask, "case-folder-picker", ctx, |answer| answer);
        self.folder_pick = Some(pick);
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
            // Kept results from an earlier setup would be resumed from and
            // crash the solver (#202): confirm deleting them first. The
            // confirmation's Delete starts the solve again, which then
            // begins at 0.
            if self.results_stale() {
                match self.stale_solve_prompt() {
                    Ok(Some(prompt)) => {
                        self.announce(&toolbar::stale_prompt_message(&prompt));
                        self.toolbar.stale_prompt = Some(prompt);
                        return;
                    }
                    Ok(None) => {}
                    Err(why) => {
                        // The saved results cannot be seen, so their
                        // staleness cannot be confirmed either: say so and
                        // let nothing start over them (#202).
                        self.status = why;
                        return;
                    }
                }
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
            // A solve that continues a stopped run says from where it
            // continues before it starts (#213). The message replaces the
            // capture notice; the run log keeps it once the job runs.
            let continues = match &command {
                Command::Solve { path, parallel, .. } => {
                    fluidcraft::reports::continue_from_message(path, parallel.resolve(path))
                        .ok()
                        .flatten()
                }
                Command::Parallel { path, ranks, .. } => {
                    fluidcraft::reports::continue_from_message(path, *ranks)
                        .ok()
                        .flatten()
                }
                _ => None,
            };
            if let Err(error) = self.start_capture(documents::CaptureNext::Dispatch(command)) {
                self.status = format!("Cannot freeze document before operation: {error}");
                return;
            }
            if let Some(message) = continues {
                self.announce(&message);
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
        // Preferences → Security: code in the case, and case files outside
        // the case folder, wait for the user to allow them (#118, #119).
        let Some(command) = self.allow_case_for(command) else {
            return;
        };
        self.start_checked(command);
    }
    /// Start an operation whose environment file and case were allowed.
    fn start_checked(&mut self, command: Command) {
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
        // Started outside a frame too (a test, a queued request).
        self.place_log();
        let log = self.output.log.clone();
        if operation.is_some() {
            log.begin_work();
        }
        let started = fluidcraft::run_log::scope_sync(&log, || Job::start_with(command, launch));
        match started {
            Ok(job) => {
                self.solving = solving;
                self.operation = operation;
                self.output_started(operation);
                self.progress_step = None;
                self.announcer = Default::default();
                self.creating_case = creating_case;
                self.job = Some(job);
                self.status = "Running…".into();
                if solving {
                    // A closed box only warns (#150).
                    self.say_solve_warnings();
                }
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
                    // The log has the command itself.
                    self.say_unrecorded(text);
                }
            }
        }
        if let Some(text) = self.announcer.due_over(&self.status, now) {
            self.say_unrecorded(text);
        }
        self.announcer.next_due_over(&self.status)
    }
    /// Geometry stage → Create independent case.
    fn create_command(&self) -> Command {
        Command::New {
            domain: self
                .domain
                .selected()
                .map(|setup| Box::new((&setup).into())),
            internal_flow: None,
            // The External volume's faces when its size is not set (#182);
            // a set size's setup holds them.
            faces: (!self.domain.enabled).then(|| Box::new(self.domain.setup.faces.clone())),
            // The fluid's starting values (#151); a disagreement between
            // fluid bodies blocks creation first.
            initial: self.case_initial().ok().map(Box::new),
            // The Scenario's Solve settings (#157).
            solve_settings: Some(Box::new(self.solve_settings.settings)),
            environment_pressure_pa: Some(self.materials.environment.pressure_pa),
            path: self.case.clone().into(),
            fluid: None,
            fluid_file: None,
            temperature_k: None,
            fluid_overrides: None,
            // The Scenario fluid's Local copy at the Environment; with no
            // fluid assigned yet the case gets the default properties and
            // the fluid is written once it is assigned.
            material: self.scenario_snapshot().map(Box::new),
            overwrite: false,
            geometry: (!self.geometry.trim().is_empty()).then(|| self.geometry.clone().into()),
            scale: self.scale,
            // Internal flow sets its own wall layers.
            layers: self.layers && !self.domain.internal(),
            solidcraft: self.converter.clone(),
        }
    }
    /// The Solve dialog's Solve, on the case's rank count.
    fn solve_command(&self) -> Command {
        Command::Solve {
            path: self.case.clone().into(),
            solver: "foamRun".into(),
            backend: fluidcraft::of::Backend::Cpu,
            parallel: fluidcraft::cli::ParallelSpec::Count(self.ranks),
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
            (&mut self.yaw, &mut self.pitch, &mut self.roll),
        )
    }
    /// Orbits the setup view by a turn on screen; see [`orbit_on_screen`].
    fn orbit(&mut self, right: f64, down: f64) {
        orbit_on_screen((&mut self.yaw, &mut self.pitch), self.roll, right, down);
    }
    /// Home on the surface view: the one orientation every 3D view
    /// shares (#240), with fit zoom and zero pan.
    fn fit(&mut self) {
        self.yaw = HOME_YAW;
        self.pitch = HOME_PITCH;
        self.roll = 0.0;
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
            None,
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
                self.status = format!("Saved execution completed; linear-solver residual check: {} at 1e-5 (the solver's own final residuals, not the results' accuracy)", if run.converged(1e-5) { "PASS" } else { "FAIL" });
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
            .then(|| self.internal_flow_blocker(true))
            .flatten();
        if self.case.trim().is_empty() {
            Some("Start a study with File → New.".into())
        } else if let Some(blocker) = internal {
            Some(blocker.into())
        } else if !self.geometry.is_empty() && !self.preview_ready() {
            Some("Preview the geometry before creating the case.".into())
        } else if !self.domain.valid(self.preview_bounds()) {
            Some("Fix the External volume in Geometry.".into())
        } else if let Some(why) = (!self.domain.internal())
            .then(|| self.domain.setup.faces.validate_values().err())
            .flatten()
        {
            // A face's own value (#182); a missing inflow or pressure blocks
            // only Solve (docs/adr/0010).
            Some(format!("{why} (in Boundary conditions)").into())
        } else if !(self.scale.is_finite() && self.scale > 0.0) {
            Some("This document's geometry scale is invalid.".into())
        } else if self.scenario_snapshot().is_none()
            && self
                .domain
                .outlet_pressures()
                .iter()
                .any(|(_, p)| *p != 0.0)
            || self.scenario_snapshot().is_none() && self.domain.has_mass_flow()
        {
            // 0/p takes the pressure as p/ρ (#171); 0 Pa needs no density.
            Some(NO_FLUID_FOR_PRESSURE.into())
        } else {
            // Fluid bodies that start differently, or an initial pressure
            // without a fluid (#151).
            self.initial_needs().map(Into::into)
        }
    }
    // The selected branch's panel under its heading. Branches are chosen in
    // the Design study tree or on the Ribbon; the study is set by File → New.
    fn editor(&mut self, ui: &mut egui::Ui) {
        let branch = self.selected_branch();
        if branch == study_tree::Branch::Geometry && self.volume_selected() {
            ui.heading(geometry_dialogs::EXTERNAL_VOLUME_TITLE);
            ui.separator();
            self.volume_settings(ui);
            return;
        }
        ui.heading(self.branch_name(branch));
        ui.separator();
        if branch.panel().is_none() {
            self.branch_placeholder(ui, branch);
            if branch == study_tree::Branch::InitialConditions {
                self.initial_conditions_pane(ui);
            }
            return;
        }
        self.geometry_review_ui(ui);
        self.stage_notice(ui);
        match self.stage {
            // No task pane: see `render_panels`.
            GEOMETRY => {}
            PHYSICS => self.physics_stage(ui),
            // No task pane: see `render_panels` (#150).
            BOUNDARY_CONDITIONS => {}
            // No task pane: the Mesh branch's menu and Mesh sizes… (#29).
            MESH => {}
            SOLVE => {
                // The keyboard route to the Solve dialog (#183).
                let button = ui.button(solve_dialog::SOLVE_ITEM);
                if button.clicked() {
                    self.open_solve_dialog(Some(button.id));
                }
                self.ranks_field(ui);
                let ready = std::path::Path::new(&self.case)
                    .join("constant/polyMesh/boundary")
                    .is_file()
                    && std::path::Path::new(&self.case)
                        .join("system/controlDict")
                        .is_file();
                let ranks = match self.ranks {
                    1 => "1 rank".to_owned(),
                    n => format!("{n} ranks"),
                };
                ui.label(format!("foamRun on CPU (OpenFOAM Foundation 14) · {ranks}"));
                ui.label(format!("OpenFOAM: {}", self.openfoam_install().describe()));
                if let Some(ran) = self.last_solve_openfoam() {
                    ui.label(ran);
                }
                if let Some(solved) = self.solved_summary() {
                    accessibility::status(ui, &solved);
                }
                self.start_summary_ui(ui);
                // What Solve needs, as the dialog's Solve lists it. A body with
                // no material is a link that opens Edit material for it.
                let needs = self.solve_needs();
                for need in &needs {
                    if need.material.is_some() {
                        let link = ui.link(&need.text);
                        if link.clicked() {
                            self.follow_need(need, Some(link.id));
                        }
                    } else {
                        ui.label(&need.text);
                    }
                }
                // A fluid's data not reaching the Environment: said, never
                // blocking.
                if let Some(warning) = self.material_warning() {
                    accessibility::status(ui, &warning);
                }
                ui.label(if ready {
                    "A completed run is not verified or validated; mesh quality is not certified."
                } else {
                    "Generate the mesh in Mesh first."
                });
                // #221: no control here starts a run; Solve… above opens
                // the Solve dialog, whose Solve does.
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
    /// The 3D mouse (#210): the listener follows the setting, and every
    /// event that arrived moves the view that is shown — the Results
    /// field view or this view — through the same camera fields the
    /// pointer and keyboard paths write.
    ///
    /// Only while the window is active (#259): spacenavd sends every event
    /// to every program connected to it, so what arrives while another
    /// window is in use is meant for that one. It is dropped, not kept for
    /// later.
    fn drain_spnav(&mut self, ctx: &egui::Context) {
        if !self.prefs.mouse3d_enabled {
            // Dropping the listener stops its thread, and a button held
            // when that happens is no longer held (#229).
            self.spnav = None;
            self.spnav_modifier_held = false;
        } else if self.spnav.is_none() {
            self.spnav = Some(spnav::Listener::start(ctx.clone()));
        }
        let Some(listener) = self.spnav.as_mut() else {
            return;
        };
        // A frame the focus changed in does not say when: a window that is
        // hidden draws no frames, so what came meanwhile may all be here.
        let active = ctx.input(|i| {
            i.focused && !(i.events.iter()).any(|e| matches!(e, egui::Event::WindowFocused(_)))
        });
        listener.set_active(ctx.input(|i| i.focused));
        if !active {
            listener.drain();
            // A release meanwhile is never seen: the button is let go, and
            // the filter and the wizard start from a cap at rest.
            self.spnav_modifier_held = false;
            self.spnav_calibrator.restart();
            if let Some(session) = self.spnav_wizard.as_mut() {
                session.forget_push();
            }
            return;
        }
        // While the calibration wizard is open (#228), the device's RAW
        // readings go to it — a distinct path from the calibrated sample
        // stream below — and the view stays put: the wizard records rest
        // and dead zones on what the device reports, before any calibration.
        // Frames with no new report still tick it: the rest and touch stages
        // are measured in seconds, and a quiet daemon sends nothing.
        if let Some(session) = self.spnav_wizard.as_mut() {
            let modifier_button = self.prefs.mouse3d_modifier_button;
            let mut latest = None;
            for event in listener.drain() {
                match event {
                    spnav::Event::Motion(sample) => latest = Some(sample),
                    spnav::Event::Button { button, down } => {
                        // The modifier button still tracks its held state
                        // while the wizard is open (#228): a press or a
                        // release that happens inside is not lost, so
                        // closing the wizard leaves no stale swap behind
                        // (#229). Fit does not run here — the view stays
                        // put while the wizard records.
                        if button == modifier_button {
                            self.spnav_modifier_held = down;
                        }
                    }
                }
            }
            session.frame(latest);
            ctx.request_repaint();
            return;
        }
        let sensitivity = f64::from(self.prefs.mouse3d_sensitivity) / 100.0;
        // The device's saved calibration, if it has one (#227): samples
        // pass its dead zones, rest offsets and settle filter before the
        // mapping below; without one they pass through as they report.
        self.spnav_calibrator.set(
            self.prefs
                .spnav_calibrations
                .get(spnav::DEVICE_KEY)
                .copied(),
        );
        let modifier = self.prefs.mouse3d_modifier;
        let modifier_button = self.prefs.mouse3d_modifier_button;
        for event in listener.drain() {
            match event {
                spnav::Event::Button { button, down } => {
                    if button != modifier_button {
                        continue;
                    }
                    self.spnav_modifier_held = down;
                    if down && modifier == preferences::Mouse3dModifier::FitOnPress {
                        // Fit on press, as the Home key fits the view that
                        // is shown (#229).
                        if self.stage == RESULTS {
                            self.fields.camera_key(egui::Key::Home, false);
                        } else {
                            self.fit();
                        }
                    }
                }
                spnav::Event::Motion(sample) => {
                    // Calibration runs on the motion samples before the
                    // mapping (#227); button events pass through untouched
                    // for the modifier handling above (#229).
                    let sample = self.spnav_calibrator.feed(sample);
                    // While the modifier button is held, the mapping swaps
                    // (#229): translation orbits and rotation pans. Releasing
                    // it restores the default mapping at once.
                    let swapped = self.spnav_modifier_held
                        && modifier == preferences::Mouse3dModifier::SwapPanOrbit;
                    let motion = if swapped {
                        sample.swapped_motion(sensitivity)
                    } else {
                        sample.motion(sensitivity)
                    };
                    if self.stage == RESULTS {
                        self.fields.spnav_motion(&motion);
                    } else {
                        motion.apply(
                            (&mut self.yaw, &mut self.pitch, &mut self.roll),
                            &mut self.zoom,
                            &mut self.pan,
                            0.05..=30.0,
                        );
                    }
                }
            }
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
        // The view takes the whole area on every branch, so the model has
        // the same size and place on each (#132); Geometry's face toolbar
        // is drawn over its top left afterwards.
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        if std::mem::take(&mut self.refocus_view) {
            response.request_focus();
        }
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
                self.orbit(f64::from(delta.x) * 0.01, f64::from(delta.y) * 0.01);
            }
            if response.dragged_by(egui::PointerButton::Middle) {
                self.pan += ui.input(|i| i.pointer.delta());
            }
            if response.hovered() {
                self.zoom = (self.zoom * (ui.input(|i| i.smooth_scroll_delta.y) * 0.002).exp())
                    .clamp(0.05, 30.0);
            }
        }
        let axes = view_axes((self.yaw, self.pitch, self.roll));
        let picking = self.visible && self.pickable_faces().is_some();
        let hint = if picking {
            self.faces_viewport(ui, rect, &response, axes, compass_rect);
            self.say_if_body_hidden(ui, rect);
            face_picking::Hint::Picking
        } else {
            self.face_hover = None;
            self.draw_view_surface(ui, rect, axes)
        };
        // External flow's External volume over the model (#184): its
        // faces on Boundary conditions, its outline elsewhere (#169).
        let hint = if self.visible && self.volume_viewport(ui, rect, &response, axes, compass_rect)
        {
            face_picking::Hint::Volume
        } else if let Some(outline) = (self.visible)
            .then(|| self.volume_outline_view(ui, rect, &response, axes, compass_rect))
            .flatten()
        {
            outline.unwrap_or(hint)
        } else {
            self.volume_cache = None;
            self.volume_hover = None;
            if self.volume_needs_preview() {
                face_picking::Hint::PreviewForVolume
            } else {
                hint
            }
        };
        if let Some(action) = compass_show(ui, rect, axes, compass_orbiting) {
            match action {
                kit::view_compass::ViewAction::Home => self.fit(),
                kit::view_compass::ViewAction::Snap { direction, .. } => self.look_from(direction),
            }
        }
        self.viewport_accessibility(ui, &response);
        let hint = face_picking::viewport_hint(ui, rect, hint);
        let (hint_width, hint_height) = (hint.size().x, hint.size().y);
        let hint_at = rect.left_bottom() + vec2(12.0, -12.0 - hint.size().y);
        self.volume_overlays.1 = Rect::from_min_size(hint_at, hint.size());
        ui.painter()
            .with_clip_rect(rect)
            .galley(hint_at, hint, t.text_dim);
        // Geometry shows the model's dimensions, bottom right (#147: what
        // the Geometry task pane showed), where the hint leaves room.
        if self.selected_branch() == study_tree::Branch::Geometry {
            if let Some(text) = self.model_dimensions() {
                let room = rect.width() - hint_width - 48.0;
                // Beside the hint; when the hint takes the width (a narrow
                // view beside the External volume's settings, #169), wrapped
                // above it at the right, in the band the External volume's
                // framing leaves for the legend, so it never crosses the box.
                let beside = room >= 120.0;
                let width = if beside { room } else { 150.0 };
                let galley =
                    ui.painter()
                        .layout(text, egui::FontId::proportional(13.0), t.text_dim, width);
                let above = if beside { 0.0 } else { hint_height + 6.0 };
                let at = rect.right_bottom() - vec2(12.0, 12.0 + above) - galley.size();
                ui.painter()
                    .with_clip_rect(rect)
                    .galley(at, galley, t.text_dim);
            }
        }
    }
}
impl Workspace {
    /// Draw what [`Workspace::view_surface`] says the 3D view shows, away
    /// from face picking: the model's shaded faces from the face cache, a
    /// wireframe, or the sentence saying why nothing is drawn. Returns the
    /// hint line for it.
    fn draw_view_surface(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        axes: kit::view_compass::ViewAxes,
    ) -> face_picking::Hint {
        match self.view_surface() {
            home::ViewSurface::Said(text) => {
                self.face_cache = None;
                say_in_view(ui, rect, text);
                face_picking::Hint::Camera
            }
            _ if !self.visible => {
                self.face_cache = None;
                face_picking::Hint::Camera
            }
            home::ViewSurface::Faces(faces) => {
                self.model_viewport(ui, rect, axes, &faces);
                self.say_if_body_hidden(ui, rect);
                face_picking::Hint::Faces
            }
            home::ViewSurface::Wireframe {
                mesh,
                generated,
                shells,
            } => {
                // The imported model in its material's colour (#149); the
                // generated surface in the accent colour. An STL of several
                // shells (#40): each shell in its piece's colour, hidden
                // ones left out.
                let by_material = !generated && self.colours_by_material();
                let colour = |shell: Option<usize>| {
                    if !by_material {
                        return Tokens::get().accent;
                    }
                    let key = match shell {
                        Some(s) => fluidcraft::geometry_tree::Key::Part(s as u32 + 1),
                        None => fluidcraft::geometry_tree::Key::Body,
                    };
                    self.body_colour(&key)
                };
                // Framed with the External volume when it is drawn (#184).
                let frame = self.view_frame();
                draw_wireframe(
                    ui,
                    rect,
                    axes,
                    mesh,
                    (self.zoom, self.pan),
                    frame,
                    shells,
                    colour,
                );
                self.face_cache = None;
                if by_material {
                    self.paint_material_legend(ui, rect, face_picking::Hint::Wireframe);
                }
                face_picking::Hint::Wireframe
            }
        }
    }
    /// Over faces drawn with the body hidden (Geometry keeps them for
    /// picking), say why the view is blank.
    fn say_if_body_hidden(&self, ui: &egui::Ui, rect: Rect) {
        if self.body_hidden() {
            say_in_view(ui, rect, MODEL_HIDDEN.into());
        }
    }
}
/// A sentence centred in the 3D view, wrapped to its width.
fn say_in_view(ui: &egui::Ui, rect: Rect, text: String) {
    let t = Tokens::get();
    let galley = ui.painter().layout(
        text,
        egui::FontId::proportional(15.0),
        t.text_dim,
        (rect.width() - 48.0).max(40.0),
    );
    ui.painter().with_clip_rect(rect).galley(
        rect.center() - galley.size() / 2.0,
        galley,
        t.text_dim,
    );
}
/// A surface's wireframe, framed by its bounds, as the 3D view draws an STL
/// model or the generated surface (at most 100 000 triangles). With
/// `shells` (each triangle's shell and whether each shell is shown, #40)
/// only shown shells are drawn, each in its `colour`.
#[allow(clippy::too_many_arguments)]
fn draw_wireframe(
    ui: &egui::Ui,
    rect: Rect,
    axes: kit::view_compass::ViewAxes,
    mesh: &fluidcraft::geometry::StlMesh,
    (zoom, pan): (f32, egui::Vec2),
    frame: Option<fluidcraft::meshing::BoundingBox>,
    shells: Option<(&[usize], Vec<bool>)>,
    colour: impl Fn(Option<usize>) -> Color32,
) {
    // Framed on `frame` (metres, the surface's units) or the surface's
    // own bounds.
    let (lo, hi) = frame.map_or_else(
        || {
            let (lo, hi) = mesh.bounding_box();
            (lo.map(f64::from), hi.map(f64::from))
        },
        |frame| (frame.min, frame.max),
    );
    let extent = (0..3).map(|i| hi[i] - lo[i]).fold(0.0_f64, f64::max);
    let diagonal = (0..3).map(|i| (hi[i] - lo[i]).powi(2)).sum::<f64>().sqrt();
    let room = frame.map(|_| face_picking::legend_room(ui, rect));
    let (at, points) = face_picking::fit(rect, extent, diagonal, room);
    let factor = points as f32 * zoom;
    let strokes: Vec<egui::Stroke> = match &shells {
        Some((_, shown)) => (0..shown.len())
            .map(|s| egui::Stroke::new(0.6, colour(Some(s))))
            .collect(),
        None => vec![egui::Stroke::new(0.6, colour(None))],
    };
    let painter = ui.painter();
    for (index, triangle) in mesh.triangles.iter().enumerate().take(100_000) {
        let stroke = match &shells {
            Some((of, shown)) => match of.get(index) {
                Some(s) if shown.get(*s) == Some(&true) => strokes[*s],
                _ => continue,
            },
            None => strokes[0],
        };
        let points = [triangle.v0, triangle.v1, triangle.v2].map(|v| {
            let d = std::array::from_fn(|i| f64::from(v[i]) - (lo[i] + hi[i]) * 0.5);
            let (p, _) = axes.pose(d);
            at + pan + vec2(p[0] as f32 * factor, p[1] as f32 * factor)
        });
        for i in 0..3 {
            painter.line_segment([points[i], points[(i + 1) % 3]], stroke);
        }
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
                // Allow for cases I created (Preferences → Security).
                self.remember_created_case(&path);
                self.remember_case(path);
            }
        }
        // Why it ended, in Messages, while the job's residuals are readable.
        self.output_finished(&result);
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
        let failed = result.is_err();
        // #48: whether the job ended well, kept before `result` is matched.
        let job_ok = result.is_ok();
        self.progress_step = None;
        // Steps too quick to have their own announcement are named here.
        let unannounced = self.announcer.finish();
        self.status = match result {
            Ok(()) if solved => "Solve completed — Results shows the latest saved field (a completed run is not verified)".into(),
            Ok(()) => "Operation completed — inspect diagnostics separately".into(),
            Err(JobFailure::Cancelled) => "Operation cancelled; cleanup completed".into(),
            Err(e) => format!("Operation failed: {e}"),
        };
        if let Some(steps) = unannounced {
            self.status = format!("{} ({steps})", self.status);
        }
        // #311: a completed solve lands on Results and loads the saved
        // field, so no extra click is needed. The load runs through the
        // same guards as an opened document: it waits while the case is
        // held, and leaving Results first drops it.
        if solved && job_ok && !self.documents.capture_failed {
            self.set_stage(RESULTS);
            self.home_page = false;
            self.auto_results = true;
        }
        if failed {
            // The log has it from Messages.
            let status = std::mem::take(&mut self.status);
            self.say_unrecorded(status);
        }
        // A new study's model that could not be previewed: where its Unit
        // system came from is still said (#173).
        if failed {
            self.say_after_preview();
        }
        // #48: a solve that meshed first starts by itself once the mesh is
        // done; a failed or cancelled mesh starts nothing.
        if std::mem::take(&mut self.solve_after_mesh) && job_ok {
            self.start_solve();
        }
    }
    fn render(&mut self, root: &mut egui::Ui) {
        self.place_log();
        // What a frame starts or writes goes to the study's log (#251).
        let log = self.output.log.clone();
        fluidcraft::run_log::scope_sync(&log, || {
            self.poll_log_export();
            self.drain_spnav(root.ctx());
            self.render_panels(root);
            self.hold_operation_focus(root.ctx());
        });
        self.record_said();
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
        let context = root.ctx().clone();
        let ctx = &context;
        self.apply_preferences(ctx);
        solidcraft_theme::apply(ctx);
        // Every value is shown and typed in the study's units (#148): the
        // Unit system, the Default units and each field's own unit.
        self.sync_field_units();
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
        // An Animation lives on Results only: leaving it frees the frames.
        if self.home_page || self.stage != RESULTS {
            self.fields.leave_results();
        }
        self.history_worker_focus(ctx);
        self.document_frame(ctx);
        self.history_worker_focus(ctx);
        self.poll_preview();
        // External flow always has an explicit External volume (#169).
        self.settle_legacy_box();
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
        self.update_check_dialog(ctx);
        self.material_dialog(ctx);
        self.material_editor(ctx);
        self.environment_dialog(ctx);
        self.unit_dialog_ui(ctx);
        self.geometry_dialog_ui(ctx);
        self.initial_dialog(ctx);
        self.boundary_dialog(ctx);
        self.solve_dialog(ctx);
        // The delete-results confirmation while a Solve waits on it (#202).
        self.stale_solve_modal(ctx);
        if self.stage == RESULTS && !self.home_page {
            self.fields.animation_dialog(ctx);
        }
        self.mesh_dialog(ctx);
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
        // Setup pages: the Ribbon under the menu bar, the Design study tree on
        // the left, the selected branch's task pane on the right, the viewport
        // between and a status area below. Branches are chosen in the tree or
        // with the Ribbon's buttons (#146).
        egui::Panel::top("ribbon").show(root, |ui| self.ribbon(ui));
        // The Results tools' strip docked directly under the Ribbon
        // (#326, #327): the Global tool's whole-model picks, or the
        // Planes tool's slice controls.
        if self.stage == RESULTS && self.fields.strip_active() {
            egui::Panel::top("results_tools").show(root, |ui| {
                let case = self.result_case().to_owned();
                let locked = !self.case_editable() || case.is_empty();
                let discard = self.discard_saved_field(&case);
                self.fields.results_strip(ui, &case, locked, discard);
            });
        }
        egui::Panel::bottom("run")
            .resizable(true)
            // Room for the Output bar's messages or plot (#32).
            .default_size(230.0)
            .show(root, |ui| {
                if let Some(recovery) = &self.recovery {
                    ui.colored_label(Color32::LIGHT_RED, recovery);
                }
                ui.label(self.study_folder_label());
                ui.horizontal_wrapped(|ui| {
                    let now = self.status_now();
                    let (shown, again) = self.status_pacer.publish(&self.status, now);
                    accessibility::status(ui, shown);
                    if let Some(again) = again {
                        ui.ctx()
                            .request_repaint_after(again.saturating_duration_since(now));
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
                // The Output bar: Messages and the convergence plot (#32).
                self.output_follow();
                ui.separator();
                self.output_bar(ui);
            });
        self.study_tree_panel(root);
        // Geometry (#147), Boundary conditions (#150) and Mesh (#29) have
        // no task pane:
        // their actions are in their menus, on the Ribbon and in the 3D view.
        // The selected External volume shows its settings there (#169).
        let no_pane = match self.selected_branch() {
            study_tree::Branch::Geometry => !self.volume_selected(),
            study_tree::Branch::BoundaryConditions => true,
            study_tree::Branch::Mesh => true, // no Mesh task pane (#29)
            _ => false,
        };
        if self.menu_bar.task_pane && !no_pane {
            // On the Setup branches at most 225 wide in a small window, so
            // the 3D view keeps room for the External volume beside the
            // compass (#169); Results keeps its own width for the field
            // view (an id of its own, so neither remembers the other's).
            let width = root.ctx().content_rect().width();
            let (id, max) = if self.stage == RESULTS {
                ("task-results", f32::INFINITY)
            } else {
                ("task", task_pane_max(width))
            };
            egui::Panel::right(id)
                .default_size(max.min(290.0))
                .max_size(max)
                .show(root, |ui| {
                    // Reveal keyboard focus at once rather than animating towards it.
                    egui::ScrollArea::vertical().animated(false).show(ui, |ui| {
                        // Each branch's panel has ids of its own: egui's
                        // automatic ids go by position, so a control would
                        // otherwise take the id, and the accessibility
                        // object, of whatever another branch drew in its
                        // place, and a screen reader keeps the kind of
                        // object it first saw under an id (Ranks read as
                        // the Geometry panel's Import geometry… button, with
                        // no value to speak, #77).
                        let branch = self.selected_branch();
                        ui.push_id(("task pane", branch), |ui| {
                            ui.add_enabled_ui(self.case_editable(), |ui| self.editor(ui));
                        });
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
    /// #171: 0/p takes the outlet pressure as p/ρ, so with no fluid the
    /// case is not created while an outlet holds a pressure; 0 Pa needs no
    /// density.
    #[test]
    fn an_outlet_pressure_without_a_fluid_blocks_creating_the_case() {
        let mut app = Workspace {
            case: "case".into(),
            ..Default::default()
        };
        app.domain.enabled = true;
        assert_eq!(app.creation_blocker(), None);
        (app.domain.setup.faces).set(
            fluidcraft::domain::Face::XMax,
            fluidcraft::internal_flow::Boundary::pressure(10.0),
        );
        assert_eq!(
            app.creation_blocker().as_deref(),
            Some(NO_FLUID_FOR_PRESSURE)
        );
        let flow_box = [fluidcraft::geometry_tree::Key::FlowBox.text()];
        assert!(app.apply_material(&flow_box, "default/fluid/water"));
        assert_eq!(app.creation_blocker(), None);
    }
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
        let root = crate::test_dirs::tempdir().unwrap();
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
        let root = crate::test_dirs::tempdir().unwrap();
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
        let (a, b) = (
            crate::test_dirs::tempdir().unwrap(),
            crate::test_dirs::tempdir().unwrap(),
        );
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
        let commands = close_frame(&mut app, &crate::text::test_context(), None, false);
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
        let ctx = crate::text::test_context();
        icons::install(&ctx);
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
            let ctx = crate::text::test_context();
            ctx.enable_accesskit();
            icons::install(&ctx);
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
        let ctx = crate::text::test_context();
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
        app.choose_home(
            HomeAction::Template(fluidcraft::template::EXTERNAL_FLOW),
            &ctx,
        );
        app.pending_location = "next-case".into();
        assert_eq!(app.case, "old-case");
        assert_eq!(app.geometry, "part.step");
        assert_eq!(app.zoom, 4.0);
        assert!(app.mesh.is_some());
        app.pending_template = None;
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
            app.pending_template = proposing.then_some(fluidcraft::template::EXTERNAL_FLOW);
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
        let ctx = crate::text::test_context();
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
    /// The 3D mouse (#210): an event from the device orbits, pans and
    /// zooms the view that is shown, through the path the device thread
    /// feeds, the sensitivity scales it, and the setting turns the
    /// listener off.
    #[test]
    fn the_3d_mouse_moves_the_setup_view() {
        let ctx = spnav::active_window();
        let mut app = Workspace::default();
        let (tx, rx) = spnav::channel();
        app.spnav = Some(spnav::Listener::from_events(rx));
        app.prefs.mouse3d_enabled = true;

        tx.send(spnav::Event::Motion(spnav::Sample {
            ry: 100,
            ..spnav::Sample::default()
        }))
        .unwrap();
        let yaw_before = app.yaw;
        app.drain_spnav(&ctx);
        let orbit_at_full = app.yaw - yaw_before;
        assert!(orbit_at_full > 0.0, "rotation orbits");

        // Half strength, as the setting says: the same event orbits half.
        let yaw_after_first = app.yaw;
        app.prefs.mouse3d_sensitivity = 50;
        tx.send(spnav::Event::Motion(spnav::Sample {
            ry: 100,
            ..spnav::Sample::default()
        }))
        .unwrap();
        app.drain_spnav(&ctx);
        assert!(
            (app.yaw - yaw_after_first - orbit_at_full / 2.0).abs() < 1e-12,
            "the sensitivity scales the orbit"
        );

        tx.send(spnav::Event::Motion(spnav::Sample {
            x: 40,
            ..spnav::Sample::default()
        }))
        .unwrap();
        app.drain_spnav(&ctx);
        assert!(app.pan.x > 0.0, "translation pans");

        app.prefs.mouse3d_enabled = false;
        app.drain_spnav(&ctx);
        assert!(app.spnav.is_none(), "the setting turns the listener off");
    }
    /// #227: a calibrated device's samples pass the dead zone, rest offset
    /// and settle filter before the mapping: a touch inside the dead zone
    /// moves nothing, a push past it orbits, and with the calibration gone
    /// the same small touch orbits as it always did.
    #[test]
    fn the_3d_mouse_calibration_filters_before_the_mapping() {
        let ctx = spnav::active_window();
        let mut app = Workspace::default();
        let (tx, rx) = spnav::channel();
        app.spnav = Some(spnav::Listener::from_events(rx));
        app.prefs.mouse3d_enabled = true;
        app.prefs.spnav_calibrations.insert(
            spnav::DEVICE_KEY.into(),
            spnav::recorded_calibration(0, 20, 100),
        );

        // Inside the dead zone: the sample reads as no motion.
        tx.send(spnav::Event::Motion(spnav::Sample {
            ry: 10,
            ..spnav::Sample::default()
        }))
        .unwrap();
        let yaw_before = app.yaw;
        app.drain_spnav(&ctx);
        assert_eq!(app.yaw, yaw_before, "the dead zone drops a small touch");

        // Past it: full deflection reads as full scale, and the mapping
        // turns that into an orbit.
        tx.send(spnav::Event::Motion(spnav::Sample {
            ry: 100,
            ..spnav::Sample::default()
        }))
        .unwrap();
        app.drain_spnav(&ctx);
        assert!(app.yaw > yaw_before, "a push past the dead zone orbits");

        // An uncalibrated device is untouched (#227): with the calibration
        // gone, the same small touch orbits as it always did.
        app.prefs.spnav_calibrations.clear();
        tx.send(spnav::Event::Motion(spnav::Sample {
            ry: 10,
            ..spnav::Sample::default()
        }))
        .unwrap();
        let yaw_after_clear = app.yaw;
        app.drain_spnav(&ctx);
        assert!(
            app.yaw > yaw_after_clear,
            "without a calibration the sample passes through"
        );
    }
    /// The modifier button (#229): while it is held, translation orbits
    /// and rotation pans — the mapping swaps — and releasing it restores
    /// the default mapping at once.
    #[test]
    fn the_modifier_button_swaps_pan_and_orbit_until_released() {
        let ctx = spnav::active_window();
        let mut app = Workspace::default();
        let (tx, rx) = spnav::channel();
        app.spnav = Some(spnav::Listener::from_events(rx));
        app.prefs.mouse3d_enabled = true;

        // Held: translation orbits instead of panning.
        tx.send(spnav::Event::Button {
            button: app.prefs.mouse3d_modifier_button,
            down: true,
        })
        .unwrap();
        tx.send(spnav::Event::Motion(spnav::Sample {
            x: 40,
            ..spnav::Sample::default()
        }))
        .unwrap();
        let (yaw_before, pan_before) = (app.yaw, app.pan.x);
        app.drain_spnav(&ctx);
        assert!(app.yaw != yaw_before, "translation orbits while held");
        assert_eq!(app.pan.x, pan_before, "and no longer pans");

        // Held: tilting to the right pans instead of orbiting.
        let (yaw_held, pan_held) = (app.yaw, app.pan.x);
        tx.send(spnav::Event::Motion(spnav::Sample {
            rz: 100,
            ..spnav::Sample::default()
        }))
        .unwrap();
        app.drain_spnav(&ctx);
        assert_eq!(
            (app.yaw, app.roll),
            (yaw_held, 0.0),
            "a tilt no longer rolls while held"
        );
        assert!(app.pan.x > pan_held, "a tilt pans while held");

        // Released: the default mapping is back at once.
        tx.send(spnav::Event::Button {
            button: app.prefs.mouse3d_modifier_button,
            down: false,
        })
        .unwrap();
        tx.send(spnav::Event::Motion(spnav::Sample {
            ry: 100,
            ..spnav::Sample::default()
        }))
        .unwrap();
        let yaw_released = app.yaw;
        app.drain_spnav(&ctx);
        assert!(
            app.yaw > yaw_released,
            "rotation orbits again after release"
        );

        // A held button does not stay held when the setting turns the
        // listener off (#229).
        tx.send(spnav::Event::Button {
            button: app.prefs.mouse3d_modifier_button,
            down: true,
        })
        .unwrap();
        app.drain_spnav(&ctx);
        assert!(app.spnav_modifier_held, "the press is held");
        app.prefs.mouse3d_enabled = false;
        app.drain_spnav(&ctx);
        assert!(
            !app.spnav_modifier_held,
            "turning the listener off drops the held state"
        );
    }
    /// A button bound to Fit fits the view on press (#229); the mapping
    /// does not swap for it.
    #[test]
    fn a_button_bound_to_fit_fits_on_press() {
        let ctx = spnav::active_window();
        let mut app = Workspace::default();
        let (tx, rx) = spnav::channel();
        app.spnav = Some(spnav::Listener::from_events(rx));
        app.prefs.mouse3d_enabled = true;
        app.prefs.mouse3d_modifier = preferences::Mouse3dModifier::FitOnPress;
        app.yaw = 2.0;
        app.zoom = 5.0;
        app.pan = egui::vec2(30.0, -10.0);

        tx.send(spnav::Event::Button {
            button: app.prefs.mouse3d_modifier_button,
            down: true,
        })
        .unwrap();
        app.drain_spnav(&ctx);
        assert_eq!(
            (app.yaw, app.pitch, app.zoom, app.pan),
            (0.65, 0.45, 1.0, egui::Vec2::ZERO),
            "press fits the view, as the Home key does"
        );
        // While held, motion still maps as default (no swap for Fit).
        tx.send(spnav::Event::Motion(spnav::Sample {
            ry: 100,
            ..spnav::Sample::default()
        }))
        .unwrap();
        let yaw_after = app.yaw;
        app.drain_spnav(&ctx);
        assert!(
            app.yaw > yaw_after,
            "rotation orbits while the Fit button is held"
        );
    }
    /// While another window is active the 3D mouse is meant for it (#259):
    /// neither view moves, a button neither fits nor stays held, and
    /// nothing is kept for when the window is active again.
    #[test]
    fn the_3d_mouse_is_left_to_the_active_window() {
        let push = || {
            spnav::Event::Motion(spnav::Sample {
                x: 200,
                z: 200,
                rx: 200,
                ry: 200,
                ..spnav::Sample::default()
            })
        };
        let cameras = |app: &Workspace| {
            (
                (app.yaw, app.pitch, app.zoom, app.pan),
                (app.fields.yaw, app.fields.pitch, app.fields.zoom),
            )
        };
        for stage in [GEOMETRY, RESULTS] {
            let ctx = spnav::active_window();
            let mut app = Workspace::default();
            let (tx, rx) = spnav::channel();
            app.spnav = Some(spnav::Listener::from_events(rx));
            app.prefs.mouse3d_enabled = true;
            app.stage = stage;
            let button = app.prefs.mouse3d_modifier_button;
            let press = |down| spnav::Event::Button { button, down };

            // Held when the window is left: its release is never seen.
            tx.send(press(true)).unwrap();
            app.drain_spnav(&ctx);
            assert!(app.spnav_modifier_held);
            let forwards = |app: &Workspace| app.spnav.as_ref().unwrap().is_active();
            assert!(forwards(&app), "the reader thread sends events on");
            let before = cameras(&app);
            tx.send(push()).unwrap();
            spnav::window_frame(&ctx, false, true);
            app.drain_spnav(&ctx);
            assert!(!app.spnav_modifier_held, "{stage}: let go");
            assert!(!forwards(&app), "the reader thread drops events");
            // Motion and a button that fits, while another is active.
            app.prefs.mouse3d_modifier = preferences::Mouse3dModifier::FitOnPress;
            app.zoom = 5.0;
            app.fields.zoom = 5.0;
            let away = cameras(&app);
            assert_ne!(away, before);
            for event in [push(), press(true), push()] {
                tx.send(event).unwrap();
                spnav::window_frame(&ctx, false, false);
                app.drain_spnav(&ctx);
            }
            assert_eq!(cameras(&app), away, "{stage}: the views stay put");
            assert!(!app.spnav_modifier_held, "{stage}");

            // What came in a hidden window, which draws no frames, is
            // found by the first frame back: it does not move the view.
            tx.send(push()).unwrap();
            tx.send(press(true)).unwrap();
            spnav::window_frame(&ctx, true, true);
            app.drain_spnav(&ctx);
            assert_eq!(cameras(&app), away, "{stage}: no jump on return");
            assert!(forwards(&app));
            spnav::window_frame(&ctx, true, false);
            app.drain_spnav(&ctx);
            assert_eq!(cameras(&app), away, "{stage}: nothing was kept");
            // From then on the device moves the view again.
            tx.send(push()).unwrap();
            spnav::window_frame(&ctx, true, false);
            app.drain_spnav(&ctx);
            assert_ne!(cameras(&app), away, "{stage}: active again");
        }
    }
    /// A lean that had settled starts over when the window is active again
    /// (#259): a push of the same size then is a new one and moves the view.
    #[test]
    fn the_settle_filter_starts_over_when_the_window_is_active_again() {
        let ctx = spnav::active_window();
        let mut app = Workspace::default();
        let (tx, rx) = spnav::channel();
        app.spnav = Some(spnav::Listener::from_events(rx));
        app.prefs.mouse3d_enabled = true;
        app.prefs
            .spnav_calibrations
            .insert(spnav::DEVICE_KEY.into(), spnav::test_calibration(0, 0, 350));
        app.spnav_calibrator
            .set(Some(spnav::test_calibration(0, 0, 350)));
        let lean = spnav::Sample {
            x: 40,
            ..spnav::Sample::default()
        };
        for _ in 0..6 {
            app.spnav_calibrator.filter(lean, 0.1);
        }
        let pan = app.pan;
        tx.send(spnav::Event::Motion(lean)).unwrap();
        app.drain_spnav(&ctx);
        assert_eq!(app.pan, pan, "a settled lean moves nothing");
        spnav::window_frame(&ctx, false, true);
        app.drain_spnav(&ctx);
        spnav::window_frame(&ctx, true, true);
        app.drain_spnav(&ctx);
        spnav::window_frame(&ctx, true, false);
        tx.send(spnav::Event::Motion(lean)).unwrap();
        app.drain_spnav(&ctx);
        assert!(app.pan.x > pan.x, "a new push moves the view");
    }
    /// On Results the 3D mouse moves the field view (#210).
    #[test]
    fn the_3d_mouse_moves_the_results_view() {
        let ctx = spnav::active_window();
        let mut app = Workspace::default();
        let (tx, rx) = spnav::channel();
        app.spnav = Some(spnav::Listener::from_events(rx));
        app.prefs.mouse3d_enabled = true;
        app.stage = RESULTS;
        app.fields.zoom = 1.0;
        tx.send(spnav::Event::Motion(spnav::Sample {
            rx: 100,
            z: 100,
            rz: 100,
            ..spnav::Sample::default()
        }))
        .unwrap();
        let (pitch, zoom) = (app.fields.pitch, app.fields.zoom);
        assert_eq!(app.fields.roll, 0.0);
        app.drain_spnav(&ctx);
        assert!(app.fields.pitch != pitch, "rotation orbits the field view");
        assert!(app.fields.zoom < zoom, "a push moves the field view away");
        assert!(app.fields.roll > 0.0, "a tilt to the right rolls it");
    }
    #[test]
    fn confirmed_cancellation_allows_pending_close() {
        let ctx = crate::text::test_context();
        let mut app = Workspace {
            closing: true,
            ..Default::default()
        };
        let commands = close_frame(&mut app, &ctx, Some(Err(JobFailure::Cancelled)), false);
        assert!(commands.contains(&egui::ViewportCommand::Close));
        assert!(app.recovery.is_none());
    }
}
