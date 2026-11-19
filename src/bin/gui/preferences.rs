//! App-wide Preferences (Edit → Preferences…): settings that persist across
//! sessions and documents in a per-user file under the platform config
//! directory. Per-case settings never live here, and nothing here is written
//! into a case document. Every setting shown takes effect; see
//! docs/accessibility.md for what was left out and why.
use super::*;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub(super) const FILE_NAME: &str = "preferences.json";
pub(super) const RANKS: std::ops::RangeInclusive<usize> = 1..=256;
pub(super) const SCALE: std::ops::RangeInclusive<f32> = 0.75..=2.0;
pub(super) const INTERVAL: std::ops::RangeInclusive<u64> = 10..=3600;
pub(super) const RECENT: std::ops::RangeInclusive<usize> = 1..=50;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    const ALL: [Theme; 3] = [Theme::System, Theme::Light, Theme::Dark];
    fn label(self) -> &'static str {
        match self {
            Theme::System => "System",
            Theme::Light => "Light",
            Theme::Dark => "Dark",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Preferences {
    pub(super) theme: Theme,
    pub(super) ui_scale: f32,
    pub(super) reduce_motion: bool,
    /// Read at start-up: eframe fixes the present mode when the window opens.
    pub(super) vsync: bool,
    /// MSAA sample count (0 or 4; wgpu guarantees 4), read at start-up.
    pub(super) msaa: u16,
    /// Rank count a new case starts with; each case keeps its own value.
    pub(super) default_ranks: usize,
    pub(super) default_case_folder: String,
    /// OpenFOAM's `etc/bashrc`, sourced for meshing and solving; empty uses
    /// an already-loaded OpenFOAM or a common install location.
    pub(super) openfoam_bashrc: String,
    pub(super) recovery_interval_secs: u64,
    pub(super) recent_limit: usize,
    pub(super) recent: Vec<String>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            ui_scale: 1.0,
            reduce_motion: false,
            vsync: true,
            msaa: 0,
            default_ranks: 1,
            default_case_folder: String::new(),
            openfoam_bashrc: String::new(),
            recovery_interval_secs: 30,
            recent_limit: 12,
            recent: Vec::new(),
        }
    }
}

impl Preferences {
    /// Clamp every value into its supported range, so a hand-edited file can
    /// never set something the dialog could not.
    pub(super) fn sanitized(mut self) -> Self {
        self.ui_scale = if self.ui_scale.is_finite() {
            self.ui_scale.clamp(*SCALE.start(), *SCALE.end())
        } else {
            1.0
        };
        self.msaa = if self.msaa >= 4 { 4 } else { 0 };
        self.openfoam_bashrc = self.openfoam_bashrc.trim().to_string();
        self.default_ranks = self.default_ranks.clamp(*RANKS.start(), *RANKS.end());
        self.recovery_interval_secs = self
            .recovery_interval_secs
            .clamp(*INTERVAL.start(), *INTERVAL.end());
        self.recent_limit = self.recent_limit.clamp(*RECENT.start(), *RECENT.end());
        let mut seen = std::collections::HashSet::new();
        self.recent.retain(|entry| seen.insert(entry.clone()));
        self.recent.truncate(self.recent_limit);
        self
    }
    pub(super) fn recovery_interval(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.recovery_interval_secs)
    }
}

/// `$XDG_CONFIG_HOME/fluidcraft/preferences.json`, else `$HOME/.config/…`.
pub(super) fn default_path() -> Option<PathBuf> {
    path_from(
        std::env::var_os("XDG_CONFIG_HOME"),
        std::env::var_os("HOME"),
    )
}

/// Relative values are ignored, as the XDG base-directory spec requires.
pub(super) fn path_from(
    xdg: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
) -> Option<PathBuf> {
    xdg.map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            home.map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|h| h.join(".config"))
        })
        .map(|base| base.join("fluidcraft").join(FILE_NAME))
}

/// Where preferences go when they change.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Store {
    /// Kept in memory without a notice (tests).
    Memory,
    /// Written to this file.
    File(PathBuf),
    /// Not written this session; the reason is announced when saving.
    SessionOnly(String),
}

pub(super) const NO_FOLDER: &str = "Preferences are kept for this session only (no config folder)";

/// Load from the platform location, or keep preferences for this session.
pub(super) fn startup() -> (Preferences, Option<String>, Store) {
    match default_path() {
        Some(path) => load(&path),
        None => (
            Preferences::default(),
            Some(NO_FOLDER.into()),
            Store::SessionOnly(NO_FOLDER.into()),
        ),
    }
}

/// Missing file: defaults, silently. Corrupt file (including invalid UTF-8):
/// defaults and a notice; the file is renamed aside, never deleted. A file
/// that cannot be read at all (permissions, I/O): defaults, a notice, and no
/// saving this session, so the file is never overwritten unseen.
pub(super) fn load(path: &Path) -> (Preferences, Option<String>, Store) {
    let store = Store::File(path.to_owned());
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return (Preferences::default(), None, store)
        }
        Err(e) => {
            let note = format!(
                "Preferences could not be read ({e}); defaults are in use and changes are kept for this session only"
            );
            return (
                Preferences::default(),
                Some(note.clone()),
                Store::SessionOnly(note),
            );
        }
    };
    match serde_json::from_slice::<Preferences>(&bytes) {
        Ok(prefs) => (prefs.sanitized(), None, store),
        Err(e) => {
            let kept = corrupt_sidecar(path);
            let note = match std::fs::rename(path, &kept) {
                Ok(()) => format!(
                    "the corrupt file was kept as {}",
                    kept.file_name().unwrap_or_default().to_string_lossy()
                ),
                Err(_) => "the corrupt file was left in place".to_owned(),
            };
            (
                Preferences::default(),
                Some(format!("Preferences were reset to defaults: {e}; {note}")),
                store,
            )
        }
    }
}

/// `preferences.json.corrupt.<n>`: the first number not yet used, so an
/// earlier corrupt file is never replaced.
fn corrupt_sidecar(path: &Path) -> PathBuf {
    (1..)
        .map(|n| path.with_extension(format!("json.corrupt.{n}")))
        .find(|candidate| !candidate.exists())
        .expect("unbounded")
}

/// Write atomically: a crash never leaves a half-written file.
pub(super) fn save(path: &Path, prefs: &Preferences) -> anyhow::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("preferences path has no folder"))?;
    std::fs::create_dir_all(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer_pretty(&mut file, prefs)?;
    std::io::Write::write_all(&mut file, b"\n")?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}

/// Start-up options that eframe fixes when the window opens.
pub(super) fn native_options(prefs: &Preferences, options: &mut eframe::NativeOptions) {
    options.multisampling = prefs.msaa;
    options.wgpu_options.surface.present_mode = if prefs.vsync {
        eframe::wgpu::PresentMode::AutoVsync
    } else {
        eframe::wgpu::PresentMode::AutoNoVsync
    };
}

/// The open dialog: an editable draft, applied only by OK or Apply.
/// The OpenFOAM selection for one Preferences value, looked up once per value:
/// the lookup reads the environment and probes several install locations,
/// too much for every frame. [`refresh`](Self::refresh) looks again.
#[derive(Default)]
pub(super) struct InstallCache {
    cached: std::cell::RefCell<Option<(String, fluidcraft::launch::Install, bool)>>,
    lookups: std::cell::Cell<usize>,
}

impl InstallCache {
    /// The install `preferred` (Preferences → OpenFOAM, empty = automatic)
    /// selects, and whether a preferred file is missing.
    pub(super) fn get(&self, preferred: &str) -> (fluidcraft::launch::Install, bool) {
        let preferred = preferred.trim();
        if let Some((key, install, missing)) = &*self.cached.borrow() {
            if key == preferred {
                return (install.clone(), *missing);
            }
        }
        self.lookups.set(self.lookups.get() + 1);
        let install = fluidcraft::launch::select_for_host(
            (!preferred.is_empty()).then(|| Path::new(preferred)),
        );
        let missing = matches!(&install, fluidcraft::launch::Install::Preferred(p) if !p.is_file());
        *self.cached.borrow_mut() = Some((preferred.to_owned(), install.clone(), missing));
        (install, missing)
    }
    /// Forget the cached lookup; the next [`get`](Self::get) looks again.
    pub(super) fn refresh(&self) {
        self.cached.borrow_mut().take();
    }
    #[cfg(all(test, feature = "gui-tests"))]
    pub(super) fn lookups(&self) -> usize {
        self.lookups.get()
    }
}

pub(super) struct Dialog {
    pub(super) draft: Preferences,
    install: InstallCache,
    focused: bool,
    // Focusable controls in drawing order last frame, for contained Tab.
    order: Vec<egui::Id>,
    return_to: Option<egui::Id>,
}

impl Workspace {
    /// Apply the settings that act at run time. Called every frame; cheap.
    pub(super) fn apply_preferences(&mut self, ctx: &egui::Context) {
        if let Some(dark) = wanted_dark(self.prefs.theme, ctx.system_theme()) {
            if dark != solidcraft_theme::is_dark() {
                solidcraft_theme::set_dark(dark);
            }
        }
        let reduce = self.prefs.reduce_motion;
        let default = egui::Style::default();
        ctx.global_style_mut(|style| {
            if reduce {
                style.animation_time = 0.0;
                style.scroll_animation = egui::style::ScrollAnimation::none();
            } else if style.animation_time == 0.0 {
                style.animation_time = default.animation_time;
                style.scroll_animation = default.scroll_animation;
            }
        });
        if self.prefs_scale_pending {
            self.prefs_scale_pending = false;
            ctx.set_zoom_factor(self.prefs.ui_scale);
        }
    }

    /// Persist the preferences with the current recent list. Returns the
    /// outcome to announce, or None when there is nothing to say.
    pub(super) fn save_preferences(&mut self) -> SaveOutcome {
        self.prefs.recent = self.recent.clone();
        match &self.prefs_store {
            Store::Memory => SaveOutcome::Applied,
            Store::SessionOnly(note) => SaveOutcome::Failed(note.clone()),
            Store::File(path) => match save(path, &self.prefs) {
                Ok(()) => SaveOutcome::Written,
                Err(e) => SaveOutcome::Failed(format!("Preferences could not be saved: {e}")),
            },
        }
    }

    /// Recent-list updates only speak up when saving fails.
    pub(super) fn save_recent(&mut self) {
        if let (SaveOutcome::Failed(note), Store::File(_)) =
            (self.save_preferences(), &self.prefs_store)
        {
            self.status = note;
        }
    }

    pub(super) fn open_preferences(&mut self) {
        self.prefs_dialog = Some(Dialog {
            draft: self.prefs.clone(),
            install: Default::default(),
            focused: false,
            order: Vec::new(),
            return_to: self.menu_bar.edit.or(self.commands_focus),
        });
    }

    fn commit_preferences(&mut self, draft: Preferences) {
        let mut draft = draft.sanitized();
        draft.recent = self.recent.clone();
        if draft.ui_scale != self.prefs.ui_scale {
            self.prefs_scale_pending = true;
        }
        let restart = draft.vsync != self.prefs.vsync || draft.msaa != self.prefs.msaa;
        self.prefs = draft;
        self.recent.truncate(self.prefs.recent_limit);
        let restart = if restart {
            "; graphics changes apply on restart"
        } else {
            ""
        };
        self.status = match self.save_preferences() {
            SaveOutcome::Written => format!("Preferences saved{restart}"),
            SaveOutcome::Applied => format!("Preferences applied{restart}"),
            SaveOutcome::Failed(note) => note,
        };
    }

    pub(super) fn preferences_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.prefs_dialog.take() else {
            return;
        };
        let popup = egui::Popup::is_any_open(ctx);
        let focused = ctx.memory(|m| m.focused());
        // Own Tab at the ends so egui's traversal cannot leave the modal.
        let (first, last) = (dialog.order.first().copied(), dialog.order.last().copied());
        let mut target = None;
        if !popup {
            ctx.input_mut(|i| {
                if focused.is_some()
                    && focused == last
                    && i.consume_key(egui::Modifiers::NONE, egui::Key::Tab)
                {
                    target = first;
                } else if focused.is_some()
                    && focused == first
                    && i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab)
                {
                    target = last;
                }
            });
            if target.is_some() {
                // egui read the Tab at the start of the pass; cancel that move
                // before the dialog's controls are drawn.
                ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
            }
            // Focus that left the dialog comes back to its first control, but
            // not on Escape: that clears focus and closes the dialog.
            let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
            if !escape && dialog.focused && focused.is_none_or(|id| !dialog.order.contains(&id)) {
                target = target.or(first);
            }
        }
        let initial = !std::mem::replace(&mut dialog.focused, true);
        let mut order = Vec::new();
        let mut outcome = None;
        let modal = egui::Modal::new(egui::Id::unique("preferences-dialog")).show(ctx, |ui| {
            ui.set_max_width(560.0);
            ui.heading("Preferences");
            ui.ctx().accesskit_node_builder(ui.scope_id(), |node| {
                node.set_role(egui::accesskit::Role::Dialog);
                node.set_label("Preferences");
            });
            let draft = &mut dialog.draft;
            let install_cache = &dialog.install;
            egui::ScrollArea::vertical()
                .max_height((ui.ctx().content_rect().height() - 160.0).max(200.0))
                .show(ui, |ui| {
                    ui.strong("Appearance");
                    let mut theme = draft.theme.label().to_owned();
                    let themes: Vec<String> =
                        Theme::ALL.iter().map(|t| t.label().to_owned()).collect();
                    let (_, id) = accessibility::combo_with_id(ui, "Theme", &mut theme, &themes);
                    order.push(id);
                    if let Some(t) = Theme::ALL.iter().find(|t| t.label() == theme) {
                        draft.theme = *t;
                    }
                    named_drag(
                        ui,
                        "UI scale",
                        egui::DragValue::new(&mut draft.ui_scale)
                            .range(SCALE)
                            .speed(0.05)
                            .fixed_decimals(2)
                            .suffix("×"),
                        &mut order,
                    );
                    ui.separator();
                    ui.strong("Accessibility");
                    let motion = ui.checkbox(
                        &mut draft.reduce_motion,
                        "Reduce motion (no animations or smooth scrolling)",
                    );
                    order.push(motion.id);
                    ui.separator();
                    ui.strong("Graphics");
                    ui.label("These apply on restart.");
                    let vsync = ui.checkbox(&mut draft.vsync, "Vertical sync (applies on restart)");
                    order.push(vsync.id);
                    let mut msaa = msaa_label(draft.msaa).to_owned();
                    let (_, id) = accessibility::combo_with_id(
                        ui,
                        "Anti-aliasing (applies on restart)",
                        &mut msaa,
                        &[msaa_label(0).to_owned(), msaa_label(4).to_owned()],
                    );
                    draft.msaa = if msaa == msaa_label(4) { 4 } else { 0 };
                    order.push(id);
                    ui.separator();
                    ui.strong("Hardware");
                    named_drag(
                        ui,
                        "Default solver ranks for new cases",
                        egui::DragValue::new(&mut draft.default_ranks).range(RANKS),
                        &mut order,
                    );
                    ui.label("Solving runs with MPI across these ranks; meshing runs serially.");
                    ui.separator();
                    ui.strong("OpenFOAM");
                    let label = ui.label("OpenFOAM environment file (etc/bashrc)");
                    let bashrc = ui
                        .add(
                            egui::TextEdit::singleline(&mut draft.openfoam_bashrc)
                                .hint_text("Empty: find OpenFOAM automatically"),
                        )
                        .labelled_by(label.id);
                    ui.ctx().accesskit_node_builder(bashrc.id, |node| {
                        node.set_label("OpenFOAM environment file (etc/bashrc)");
                    });
                    order.push(bashrc.id);
                    let (install, missing) = install_cache.get(&draft.openfoam_bashrc);
                    ui.label(if missing {
                        format!("This file does not exist. {}", install.describe())
                    } else {
                        install.describe()
                    });
                    ui.label("Meshing and solving load this file first, in their own shell; Fluidcraft's environment is not changed.");
                    ui.separator();
                    ui.strong("Files");
                    let label = ui.label("Default case folder");
                    let folder = ui
                        .add(
                            egui::TextEdit::singleline(&mut draft.default_case_folder)
                                .hint_text("Folder pickers start here"),
                        )
                        .labelled_by(label.id);
                    ui.ctx().accesskit_node_builder(folder.id, |node| {
                        node.set_label("Default case folder");
                    });
                    order.push(folder.id);
                    named_drag(
                        ui,
                        "Recovery snapshot interval",
                        egui::DragValue::new(&mut draft.recovery_interval_secs)
                            .range(INTERVAL)
                            .suffix(" s"),
                        &mut order,
                    );
                    named_drag(
                        ui,
                        "Number of recent files",
                        egui::DragValue::new(&mut draft.recent_limit).range(RECENT),
                        &mut order,
                    );
                });
            ui.separator();
            ui.horizontal(|ui| {
                for (name, action) in [
                    ("OK", Commit::Ok),
                    ("Apply", Commit::Apply),
                    ("Cancel", Commit::Cancel),
                ] {
                    let button = ui.button(name);
                    order.push(button.id);
                    if button.clicked() {
                        outcome = Some((action, button.id));
                    }
                }
            });
        });
        if initial {
            target = order.first().copied();
        }
        if let Some(id) = target {
            ctx.memory_mut(|m| m.request_focus(id));
            ctx.request_repaint();
        }
        dialog.order = order;
        if outcome.is_none() && modal.should_close() {
            outcome = Some((Commit::Cancel, egui::Id::NULL));
        }
        match outcome {
            Some((Commit::Apply, _)) => {
                self.commit_preferences(dialog.draft.clone());
                self.prefs_dialog = Some(dialog);
            }
            Some((action, id)) => {
                if action == Commit::Ok {
                    self.commit_preferences(dialog.draft);
                }
                self.commands_return = Some((2, Some(id), dialog.return_to));
            }
            None => self.prefs_dialog = Some(dialog),
        }
    }

    /// View → Dark theme sets an explicit theme and keeps it.
    pub(super) fn toggle_dark_theme(&mut self) {
        self.prefs.theme = if solidcraft_theme::is_dark() {
            Theme::Light
        } else {
            Theme::Dark
        };
        self.save_recent();
    }

    /// Recent cases with whether each folder still exists; a missing one is
    /// listed disabled and named "(missing)".
    pub(super) fn recent_entries(&self) -> Vec<(String, bool)> {
        self.recent
            .iter()
            .map(|path| {
                let present = Path::new(path).is_dir();
                let name = if present {
                    format!("Open recent: {path}")
                } else {
                    format!("Open recent: {path} (missing)")
                };
                (name, present)
            })
            .collect()
    }
}

#[derive(Debug, PartialEq)]
pub(super) enum SaveOutcome {
    Written,
    Applied,
    Failed(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Commit {
    Ok,
    Apply,
    Cancel,
}

/// Light or Dark force the theme; System follows the desktop when the
/// platform reports a theme and otherwise leaves the current one.
pub(super) fn wanted_dark(theme: Theme, system: Option<egui::Theme>) -> Option<bool> {
    match theme {
        Theme::Light => Some(false),
        Theme::Dark => Some(true),
        Theme::System => system.map(|t| t == egui::Theme::Dark),
    }
}

fn msaa_label(samples: u16) -> &'static str {
    if samples >= 4 {
        "4× multisampling"
    } else {
        "Off"
    }
}

fn named_drag(ui: &mut egui::Ui, name: &str, drag: egui::DragValue, order: &mut Vec<egui::Id>) {
    ui.horizontal(|ui| {
        let label = ui.label(name);
        let response = ui.add(drag).labelled_by(label.id);
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_label(name));
        order.push(response.id);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_through_a_config_file() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("fluidcraft").join(FILE_NAME);
        let prefs = Preferences {
            theme: Theme::Dark,
            ui_scale: 1.25,
            reduce_motion: true,
            vsync: false,
            msaa: 4,
            default_ranks: 8,
            default_case_folder: "cases".into(),
            openfoam_bashrc: "/opt/openfoam14/etc/bashrc".into(),
            recovery_interval_secs: 120,
            recent_limit: 3,
            recent: vec!["a".into(), "b".into()],
        };
        save(&path, &prefs)?;
        assert_eq!(load(&path), (prefs, None, Store::File(path.clone())));
        Ok(())
    }

    #[test]
    fn missing_file_gives_defaults_without_notice() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("absent").join(FILE_NAME);
        assert_eq!(
            load(&path),
            (Preferences::default(), None, Store::File(path.clone()))
        );
        assert!(!path.exists(), "loading never creates the file");
        Ok(())
    }

    #[test]
    fn corrupt_file_resets_to_defaults_announces_and_keeps_the_file() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join(FILE_NAME);
        std::fs::write(&path, "{ not json")?;
        let (prefs, notice, store) = load(&path);
        assert_eq!(prefs, Preferences::default());
        assert_eq!(store, Store::File(path.clone()), "saving still allowed");
        let notice = notice.expect("a reset is announced");
        assert!(notice.contains("reset to defaults"), "{notice}");
        assert_eq!(
            std::fs::read_to_string(root.path().join("preferences.json.corrupt.1"))?,
            "{ not json"
        );
        // Wrong types are corrupt too; out-of-range values are clamped.
        std::fs::write(&path, r#"{"ui_scale": "big"}"#)?;
        assert!(load(&path).1.is_some());
        std::fs::write(
            &path,
            r#"{"ui_scale": 9, "msaa": 3, "default_ranks": 0, "recovery_interval_secs": 1, "recent_limit": 0, "recent": ["x", "y"]}"#,
        )?;
        let (prefs, notice, _) = load(&path);
        assert_eq!(notice, None);
        assert_eq!(prefs.ui_scale, 2.0);
        assert_eq!(prefs.msaa, 0);
        assert_eq!(prefs.default_ranks, 1);
        assert_eq!(prefs.recovery_interval_secs, 10);
        assert_eq!(prefs.recent, vec!["x".to_owned()]);
        Ok(())
    }

    #[test]
    fn startup_announces_a_reset_and_restores_recent_files() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join(FILE_NAME);
        std::fs::write(&path, "garbage")?;
        let (prefs, notice, store) = load(&path);
        let app = Workspace::with_preferences(prefs, store, notice, Default::default());
        assert!(app.status.contains("reset to defaults"), "{}", app.status);

        let mut app = Workspace::with_preferences(
            Preferences::default(),
            Store::File(path.clone()),
            None,
            Default::default(),
        );
        app.prefs.recent_limit = 3;
        for case in ["c1", "c2", "c3", "c4"] {
            app.remember_case(case.into());
        }
        assert_eq!(app.recent, ["c4", "c3", "c2"]);
        // A new session gets the same Open Recent list.
        let (prefs, _, store) = load(&path);
        let next = Workspace::with_preferences(prefs, store, None, Default::default());
        assert_eq!(next.recent, ["c4", "c3", "c2"]);
        Ok(())
    }

    #[test]
    fn invalid_utf8_is_treated_as_corrupt_and_kept_aside() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join(FILE_NAME);
        std::fs::write(&path, [0xff, 0xfe, 0x00])?;
        let (prefs, notice, store) = load(&path);
        assert_eq!(prefs, Preferences::default());
        assert!(notice.is_some_and(|n| n.contains("reset to defaults")));
        assert_eq!(store, Store::File(path.clone()));
        assert!(!path.exists());
        assert_eq!(
            std::fs::read(root.path().join("preferences.json.corrupt.1"))?,
            [0xff, 0xfe, 0x00]
        );
        Ok(())
    }

    #[test]
    fn unreadable_file_stops_saving_for_the_session() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        // A directory where the file should be: reading fails, and not NotFound.
        let path = root.path().join(FILE_NAME);
        std::fs::create_dir(&path)?;
        let (_, notice, store) = load(&path);
        let notice = notice.expect("announced");
        assert!(notice.contains("this session only"), "{notice}");
        assert!(matches!(store, Store::SessionOnly(_)));
        let mut app = Workspace::with_preferences(
            Preferences::default(),
            store,
            Some(notice),
            Default::default(),
        );
        app.commit_preferences(Preferences {
            ui_scale: 1.5,
            ..Default::default()
        });
        assert!(app.status.contains("this session only"), "{}", app.status);
        assert!(path.is_dir(), "the unreadable path is untouched");
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn permission_denied_stops_saving_for_the_session() -> anyhow::Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir()?;
        let path = root.path().join(FILE_NAME);
        std::fs::write(&path, "{}")?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000))?;
        if std::fs::read(&path).is_ok() {
            return Ok(()); // running as root: permissions are not enforced
        }
        let (_, notice, store) = load(&path);
        assert!(notice.is_some_and(|n| n.contains("this session only")));
        assert!(matches!(store, Store::SessionOnly(_)));
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        assert_eq!(std::fs::read_to_string(&path)?, "{}");
        Ok(())
    }

    #[test]
    fn repeated_corruption_keeps_every_earlier_file() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join(FILE_NAME);
        std::fs::write(&path, "first")?;
        load(&path);
        std::fs::write(&path, "second")?;
        let (_, notice, _) = load(&path);
        assert!(notice.is_some_and(|n| n.contains("preferences.json.corrupt.2")));
        assert_eq!(
            std::fs::read_to_string(root.path().join("preferences.json.corrupt.1"))?,
            "first"
        );
        assert_eq!(
            std::fs::read_to_string(root.path().join("preferences.json.corrupt.2"))?,
            "second"
        );
        Ok(())
    }

    #[test]
    fn no_config_folder_says_session_only_and_memory_mode_says_applied() {
        let mut app = Workspace::with_preferences(
            Preferences::default(),
            Store::SessionOnly(NO_FOLDER.into()),
            None,
            Default::default(),
        );
        app.commit_preferences(Preferences::default());
        assert_eq!(app.status, NO_FOLDER);
        let mut app = Workspace::default();
        app.commit_preferences(Preferences::default());
        assert_eq!(app.status, "Preferences applied");
    }

    #[test]
    fn config_path_ignores_relative_xdg_and_home() {
        use std::ffi::OsString;
        let p = |x: Option<&str>, h: Option<&str>| {
            path_from(x.map(OsString::from), h.map(OsString::from))
        };
        let want = |base: &str| Some(Path::new(base).join("fluidcraft").join(FILE_NAME));
        assert_eq!(p(Some("/x"), Some("/h")), want("/x"));
        assert_eq!(p(Some("rel"), Some("/h")), want("/h/.config"));
        assert_eq!(p(None, Some("/h")), want("/h/.config"));
        assert_eq!(p(None, Some("rel")), None);
        assert_eq!(p(Some("rel"), Some("")), None);
        assert_eq!(p(None, None), None);
    }

    #[test]
    fn recent_list_is_deduplicated_and_marks_missing_folders() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let here = root.path().to_string_lossy().into_owned();
        let gone = root.path().join("gone").to_string_lossy().into_owned();
        let prefs = Preferences {
            recent: vec![here.clone(), gone.clone(), here.clone()],
            ..Default::default()
        }
        .sanitized();
        assert_eq!(prefs.recent, [here.clone(), gone.clone()]);
        let app = Workspace::with_preferences(prefs, Store::Memory, None, Default::default());
        assert_eq!(
            app.recent_entries(),
            [
                (format!("Open recent: {here}"), true),
                (format!("Open recent: {gone} (missing)"), false),
            ]
        );
        Ok(())
    }

    #[test]
    fn graphics_settings_reach_the_native_options() {
        let mut options = eframe::NativeOptions::default();
        native_options(&Preferences::default(), &mut options);
        assert_eq!(options.multisampling, 0);
        assert_eq!(
            options.wgpu_options.surface.present_mode,
            eframe::wgpu::PresentMode::AutoVsync
        );
        let prefs = Preferences {
            vsync: false,
            msaa: 4,
            ..Default::default()
        };
        native_options(&prefs, &mut options);
        assert_eq!(options.multisampling, 4);
        assert_eq!(
            options.wgpu_options.surface.present_mode,
            eframe::wgpu::PresentMode::AutoNoVsync
        );
    }

    #[test]
    fn theme_choice_maps_to_dark_or_light() {
        use egui::Theme as T;
        assert_eq!(wanted_dark(Theme::Dark, Some(T::Light)), Some(true));
        assert_eq!(wanted_dark(Theme::Light, Some(T::Dark)), Some(false));
        assert_eq!(wanted_dark(Theme::System, Some(T::Dark)), Some(true));
        assert_eq!(wanted_dark(Theme::System, Some(T::Light)), Some(false));
        assert_eq!(wanted_dark(Theme::System, None), None);
    }

    #[test]
    fn default_ranks_seed_new_cases_but_not_documents() {
        let mut app = Workspace::default();
        app.prefs.default_ranks = 6;
        app.apply_setup_value(&serde_json::Value::Null, true);
        assert_eq!(app.ranks, 6);
        app.apply_setup_value(&serde_json::json!({"ranks": 2}), false);
        assert_eq!(app.ranks, 2);
        // An older document without a rank count keeps the previous meaning,
        // even when its stored setup is empty.
        app.apply_setup_value(&serde_json::json!({"scale": 1.0}), false);
        assert_eq!(app.ranks, 1);
        app.apply_setup_value(&serde_json::Value::Null, false);
        assert_eq!(app.ranks, 1);
    }

    #[test]
    fn default_case_folder_is_where_the_case_picker_starts() {
        let mut app = Workspace::default();
        assert_eq!(app.browse_start(), None);
        app.prefs.default_case_folder = "cases".into();
        assert_eq!(app.browse_start(), Some("cases"));
        app.case = "current".into();
        assert_eq!(app.browse_start(), Some("current"));
    }

    #[test]
    fn document_picker_starts_like_the_case_picker() {
        let ctx = egui::Context::default();
        let mut app = Workspace::default();
        app.document_picker(false, &ctx);
        assert_eq!(app.documents.picker_start, None);
        app.documents.picker = None;
        app.prefs.default_case_folder = "cases".into();
        app.document_picker(false, &ctx);
        assert_eq!(app.documents.picker_start.as_deref(), Some("cases"));
        app.documents.picker = None;
        app.case = "current".into();
        app.document_picker(true, &ctx);
        assert_eq!(app.documents.picker_start.as_deref(), Some("current"));
    }
}

#[cfg(all(test, feature = "gui-tests"))]
mod gui_tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }
    fn frame(
        app: &mut Workspace,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
    ) -> egui::accesskit::TreeUpdate {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(900.0, 600.0))),
                events,
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        output.textures_delta.clear();
        output.platform_output.accesskit_update.unwrap()
    }
    fn focused(tree: &egui::accesskit::TreeUpdate) -> Option<egui::accesskit::Node> {
        tree.nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .map(|(_, node)| node.clone())
    }
    fn settled(app: &mut Workspace, ctx: &egui::Context) -> Option<String> {
        let mut label = None;
        for _ in 0..4 {
            label = focused(&frame(app, ctx, vec![])).and_then(|n| n.label().map(str::to_owned));
        }
        label
    }
    fn press(
        app: &mut Workspace,
        ctx: &egui::Context,
        k: egui::Key,
        m: egui::Modifiers,
    ) -> Option<String> {
        frame(app, ctx, vec![key(k, m)]);
        settled(app, ctx)
    }
    fn tab_to(app: &mut Workspace, ctx: &egui::Context, target: &str) {
        for _ in 0..80 {
            if press(app, ctx, egui::Key::Tab, egui::Modifiers::NONE).as_deref() == Some(target) {
                return;
            }
        }
        panic!("{target} not reached by Tab");
    }
    // Edit → Preferences… by keyboard only.
    fn open(app: &mut Workspace, ctx: &egui::Context) {
        frame(app, ctx, vec![]);
        tab_to(app, ctx, "Edit");
        press(app, ctx, egui::Key::Enter, egui::Modifiers::NONE);
        tab_to(app, ctx, "Preferences…");
        press(app, ctx, egui::Key::Enter, egui::Modifiers::NONE);
        assert!(app.prefs_dialog.is_some());
    }

    const STOPS: [&str; 12] = [
        "Theme: System",
        "UI scale",
        "Reduce motion (no animations or smooth scrolling)",
        "Vertical sync (applies on restart)",
        "Anti-aliasing (applies on restart): Off",
        "Default solver ranks for new cases",
        "OpenFOAM environment file (etc/bashrc)",
        "Default case folder",
        "Recovery snapshot interval",
        "Number of recent files",
        "OK",
        "Apply",
    ];

    #[test]
    fn dialog_starts_on_theme_contains_tab_and_escape_returns_to_edit() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        open(&mut app, &ctx);
        let tree = frame(&mut app, &ctx, vec![]);
        assert!(tree
            .nodes
            .iter()
            .any(|(_, n)| n.role() == egui::accesskit::Role::Dialog
                && n.label() == Some("Preferences")));
        assert_eq!(settled(&mut app, &ctx).as_deref(), Some(STOPS[0]));
        // Forward through every named control, then wrap inside the dialog.
        for stop in STOPS[1..].iter().chain(&["Cancel", STOPS[0]]) {
            let got = press(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::NONE);
            assert_eq!(got.as_deref(), Some(*stop));
        }
        assert_eq!(
            press(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::SHIFT).as_deref(),
            Some("Cancel")
        );
        // Values are published: the drag values carry numbers.
        let tree = frame(&mut app, &ctx, vec![]);
        let scale = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some("UI scale"))
            .map(|(_, n)| n.numeric_value());
        assert_eq!(scale, Some(Some(1.0)));
        assert_eq!(
            press(&mut app, &ctx, egui::Key::Escape, egui::Modifiers::NONE).as_deref(),
            Some("Edit")
        );
        assert!(app.prefs_dialog.is_none());
    }

    #[test]
    fn cancel_discards_apply_keeps_open_ok_commits_and_closes() -> anyhow::Result<()> {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let root = tempfile::tempdir()?;
        let path = root.path().join("cfg").join(FILE_NAME);
        let mut app = Workspace::with_preferences(
            Preferences::default(),
            Store::File(path.clone()),
            None,
            Default::default(),
        );
        open(&mut app, &ctx);
        app.prefs_dialog
            .as_mut()
            .unwrap()
            .draft
            .recovery_interval_secs = 90;
        tab_to(&mut app, &ctx, "Cancel");
        assert_eq!(
            press(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE).as_deref(),
            Some("Edit")
        );
        assert_eq!(app.prefs.recovery_interval_secs, 30);
        assert!(!path.exists(), "Cancel writes nothing");

        open(&mut app, &ctx);
        app.prefs_dialog
            .as_mut()
            .unwrap()
            .draft
            .recovery_interval_secs = 90;
        tab_to(&mut app, &ctx, "Apply");
        assert_eq!(
            press(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE).as_deref(),
            Some("Apply")
        );
        assert!(app.prefs_dialog.is_some());
        assert_eq!(app.prefs.recovery_interval_secs, 90);
        assert_eq!(load(&path).0.recovery_interval_secs, 90);
        assert_eq!(app.status, "Preferences saved");

        app.prefs_dialog.as_mut().unwrap().draft.msaa = 4;
        tab_to(&mut app, &ctx, "OK");
        assert_eq!(
            press(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE).as_deref(),
            Some("Edit")
        );
        assert!(app.prefs_dialog.is_none());
        assert_eq!(load(&path).0.msaa, 4);
        assert!(app.status.contains("apply on restart"), "{}", app.status);
        Ok(())
    }

    #[test]
    fn escape_in_a_combo_popup_closes_only_the_popup() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        open(&mut app, &ctx);
        assert_eq!(settled(&mut app, &ctx).as_deref(), Some(STOPS[0]));
        press(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        assert!(egui::Popup::is_any_open(&ctx));
        assert_eq!(
            press(&mut app, &ctx, egui::Key::Escape, egui::Modifiers::NONE).as_deref(),
            Some(STOPS[0])
        );
        assert!(app.prefs_dialog.is_some());
    }

    #[test]
    fn shortcuts_are_ignored_while_preferences_are_open() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        open(&mut app, &ctx);
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::F1, egui::Modifiers::NONE)],
        );
        assert!(app.menu_bar.dialog.is_none());
        assert!(app.prefs_dialog.is_some());
    }

    #[test]
    fn ui_scale_and_reduce_motion_take_effect() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        frame(&mut app, &ctx, vec![]);
        let draft = Preferences {
            ui_scale: 1.5,
            reduce_motion: true,
            ..Default::default()
        };
        app.commit_preferences(draft);
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![]);
        assert_eq!(ctx.zoom_factor(), 1.5);
        assert_eq!(ctx.global_style().animation_time, 0.0);
        app.commit_preferences(Preferences::default());
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![]);
        assert_eq!(ctx.zoom_factor(), 1.0);
        assert!(ctx.global_style().animation_time > 0.0);
    }

    #[test]
    fn recovery_snapshot_follows_the_interval() -> anyhow::Result<()> {
        for (interval, due) in [(120, false), (30, true)] {
            let ctx = kit::test_support::context();
            ctx.enable_accesskit();
            let root = tempfile::tempdir()?;
            let mut app = Workspace::default();
            app.prefs.recovery_interval_secs = interval;
            app.sync_document(false)?;
            app.documents.recovery_path = Some(root.path().join("r.flc"));
            let before = Instant::now() - Duration::from_secs(31);
            app.documents.last_recovery = Some(before);
            frame(&mut app, &ctx, vec![]);
            let ran = app.documents.last_recovery != Some(before);
            assert_eq!(ran, due, "interval {interval}s");
        }
        Ok(())
    }
}
