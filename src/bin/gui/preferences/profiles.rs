//! Preferences profiles: the look and units settings kept together under a
//! name ("Laptop", "Big screen") and switched at once, saved in Preferences
//! and exported or imported as one `fluidcraft-profile/1` file.
//!
//! Adapted from SolidCraft's settings profiles
//! (crates/ui-egui/src/settings_profiles.rs, MIT OR Apache-2.0, The SolidCraft
//! Authors). As there, a profile holds only listed keys: settings that belong
//! to this computer (graphics card, hardware, the OpenFOAM installation) and
//! every Security setting stay out, so importing a profile can never loosen a
//! trust decision. Every document is checked first: other keys are dropped,
//! names and sizes are capped, and each value is applied through the same
//! checks a hand-edited preferences file gets.
use super::*;
use serde_json::{Map, Value};

/// The format tag of a profile document.
pub(in crate::preferences) const FORMAT: &str = "fluidcraft-profile/1";
/// Most profiles kept.
pub(in crate::preferences) const MAX_PROFILES: usize = 32;
/// Most characters in a profile name.
pub(in crate::preferences) const MAX_NAME: usize = 64;
/// Most bytes read from a profile file.
pub(in crate::preferences) const MAX_FILE_BYTES: u64 = 64 * 1024;

/// The preferences a profile holds: Appearance and Units.
pub(in crate::preferences) const HELD: &[&str] = &[
    "theme",
    "ui_scale",
    "reduce_motion",
    "startup_length_units",
    "setup_units",
    "result_units",
];

/// A named set of the [`HELD`] settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Profile {
    pub(crate) name: String,
    pub(crate) settings: Map<String, Value>,
}

/// A name trimmed to one line and [`MAX_NAME`] characters; `None` if empty.
pub(in crate::preferences) fn clean_name(name: &str) -> Option<String> {
    let name: String = name
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect();
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// The held settings of `prefs`, under `name`.
pub(in crate::preferences) fn capture(prefs: &Preferences, name: &str) -> Option<Profile> {
    let name = clean_name(name)?;
    let all = serde_json::to_value(prefs).ok()?;
    let settings = HELD
        .iter()
        .filter_map(|key| all.get(*key).map(|v| (key.to_string(), v.clone())))
        .collect();
    Some(Profile { name, settings })
}

/// Set each held setting of `profile` on `prefs`. A value this version can't
/// read keeps the current one; the result is clamped like a loaded file.
pub(in crate::preferences) fn apply(prefs: &Preferences, profile: &Profile) -> Preferences {
    let mut current = prefs.clone();
    for (key, value) in &profile.settings {
        // A profile from before #148 held the unit family as `unit_system`.
        let key = match key.as_str() {
            settings::LEGACY_UNIT_SYSTEM
                if !profile
                    .settings
                    .contains_key(settings::STARTUP_LENGTH_UNITS) =>
            {
                settings::STARTUP_LENGTH_UNITS
            }
            key => key,
        };
        if !HELD.contains(&key) {
            continue;
        }
        let Ok(Value::Object(mut map)) = serde_json::to_value(&current) else {
            break;
        };
        map.insert(key.to_owned(), value.clone());
        if let Ok(next) = serde_json::from_value::<Preferences>(Value::Object(map)) {
            current = next;
        }
    }
    let recent = current.recent.clone();
    let mut sanitized = current.sanitized();
    sanitized.recent = recent;
    sanitized
}

/// Whether applying `profile` would change nothing.
pub(in crate::preferences) fn is_active(prefs: &Preferences, profile: &Profile) -> bool {
    apply(prefs, profile) == *prefs
}

/// The file an exported profile is written as.
pub(in crate::preferences) fn export(profile: &Profile) -> String {
    let document = serde_json::json!({
        "format": FORMAT,
        "name": profile.name,
        "settings": profile.settings,
    });
    serde_json::to_string_pretty(&document).unwrap_or_default()
}

/// Read a profile file: its format must match; other keys are dropped.
pub(in crate::preferences) fn import(bytes: &[u8]) -> Result<Profile, String> {
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("This file is too large to be a profile.".into());
    }
    let value: Value =
        serde_json::from_slice(bytes).map_err(|_| "This file is not a Fluidcraft profile.")?;
    if value.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err("This file is not a Fluidcraft profile.".into());
    }
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .and_then(clean_name)
        .ok_or("The profile has no name.")?;
    let settings = value
        .get("settings")
        .and_then(Value::as_object)
        .map(|map| {
            map.iter()
                .filter(|(key, _)| HELD.contains(&key.as_str()))
                .filter_map(|(key, value)| Some((key.clone(), checked(key, value)?)))
                .collect()
        })
        .unwrap_or_default();
    Ok(Profile { name, settings })
}

/// `value` for the held setting `key` as this version would store it: read
/// as its type and clamped like a loaded file; None when it can't be read.
fn checked(key: &str, value: &Value) -> Option<Value> {
    let Ok(Value::Object(mut map)) = serde_json::to_value(Preferences::default()) else {
        return None;
    };
    map.insert(key.to_owned(), value.clone());
    let prefs = serde_json::from_value::<Preferences>(Value::Object(map))
        .ok()?
        .sanitized();
    serde_json::to_value(prefs).ok()?.get(key).cloned()
}

/// Why a profile was not added.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::preferences) enum AddError {
    /// A profile has this name; [`replace`] it after asking.
    Exists(String),
    Full,
}

impl std::fmt::Display for AddError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Exists(name) => write!(f, "A profile named \u{201c}{name}\u{201d} exists."),
            Self::Full => write!(f, "At most {MAX_PROFILES} profiles can be kept."),
        }
    }
}

/// Put `profile` in place of the one with its name (or add it).
pub(in crate::preferences) fn replace(list: &mut Vec<Profile>, profile: Profile) {
    if let Some(index) = list.iter().position(|p| p.name == profile.name) {
        list[index] = profile;
    } else if list.len() < MAX_PROFILES {
        list.push(profile);
    }
}

/// Add `profile`. A name in use or a full list is refused.
pub(in crate::preferences) fn add(
    list: &mut Vec<Profile>,
    profile: Profile,
) -> Result<(), AddError> {
    if list.iter().any(|p| p.name == profile.name) {
        return Err(AddError::Exists(profile.name));
    }
    if list.len() >= MAX_PROFILES {
        return Err(AddError::Full);
    }
    list.push(profile);
    Ok(())
}

/// Add `profile` from the Profiles section: a name in use waits for the
/// user to confirm the replacement. Returns the note to show.
fn offer(app: &mut Workspace, profile: Profile, done: &str) -> String {
    let name = profile.name.clone();
    match add(&mut app.prefs.profiles, profile.clone()) {
        Ok(()) => format!("{done} \u{201c}{name}\u{201d}"),
        Err(AddError::Exists(_)) => {
            app.prefs_dialog.profile_replace = Some(profile);
            format!("A profile named \u{201c}{name}\u{201d} exists. Replace it?")
        }
        Err(error) => error.to_string(),
    }
}

/// A profile file being chosen: what to do with it.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::preferences) enum FileOp {
    Import,
    Export(usize),
}

pub(in crate::preferences) type FilePick =
    std::sync::mpsc::Receiver<(FileOp, Result<Option<PathBuf>, String>)>;

impl Workspace {
    /// Import… or Export… on the platform's file chooser.
    fn choose_profile_file(&mut self, ctx: &egui::Context, op: FileOp) {
        if self.prefs_dialog.profile_pick.is_some() {
            return;
        }
        let mut dialog = self
            .folder_dialog
            .clone()
            .add_filter("Fluidcraft profile", &["json"]);
        if let Some(home) = std::env::var_os("HOME") {
            dialog = dialog.set_directory(home);
        }
        if let FileOp::Export(index) = &op {
            let name = self
                .prefs
                .profiles
                .get(*index)
                .map(|p| p.name.clone())
                .unwrap_or_default();
            dialog = dialog
                .set_title("Export profile")
                .set_file_name(format!("{name}.json"));
        } else {
            dialog = dialog.set_title("Import profile");
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        let task_op = op.clone();
        let spawned = std::thread::Builder::new()
            .name("profile-file-picker".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map(|runtime| {
                            runtime
                                .block_on(async {
                                    match task_op {
                                        FileOp::Import => dialog.pick_file().await,
                                        FileOp::Export(_) => dialog.save_file().await,
                                    }
                                })
                                .map(|file| file.path().to_owned())
                        })
                        .map_err(|error| error.to_string())
                }))
                .unwrap_or_else(|_| Err("native chooser failed".into()));
                let _ = sender.send((task_op, result));
                ctx.request_repaint();
            });
        match spawned {
            Ok(_) => self.prefs_dialog.profile_pick = Some(receiver),
            Err(error) => self.finish_profile_file(op, Err(error.to_string())),
        }
    }

    pub(in crate::preferences) fn poll_profile_pick(&mut self) {
        let Some(receiver) = &self.prefs_dialog.profile_pick else {
            return;
        };
        let (op, result) = match receiver.try_recv() {
            Ok(done) => done,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                (FileOp::Import, Err("worker disconnected".into()))
            }
        };
        self.prefs_dialog.profile_pick = None;
        self.finish_profile_file(op, result);
    }

    /// Read or write the chosen profile file and say what happened.
    pub(in crate::preferences) fn finish_profile_file(
        &mut self,
        op: FileOp,
        result: Result<Option<PathBuf>, String>,
    ) {
        let path = match result {
            Ok(None) => return,
            Ok(Some(path)) => path,
            Err(error) => {
                self.prefs_dialog.profile_note =
                    Some(format!("The file chooser is not available: {error}"));
                return;
            }
        };
        self.prefs_dialog.profile_note = Some(match op {
            FileOp::Export(index) => match self.prefs.profiles.get(index) {
                Some(profile) => match std::fs::write(&path, export(profile)) {
                    Ok(()) => format!("Exported \u{201c}{}\u{201d}", profile.name),
                    Err(e) => format!("The profile could not be written: {e}"),
                },
                None => return,
            },
            FileOp::Import => {
                let read = std::fs::File::open(&path).and_then(|file| {
                    use std::io::Read;
                    let mut bytes = Vec::new();
                    file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes)?;
                    Ok(bytes)
                });
                match read.map_err(|e| format!("The file could not be read: {e}")) {
                    Err(note) => note,
                    Ok(bytes) => match import(&bytes) {
                        Err(note) => note,
                        Ok(profile) => offer(self, profile, "Imported"),
                    },
                }
            }
        });
    }
}

/// The Profiles section of the General page.
pub(in crate::preferences) fn section(ui: &mut egui::Ui, app: &mut Workspace) {
    kit::settings_section(ui, "profiles", "Profiles", |ui| {
        note(
            ui,
            "A profile keeps the Appearance and Units settings under a name so you can switch them at once. Settings for this computer (graphics card, hardware, OpenFOAM) and Security settings are never part of a profile.",
        );
        let mut remove = None;
        let mut use_profile = None;
        let mut export_profile = None;
        for (index, profile) in app.prefs.profiles.iter().enumerate() {
            let active = is_active(&app.prefs, profile);
            let label = if active {
                format!("{} (in use)", profile.name)
            } else {
                profile.name.clone()
            };
            kit::row(ui, &label, |ui| {
                ui.horizontal(|ui| {
                    let apply = ui.add_enabled(!active, egui::Button::new("Use"));
                    named(ui, &apply, &format!("Use profile {}", profile.name));
                    if apply.clicked() {
                        use_profile = Some(index);
                    }
                    let export = ui.button("Export…");
                    named(ui, &export, &format!("Export profile {}", profile.name));
                    if export.clicked() {
                        export_profile = Some(index);
                    }
                    let delete = ui.button("Remove");
                    named(ui, &delete, &format!("Remove profile {}", profile.name));
                    if delete.clicked() {
                        remove = Some(index);
                    }
                })
                .response
            });
        }
        if let Some(index) = use_profile {
            if let Some(profile) = app.prefs.profiles.get(index).cloned() {
                app.prefs = apply(&app.prefs, &profile);
                app.prefs_dialog.profile_note =
                    Some(format!("Using \u{201c}{}\u{201d}", profile.name));
            }
        }
        if let Some(index) = remove {
            if index < app.prefs.profiles.len() {
                let gone = app.prefs.profiles.remove(index);
                app.prefs_dialog.profile_note =
                    Some(format!("Removed \u{201c}{}\u{201d}", gone.name));
            }
        }
        if let Some(index) = export_profile {
            app.choose_profile_file(ui.ctx(), FileOp::Export(index));
        }
        kit::row(ui, "New profile name", |ui| {
            let (_, response) =
                kit::text_field_reserving(ui, &mut app.prefs_dialog.profile_name, "Laptop", 0.0);
            named(ui, &response, "New profile name");
            response
        });
        if app.prefs_dialog.profile_name.chars().count() > MAX_NAME {
            app.prefs_dialog.profile_name = app
                .prefs_dialog
                .profile_name
                .chars()
                .take(MAX_NAME)
                .collect();
        }
        ui.horizontal(|ui| {
            let can_save = clean_name(&app.prefs_dialog.profile_name).is_some();
            let save = ui.add_enabled(can_save, egui::Button::new("Save as new profile"));
            named(ui, &save, "Save as new profile");
            if save.clicked() {
                if let Some(profile) = capture(&app.prefs, &app.prefs_dialog.profile_name) {
                    app.prefs_dialog.profile_name.clear();
                    let note = offer(app, profile, "Saved");
                    app.prefs_dialog.profile_note = Some(note);
                }
            }
            let import_button = ui.button("Import profile…");
            named(ui, &import_button, "Import profile…");
            if import_button.clicked() {
                app.choose_profile_file(ui.ctx(), FileOp::Import);
            }
        });
        if let Some(text) = &app.prefs_dialog.profile_note {
            note(ui, text);
        }
        if let Some(pending) = app.prefs_dialog.profile_replace.clone() {
            ui.horizontal(|ui| {
                let replace_button = ui.button("Replace");
                named(
                    ui,
                    &replace_button,
                    &format!("Replace profile {}", pending.name),
                );
                if replace_button.clicked() {
                    app.prefs_dialog.profile_note =
                        Some(format!("Replaced \u{201c}{}\u{201d}", pending.name));
                    replace(&mut app.prefs.profiles, pending.clone());
                    app.prefs_dialog.profile_replace = None;
                }
                let keep = ui.button("Keep the existing profile");
                named(ui, &keep, "Keep the existing profile");
                if keep.clicked() {
                    app.prefs_dialog.profile_note = None;
                    app.prefs_dialog.profile_replace = None;
                }
            });
        }
    });
}
