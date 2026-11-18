#[path = "gui/accessibility.rs"]
mod accessibility;
#[path = "gui/documents.rs"]
mod documents;
#[path = "gui/domain_editor.rs"]
mod domain_editor;
#[path = "gui/fields.rs"]
mod fields;
#[path = "gui/home.rs"]
mod home;
#[path = "gui/menu_bar.rs"]
mod menu_bar;
#[path = "gui/preferences.rs"]
mod preferences;
#[path = "gui/simulations.rs"]
mod simulations;
#[path = "gui/start_summary.rs"]
mod start_summary;
use eframe::egui::{self, pos2, vec2, Color32, Rect, Sense};
use fluidcraft::{
    cli::Command,
    workspace::{Job, JobFailure},
};
use solidcraft_theme::{TabAccent, Tokens};
use solidcraft_ui_kit as kit;
const STAGES: [&str; 7] = [
    "Geometry",
    "Domain",
    "Mesh",
    "Materials",
    "Boundaries",
    "Solve",
    "Results",
];
fn main() -> eframe::Result {
    let (prefs, notice, store) = preferences::startup();
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };
    preferences::native_options(&prefs, &mut options);
    eframe::run_native(
        "Fluidcraft",
        options,
        Box::new(|cc| {
            solidcraft_look::install(&cc.egui_ctx);
            solidcraft_theme::apply(&cc.egui_ctx);
            Ok(Box::new(Workspace::with_preferences(
                prefs,
                store,
                notice,
                rfd::AsyncFileDialog::new().set_parent(cc),
            )))
        }),
    )
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum HomeAction {
    Start,
    New,
    Open,
    Import,
    Templates,
    Box,
    Recent(usize),
    Resume,
}

// Store views only, never commands, native pickers or setup snapshots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Route {
    Home,
    New,
    Templates,
    Setup(usize),
}
struct Workspace {
    fields: fields::View,
    domain: domain_editor::Editor,
    home_page: bool,
    home_section: HomeAction,
    confirmation_focus: Option<Option<egui::Id>>,
    commands_focus: Option<egui::Id>,
    restore_commands_focus: u8,
    // Menu bar: whether a menu was open last frame and which trigger opened
    // it, so keyboard focus returns there once a chosen item or Escape closes it.
    commands_open: bool,
    menu_trigger: Option<egui::Id>,
    menu_bar: menu_bar::State,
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
    pending_geometry: Option<String>,
    pending_box: bool,
    reading_preview: bool,
    preview_file: Option<std::path::PathBuf>,
    preview_read: Option<std::sync::mpsc::Receiver<Result<fluidcraft::geometry::StlMesh, String>>>,
    // Drop the job before the snapshot it may still be converting.
    job: Option<Job>,
    documents: documents::Documents,
    simulations: simulations::Simulations,
    preview_reader: Option<home::PreviewReader>,
    preview_source: Option<home::PreviewSource>,
    preview_mesh: Option<fluidcraft::geometry::StlMesh>,
    geometry_picker: bool,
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
    closing: bool,
    recovery: Option<String>,
    folder_dialog: rfd::AsyncFileDialog,
    folder_pick: Option<std::sync::mpsc::Receiver<Result<Option<std::path::PathBuf>, String>>>,
    folder_notice: Option<String>,
    prefs: preferences::Preferences,
    prefs_store: preferences::Store,
    prefs_dialog: Option<preferences::Dialog>,
    prefs_scale_pending: bool,
}
impl Default for Workspace {
    fn default() -> Self {
        Self {
            fields: Default::default(),
            documents: Default::default(),
            simulations: Default::default(),
            domain: Default::default(),
            home_page: true,
            home_section: HomeAction::Start,
            confirmation_focus: None,
            commands_focus: None,
            restore_commands_focus: 0,
            commands_open: false,
            menu_trigger: None,
            menu_bar: Default::default(),
            task_focus: None,
            commands_return: None,
            operation_focus: None,
            operation_focus_captured: false,
            operation_hold_released: false,
            cancel_return: None,
            pending_geometry: None,
            pending_box: false,
            reading_preview: true,
            preview_file: None,
            preview_read: None,
            preview_source: None,
            preview_mesh: None,
            preview_reader: None,
            geometry_picker: false,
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
            closing: false,
            recovery: None,
            folder_dialog: rfd::AsyncFileDialog::new(),
            folder_pick: None,
            folder_notice: None,
            prefs: Default::default(),
            prefs_store: preferences::Store::Memory,
            prefs_dialog: None,
            prefs_scale_pending: false,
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
            ranks: prefs.default_ranks,
            prefs: prefs.sanitized(),
            prefs_store,
            prefs_scale_pending: true,
            folder_dialog,
            ..Default::default()
        };
        if let Some(notice) = notice {
            app.status = notice;
        }
        app
    }
    fn route(&self) -> Route {
        if !self.home_page {
            return Route::Setup(self.stage);
        }
        match self.home_section {
            HomeAction::New => Route::New,
            HomeAction::Templates => Route::Templates,
            _ => Route::Home,
        }
    }
    fn navigation_enabled(&self) -> bool {
        self.case_editable() && self.pending_geometry.is_none() && !self.pending_box
    }
    fn apply_route(&mut self, route: Route) {
        self.home_page = !matches!(route, Route::Setup(_));
        match route {
            Route::Home => self.home_section = HomeAction::Start,
            Route::New => self.home_section = HomeAction::New,
            Route::Templates => self.home_section = HomeAction::Templates,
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
            && !self.closing
    }
    // Worker locks disable the activating control, so egui drops its focus.
    // Return focus there once the lock clears unless a modal, picker or the
    // user has chosen another control in the meantime.
    fn operation_focus(&mut self, ctx: &egui::Context) {
        // A native STEP/folder chooser also disables its activating control.
        let working = self.job.is_some()
            || self.documents.persisting()
            || self.preview_read.is_some()
            || self.folder_pick.is_some();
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
            || self.pending_geometry.is_some()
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
    fn set_case(&mut self, case: String) {
        if self.case != case {
            if let Some(doc) = self.documents.document.as_mut() {
                doc.archive_case_attachment();
            }
            self.simulations.clear_results();
            self.case = case;
            self.fields = Default::default();
            self.mesh = None;
            self.detail.clear();
            self.status = "Case changed; inspect current evidence".into();
        }
    }
    fn remember_case(&mut self, path: String) {
        self.recent.retain(|entry| entry != &path);
        self.recent.insert(0, path);
        self.recent.truncate(self.prefs.recent_limit);
        self.save_recent();
    }
    fn finish_folder_pick(&mut self, result: Result<Option<std::path::PathBuf>, String>) {
        // Closing/recovery always takes precedence over a late native response.
        if self.closing || self.recovery.is_some() || self.job.is_some() {
            return;
        }
        match result {
            Ok(Some(path)) => match path.into_os_string().into_string() {
                Ok(path) => {
                    if self.geometry_picker {
                        self.pending_geometry = Some(path);
                    } else {
                        self.set_case(path.clone());
                        self.remember_case(path);
                        self.navigate(Route::Setup(self.stage));
                    }
                    self.folder_notice = None;
                }
                Err(_) => {
                    self.folder_notice =
                        Some("This path is not valid UTF-8; the case was not changed.".into())
                }
            },
            // rfd returns None for cancellation (and some backend failures).
            // Do not invent a failure or a manual-entry control on Home.
            Ok(None) => self.folder_notice = None,
            Err(error) => {
                let kind = if self.geometry_picker {
                    "STEP file"
                } else {
                    "Folder"
                };
                self.folder_notice = Some(format!(
                    "{kind} chooser unavailable: {error}. Retry selection."
                ));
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
        self.browse(ctx, false);
    }
    fn browse(&mut self, ctx: &egui::Context, geometry: bool) {
        if !self.case_editable() {
            return;
        }
        self.geometry_picker = geometry;
        let mut dialog = self.folder_dialog.clone().set_title(if geometry {
            "Import STEP geometry"
        } else {
            "Select OpenFOAM case directory / new destination"
        });
        if geometry {
            dialog = dialog.add_filter("STEP geometry", &["step", "stp"]);
        }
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
                            let file = if geometry {
                                runtime.block_on(dialog.pick_file())
                            } else {
                                runtime.block_on(dialog.pick_folder())
                            };
                            file.map(|file| file.path().to_owned())
                        })
                        .map_err(|error| error.to_string())
                }))
                .unwrap_or_else(|_| Err("native chooser failed".into()));
                let _ = sender.send(result);
                ctx.request_repaint();
            }) {
            Ok(_) => {
                self.folder_pick = Some(receiver);
                let kind = if geometry { "STEP file" } else { "Folder" };
                self.folder_notice = Some(format!(
                    "{kind} chooser open; cancel to keep the current setup."
                ));
            }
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
        if let Err(error) = self.require_geometry_review(&command) {
            self.status = error.to_string();
            return;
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
            match snapshot.and_then(|(history, selection)| {
                self.start_history_work(move |doc| {
                    simulations::persist(doc, &history, selection)?;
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
        self.detail.clear();
        self.fields = Default::default();
        self.mesh = None;
        let creating_case = match &command {
            Command::New { path, .. } => Some(path.to_string_lossy().into_owned()),
            _ => None,
        };
        match Job::start(command) {
            Ok(job) => {
                self.creating_case = creating_case;
                self.job = Some(job);
                self.status = "Running — see terminal for tool output".into();
            }
            Err(error) => {
                self.simulations.captured = None;
                self.status = format!("Cannot start: {error}");
            }
        }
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
        self.fields = Default::default();
        self.mesh = None;
        self.status = "Reading generated surface…".into();
        self.read_surface_background(
            std::path::Path::new(&self.case).join("constant/geometry"),
            false,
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
    fn editor(&mut self, ui: &mut egui::Ui) {
        ui.heading(STAGES[self.stage]);
        ui.separator();
        ui.horizontal(|ui| {
            let previous = ui.add_enabled(self.stage > 0, egui::Button::new("Previous"));
            let next = ui.add_enabled(self.stage + 1 < STAGES.len(), egui::Button::new("Next"));
            // Reaching either end disables the activated button; keep keyboard
            // focus on the opposite, still-enabled stage button.
            if previous.clicked() {
                self.navigate(Route::Setup(self.stage - 1));
                if self.stage == 0 && previous.has_focus() {
                    next.request_focus();
                }
            }
            if next.clicked() {
                self.navigate(Route::Setup(self.stage + 1));
                if self.stage + 1 == STAGES.len() && next.has_focus() {
                    previous.request_focus();
                }
            }
        });
        let case_label = ui.label("OpenFOAM case directory (not a .flc document)");
        ui.horizontal(|ui| {
            let mut case = self.case.clone();
            let width = (ui.available_width() - 80.0).max(40.0);
            if ui
                .add_sized([width, 22.0], egui::TextEdit::singleline(&mut case))
                .labelled_by(case_label.id)
                .changed()
            {
                self.set_case(case);
            }
            if ui.button("Browse…").clicked() {
                self.browse_case(ui.ctx());
            }
        });
        if let Some(notice) = &self.folder_notice {
            ui.small(notice);
        }
        self.geometry_review_ui(ui);
        match self.stage {
            0 => {
                ui.label("STEP geometry (optional for box template)");
                if ui.button("Import STEP…").clicked() {
                    self.browse(ui.ctx(), true);
                }
                let mut geometry = self.geometry.clone();
                let mut scale = self.scale;
                let advanced = ui.collapsing("Advanced geometry path", |ui| {
                    let label = ui.label("STEP geometry path");
                    ui.text_edit_singleline(&mut geometry).labelled_by(label.id);
                });
                accessibility::disclosure_state(ui, &advanced);
                let label = ui.label("Scale to metres");
                ui.add(egui::DragValue::new(&mut scale).speed(0.001))
                    .labelled_by(label.id);
                self.edit_geometry(geometry, scale);
                let mesh_options = ui.collapsing("Advanced mesh options", |ui| {
                    ui.checkbox(&mut self.layers, "Generate boundary layers");
                });
                accessibility::disclosure_state(ui, &mesh_options);
                ui.label("Converter coordinates × scale = metres. Source units are not inferred. Preview uses the shared STEP converter. Verify the resulting dimensions; conversion is not geometry qualification.");
                if !self.geometry.is_empty() {
                    if ui.button("Preview geometry and dimensions").clicked() {
                        self.preview_geometry();
                    }
                    if self.preview_ready() {
                        if let Some(mesh) = &self.preview_mesh {
                            let (lo, hi) = mesh.bounding_box();
                            ui.label(format!(
                                "Dimensions [m]: {:.6} × {:.6} × {:.6}",
                                hi[0] - lo[0],
                                hi[1] - lo[1],
                                hi[2] - lo[2]
                            ));
                            ui.label("Needs review — closedness, orientation and fluid domain not checked");
                        }
                    } else {
                        ui.label(
                            "Needs input — preview current geometry and scale before creation",
                        );
                    }
                }
                ui.label("Material is collected before case generation. Existing directories are never overwritten.");
                let ready = self.domain.valid(self.preview_bounds())
                    && (self.geometry.is_empty() || self.preview_ready())
                    && !self.case.trim().is_empty()
                    && self.scale.is_finite()
                    && self.scale > 0.0
                    && fluidcraft::materials::builtin(&self.fluid)
                        .and_then(|d| d.evaluate(self.temperature, None))
                        .is_ok();
                ui.label(if ready {
                    "Ready for case generation (not mesh qualification)"
                } else {
                    "Needs input — destination, positive scale and valid material required"
                });
                if ui
                    .add_enabled(ready, egui::Button::new("Create independent case"))
                    .clicked()
                {
                    self.start(Command::New {
                        domain: self.domain.selected().map(Box::new),
                        path: self.case.clone().into(),
                        fluid: Some(self.fluid.clone()),
                        fluid_file: None,
                        temperature_k: Some(self.temperature),
                        fluid_overrides: None,
                        overwrite: false,
                        geometry: (!self.geometry.trim().is_empty())
                            .then(|| self.geometry.clone().into()),
                        scale: self.scale,
                        layers: self.layers,
                        solidcraft: None,
                    });
                }
                if ui.button("Load generated surface").clicked() {
                    self.load_surface();
                }
            }
            1 => {
                let bounds = self.preview_bounds();
                self.domain.show(ui, false, bounds);
            }
            2 => {
                ui.label(
                    "OpenFOAM blockMesh + snappyHexMesh pipeline. Uses the case dictionaries.",
                );
                let ready = std::path::Path::new(&self.case)
                    .join("system/blockMeshDict")
                    .is_file();
                ui.label(if ready {
                    "Needs review — inspect domain and boundary dictionaries before meshing"
                } else {
                    "Needs input — create or select a case with system/blockMeshDict"
                });
                if ui
                    .add_enabled(ready, egui::Button::new("Generate mesh"))
                    .clicked()
                {
                    self.start(Command::Mesh {
                        path: self.case.clone().into(),
                    });
                }
                ui.label("Surface preview is not the resulting volume mesh. Mesh quality is reported by the tool.");
            }
            3 => {
                let fluids =
                    ["water", "dry_air", "therminol_66", "liquid_sodium"].map(String::from);
                accessibility::combo(ui, "Fluid for new case", &mut self.fluid, &fluids);
                let label = ui.label("Operating temperature [K]");
                ui.add(egui::DragValue::new(&mut self.temperature).speed(0.1))
                    .labelled_by(label.id);
                match fluidcraft::materials::builtin(&self.fluid)
                    .and_then(|d| d.evaluate(self.temperature, None))
                {
                    Ok(snapshot) => {
                        ui.label(serde_json::to_string_pretty(&snapshot).unwrap_or_default());
                    }
                    Err(e) => {
                        ui.colored_label(Color32::LIGHT_RED, e.to_string());
                    }
                }
                ui.label("Isothermal properties, not solved heat transfer. Changes apply only to the next new case.");
            }
            4 => {
                let bounds = self.preview_bounds();
                self.domain.show(ui, true, bounds);
            }
            5 => {
                ui.label("CPU / OpenFOAM Foundation 14");
                let ranks = ui.add(
                    egui::DragValue::new(&mut self.ranks)
                        .range(1..=256)
                        .prefix("Ranks: "),
                );
                ui.ctx()
                    .accesskit_node_builder(ranks.id, |node| node.set_label("Ranks"));
                let ready = std::path::Path::new(&self.case)
                    .join("constant/polyMesh/boundary")
                    .is_file()
                    && std::path::Path::new(&self.case)
                        .join("system/controlDict")
                        .is_file();
                ui.label(format!(
                    "Scenario: {} · foamRun / CPU · {} ranks · Storage estimate: unknown",
                    self.case, self.ranks
                ));
                let summary_available = self.start_summary_ui(ui);
                ui.label(if ready {
                    "Needs review — mesh present; quality not certified"
                } else {
                    "Needs input — case controls and generated volume mesh required"
                });
                if ui
                    .add_enabled(
                        ready && summary_available,
                        egui::Button::new("Start simulation"),
                    )
                    .clicked()
                {
                    self.start(Command::Solve {
                        path: self.case.clone().into(),
                        solver: "foamRun".into(),
                        backend: fluidcraft::of::Backend::Cpu,
                        parallel: self.ranks,
                    });
                }
                ui.label("Execution success is separate from residual diagnostics, numerical verification and experimental validation.");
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
    fn viewport(&mut self, ui: &mut egui::Ui) {
        if self.stage == 6 {
            let case = self.result_case().to_owned();
            let discard = self.discard_saved_field(&case);
            self.fields.synchronize(&case, discard);
            if !self.simulations.source.is_empty() {
                ui.label(&self.simulations.source);
            }
            self.fields.show(ui, &case);
            return;
        }
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let t = Tokens::get();
        ui.painter().rect_filled(rect, 0, t.viewport_bottom);
        let compass_rect = Rect::from_min_size(
            pos2(rect.right() - 120.0, rect.top() + 8.0),
            vec2(112.0, 130.0),
        );
        let over_compass = response
            .hover_pos()
            .is_some_and(|p| compass_rect.contains(p));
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
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let axes = kit::view_compass::ViewAxes {
            right: [cy, -sy, 0.0],
            up: [sy * sp, cy * sp, cp],
            back: [-sy * cp, -cy * cp, sp],
        };
        if self.visible {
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
        if let Some(action) = kit::view_compass::show(
            ui,
            &kit::view_compass::Compass {
                clip: rect,
                centre: compass_rect.center_top() + vec2(0.0, 55.0),
                axes,
                hover: ui.input(|i| i.pointer.hover_pos()),
                orbiting: false,
                snap_hint: false,
                home_label: "Fit".into(),
            },
        ) {
            match action {
                kit::view_compass::ViewAction::Home => self.fit(),
                kit::view_compass::ViewAction::Snap { direction, .. } => {
                    self.yaw = (-direction[0]).atan2(-direction[1]);
                    self.pitch = direction[2].asin();
                }
            }
        }
        ui.ctx()
            .accesskit_node_builder(ui.scope_id().with("axis_view_home"), |node| {
                node.set_role(egui::accesskit::Role::Button);
                node.set_label("Fit view");
            });
        self.viewport_accessibility(ui, &response);
        ui.painter().text(
            rect.left_bottom() + vec2(12.0, -12.0),
            egui::Align2::LEFT_BOTTOM,
            "Surface wireframe · right-drag orbit · middle-drag pan · wheel zoom",
            egui::FontId::proportional(12.0),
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
        self.status = match result {
            Ok(()) => "Operation completed — inspect diagnostics separately".into(),
            Err(JobFailure::Cancelled) => "Operation cancelled; cleanup completed".into(),
            Err(e) => format!("Operation failed: {e}"),
        };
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
        let context = root.ctx().clone();
        let ctx = &context;
        self.apply_preferences(ctx);
        solidcraft_theme::apply(ctx);
        // Defer completion capture until the persistence owner returns the document.
        let outcome = if self.documents.persisting() {
            None
        } else {
            self.job.as_mut().and_then(Job::poll)
        };
        self.lifecycle(ctx, outcome);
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
        self.accessibility_shortcuts(ctx);
        self.confirm_selection(ctx);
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
            if self.preview_read.is_some() || self.folder_pick.is_some() || self.job.is_some() {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            }
            return;
        }
        egui::Panel::top("app").show(root,|ui| { let (bar,_) = ui.allocate_exact_size(vec2(ui.available_width(),kit::app_bar::HEIGHT),Sense::hover());
            let button=|id,icon,tip,enabled| kit::app_bar::BarButton{id,icon,tip,enabled,narrow:false,wide_only:false};
            let data=kit::app_bar::AppBar{
                mark:&|p,at|{p.circle_filled(at,8.0,Tokens::get().accent);},name:"Fluidcraft",
                home:button("home","home","Start page",self.navigation_enabled()),file:"Case",file_open:false,plugins:None,
                actions:vec![button("check","settings","Check OpenFOAM tools",self.job.is_none() && self.recovery.is_none()),button("surface","open","Load generated surface",self.job.is_none() && self.recovery.is_none())],
                quick:0,help:button("help","help","Workflow help",true),settings:button("settings","settings","Material setup",true),
                report:kit::app_bar::Report{label:"Diagnostics",tip:"Read-only saved results",icon_only:true},search:false,search_shortcut:None,assistant:false,
                version:None,handles:kit::app_bar::Handles{home:&["home"],home_rect:&["home-rect"],file:&["case"],file_rect:&["case-rect"],plugins:"plugins",button:&["app:"],separator:"separator",search:"search",report:"report",settings:"settings",version:"version"}
            };
            let output = kit::app_bar::show(ui,&data,bar,bar);
            ui.ctx().accesskit_node_builder(ui.scope_id().with("sc_prefs_button"), |node| { node.set_role(egui::accesskit::Role::Button); node.set_label("Material setup"); });
            for action in output.actions {
                match action {
                    kit::app_bar::BarAction::Home=>self.navigate(Route::Home),
                    kit::app_bar::BarAction::Button{id}=>match id.as_str(){"check"=>self.start(Command::Check),"surface"=>self.load_surface(),"settings"=>self.navigate(Route::Setup(3)),_=>{}},
                    kit::app_bar::BarAction::File{..}=>self.navigate(Route::Setup(0)),
                    kit::app_bar::BarAction::Report=>self.navigate(Route::Setup(6)),
                    kit::app_bar::BarAction::Help{..}=>self.detail="Geometry and material inputs are collected before case creation. Run mesh and solve explicitly; Results never launches a solver. Domain/BC editing and volume-field viewing remain unsupported.".into(),
                    _=>{}
                }
            }
            let (rect,_) = ui.allocate_exact_size(vec2(ui.available_width(),32.0),Sense::hover());
            let tabs=kit::ribbon::Tabs { tabs:STAGES.iter().map(|s| kit::ribbon::Tab{id:s,label:s,accent:TabAccent::current(ctx),contextual:false,aliases:&[]}).collect(), active:STAGES[self.stage],add:None,menu_open_from:&|_|false,search_width:0.0,buttons:vec![],floating:false,underline:None,handles:kit::ribbon::TabHandles{tab:"stage:",tab_rect:"stage-rect:",add:"stage-add",action:"stage-action:"}};
            for action in kit::ribbon::tabs(ui,&tabs,rect).actions { if let kit::ribbon::TabAction::Select{index,..}=action {self.navigate(Route::Setup(index));} }
        });
        egui::Panel::top("actions").show(root, |ui| {
            use kit::ribbon as r;
            let entries = [
                ("setup", "Setup", "settings"),
                ("preview", "Surface", "open"),
                ("mesh", "Mesh", "mesh"),
                ("solve", "Run", "play"),
                ("results", "Results", "report"),
                ("fit", "Fit view", "home"),
            ];
            let group = r::Group {
                key: "simulation",
                name: "Simulation",
                label: "Simulation tools",
                tip: "Shared engine operations",
                buttons: entries
                    .iter()
                    .map(|(id, label, icon)| r::Button {
                        id,
                        run: id,
                        label,
                        name: label,
                        icon,
                        size: r::ButtonSize {
                            width: 76.0,
                            min_width: 54.0,
                        },
                        enabled: self.job.is_none() && self.recovery.is_none() || *id == "fit",
                        pressed: false,
                        exit: false,
                        split: None,
                        app_paints: false,
                        covers: &[],
                    })
                    .collect(),
                cells: vec![],
                commands: entries.iter().map(|e| e.0).collect(),
                icon: Some("settings"),
                enabled: true,
                open: false,
                running: None,
                more: vec![],
            };
            let row = r::Row {
                groups: vec![group],
                labels: true,
                accent: TabAccent::current(ctx),
                exit: false,
                reveal: None,
                more_tip: "More tools",
                handles: r::Handles {
                    button: &["tool:"],
                    button_rect: "tool-rect:",
                    split: "split:",
                    cell: &["cell:"],
                    collapsed: "collapsed:",
                    section: "section:",
                    section_target: "section-target:",
                    group: "group:",
                    running: "running:",
                    reveal: "reveal:",
                    more: "more:",
                    more_row: "more-row:",
                    collapsed_count: "collapsed-count",
                    more_count: "more-count",
                    trimmed_count: "trimmed-count",
                    drag: "drag:",
                    drag_remove: "drag-remove:",
                },
            };
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), r::GROUP_HEIGHT), Sense::hover());
            let actions = r::show(ui, &row, rect, &mut |_, _| false).actions;
            accessibility::name_unlabeled_focus(ui.ctx(), |focus| {
                rect.contains(focus.center())
                    .then(|| "Simulation tools".to_owned())
            });
            for action in actions {
                if let r::Action::Run { id, .. } = action {
                    match id.as_str() {
                        "setup" => self.navigate(Route::Setup(0)),
                        "preview" => self.load_surface(),
                        "mesh" => self.navigate(Route::Setup(2)),
                        "solve" => self.navigate(Route::Setup(5)),
                        "results" => self.navigate(Route::Setup(6)),
                        "fit" => self.fit(),
                        _ => {}
                    }
                }
            }
        });
        egui::Panel::bottom("run")
            .resizable(true)
            .default_size(150.0)
            .show(root, |ui| {
                egui::ScrollArea::horizontal()
                    .id_salt("workflow-stages")
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if let Some(stage) =
                                kit::StageBar::header(ui, self.stage, &STAGES, &[]).stage
                            {
                                self.navigate(Route::Setup(stage));
                            }
                        });
                    });
                if let Some(recovery) = &self.recovery {
                    ui.colored_label(Color32::LIGHT_RED, recovery);
                }
                ui.horizontal_wrapped(|ui| {
                    accessibility::status(ui, &self.status);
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
                egui::ScrollArea::vertical()
                    .id_salt("pane-content")
                    .show(ui, |ui| {
                        ui.push_id("diagnostics", |ui| {
                            ui.monospace(&self.detail);
                        });
                    });
            });
        if self.menu_bar.stage_list {
            egui::Panel::left("browser")
                .default_size(210.0)
                .show(root, |ui| {
                    let output = kit::browser::Browser::new(
                        &mut self.browser,
                        kit::browser::Style::default(),
                        0,
                    )
                    .keyboard(true)
                    .header(kit::browser::Header {
                        title: "Browser",
                        ..Default::default()
                    })
                    .show(ui, |rows| {
                        for (i, label) in STAGES.iter().enumerate() {
                            rows.row(kit::browser::Node {
                                id: i as u64,
                                key: label,
                                row: kit::Row {
                                    label,
                                    icon: "folder",
                                    selected: self.stage == i,
                                    ..Default::default()
                                },
                                ..Default::default()
                            });
                        }
                    });
                    let rows: Vec<_> = output
                        .drawn
                        .iter()
                        .map(|d| (d.rect, d.label.clone()))
                        .collect();
                    accessibility::name_unlabeled_focus(ui.ctx(), |rect| {
                        rows.iter()
                            .find(|(row, _)| row.contains(rect.center()))
                            .map(|(_, label)| label.clone())
                    });
                    for event in output.events {
                        if let kit::browser::Event::Click(id) = event {
                            self.navigate(Route::Setup(id as usize));
                        }
                    }
                    ui.checkbox(&mut self.visible, "Show surface");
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
        if self.preview_read.is_some() || self.job.is_some() || self.folder_pick.is_some() {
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
    fn selected_folder_and_typing_share_invalidation() {
        let mut picked = case_with_evidence();
        picked.finish_folder_pick(Ok(Some("new-case".into())));
        let mut typed = case_with_evidence();
        typed.set_case("new-case".into());
        assert_eq!(picked.case, typed.case);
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
        let (sender, receiver) = std::sync::mpsc::channel();
        app.folder_pick = Some(receiver);
        assert!(!app.case_editable());
        app.browse_case(&egui::Context::default());
        app.start(Command::Check);
        assert!(app.job.is_none());
        sender.send(Ok(Some("picked-case".into()))).unwrap();
        app.poll_folder_pick();
        assert_eq!(app.case, "picked-case");
        assert!(app.case_editable());
        let (sender, receiver) = std::sync::mpsc::channel();
        app.folder_pick = Some(receiver);
        drop(sender);
        app.poll_folder_pick();
        assert!(app.case_editable());
        assert!(app.folder_notice.as_ref().unwrap().contains("disconnected"));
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
        app.finish_folder_pick(Ok(Some(std::ffi::OsString::from_vec(vec![0xff]).into())));
        assert_eq!(app.case, "old-case");
        assert_eq!(app.detail, "saved diagnostics");
        assert!(app.folder_notice.unwrap().contains("UTF-8"));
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
                Route::Setup(6),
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
    fn material_setup_gear_is_named_material_setup() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let bounds = Rect::from_min_size(egui::Pos2::ZERO, vec2(1280.0, 800.0));
        let mut app = Workspace::default();
        app.navigate(Route::Setup(0));
        let tree = settle(&mut app, &ctx, bounds)
            .platform_output
            .accesskit_update
            .unwrap();
        let labels: Vec<_> = tree.nodes.iter().filter_map(|(_, n)| n.label()).collect();
        assert!(labels.contains(&"Material setup"), "{labels:?}");
        assert!(
            !labels.iter().any(|l| l.eq_ignore_ascii_case("settings")),
            "{labels:?}"
        );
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
        for geometry in [false, true] {
            let mut app = case_with_evidence();
            app.geometry_picker = geometry;
            app.folder_notice = Some("chooser open".into());
            let route = app.route();
            app.finish_folder_pick(Ok(None));
            assert!(app.folder_notice.is_none());
            assert_eq!(app.route(), route);
            assert_eq!(app.case, "old-case");
        }
    }

    #[test]
    fn step_picker_cancel_and_selection_are_non_destructive() {
        let mut app = case_with_evidence();
        app.geometry_picker = true;
        app.geometry = "old.step".into();
        app.finish_folder_pick(Ok(None));
        assert!(app.pending_geometry.is_none());
        app.finish_folder_pick(Ok(Some("new.step".into())));
        assert_eq!(app.pending_geometry.as_deref(), Some("new.step"));
        assert_eq!(app.geometry, "old.step");
        assert_eq!(app.case, "old-case");
        assert!(app.mesh.is_some());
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
