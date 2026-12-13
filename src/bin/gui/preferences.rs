//! App-wide Preferences (Edit → Preferences…): settings that persist across
//! sessions and documents in a per-user file under the platform config
//! directory. Nothing in that file is written into a case document. One
//! study setting is shown here too, labelled as saved with the study: the
//! open study's **Unit system**, at the top of Units (#172). Changing it is
//! the named command Change length units, which Edit → Undo puts back;
//! the window's Cancel puts back only the settings kept on this computer.
//!
//! The window is the SolidCraft UI kit's Preferences window (sidebar of
//! pages in groups, search with Ctrl+F, Restore page defaults, Cancel / Apply
//! / OK over a snapshot). Changes show at once; Cancel puts back what was
//! there when the window opened or at the last Apply. Every setting shown
//! takes effect; see docs/accessibility.md for what was left out and why.
use super::*;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[path = "preferences/case_check.rs"]
mod case_check;
#[path = "preferences/hardware.rs"]
mod hardware;
#[path = "preferences/openfoam.rs"]
mod openfoam;
#[path = "preferences/pages.rs"]
mod pages;
#[path = "preferences/profiles.rs"]
mod profiles;
#[path = "preferences/security.rs"]
mod security;
#[path = "preferences/settings.rs"]
mod settings;
#[path = "preferences/signing.rs"]
mod signing;

pub(crate) use settings::Preferences;
use settings::{setting, TrustedFile};

pub(super) const FILE_NAME: &str = "preferences.json";
/// Solver cores; 0 chooses for this computer.
pub(super) const RANKS: std::ops::RangeInclusive<usize> = 0..=256;
pub(super) const SCALE: std::ops::RangeInclusive<f32> = 0.75..=2.0;
pub(super) const INTERVAL: std::ops::RangeInclusive<u64> = 10..=3600;
/// Days a recovery snapshot is kept.
pub(super) const KEEP_DAYS: std::ops::RangeInclusive<u64> = 1..=3650;
pub(super) const RECENT: std::ops::RangeInclusive<usize> = 1..=50;
pub(super) const MOUSE3D_SENSITIVITY: std::ops::RangeInclusive<u32> = 10..=400;
/// The 3D mouse buttons the modifier can be bound to, numbered from 0 as
/// spacenavd numbers them (#229).
pub(super) const MOUSE3D_MODIFIER_BUTTON: std::ops::RangeInclusive<u32> = 0..=31;

// The pages, in the order the sidebar lists them.
const PAGE_GENERAL: usize = 0;
const PAGE_APPEARANCE: usize = 1;
const PAGE_LAYOUT: usize = 2;
const PAGE_GRAPHICS: usize = 3;
const PAGE_SETUP: usize = 4;
const PAGE_UNITS: usize = 5;
/// The General page, for the screenshot scenes.
#[cfg(test)]
pub(super) const PAGE_GENERAL_FOR_TESTS: usize = PAGE_GENERAL;
/// The Setup page, for the screenshot scenes (#313).
#[cfg(test)]
pub(super) const PAGE_SETUP_FOR_TESTS: usize = PAGE_SETUP;
/// The Units page, for the units tests outside this module.
#[cfg(test)]
pub(super) const PAGE_UNITS_FOR_TESTS: usize = PAGE_UNITS;
/// The 3D mouse page, for the calibration wizard tests (#228).
#[cfg(test)]
pub(super) const PAGE_MOUSE3D_FOR_TESTS: usize = PAGE_MOUSE3D;
/// The Shortcuts page, for the shortcut chip scenes (#317).
#[cfg(test)]
pub(super) const PAGE_SHORTCUTS_FOR_TESTS: usize = PAGE_SHORTCUTS;
pub(super) const PAGE_OPENFOAM: usize = 6;
const PAGE_HARDWARE: usize = 7;
const PAGE_SECURITY: usize = 8;
const PAGE_TOOLS: usize = 9;
const PAGE_NAVIGATION: usize = 10;
const PAGE_MOUSE3D: usize = 11;
const PAGE_SHORTCUTS: usize = 12;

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

/// What the 3D mouse's modifier button does while held (#229).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Mouse3dModifier {
    /// Translation pans and rotation orbits swap while the button is
    /// held; releasing it restores the default mapping at once.
    #[default]
    SwapPanOrbit,
    /// The view fits on press.
    FitOnPress,
}

impl Mouse3dModifier {
    const ALL: [Mouse3dModifier; 2] = [Mouse3dModifier::SwapPanOrbit, Mouse3dModifier::FitOnPress];
    fn label(self) -> &'static str {
        match self {
            Mouse3dModifier::SwapPanOrbit => "Swaps pan and orbit while held",
            Mouse3dModifier::FitOnPress => "Fits the view on press",
        }
    }
}

macro_rules! page {
    ($icon:literal, $label:literal, $group:expr, $handle:literal, $draw:path, $page:expr) => {
        kit::prefs_window::Page::Host(kit::prefs_window::HostPage {
            icon: kit::Icon::Kit($icon),
            label: $label,
            group: $group,
            handle: $handle,
            scroll: true,
            draw: $draw,
            defaults: |app: &mut Workspace| app.restore_page_defaults($page),
        })
    };
}

/// The sidebar: General; Look; Work; Input. Assistant and Plugins come with
/// the assistant work (#112).
const PAGES: &[kit::prefs_window::Page<Workspace>] = &[
    page!(
        "prefs_general",
        "General",
        None,
        "prefs:page:general",
        pages::general,
        PAGE_GENERAL
    ),
    page!(
        "prefs_appearance",
        "Appearance",
        Some("Look"),
        "prefs:page:appearance",
        pages::appearance,
        PAGE_APPEARANCE
    ),
    page!(
        "prefs_layout",
        "Layout",
        None,
        "prefs:page:layout",
        pages::layout,
        PAGE_LAYOUT
    ),
    page!(
        "prefs_graphics",
        "Graphics",
        None,
        "prefs:page:graphics",
        pages::graphics,
        PAGE_GRAPHICS
    ),
    page!(
        "prefs_design",
        "Setup",
        Some("Work"),
        "prefs:page:setup",
        pages::setup,
        PAGE_SETUP
    ),
    page!(
        "measure",
        "Units",
        None,
        "prefs:page:units",
        pages::units,
        PAGE_UNITS
    ),
    page!(
        "folder",
        "OpenFOAM",
        None,
        "prefs:page:openfoam",
        openfoam::page,
        PAGE_OPENFOAM
    ),
    page!(
        "settings_monitor",
        "Hardware",
        None,
        "prefs:page:hardware",
        hardware::page,
        PAGE_HARDWARE
    ),
    page!(
        "shield",
        "Security",
        None,
        "prefs:page:security",
        security::page,
        PAGE_SECURITY
    ),
    page!(
        "prefs_tools",
        "Tools",
        None,
        "prefs:page:tools",
        pages::tools,
        PAGE_TOOLS
    ),
    page!(
        "prefs_navigation",
        "Navigation",
        Some("Input"),
        "prefs:page:navigation",
        pages::navigation,
        PAGE_NAVIGATION
    ),
    page!(
        "prefs_mouse3d",
        "3D mouse",
        None,
        "prefs:page:mouse3d",
        pages::mouse3d,
        PAGE_MOUSE3D
    ),
    page!(
        "prefs_shortcuts",
        "Shortcuts",
        None,
        "prefs:page:shortcuts",
        pages::shortcuts,
        PAGE_SHORTCUTS
    ),
];

/// Space on a focused button or check box also arrives as the text " ",
/// which the window's type-to-search would take, moving focus to search
/// instead of pressing the control. Drop that text when focus is on a
/// control that is not a text field; the Space key itself still presses it.
fn space_activates_focus(ctx: &egui::Context) {
    let Some(focus) = ctx.memory(|m| m.focused()) else {
        return;
    };
    // Text fields keep their state under their id; they take the space.
    if egui::TextEdit::load_state(ctx, focus).is_some() {
        return;
    }
    ctx.input_mut(|input| {
        let space = input.events.iter().any(|e| {
            matches!(
                e,
                egui::Event::Key {
                    key: egui::Key::Space,
                    pressed: true,
                    ..
                }
            )
        });
        if space {
            input
                .events
                .retain(|e| !matches!(e, egui::Event::Text(text) if text == " "));
        }
    });
}

/// A page note that wraps to the page width. The kit's inline note wraps
/// only inside a wrapping layout, and a settings section is not one, so a
/// long note was cut off at the page edge.
pub(super) fn note(ui: &mut egui::Ui, text: &str) {
    ui.horizontal_wrapped(|ui| kit::settings_inline_note(ui, text));
}

/// The window's id; its search field is [`kit::prefs_window::search_id`] of it.
fn window_id() -> egui::Id {
    egui::Id::unique("fluidcraft-preferences")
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
    startup_at(default_path())
}

fn startup_at(path: Option<PathBuf>) -> (Preferences, Option<String>, Store) {
    match path {
        Some(path) => load(&path),
        None => (
            unknown(),
            Some(NO_FOLDER.into()),
            Store::SessionOnly(NO_FOLDER.into()),
        ),
    }
}

/// The defaults when what the user chose can't be known: they may have
/// chosen to keep every recovery snapshot, so none is deleted until they
/// turn that on again (docs/adr/0029).
fn unknown() -> Preferences {
    Preferences {
        recovery_delete_old: false,
        ..Default::default()
    }
}

/// What a notice about [`unknown`] preferences adds.
const SNAPSHOTS_KEPT: &str =
    "old recovery snapshots are kept until you turn deleting them on in Preferences → General";

/// Whether something in `path`'s place, or on the way to it, is a link to
/// nothing, such as into a folder on a drive that isn't connected.
fn link_to_nothing(path: &Path) -> bool {
    path.ancestors().any(|p| p.is_symlink() && !p.exists())
}

/// Whether the missing file at `path` may have held preferences: one was
/// once put aside as corrupt, the folder can't be looked into, or it is a
/// link, such as to a drive whose mount point is empty now.
fn may_be_lost(path: &Path) -> bool {
    let start = path.with_extension("json.corrupt.");
    let (Some(folder), Some(start)) = (path.parent(), start.file_name()) else {
        return false;
    };
    let start = start.to_string_lossy();
    match std::fs::read_dir(folder) {
        Ok(entries) => {
            folder.is_symlink()
                || entries
                    .flatten()
                    .any(|e| e.file_name().to_string_lossy().starts_with(&*start))
        }
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    }
}

/// Missing file: defaults, silently, or [`unknown`] preferences where one
/// [`may_be_lost`]. Corrupt file (including invalid UTF-8): [`unknown`],
/// which is saved at once, and a notice; the file is renamed aside, never
/// deleted. A file
/// that cannot be read at all (permissions, I/O, a link to nothing):
/// [`unknown`], a notice, and no saving this session, so the file is never
/// overwritten unseen.
pub(super) fn load(path: &Path) -> (Preferences, Option<String>, Store) {
    let store = Store::File(path.to_owned());
    let unreadable = |why: String| {
        let note = format!(
            "Preferences could not be read ({why}); defaults are in use, changes are kept for this session only, and {SNAPSHOTS_KEPT}"
        );
        (unknown(), Some(note.clone()), Store::SessionOnly(note))
    };
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if link_to_nothing(path) {
                return unreadable("a link to it leads nowhere".into());
            }
            let prefs = match may_be_lost(path) {
                true => unknown(),
                false => Preferences::default(),
            };
            return (prefs, None, store);
        }
        Err(e) => return unreadable(e.to_string()),
    };
    match settings::migrate(&bytes) {
        Ok(prefs) => (prefs, None, store),
        Err(e) => {
            let kept = corrupt_sidecar(path);
            let note = match std::fs::rename(path, &kept) {
                Ok(()) => {
                    // Saved now, so that it holds whatever becomes of the
                    // file put aside; if it can't be, that file says so.
                    let _ = save(path, &unknown());
                    format!(
                        "the corrupt file was kept as {}",
                        kept.file_name().unwrap_or_default().to_string_lossy()
                    )
                }
                Err(_) => "the corrupt file was left in place".to_owned(),
            };
            (
                unknown(),
                Some(format!(
                    "Preferences were reset to defaults: {e}; {note}; {SNAPSHOTS_KEPT}"
                )),
                store,
            )
        }
    }
}

/// What the file at `path` says of old recovery snapshots now; None when
/// there is no file and never was a corrupt one.
fn recovery_choice_in(path: &Path) -> Option<(bool, u64)> {
    let keep = Some(unknown().recovery_choice());
    match std::fs::read(path) {
        Ok(bytes) => settings::migrate(&bytes).map_or(keep, |p| Some(p.recovery_choice())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            keep.filter(|_| may_be_lost(path) || link_to_nothing(path))
        }
        Err(_) => keep,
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
    // `version` is the format this build writes: a file read as a newer
    // format keeps the keys it does not know (in `other`), but is written in
    // this one. `written_by` names the release that wrote it.
    let mut prefs = Preferences {
        version: settings::VERSION,
        written_by: env!("CARGO_PKG_VERSION").to_owned(),
        ..prefs.clone()
    };
    prefs.other.insert(
        settings::LEGACY_UNIT_SYSTEM.to_owned(),
        settings::legacy_unit_system(prefs.startup_length_units).into(),
    );
    serde_json::to_writer_pretty(&mut file, &prefs)?;
    std::io::Write::write_all(&mut file, b"\n")?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}

/// Start-up options that eframe fixes when the window opens: vertical sync,
/// multisampling and the graphics card.
pub(super) fn native_options(prefs: &Preferences, options: &mut eframe::NativeOptions) {
    options.multisampling = prefs.msaa;
    options.wgpu_options.surface.present_mode = if prefs.vsync {
        eframe::wgpu::PresentMode::AutoVsync
    } else {
        eframe::wgpu::PresentMode::AutoNoVsync
    };
    let preference = prefs.graphics_adapter.clone();
    if preference.is_empty() {
        return;
    }
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        setup.native_adapter_selector = Some(std::sync::Arc::new(move |adapters, surface| {
            let choices: Vec<(String, bool)> = adapters
                .iter()
                .map(|adapter| {
                    let compatible = surface.is_none_or(|s| adapter.is_surface_supported(s));
                    (adapter.get_info().name, compatible)
                })
                .collect();
            if let Some(note) = adapter_fallback(&choices, &preference) {
                if let Ok(mut slot) = ADAPTER_NOTE.lock() {
                    *slot = Some(note);
                }
            }
            Ok(choose_adapter(&choices, &preference)
                .and_then(|i| adapters.get(i))
                .cloned())
        }));
    }
}

/// The card named `preference` among `(name, works with the window)`:
/// exactly, then ignoring case, and only among cards that can draw to the
/// window. No match leaves the choice to the system ([`adapter_fallback`]
/// says why).
///
/// From SolidCraft's `startup::choose_adapter` (apps/solidcraft/src/startup.rs,
/// MIT OR Apache-2.0, The SolidCraft Authors), without its environment override.
pub(super) fn choose_adapter(adapters: &[(String, bool)], preference: &str) -> Option<usize> {
    if preference.is_empty() {
        return None;
    }
    let find = |pred: &dyn Fn(&str) -> bool| {
        adapters
            .iter()
            .position(|(name, compatible)| *compatible && pred(name))
    };
    find(&|name| name == preference).or_else(|| find(&|name| name.eq_ignore_ascii_case(preference)))
}

/// Why the saved card was not used, when it wasn't.
pub(super) fn adapter_fallback(adapters: &[(String, bool)], preference: &str) -> Option<String> {
    if preference.is_empty() || choose_adapter(adapters, preference).is_some() {
        return None;
    }
    let named = adapters
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case(preference));
    Some(if named {
        format!("The graphics card \u{201c}{preference}\u{201d} can't draw this window; Fluidcraft is using the system default. Choose another under Preferences \u{2192} Graphics.")
    } else {
        format!("The graphics card \u{201c}{preference}\u{201d} was not found; Fluidcraft is using the system default. Choose another under Preferences \u{2192} Graphics.")
    })
}

/// What the card chooser said at start-up, for the app to announce.
pub(super) static ADAPTER_NOTE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// The file, beside the preferences, naming the card a start is trying. It is
/// removed after the first frame, so finding it means that start failed.
pub(super) const CARD_ATTEMPT: &str = "graphics-card-attempt";

/// The card to start with: the saved one, unless the last start with that
/// very card never reached its first frame; then the system default, and why.
pub(super) fn startup_card(attempt: Option<&str>, preference: &str) -> (String, Option<String>) {
    match attempt {
        Some(card) if !preference.is_empty() && card == preference => (
            String::new(),
            Some(format!("Fluidcraft did not start with the graphics card \u{201c}{preference}\u{201d} last time, so it is using the system default. Choose another under Preferences \u{2192} Graphics.")),
        ),
        _ => (preference.to_owned(), None),
    }
}

pub(super) fn read_card_attempt(marker: &Path) -> Option<String> {
    std::fs::read_to_string(marker)
        .ok()
        .map(|text| text.trim().to_owned())
        .filter(|card| !card.is_empty())
}

pub(super) fn record_card_attempt(marker: &Path, card: &str) {
    if card.is_empty() {
        let _ = std::fs::remove_file(marker);
    } else {
        let _ = std::fs::write(marker, card);
    }
}

pub(super) fn clear_card_attempt(marker: &Path) {
    let _ = std::fs::remove_file(marker);
}

/// Before the window opens: skip a card whose last start failed (and forget
/// it), then note this attempt. Returns the notice to show, if any.
pub(super) fn guard_card(prefs: &mut Preferences, store: &Store) -> Option<String> {
    let Store::File(path) = store else {
        return None;
    };
    let marker = path.with_file_name(CARD_ATTEMPT);
    let (card, note) = startup_card(
        read_card_attempt(&marker).as_deref(),
        &prefs.graphics_adapter,
    );
    if note.is_some() {
        prefs.graphics_adapter = card.clone();
        let _ = save(path, prefs);
    }
    record_card_attempt(&marker, &card);
    note
}

/// A graphics card as the driver lists it at start-up.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Card {
    pub(super) name: String,
    pub(super) vendor: u32,
    pub(super) device: u32,
    /// "integrated", "discrete", "software"…
    pub(super) kind: String,
}

impl Card {
    fn label(&self) -> String {
        format!("{} ({})", self.name, self.kind)
    }
}

/// The cards the renderer found and the one it uses, from eframe's creation
/// context; nothing without a wgpu renderer.
pub(super) fn cards(cc: &eframe::CreationContext<'_>) -> (Vec<Card>, Option<String>) {
    let Some(state) = cc.wgpu_render_state.as_ref() else {
        return (Vec::new(), None);
    };
    let card = |info: eframe::wgpu::AdapterInfo| Card {
        kind: match info.device_type {
            eframe::wgpu::DeviceType::IntegratedGpu => "integrated",
            eframe::wgpu::DeviceType::DiscreteGpu => "dedicated",
            eframe::wgpu::DeviceType::VirtualGpu => "virtual",
            eframe::wgpu::DeviceType::Cpu => "software",
            eframe::wgpu::DeviceType::Other => "other",
        }
        .into(),
        name: info.name,
        vendor: info.vendor,
        device: info.device,
    };
    let mut cards: Vec<Card> = Vec::new();
    for adapter in &state.available_adapters {
        let card = card(adapter.get_info());
        // The same card is listed once per graphics API.
        if !cards.iter().any(|c| c.name == card.name) {
            cards.push(card);
        }
    }
    (cards, Some(state.adapter.get_info().name))
}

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

/// A result a worker thread delivers later.
pub(super) enum Pending<T> {
    Idle,
    Running(std::sync::mpsc::Receiver<T>),
    Ready(T),
    /// The work stopped without a result (its thread panicked or could not
    /// start). It is not started again until the user asks.
    Failed(String),
}

impl<T: Send + 'static> Pending<T> {
    /// Start `work` on its own thread unless it runs or ran already.
    fn start(
        &mut self,
        ctx: &egui::Context,
        name: &str,
        work: impl FnOnce() -> T + Send + 'static,
    ) {
        if !matches!(self, Self::Idle) {
            return;
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        let spawned =
            std::thread::Builder::new()
                .name(name.into())
                .spawn(fluidcraft::run_log::inherit(move || {
                    let _ = sender.send(work());
                    ctx.request_repaint();
                }));
        *self = match spawned {
            Ok(_) => Self::Running(receiver),
            Err(error) => Self::Failed(error.to_string()),
        };
    }
    /// Take up the result if it arrived; the value once ready.
    fn poll(&mut self) -> Option<&T> {
        if let Self::Running(receiver) = self {
            match receiver.try_recv() {
                Ok(value) => *self = Self::Ready(value),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    *self = Self::Failed("it stopped before it finished".into());
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        match self {
            Self::Ready(value) => Some(value),
            _ => None,
        }
    }
    /// Why the work failed, if it did.
    fn failure(&self) -> Option<&str> {
        match self {
            Self::Failed(why) => Some(why),
            _ => None,
        }
    }
}

/// An operation waiting for the user to allow its OpenFOAM environment file.
pub(super) struct TrustPrompt {
    path: PathBuf,
    sha256: String,
    /// The file was allowed before with other contents.
    changed: bool,
    /// The operation to start once allowed; None when only a check asked.
    command: Option<Command>,
    focused: bool,
    return_to: Option<egui::Id>,
}

/// The Preferences window's state, and what its pages looked up.
pub(super) struct Dialog {
    state: kit::prefs_window::State<Preferences>,
    return_to: Option<egui::Id>,
    /// What was last saved or applied: OK writes only when this differs.
    committed: Option<Preferences>,
    /// The interface scale last given to egui while the window is open.
    scale: f32,
    focus_search: bool,
    pub(super) cards: Vec<Card>,
    pub(super) active_card: Option<String>,
    hardware: Pending<fluidcraft::hardware::Hardware>,
    pub(super) installs: Pending<Vec<fluidcraft::of::install::InstallInfo>>,
    /// The installation the selected bashrc belongs to, read once per path.
    install_info:
        std::cell::RefCell<Option<(PathBuf, Option<fluidcraft::of::install::InstallInfo>)>>,
    pick: Option<std::sync::mpsc::Receiver<Result<Option<PathBuf>, String>>>,
    pick_note: Option<String>,
    /// #313: the Setup page's folder chooser for Default case folder.
    case_folder_pick: Option<std::sync::mpsc::Receiver<Result<Option<PathBuf>, String>>>,
    case_folder_note: Option<String>,
    profile_pick: Option<profiles::FilePick>,
    /// The first frame has been drawn (the graphics card started).
    started: bool,
    /// What the last profile action did, shown under the Profiles section.
    profile_note: Option<String>,
    /// The name typed for Save as new profile.
    profile_name: String,
    /// A saved or imported profile whose name is in use, until the user
    /// confirms replacing it.
    profile_replace: Option<profiles::Profile>,
    pub(super) trust: Option<TrustPrompt>,
    /// A mesh or solve waiting for the user to allow its case's code or
    /// files outside it (#118, #119).
    pub(super) case_check: Option<case_check::CasePrompt>,
    /// The secret keys GnuPG can sign with (Security → Signing).
    secret_keys: Pending<signing::Keys>,
    /// A signing after Save, until GnuPG answers.
    signing: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    /// The fingerprint typed to trust, and why it was refused.
    trust_typed: String,
    trust_note: Option<String>,
    /// What the user allowed in the case question this session, per case
    /// folder ([`fluidcraft::signing::review_keys`]): signing on Save
    /// covers code only when it was allowed here first.
    pub(super) reviewed: std::collections::BTreeMap<PathBuf, std::collections::BTreeSet<String>>,
}

impl Default for Dialog {
    fn default() -> Self {
        Self {
            state: Default::default(),
            return_to: None,
            committed: None,
            scale: 1.0,
            focus_search: false,
            cards: Vec::new(),
            active_card: None,
            hardware: Pending::Idle,
            installs: Pending::Idle,
            install_info: Default::default(),
            pick: None,
            pick_note: None,
            case_folder_pick: None,
            case_folder_note: None,
            profile_pick: None,
            started: false,
            profile_note: None,
            profile_name: String::new(),
            profile_replace: None,
            trust: None,
            case_check: None,
            secret_keys: Pending::Idle,
            signing: None,
            trust_typed: String::new(),
            trust_note: None,
            reviewed: Default::default(),
        }
    }
}

impl Dialog {
    /// The window, the environment-file question or the case check is up:
    /// other shortcuts wait.
    pub(super) fn is_open(&self) -> bool {
        self.state.open || self.trust.is_some() || self.case_check.is_some()
    }
    /// The page shown.
    #[cfg(all(test, feature = "gui-tests"))]
    pub(super) fn page(&self) -> usize {
        self.state.section
    }
}

impl kit::prefs_window::Host for Workspace {
    type Snapshot = Preferences;
    fn window(&mut self) -> &mut kit::prefs_window::State<Preferences> {
        &mut self.prefs_dialog.state
    }
    fn window_ref(&self) -> &kit::prefs_window::State<Preferences> {
        &self.prefs_dialog.state
    }
    fn take_snapshot(&self) -> Preferences {
        self.prefs.clone()
    }
    fn matches(&self, snapshot: &Preferences) -> bool {
        self.prefs == *snapshot
    }
    fn restore(&mut self, snapshot: &Preferences) -> Result<(), String> {
        self.prefs = snapshot.clone();
        self.follow_scale();
        Ok(())
    }
    fn confirm(&mut self) -> Result<(), String> {
        let recent = std::mem::take(&mut self.prefs.recent);
        self.prefs = std::mem::take(&mut self.prefs).sanitized();
        self.prefs.recent = recent;
        Ok(())
    }
    fn apply(&mut self) -> Result<(), String> {
        self.commit_preferences();
        Ok(())
    }
    fn closed(&mut self) {
        // OK: commit what changed. Cancel already put the snapshot back, which
        // is what was last committed.
        if self.prefs_dialog.committed.as_ref() != Some(&self.prefs) {
            self.commit_preferences();
        }
        self.prefs_dialog.committed = None;
    }
}

impl Workspace {
    /// Apply the settings that act at run time. Called every frame; cheap.
    pub(super) fn apply_preferences(&mut self, ctx: &egui::Context) {
        if !self.prefs_dialog.started {
            // The first frame: the card started. Say if it wasn't the saved one.
            self.prefs_dialog.started = true;
            if let Store::File(path) = &self.prefs_store {
                clear_card_attempt(&path.with_file_name(CARD_ATTEMPT));
            }
            if let Some(note) = ADAPTER_NOTE.lock().ok().and_then(|mut n| n.take()) {
                self.status = note;
            }
        }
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

    /// While the window is open the scale follows it, so the change shows.
    fn follow_scale(&mut self) {
        if self.prefs.ui_scale != self.prefs_dialog.scale {
            self.prefs_dialog.scale = self.prefs.ui_scale;
            self.prefs_scale_pending = true;
        }
    }

    /// Persist the preferences with the current recent list. While the window
    /// is open, what it would put back on Cancel is written instead, so a
    /// change that was not applied never reaches the file. Returns the
    /// outcome to announce.
    pub(super) fn save_preferences(&mut self) -> SaveOutcome {
        self.prefs.recent = self.recent.clone();
        let held = self
            .prefs_dialog
            .state
            .snapshot()
            .filter(|_| self.prefs_dialog.state.open)
            .map(|held| Preferences {
                recent: self.recent.clone(),
                ..held.clone()
            });
        let mut prefs = held.unwrap_or_else(|| self.prefs.clone());
        // Another window may have chosen meanwhile to keep old recovery
        // snapshots: of the two settings, only one changed in this window
        // replaces the file's.
        let choice = prefs.recovery_choice();
        if let Store::File(path) = &self.prefs_store {
            if let Some((delete, days)) = recovery_choice_in(path) {
                if choice.0 == self.recovery_choice.0 {
                    prefs.recovery_delete_old = delete;
                }
                if choice.1 == self.recovery_choice.1 {
                    prefs.recovery_keep_days = days;
                }
            }
        }
        match &self.prefs_store {
            Store::Memory => SaveOutcome::Applied,
            Store::SessionOnly(note) => SaveOutcome::Failed(note.clone()),
            Store::File(path) => match save(path, &prefs) {
                Ok(()) => {
                    self.recovery_choice = choice;
                    SaveOutcome::Written
                }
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

    /// Writes the preferences to the file now (#228): through the window's
    /// Apply while it is open, so the change is kept in its snapshot and the
    /// window's Cancel does not put it back; directly when the window is
    /// closed. Used by the 3D mouse calibration wizard, which saves outside
    /// the window's own OK.
    pub(super) fn persist_now(&mut self) {
        if self.prefs_dialog.state.open {
            // Apply saves and takes a fresh snapshot, keeping the window open.
            let _ = kit::prefs_window::press(self, PAGES, kit::prefs_window::Button::Apply);
        } else {
            let _ = self.save_preferences();
        }
    }

    #[cfg(test)]
    pub(super) fn preferences_open(&self) -> bool {
        self.prefs_dialog.state.open
    }
    pub(super) fn open_preferences(&mut self) {
        self.open_preferences_at(PAGE_GENERAL);
    }

    /// Show what the file says of old recovery snapshots now: another window
    /// may have changed it. A change of this window's that could not be
    /// saved stays.
    fn refresh_recovery_choice(&mut self) {
        let Store::File(path) = &self.prefs_store else {
            return;
        };
        if self.prefs.recovery_choice() != self.recovery_choice {
            return;
        }
        if let Some(there) = recovery_choice_in(path) {
            (
                self.prefs.recovery_delete_old,
                self.prefs.recovery_keep_days,
            ) = there;
            self.recovery_choice = there;
        }
    }

    /// Preferences → Security (screenshots).
    #[cfg(all(test, feature = "gui-tests"))]
    pub(super) fn open_security_preferences(&mut self) {
        self.open_preferences_at(PAGE_SECURITY);
    }

    /// Preferences → Security with these signing keys listed (screenshots).
    #[cfg(all(test, feature = "gui-tests"))]
    pub(super) fn open_security_preferences_with_keys(
        &mut self,
        keys: Vec<fluidcraft::signing::SecretKey>,
    ) {
        self.open_preferences_at(PAGE_SECURITY);
        self.prefs_dialog.secret_keys = Pending::Ready(Ok(keys));
    }

    /// Preferences → OpenFOAM with these installations found (screenshots).
    #[cfg(all(test, feature = "gui-tests"))]
    pub(super) fn open_openfoam_preferences_with(
        &mut self,
        installs: Vec<fluidcraft::of::install::InstallInfo>,
    ) {
        self.open_preferences_at(PAGE_OPENFOAM);
        self.prefs_dialog.installs = Pending::Ready(installs);
    }

    pub(super) fn open_preferences_at(&mut self, page: usize) {
        if !self.prefs_dialog.state.open {
            self.refresh_recovery_choice();
        }
        let dialog = &mut self.prefs_dialog;
        dialog.state.open_at(page, PAGES.len());
        dialog.return_to = self.menu_bar.edit.or(self.commands_focus);
        dialog.committed = Some(self.prefs.clone());
        dialog.scale = self.prefs.ui_scale;
        dialog.focus_search = true;
        dialog.pick_note = None;
        dialog.case_folder_note = None;
        dialog.profile_note = None;
        // Look at the hardware and the installations again on each opening.
        dialog.hardware = Pending::Idle;
        dialog.installs = Pending::Idle;
        dialog.install_info.borrow_mut().take();
        self.openfoam.refresh();
    }

    /// Apply and save the current preferences (OK, Apply) and say so.
    fn commit_preferences(&mut self) {
        let before = self.prefs_dialog.committed.take();
        let restart = before.as_ref().is_some_and(|b| {
            b.vsync != self.prefs.vsync
                || b.msaa != self.prefs.msaa
                || b.graphics_adapter != self.prefs.graphics_adapter
        });
        self.prefs.recent = self.recent.clone();
        self.recent.truncate(self.prefs.recent_limit);
        self.prefs.recent.truncate(self.prefs.recent_limit);
        self.openfoam.refresh();
        // Saving writes the live values: the window's snapshot is replaced
        // right after (Apply) or was already taken out (OK).
        let open = std::mem::replace(&mut self.prefs_dialog.state.open, false);
        let outcome = self.save_preferences();
        self.prefs_dialog.state.open = open;
        self.prefs_dialog.committed = Some(self.prefs.clone());
        let restart = if restart {
            "; graphics changes apply on restart"
        } else {
            ""
        };
        self.status = match outcome {
            SaveOutcome::Written => format!("Preferences saved{restart}"),
            SaveOutcome::Applied => format!("Preferences applied{restart}"),
            SaveOutcome::Failed(note) => note,
        };
    }

    /// Restore page defaults for `page`.
    fn restore_page_defaults(&mut self, page: usize) {
        settings::reset_page(&mut self.prefs, page);
        self.follow_scale();
    }

    pub(super) fn preferences_dialog(&mut self, ctx: &egui::Context) {
        // The message catalogs install once at startup (crate::text, #177), not here: the
        // first frame of a test process, or of the app, reads messages before this runs.
        self.trust_prompt(ctx);
        self.case_prompt(ctx);
        self.poll_signing(ctx);
        if !self.prefs_dialog.state.open {
            return;
        }
        // Set up solver's dialog, drawn above this window, takes Escape.
        if self.solver_setup.is_open() {
            self.solver_setup.take_escape(ctx);
        }
        self.poll_openfoam_pick();
        self.poll_case_folder_pick();
        self.poll_profile_pick();
        space_activates_focus(ctx);
        let options = kit::prefs_window::Options {
            id: window_id(),
            prefix: "prefs",
            labels: kit::prefs_window::Labels {
                title: "Preferences",
                icon: "settings",
                ok: "OK",
                cancel: "Cancel",
                apply: "Apply",
                restore_defaults_hint: "Put this page's settings back to how Fluidcraft comes",
            },
            sidebar_footer: None,
            above_page: None,
        };
        // Focus starts in the search field, once the window has drawn it.
        let search = kit::prefs_window::search_id(window_id());
        if self.prefs_dialog.focus_search {
            if ctx.memory(|m| m.has_focus(search)) {
                self.prefs_dialog.focus_search = false;
            } else {
                ctx.memory_mut(|m| m.request_focus(search));
                ctx.request_repaint();
            }
        }
        if let Some(button) = footer_enter(ctx) {
            if button != kit::prefs_window::Button::Apply || kit::prefs_window::apply_pending(self)
            {
                let _ = kit::prefs_window::press(self, PAGES, button);
            }
        }
        kit::prefs_window::show(ctx, self, PAGES, &options, |app| app.follow_scale());
        ctx.accesskit_node_builder(search, |node| node.set_label("Search preferences"));
        if self.prefs_dialog.state.open {
            // Modal: focus and clicks stay in the window (and its popups) until it closes.
            if let Some(layer) = ctx.read_response(search).map(|r| r.layer_id) {
                ctx.memory_mut(|m| m.set_modal_layer(layer));
            }
        }
        if !self.prefs_dialog.state.open {
            // Closed: focus goes back to Edit once the window's controls are gone.
            let focused = ctx.memory(|m| m.focused());
            self.commands_return = Some((2, focused, self.prefs_dialog.return_to));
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

/// Light or Dark force the theme; System follows the desktop when the
/// platform reports a theme and otherwise leaves the current one.
pub(super) fn wanted_dark(theme: Theme, system: Option<egui::Theme>) -> Option<bool> {
    match theme {
        Theme::Light => Some(false),
        Theme::Dark => Some(true),
        Theme::System => system.map(|t| t == egui::Theme::Dark),
    }
}

/// Enter on a focused footer button presses it. The kit's window keeps Enter
/// for its fields, so its footer buttons would otherwise answer only Space.
fn footer_enter(ctx: &egui::Context) -> Option<kit::prefs_window::Button> {
    use kit::prefs_window::Button;
    if egui::Popup::is_any_open(ctx)
        || !ctx.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::Enter))
    {
        return None;
    }
    let id = ctx.memory(|m| m.focused())?;
    let centre = ctx.read_response(id)?.rect.center();
    let button = [
        ("ok", Button::Ok),
        ("apply", Button::Apply),
        ("cancel", Button::Cancel),
        ("defaults", Button::Defaults),
    ]
    .into_iter()
    .find(|(name, _)| {
        solidcraft_ui_registry::rect_of(&format!("prefs:{name}"))
            .is_some_and(|r| r.contains(centre))
    })?
    .1;
    ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
    Some(button)
}

/// The kit's whole-number setting over `value` in `range`, named `name`,
/// with the keys of a spin button (#77, `spin`): Up and Down step it by
/// one, Page Up and Page Down by ten. The kit draws the field inside its
/// row, so the id it had last frame names it; a step marks the response
/// changed, as a typed value does.
fn whole_number<T: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    name: &str,
    value: &mut T,
    range: std::ops::RangeInclusive<T>,
) -> egui::Response {
    let key = egui::Id::unique(("preferences spin button", name));
    let steps = spin::take_steps_for(ui, key);
    let now = value.to_f64();
    if steps != 0 {
        let limits = range.start().to_f64()..=range.end().to_f64();
        *value = T::from_f64(spin::stepped(now, steps, 1.0, 0, Some(&limits)));
    }
    let mut response = kit::settings_whole_number(ui, value, range);
    spin::drawn(ui, key, response.id);
    named(ui, &response, name);
    if value.to_f64() != now {
        response.mark_changed();
    }
    response
}

/// Give a control its accessible name, as a reader announces it.
fn named(ui: &egui::Ui, response: &egui::Response, name: &str) {
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_label(name));
}

#[cfg(test)]
#[path = "preferences/tests.rs"]
mod tests;
