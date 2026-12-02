//! Menu bar (File, Edit, View, Case, Help), the Home button, the page-local
//! Back to Home link and the standard shortcuts. Every item runs an existing
//! backend; items without one are left out (see docs/accessibility.md).
use super::*;

pub(super) const OPENFOAM_URL: &str = "https://openfoam.org";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MenuCommand {
    Home,
    New,
    Open,
    Recent(usize),
    Templates,
    BoxExample,
    Save,
    SaveAs,
    SaveTemplate,
    Recover,
    Close,
    Quit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    TaskPane,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    FullScreen,
    DarkTheme,
    Preferences,
    Resume,
    CheckTools,
    LoadSurface,
    CancelOperation,
    // The toolbar's Solve (F8) and build the current stage (F7); not menu items.
    Solve,
    Build,
    SimulationHistory,
    CurrentResults,
    Shortcuts,
    UserGuide,
    WorkflowHelp,
    OpenFoamSite,
    ReportIssue,
    About,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Dialog {
    About,
    Shortcuts,
    UserGuide,
    WorkflowHelp,
    /// Help → Report an issue: the report, as it would be sent (#121).
    ReportIssue,
}

/// What About found about the OpenFOAM operations use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Found {
    pub(super) version: String,
    /// Read from the installation's own files; `None` when they don't say.
    pub(super) distribution: Option<fluidcraft::of::install::Distribution>,
    /// The installation folder (`WM_PROJECT_DIR`), for problem reports to
    /// keep only the part of a path below it.
    pub(super) project_dir: Option<std::path::PathBuf>,
}

impl Found {
    /// The About line: the version and the distribution as detected.
    pub(super) fn describe(&self) -> String {
        use fluidcraft::of::install::DETECTED_FROM;
        match self.distribution {
            Some(distribution) => format!(
                "OpenFOAM: {} ({} distribution, detected from {DETECTED_FROM})",
                self.version,
                distribution.label()
            ),
            None => format!(
                "OpenFOAM: {} (distribution not detected: the installation's etc/bashrc names no OpenFOAM website)",
                self.version
            ),
        }
    }
}

pub(super) enum Probe {
    Idle,
    Running(std::sync::mpsc::Receiver<Result<Found, String>>),
    Done(Result<Found, String>),
}

pub(super) struct State {
    pub(super) task_pane: bool,
    pub(super) dialog: Option<Dialog>,
    dialog_focused: bool,
    dialog_return: Option<egui::Id>,
    pub(super) openfoam: Probe,
    /// The `etc/bashrc` the probe ran in (None: the app's own environment).
    openfoam_probed: Option<Option<std::path::PathBuf>>,
    pub(super) home: Option<egui::Id>,
    help: Option<egui::Id>,
    pub(super) edit: Option<egui::Id>,
    // Last focused text field: Cut/Copy/Paste act on it after the menu closes.
    last_text: Option<egui::Id>,
    clipboard: Option<(egui::ViewportCommand, egui::Id)>,
    pub(super) opened_url: Option<String>,
    /// The problem report shown by Report an issue, paths removed.
    pub(super) report: String,
    /// The user guide section shown (Help → User guide).
    pub(super) guide_section: usize,
    /// The user guide's enabled controls last frame, in Tab order.
    guide_controls: Vec<egui::Id>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            task_pane: true,
            dialog: None,
            dialog_focused: false,
            dialog_return: None,
            openfoam: Probe::Idle,
            openfoam_probed: None,
            home: None,
            help: None,
            edit: None,
            last_text: None,
            clipboard: None,
            opened_url: None,
            report: String::new(),
            guide_section: 0,
            guide_controls: Vec::new(),
        }
    }
}

/// Shortcut text shown in the menus and in Help → Keyboard shortcuts.
pub(super) const SHORTCUTS: [(&str, &str); 20] = [
    ("New", "Ctrl+N"),
    ("Open document", "Ctrl+O"),
    ("Save", "Ctrl+S"),
    ("Save As", "Ctrl+Shift+S"),
    ("Close document", "Ctrl+W"),
    ("Quit", "Ctrl+Q"),
    (
        "Undo, Redo a setup change",
        "Ctrl+Z; Ctrl+Y or Ctrl+Shift+Z",
    ),
    ("Cut, Copy, Paste in a text field", "Ctrl+X, Ctrl+C, Ctrl+V"),
    ("Zoom in, out, reset", "Ctrl+Plus, Ctrl+Minus, Ctrl+0"),
    ("Full screen", "F11"),
    ("Keyboard shortcuts", "F1"),
    ("Home", "Alt+Home"),
    (
        "Build what the selected branch makes: preview or create the case, generate the mesh, or solve",
        super::toolbar::BUILD_SHORTCUT,
    ),
    (
        "Solve, or list what it needs",
        super::toolbar::SOLVE_SHORTCUT,
    ),
    (
        "Open the menu bar's menus",
        "Tab to File, Edit, View, Case or Help, then Enter",
    ),
    ("Move focus", "Tab, Shift+Tab"),
    ("Activate", "Enter, Space"),
    ("Close a menu or dialog", "Escape"),
    (
        "Focused number field",
        "Up, Down step it; Page Up, Page Down by ten steps",
    ),
    (
        "Focused surface camera",
        "Arrows orbit, Shift+arrows pan, Plus/Minus zoom, Home fits",
    ),
];

fn shortcut(command: MenuCommand) -> &'static str {
    match command {
        MenuCommand::New => "Ctrl+N",
        MenuCommand::Open => "Ctrl+O",
        MenuCommand::Save => "Ctrl+S",
        MenuCommand::SaveAs => "Ctrl+Shift+S",
        MenuCommand::Close => "Ctrl+W",
        MenuCommand::Quit => "Ctrl+Q",
        MenuCommand::Undo => "Ctrl+Z",
        MenuCommand::Redo => "Ctrl+Y",
        MenuCommand::Cut => "Ctrl+X",
        MenuCommand::Copy => "Ctrl+C",
        MenuCommand::Paste => "Ctrl+V",
        MenuCommand::ZoomIn => "Ctrl+Plus",
        MenuCommand::ZoomOut => "Ctrl+Minus",
        MenuCommand::ZoomReset => "Ctrl+0",
        MenuCommand::FullScreen => "F11",
        MenuCommand::Shortcuts => "F1",
        MenuCommand::Home => "Alt+Home",
        _ => "",
    }
}

fn item(
    ui: &mut egui::Ui,
    label: &str,
    command: MenuCommand,
    enabled: bool,
    chosen: &mut Option<MenuCommand>,
) {
    let text = shortcut(command);
    let mut button = egui::Button::new(label);
    if !text.is_empty() {
        button = button.shortcut_text(text);
    }
    let response = ui.add_enabled(enabled, button);
    // The name is the action; the shortcut is published separately so a
    // screen reader does not read it as part of the name.
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_label(label);
        if !text.is_empty() {
            node.set_keyboard_shortcut(text);
        }
    });
    if response.clicked() {
        *chosen = Some(command);
        ui.close();
    }
}

// A menu trigger announces that it opens a menu and whether it is open.
fn trigger<R>(ui: &egui::Ui, menu: &egui::InnerResponse<Option<R>>) {
    let open = menu.inner.is_some();
    ui.ctx().accesskit_node_builder(menu.response.id, |node| {
        node.set_has_popup(egui::accesskit::HasPopup::Menu);
        node.set_expanded(open);
    });
}

fn toggle(
    ui: &mut egui::Ui,
    label: &str,
    on: bool,
    command: MenuCommand,
    chosen: &mut Option<MenuCommand>,
) {
    let mut value = on;
    if ui.checkbox(&mut value, label).clicked() {
        *chosen = Some(command);
        ui.close();
    }
}

impl Workspace {
    fn modal_open(&self) -> bool {
        self.documents.prompting()
            || self.selection_pending()
            || self.menu_bar.dialog.is_some()
            || self.length_units.is_some()
            || self.prefs_dialog.is_open()
    }

    /// Standard shortcuts: modified keys, plus F1, F7, F8 and F11, which text
    /// editing does not use. F7 (Build) and F8 (Solve) are
    /// ignored while a text field or a value is being edited, so an
    /// unfinished entry never starts an operation.
    /// Zoom (Ctrl+Plus/Minus/0) and clipboard keys stay with egui.
    pub(super) fn accessibility_shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, KeyboardShortcut as S, Modifiers as M};
        if self.modal_open() {
            return;
        }
        let focused = ctx.memory(|m| m.focused());
        // Shift+S first: Ctrl+S would also match Ctrl+Shift+S.
        let table = [
            (S::new(M::COMMAND | M::SHIFT, Key::S), MenuCommand::SaveAs),
            (S::new(M::COMMAND, Key::S), MenuCommand::Save),
            (S::new(M::COMMAND, Key::N), MenuCommand::New),
            (S::new(M::COMMAND, Key::O), MenuCommand::Open),
            (S::new(M::COMMAND, Key::W), MenuCommand::Close),
            (S::new(M::COMMAND, Key::Q), MenuCommand::Quit),
            // Shift+Z first: Ctrl+Z would also match Ctrl+Shift+Z.
            (S::new(M::COMMAND | M::SHIFT, Key::Z), MenuCommand::Redo),
            (S::new(M::COMMAND, Key::Z), MenuCommand::Undo),
            (S::new(M::COMMAND, Key::Y), MenuCommand::Redo),
            (S::new(M::NONE, Key::F11), MenuCommand::FullScreen),
            (S::new(M::NONE, Key::F1), MenuCommand::Shortcuts),
            (S::new(M::ALT, Key::Home), MenuCommand::Home),
            (S::new(M::NONE, Key::F8), MenuCommand::Solve),
            (S::new(M::NONE, Key::F7), MenuCommand::Build),
        ];
        let editing = ctx.text_edit_focused();
        for (keys, command) in table {
            // A text field keeps its own Undo and Redo of the typing.
            let held = matches!(
                command,
                MenuCommand::Solve | MenuCommand::Build | MenuCommand::Undo | MenuCommand::Redo
            );
            if held && editing {
                continue;
            }
            if ctx.input_mut(|i| i.consume_shortcut(&keys)) {
                self.run_menu_command(command, ctx);
                // The focused control usually vanishes with its page; land on
                // the persistent File menu unless a dialog or another control
                // takes focus first.
                if command == MenuCommand::Home {
                    self.commands_return = Some((2, focused, None));
                }
                break;
            }
        }
    }

    pub(super) fn run_menu_command(&mut self, command: MenuCommand, ctx: &egui::Context) {
        match command {
            MenuCommand::Home => self.navigate(Route::Home),
            MenuCommand::New => self.file_new(ctx),
            MenuCommand::Open => self.file_open(ctx),
            MenuCommand::Recent(index) => self.choose_home(HomeAction::Recent(index), ctx),
            MenuCommand::Templates => self.choose_home(HomeAction::Templates, ctx),
            MenuCommand::BoxExample => self.choose_home(HomeAction::Box, ctx),
            MenuCommand::Save => self.file_save(ctx),
            MenuCommand::SaveAs => self.file_save_as(ctx),
            MenuCommand::SaveTemplate => self.save_template(ctx),
            MenuCommand::SimulationHistory => self.simulations.show = !self.simulations.show,
            MenuCommand::CurrentResults => self.use_current_results(),
            MenuCommand::Recover => self.file_recover(),
            MenuCommand::Close => self.file_close(ctx),
            // The window's close request runs the unsaved-changes and
            // operation-cleanup checks, as the title-bar close does.
            MenuCommand::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            MenuCommand::Undo => self.undo(),
            MenuCommand::Redo => self.redo(),
            MenuCommand::Cut | MenuCommand::Copy | MenuCommand::Paste => {
                if let Some(id) = self.menu_bar.last_text {
                    let request = match command {
                        MenuCommand::Cut => egui::ViewportCommand::RequestCut,
                        MenuCommand::Copy => egui::ViewportCommand::RequestCopy,
                        _ => egui::ViewportCommand::RequestPaste,
                    };
                    self.menu_bar.clipboard = Some((request, id));
                }
            }
            MenuCommand::TaskPane => self.menu_bar.task_pane = !self.menu_bar.task_pane,
            MenuCommand::ZoomIn => egui::gui_zoom::zoom_in(ctx),
            MenuCommand::ZoomOut => egui::gui_zoom::zoom_out(ctx),
            MenuCommand::ZoomReset => ctx.set_zoom_factor(1.0),
            MenuCommand::FullScreen => {
                let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
            }
            MenuCommand::Preferences => self.open_preferences(),
            MenuCommand::DarkTheme => {
                self.toggle_dark_theme();
                solidcraft_theme::set_dark(!solidcraft_theme::is_dark());
                solidcraft_theme::apply(ctx);
            }
            MenuCommand::Resume => self.choose_home(HomeAction::Resume, ctx),
            MenuCommand::CheckTools => self.start(Command::Check),
            MenuCommand::LoadSurface => self.load_surface(),
            MenuCommand::CancelOperation => {
                if let Some(job) = &self.job {
                    job.cancel();
                    self.status = "Cancellation requested; waiting for cleanup".into();
                }
            }
            // Setup pages only: the toolbar with Solve is there.
            MenuCommand::Solve if !self.home_page => self.toolbar_solve(),
            MenuCommand::Solve => {}
            MenuCommand::Build if !self.home_page => self.build_stage(),
            MenuCommand::Build => {}
            MenuCommand::Shortcuts => self.open_dialog(Dialog::Shortcuts),
            MenuCommand::WorkflowHelp => self.open_dialog(Dialog::WorkflowHelp),
            MenuCommand::UserGuide => {
                self.menu_bar.guide_section = 0;
                self.menu_bar.guide_controls.clear();
                self.open_dialog(Dialog::UserGuide);
                self.status = format!("User guide opened. {}", user_guide::position(0));
            }
            MenuCommand::About => {
                self.open_dialog(Dialog::About);
                // Probe the OpenFOAM operations would use; again if that changed.
                self.openfoam.refresh();
                let bashrc = self.openfoam_install().bashrc().map(Into::into);
                let same = self.menu_bar.openfoam_probed.as_ref() == Some(&bashrc);
                if !(same
                    && matches!(
                        self.menu_bar.openfoam,
                        Probe::Done(Ok(_)) | Probe::Running(_)
                    ))
                {
                    self.menu_bar.openfoam = match self.openfoam_check_blocked(bashrc.as_deref()) {
                        Some(reason) => Probe::Done(Err(reason)),
                        None => Probe::Running(probe_openfoam(bashrc.clone())),
                    };
                    self.menu_bar.openfoam_probed = Some(bashrc);
                }
            }
            MenuCommand::OpenFoamSite => self.open_link(OPENFOAM_URL),
            MenuCommand::ReportIssue => {
                self.menu_bar.report = self.problem_report();
                self.menu_bar.guide_controls.clear();
                self.open_dialog(Dialog::ReportIssue);
                self.status = "Report an issue: check the report before sending it".into();
            }
        }
    }

    fn open_dialog(&mut self, dialog: Dialog) {
        self.menu_bar.dialog = Some(dialog);
        self.menu_bar.dialog_focused = false;
        self.menu_bar.dialog_return = self.menu_bar.help.or(self.commands_focus);
    }

    /// The problem report as Report an issue shows and sends it: versions,
    /// the last status and log, local paths and the user's name removed.
    pub(super) fn problem_report(&self) -> String {
        use fluidcraft::problem_report::{Report, Scrub};
        let openfoam = match &self.menu_bar.openfoam {
            Probe::Done(Ok(found)) => found.describe().trim_start_matches("OpenFOAM: ").to_owned(),
            _ => "not checked (Help → About Fluidcraft checks it)".to_owned(),
        };
        let study = self.documents.study.as_ref().map(|(_, root)| root.clone());
        let case = std::path::PathBuf::from(&self.case);
        let mut named: Vec<(&std::path::Path, &str)> = vec![(case.as_path(), "case folder")];
        if let Some(study) = &study {
            named.push((study.as_path(), "study folder"));
        }
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        let user = std::env::var("USER").ok();
        let openfoam_root = match &self.menu_bar.openfoam {
            Probe::Done(Ok(found)) => found.project_dir.clone(),
            _ => None,
        };
        let mut scrub =
            Scrub::new(&named, home.as_deref(), user.as_deref()).with_host(host_name().as_deref());
        if let Some(root) = &openfoam_root {
            scrub = scrub.with_openfoam(root);
        }
        Report {
            fluidcraft: env!("CARGO_PKG_VERSION").into(),
            os: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
            openfoam,
            status: self.status.clone(),
            log: self.detail.clone(),
        }
        .text(&scrub)
    }

    pub(super) fn open_link(&mut self, url: &str) {
        self.open_url(url, url);
    }

    /// Open `url` in the browser; the status names it as `shown`.
    fn open_url(&mut self, url: &str, shown: &str) {
        self.menu_bar.opened_url = Some(url.to_owned());
        #[cfg(not(test))]
        let result = std::process::Command::new("xdg-open")
            .arg(url)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map(|mut child| {
                // Reap the opener; the browser itself outlives it.
                std::thread::spawn(move || child.wait());
            });
        #[cfg(test)]
        let result: std::io::Result<()> = Ok(());
        self.status = match result {
            Ok(()) => format!("Opening {shown} in the web browser"),
            Err(error) => format!("Could not open {shown}: {error}"),
        };
    }

    /// The page-local Back link, only on the New and Templates pages.
    pub(super) fn back_link(&mut self, ui: &mut egui::Ui) {
        if !matches!(self.route(), Route::New | Route::Templates) {
            return;
        }
        let link = ui.add_enabled(self.navigation_enabled(), egui::Link::new("Back to Home"));
        if link.clicked() {
            let had_focus = link.has_focus();
            self.navigate(Route::Home);
            // The link vanishes with its page: keep keyboard focus on Home.
            if had_focus {
                self.commands_return = Some((2, Some(link.id), self.menu_bar.home));
            }
        }
    }

    pub(super) fn menu_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let focused = ctx.memory(|m| m.focused());
        if let Some(id) = focused {
            if egui::text_edit::TextEditState::load(&ctx, id).is_some() {
                self.menu_bar.last_text = Some(id);
            }
        }
        if let Some((request, id)) = self.menu_bar.clipboard.take() {
            ctx.memory_mut(|m| m.request_focus(id));
            ctx.send_viewport_cmd(request);
        }
        let text_target = self
            .menu_bar
            .last_text
            .filter(|id| ctx.read_response(*id).is_some_and(|r| r.enabled()));
        // Home: a house icon outside the menus, always present.
        let (rect, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
        let home = ui
            .add_enabled_ui(self.navigation_enabled(), |ui| {
                kit::icon_button_at(ui, rect, "home", "Home")
            })
            .inner;
        self.menu_bar.home = Some(home.id);
        let mut chosen = home.clicked().then_some(MenuCommand::Home);
        let mut open = None;
        let navigation = self.navigation_enabled();
        let editable = self.case_editable();
        egui::MenuBar::new().ui(ui, |ui| {
            let file = ui.menu_button("File", |ui| {
                item(
                    ui,
                    "New",
                    MenuCommand::New,
                    self.file_new_enabled(),
                    &mut chosen,
                );
                item(
                    ui,
                    "New from template…",
                    MenuCommand::Templates,
                    navigation,
                    &mut chosen,
                );
                item(
                    ui,
                    "Open…",
                    MenuCommand::Open,
                    self.file_new_enabled(),
                    &mut chosen,
                );
                ui.add_enabled_ui(navigation && !self.recent.is_empty(), |ui| {
                    let sub = ui.menu_button("Open Recent", |ui| {
                        for (index, (name, present)) in
                            self.recent_entries().into_iter().enumerate()
                        {
                            item(ui, &name, MenuCommand::Recent(index), present, &mut chosen);
                        }
                    });
                    trigger(ui, &sub);
                });
                item(
                    ui,
                    "Box baseline example",
                    MenuCommand::BoxExample,
                    navigation,
                    &mut chosen,
                );
                ui.separator();
                item(
                    ui,
                    "Save",
                    MenuCommand::Save,
                    self.file_save_enabled(),
                    &mut chosen,
                );
                item(
                    ui,
                    "Save As…",
                    MenuCommand::SaveAs,
                    self.file_save_as_enabled(),
                    &mut chosen,
                );
                item(
                    ui,
                    "Save setup as template…",
                    MenuCommand::SaveTemplate,
                    self.save_template_enabled(),
                    &mut chosen,
                );
                item(
                    ui,
                    "Recover…",
                    MenuCommand::Recover,
                    self.file_new_enabled(),
                    &mut chosen,
                );
                ui.separator();
                item(
                    ui,
                    "Close",
                    MenuCommand::Close,
                    self.file_new_enabled(),
                    &mut chosen,
                );
                item(ui, "Quit", MenuCommand::Quit, true, &mut chosen);
            });
            self.commands_focus = Some(file.response.id);
            trigger(ui, &file);
            open = open.or(file.inner.is_some().then_some(file.response.id));
            let edit = ui.menu_button("Edit", |ui| {
                // Named after the command they act on (docs/adr/0015).
                let undo = super::commands::undo_label(&self.history);
                let undo_enabled = self.undo_enabled();
                item(ui, &undo, MenuCommand::Undo, undo_enabled, &mut chosen);
                let redo = super::commands::redo_label(&self.history);
                let redo_enabled = self.redo_enabled();
                item(ui, &redo, MenuCommand::Redo, redo_enabled, &mut chosen);
                ui.separator();
                let text = text_target.is_some();
                item(ui, "Cut", MenuCommand::Cut, text, &mut chosen);
                item(ui, "Copy", MenuCommand::Copy, text, &mut chosen);
                item(ui, "Paste", MenuCommand::Paste, text, &mut chosen);
                ui.separator();
                item(
                    ui,
                    "Preferences…",
                    MenuCommand::Preferences,
                    true,
                    &mut chosen,
                );
            });
            self.menu_bar.edit = Some(edit.response.id);
            trigger(ui, &edit);
            open = open.or(edit.inner.is_some().then_some(edit.response.id));
            let view = ui.menu_button("View", |ui| {
                toggle(
                    ui,
                    "Task pane",
                    self.menu_bar.task_pane,
                    MenuCommand::TaskPane,
                    &mut chosen,
                );
                ui.separator();
                item(ui, "Zoom in", MenuCommand::ZoomIn, true, &mut chosen);
                item(ui, "Zoom out", MenuCommand::ZoomOut, true, &mut chosen);
                item(ui, "Reset zoom", MenuCommand::ZoomReset, true, &mut chosen);
                item(
                    ui,
                    "Full screen",
                    MenuCommand::FullScreen,
                    true,
                    &mut chosen,
                );
                toggle(
                    ui,
                    "Dark theme",
                    solidcraft_theme::is_dark(),
                    MenuCommand::DarkTheme,
                    &mut chosen,
                );
                ui.separator();
                let sub = ui.menu_button("Camera and surface", |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(360.0)
                        .show(ui, |ui| self.camera_controls(ui));
                });
                trigger(ui, &sub);
            });
            trigger(ui, &view);
            open = open.or(view.inner.is_some().then_some(view.response.id));
            let case = ui.menu_button("Case", |ui| {
                // No setup steps here: the Design study tree is the keyboard
                // route into setup (#146).
                item(
                    ui,
                    "Resume current setup",
                    MenuCommand::Resume,
                    navigation,
                    &mut chosen,
                );
                ui.separator();
                item(
                    ui,
                    "Check OpenFOAM tools",
                    MenuCommand::CheckTools,
                    editable,
                    &mut chosen,
                );
                item(
                    ui,
                    "Load generated surface",
                    MenuCommand::LoadSurface,
                    editable,
                    &mut chosen,
                );
                item(
                    ui,
                    "Cancel operation",
                    MenuCommand::CancelOperation,
                    self.job.is_some(),
                    &mut chosen,
                );
                ui.separator();
                toggle(
                    ui,
                    "Simulation history",
                    self.simulations.show,
                    MenuCommand::SimulationHistory,
                    &mut chosen,
                );
                item(
                    ui,
                    "Use current case results",
                    MenuCommand::CurrentResults,
                    self.current_results_enabled(),
                    &mut chosen,
                );
            });
            trigger(ui, &case);
            open = open.or(case.inner.is_some().then_some(case.response.id));
            let help = ui.menu_button("Help", |ui| {
                item(ui, "User guide", MenuCommand::UserGuide, true, &mut chosen);
                item(
                    ui,
                    "Keyboard shortcuts",
                    MenuCommand::Shortcuts,
                    true,
                    &mut chosen,
                );
                item(
                    ui,
                    "Status and workflow help",
                    MenuCommand::WorkflowHelp,
                    true,
                    &mut chosen,
                );
                ui.separator();
                item(
                    ui,
                    "openfoam.org website",
                    MenuCommand::OpenFoamSite,
                    true,
                    &mut chosen,
                );
                item(
                    ui,
                    "Report an issue",
                    MenuCommand::ReportIssue,
                    true,
                    &mut chosen,
                );
                ui.separator();
                item(
                    ui,
                    "About Fluidcraft",
                    MenuCommand::About,
                    true,
                    &mut chosen,
                );
            });
            self.menu_bar.help = Some(help.response.id);
            trigger(ui, &help);
            open = open.or(help.inner.is_some().then_some(help.response.id));
        });
        // Choosing an item (or Escape) closes the menu and egui drops focus
        // with the vanished item. Return it to that menu's trigger unless the
        // action or the user focuses something else in the meantime.
        let focused = ctx.memory(|m| m.focused());
        if let (Some(trigger), None) = (self.menu_trigger, open) {
            self.commands_return = Some((2, focused.filter(|id| *id != trigger), Some(trigger)));
        }
        self.commands_open = open.is_some();
        self.menu_trigger = open;
        if let Some(command) = chosen {
            self.run_menu_command(command, &ctx);
            if matches!(
                command,
                MenuCommand::Cut | MenuCommand::Copy | MenuCommand::Paste
            ) {
                // Focus goes back to the text field, not the Edit menu.
                self.commands_return = None;
            }
        }
        self.dialog(&ctx);
        self.preferences_dialog(&ctx);
        if let Some((frames, item, target)) = self.commands_return.take() {
            let focused = ctx.memory(|m| m.focused());
            // Drop the return if a menu reopened or another control took focus.
            let moved_on = self.commands_open || (focused.is_some() && focused != item);
            let target = target.or(self.commands_focus);
            if !moved_on && frames > 1 {
                self.commands_return = Some((frames - 1, item, target));
                ctx.request_repaint();
            } else if let (false, Some(target)) = (moved_on, target) {
                ctx.memory_mut(|m| m.request_focus(target));
            }
        }
        if self.restore_commands_focus > 0 {
            self.restore_commands_focus -= 1;
            if let (0, Some(file)) = (self.restore_commands_focus, self.commands_focus) {
                ctx.memory_mut(|m| m.request_focus(file));
            }
            ctx.request_repaint();
        }
    }

    fn dialog(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.menu_bar.dialog else {
            return;
        };
        if let Probe::Running(receiver) = &self.menu_bar.openfoam {
            match receiver.try_recv() {
                Ok(result) => self.menu_bar.openfoam = Probe::Done(result),
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100))
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.menu_bar.openfoam = Probe::Done(Err("detection stopped".into()))
                }
            }
        }
        let title = match dialog {
            Dialog::About => "About Fluidcraft",
            Dialog::Shortcuts => "Keyboard shortcuts",
            Dialog::WorkflowHelp => "Status and workflow help",
            Dialog::UserGuide => "User guide",
            Dialog::ReportIssue => "Report an issue",
        };
        // Own Tab before egui's traversal can carry focus out of the modal (it
        // wraps to the menu bar). Close is the only control, except in the user
        // guide, where Tab cycles through its enabled buttons.
        let tab = ctx.input_mut(|i| {
            // Shift first: the plain pattern also matches Shift+Tab.
            if i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab) {
                Some(false)
            } else if i.consume_key(egui::Modifiers::NONE, egui::Key::Tab) {
                Some(true)
            } else {
                None
            }
        });
        if tab.is_some() {
            let focused = ctx.memory(|m| m.focused());
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
            let controls = &self.menu_bar.guide_controls;
            let several = matches!(dialog, Dialog::UserGuide | Dialog::ReportIssue);
            if let (true, Some(forward), false) = (several, tab, controls.is_empty()) {
                let at = focused.and_then(|id| controls.iter().position(|c| *c == id));
                let n = controls.len();
                let next = match (at, forward) {
                    (Some(at), true) => (at + 1) % n,
                    (Some(at), false) => (at + n - 1) % n,
                    (None, true) => 0,
                    (None, false) => n - 1,
                };
                let target = controls[next];
                ctx.memory_mut(|m| m.request_focus(target));
            }
        }
        // The user guide and the report have several buttons; the other
        // dialogs only Close.
        let several = matches!(dialog, Dialog::UserGuide | Dialog::ReportIssue);
        let tab = tab.is_some() && !several;
        let first = !std::mem::replace(&mut self.menu_bar.dialog_focused, true);
        let mut close = false;
        let mut close_id = None;
        let mut guide_controls = Vec::new();
        let mut guide_default = None;
        let modal = egui::Modal::new(egui::Id::unique(("menu-dialog", title))).show(ctx, |ui| {
            ui.set_max_width(520.0);
            ui.heading(title);
            ui.ctx().accesskit_node_builder(ui.scope_id(), |node| {
                node.set_role(egui::accesskit::Role::Dialog);
                node.set_label(title);
            });
            match dialog {
                Dialog::About => {
                    ui.label(format!("Fluidcraft {}", env!("CARGO_PKG_VERSION")));
                    let openfoam = match &self.menu_bar.openfoam {
                        Probe::Idle | Probe::Running(_) => "OpenFOAM: detecting…".to_owned(),
                        Probe::Done(Ok(found)) => found.describe(),
                        Probe::Done(Err(error)) => format!("OpenFOAM: not detected ({error})"),
                    };
                    accessibility::status(ui, &openfoam);
                }
                Dialog::WorkflowHelp => {
                    accessibility::status(ui, &self.status);
                    if let Some(message) = &self.recovery {
                        ui.label(message);
                    }
                    ui.label("Geometry, domain, boundary and material inputs precede case creation. Mesh and Solve are explicit operations. Results inspects saved fields without launching a solver. Supported domain controls generate a box or the exterior of one solid; arbitrary patch roles and internal-volume extraction are unsupported.");
                    if !self.detail.is_empty() {
                        egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                            ui.monospace(&self.detail);
                        });
                    }
                }
                Dialog::UserGuide => {
                    let all = user_guide::sections();
                    let last = all.len().saturating_sub(1);
                    let index = self.menu_bar.guide_section.min(last);
                    // A polite live region: moving to another section reads it out.
                    accessibility::status(ui, &user_guide::position(index));
                    if let Some(section) = all.get(index) {
                        ui.add_space(4.0);
                        for paragraph in &section.paragraphs {
                            ui.label(paragraph);
                        }
                    }
                    ui.add_space(8.0);
                    let mut moved = None;
                    ui.horizontal(|ui| {
                        let previous =
                            ui.add_enabled(index > 0, egui::Button::new("Previous section"));
                        let next =
                            ui.add_enabled(index < last, egui::Button::new("Next section"));
                        if previous.clicked() {
                            moved = Some(index - 1);
                        }
                        if next.clicked() {
                            moved = Some(index + 1);
                        }
                        for (button, enabled) in [(&previous, index > 0), (&next, index < last)] {
                            if enabled {
                                guide_controls.push(button.id);
                            }
                        }
                        guide_default = if index < last {
                            Some(next.id)
                        } else if index > 0 {
                            Some(previous.id)
                        } else {
                            None
                        };
                    });
                    if let Some(moved) = moved {
                        self.menu_bar.guide_section = moved;
                    }
                }
                Dialog::ReportIssue => {
                    use fluidcraft::problem_report::{draft_url, Destination};
                    let draft = self.prefs.problem_reports == Destination::GithubDraft;
                    ui.label(if draft {
                        "This is everything the report says. Open GitHub draft fills in an issue in the Fluidcraft repository in your web browser; check it there and send it yourself. Who can read it depends on that repository."
                    } else {
                        "This is everything the report says. Fluidcraft has no private address for reports yet: copy the report and send it to the maintainers privately (SECURITY.md). To file a GitHub issue draft instead, choose it in Preferences → Security."
                    });
                    ui.label("Paths on this computer (all of them below your home folder), your user name, the computer's name and process ids are removed. Add what you did and what you expected at the top.");
                    egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                        ui.monospace(&self.menu_bar.report);
                    });
                    ui.horizontal(|ui| {
                        let copy = ui.button("Copy report");
                        guide_controls.push(copy.id);
                        guide_default = Some(copy.id);
                        if copy.clicked() {
                            ui.ctx().copy_text(self.menu_bar.report.clone());
                            self.status = "Report copied".into();
                        }
                        if draft {
                            let open = ui.button("Open GitHub draft");
                            guide_controls.push(open.id);
                            if open.clicked() {
                                let url = draft_url("Problem report", &self.menu_bar.report);
                                self.open_url(&url, "the GitHub draft (check it before sending)");
                            }
                        }
                    });
                }
                Dialog::Shortcuts => {
                    egui::Grid::new("shortcuts").num_columns(2).show(ui, |ui| {
                        for (action, keys) in SHORTCUTS {
                            ui.label(action);
                            ui.label(keys);
                            ui.end_row();
                        }
                    });
                }
            }
            let button = ui.button("Close");
            close = button.clicked();
            close_id = Some(button.id);
            if several {
                guide_controls.push(button.id);
                // Focus starts on Next section and never leaves the guide's
                // enabled buttons (a button that just became disabled hands it on).
                let focused = ui.ctx().memory(|m| m.focused());
                let inside = focused.is_some_and(|id| guide_controls.contains(&id));
                if (first || !inside) && !close {
                    ui.ctx()
                        .memory_mut(|m| m.request_focus(guide_default.unwrap_or(button.id)));
                }
            } else if (first || tab || !button.has_focus()) && !close {
                button.request_focus();
            }
        });
        self.menu_bar.guide_controls = guide_controls;
        if close || modal.should_close() {
            self.menu_bar.dialog = None;
            // The control that had focus vanishes with the dialog: in the user
            // guide that may be a section button rather than Close.
            let focused = ctx.memory(|m| m.focused());
            let item = match focused {
                Some(id) if self.menu_bar.guide_controls.contains(&id) => Some(id),
                _ => close_id,
            };
            self.commands_return = Some((2, item, self.menu_bar.dialog_return.take()));
        }
    }
}

/// The version of the OpenFOAM in `bashrc` (as Mesh and Solve load it), or
/// of one already on `PATH`.
fn probe_openfoam(
    bashrc: Option<std::path::PathBuf>,
) -> std::sync::mpsc::Receiver<Result<Found, String>> {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let result = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())
            .and_then(|runtime| {
                runtime
                    .block_on(async {
                        let environment = match &bashrc {
                            Some(bashrc) => {
                                fluidcraft::launch::Environment::from_bashrc(bashrc).await?
                            }
                            None => Default::default(),
                        };
                        // The installation this environment runs, named by
                        // its own files rather than guessed from the version.
                        let project = environment
                            .get(fluidcraft::launch::PROJECT_DIR_VAR)
                            .map(std::path::PathBuf::from)
                            .or_else(|| {
                                std::env::var_os(fluidcraft::launch::PROJECT_DIR_VAR)
                                    .map(Into::into)
                            });
                        let version = fluidcraft::launch::with_environment(
                            environment,
                            fluidcraft::of::openfoam_version(),
                        )
                        .await?;
                        let distribution = project
                            .as_deref()
                            .and_then(fluidcraft::of::install::detected_distribution);
                        anyhow::Ok(Found {
                            version,
                            distribution,
                            project_dir: project,
                        })
                    })
                    .map_err(|e| e.to_string())
            });
        let _ = sender.send(result);
    });
    receiver
}

/// This computer's name, for problem reports to remove.
pub(super) fn host_name() -> Option<String> {
    #[cfg(unix)]
    {
        let mut buffer = [0u8; 256];
        // SAFETY: the buffer is valid for its length; gethostname writes at
        // most that many bytes.
        let result = unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len()) };
        if result == 0 {
            let end = buffer.iter().position(|b| *b == 0).unwrap_or(buffer.len());
            let name = String::from_utf8_lossy(&buffer[..end]).trim().to_owned();
            if !name.is_empty() {
                return Some(name);
            }
        }
        None
    }
    #[cfg(not(unix))]
    {
        std::env::var("COMPUTERNAME").ok()
    }
}
