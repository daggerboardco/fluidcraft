//! Preferences → Security: everything that runs or fetches something on this
//! computer. The OpenFOAM environment file is a bash script Fluidcraft runs
//! before meshing and solving, so it asks before running a file it has not
//! run before, or one that changed since it was allowed.
use super::*;
use sha2::{Digest, Sha256};

/// Most files read from etc/config.sh for the environment's hash.
const MAX_CONFIG_FILES: usize = 256;

/// The files an OpenFOAM environment is made of, in a fixed order: etc/bashrc,
/// etc/prefs.sh when present, and every file in etc/config.sh. The user's own
/// ~/.OpenFOAM files are not included; the Security page says so.
fn environment_files(bashrc: &Path) -> Vec<PathBuf> {
    let mut files = vec![bashrc.to_path_buf()];
    let Some(etc) = bashrc.parent() else {
        return files;
    };
    let prefs = etc.join("prefs.sh");
    if prefs.is_file() {
        files.push(prefs);
    }
    if let Ok(entries) = std::fs::read_dir(etc.join("config.sh")) {
        let mut config: Vec<PathBuf> = entries
            .take(MAX_CONFIG_FILES)
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect();
        config.sort();
        files.extend(config);
    }
    files
}

/// What identifies a version of the files without reading them.
type Stamp = Vec<(PathBuf, Option<std::time::SystemTime>, u64)>;

fn stamp(files: &[PathBuf]) -> Stamp {
    files
        .iter()
        .map(|f| {
            let meta = std::fs::metadata(f).ok();
            (
                f.clone(),
                meta.as_ref().and_then(|m| m.modified().ok()),
                meta.map_or(0, |m| m.len()),
            )
        })
        .collect()
}

#[cfg(test)]
thread_local! {
    static HASHES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many times this thread hashed an environment (for tests of the cache).
#[cfg(test)]
pub(super) fn hashes_computed() -> usize {
    HASHES.with(std::cell::Cell::get)
}

/// SHA-256 over the environment's files (names and contents); None when
/// etc/bashrc cannot be read. Cached by path and modification times, so a
/// page drawn every frame reads the files only when they change.
pub(super) fn environment_sha256(bashrc: &Path) -> Option<String> {
    type Cache = std::collections::HashMap<PathBuf, (Stamp, Option<String>)>;
    static CACHE: std::sync::Mutex<Option<Cache>> = std::sync::Mutex::new(None);
    let files = environment_files(bashrc);
    let now = stamp(&files);
    if let Ok(cache) = CACHE.lock() {
        if let Some((seen, hash)) = cache.as_ref().and_then(|c| c.get(bashrc)) {
            if *seen == now {
                return hash.clone();
            }
        }
    }
    #[cfg(test)]
    HASHES.with(|n| n.set(n.get() + 1));
    let hash = (|| {
        let mut hasher = Sha256::new();
        let etc = bashrc.parent().unwrap_or(Path::new(""));
        for (index, file) in files.iter().enumerate() {
            let bytes = match std::fs::read(file) {
                Ok(bytes) => bytes,
                Err(_) if index > 0 => continue,
                Err(_) => return None,
            };
            let name = file.strip_prefix(etc).unwrap_or(file);
            hasher.update(name.to_string_lossy().as_bytes());
            hasher.update([0]);
            hasher.update((bytes.len() as u64).to_le_bytes());
            hasher.update(&bytes);
        }
        Some(
            hasher
                .finalize()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>(),
        )
    })();
    if let Ok(mut cache) = CACHE.lock() {
        cache
            .get_or_insert_with(Default::default)
            .insert(bashrc.to_path_buf(), (now, hash.clone()));
    }
    hash
}

/// Whether an environment file may run without asking.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    Allowed,
    /// Ask; `changed` when it was allowed before with other contents.
    Ask {
        sha256: String,
        changed: bool,
    },
    /// Unreadable: running it fails anyway and names the file.
    Unreadable,
}

pub(super) fn verdict(prefs: &Preferences, bashrc: &Path) -> Verdict {
    if !prefs.confirm_openfoam_environment {
        return Verdict::Allowed;
    }
    let Some(sha256) = environment_sha256(bashrc) else {
        return Verdict::Unreadable;
    };
    let path = bashrc.to_string_lossy();
    let known: Vec<&TrustedFile> = prefs
        .trusted_environments
        .iter()
        .filter(|t| t.path == path)
        .collect();
    if known.iter().any(|t| t.sha256 == sha256) {
        Verdict::Allowed
    } else {
        Verdict::Ask {
            sha256,
            changed: !known.is_empty(),
        }
    }
}

impl Workspace {
    /// The operation `command`, if its OpenFOAM environment file may run now.
    /// Otherwise it waits for the user's answer and None is returned.
    pub(crate) fn allow_openfoam_for(&mut self, command: Command) -> Option<Command> {
        self.openfoam.refresh();
        let install = self.openfoam_install();
        let Some(bashrc) = install.bashrc() else {
            return Some(command);
        };
        match verdict(&self.prefs, bashrc) {
            Verdict::Allowed | Verdict::Unreadable => Some(command),
            Verdict::Ask { sha256, changed } => {
                self.prefs_dialog.trust = Some(TrustPrompt {
                    path: bashrc.to_path_buf(),
                    sha256,
                    changed,
                    command: Some(command),
                    focused: false,
                    return_to: self.commands_focus,
                });
                self.status = "Waiting: allow the OpenFOAM environment file?".into();
                None
            }
        }
    }

    /// Why `bashrc` may not run for a check (Help → About), if it may not.
    pub(crate) fn openfoam_check_blocked(&self, bashrc: Option<&Path>) -> Option<String> {
        let bashrc = bashrc?;
        matches!(verdict(&self.prefs, bashrc), Verdict::Ask { .. }).then(|| {
            format!(
                "not checked: {} has not been allowed yet. Start an operation, or allow it in Preferences → OpenFOAM.",
                bashrc.display()
            )
        })
    }

    /// Record the file as allowed with its current contents.
    fn allow_environment(&mut self, path: &Path, sha256: String) {
        let path = path.to_string_lossy().into_owned();
        self.prefs.trusted_environments.retain(|t| t.path != path);
        self.prefs
            .trusted_environments
            .push(TrustedFile { path, sha256 });
    }

    /// Allow the selected OpenFOAM's environment file as it is now (the
    /// OpenFOAM page's Allow button). Returns whether anything was allowed.
    pub(super) fn allow_selected_environment(&mut self) -> bool {
        let install = self.openfoam.get(&self.prefs.openfoam_bashrc).0;
        let Some(bashrc) = install.bashrc().map(Path::to_path_buf) else {
            return false;
        };
        match environment_sha256(&bashrc) {
            Some(sha256) => {
                self.allow_environment(&bashrc, sha256);
                true
            }
            None => false,
        }
    }

    /// The question, while one is up. Allow records the file and starts the
    /// waiting operation; Cancel or Escape starts nothing.
    pub(in crate::preferences) fn trust_prompt(&mut self, ctx: &egui::Context) {
        let Some(mut prompt) = self.prefs_dialog.trust.take() else {
            return;
        };
        let mut answer = None;
        let mut cancel_id = None;
        let mut allow_id = None;
        let title = "Allow the OpenFOAM environment file?";
        let modal = egui::Modal::new(egui::Id::unique("openfoam-environment-prompt")).show(ctx, |ui| {
            ui.set_max_width(520.0);
            ui.ctx().accesskit_node_builder(ui.scope_id(), |node| {
                node.set_role(egui::accesskit::Role::AlertDialog);
                node.set_label(title);
            });
            ui.heading(title);
            ui.label("Fluidcraft loads OpenFOAM by running this file with bash before it meshes or solves:");
            ui.monospace(prompt.path.display().to_string());
            ui.label(if prompt.changed {
                "This file changed since you allowed it."
            } else {
                "Fluidcraft has not run this file before."
            });
            ui.label("Allow it only if you trust where it came from. You can stop asking in Preferences → Security.");
            ui.horizontal(|ui| {
                let allow = kit::button(
                    ui,
                    if prompt.command.is_some() { "Allow and continue" } else { "Allow" },
                    kit::Button::Normal,
                );
                allow_id = Some(allow.id);
                let cancel = kit::button(ui, "Cancel", kit::Button::Normal);
                cancel_id = Some(cancel.id);
                if allow.clicked() {
                    answer = Some(true);
                } else if cancel.clicked() {
                    answer = Some(false);
                }
            });
        });
        // Focus starts on Cancel and stays on the two buttons.
        let focused = ctx.memory(|m| m.focused());
        let inside = focused.is_some() && (focused == allow_id || focused == cancel_id);
        if !std::mem::replace(&mut prompt.focused, true) || !inside {
            if let Some(cancel) = cancel_id {
                ctx.memory_mut(|m| m.request_focus(cancel));
                ctx.request_repaint();
            }
        }
        if answer.is_none() && modal.should_close() {
            answer = Some(false);
        }
        match answer {
            None => self.prefs_dialog.trust = Some(prompt),
            Some(allowed) => {
                self.commands_return = Some((2, focused, prompt.return_to));
                if allowed {
                    self.allow_environment(&prompt.path, prompt.sha256);
                    self.save_recent();
                    if let Some(command) = prompt.command {
                        self.launch_command(command);
                    } else {
                        self.status = "OpenFOAM environment file allowed".into();
                    }
                } else {
                    self.status =
                        "Not started: the OpenFOAM environment file was not allowed".into();
                }
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn allow_openfoam_environment(&mut self) {
        assert!(
            self.allow_selected_environment(),
            "no environment file to allow"
        );
    }
}

/// The Security page.
pub(super) fn page(ui: &mut egui::Ui, app: &mut Workspace) {
    kit::settings_page(ui, |ui| {
        kit::settings_heading(
            ui,
            "Security",
            "What Fluidcraft runs or fetches on this computer. These settings stay on this computer.",
        );
        kit::settings_section(ui, "environment", "OpenFOAM environment file", |ui| {
            let response = setting::confirm_openfoam_environment(app, ui);
            named(
                ui,
                &response,
                "Ask before running a new or changed OpenFOAM environment file",
            );
            note(
                ui,
                "The environment file (etc/bashrc) is a bash script. Fluidcraft runs it before meshing and solving, so it asks the first time it uses a file and again whenever the file changes.",
            );
            note(
                ui,
                "What is checked: etc/bashrc and the files it reads from the same etc folder (etc/prefs.sh and etc/config.sh). Not checked: OpenFOAM settings in your home folder (~/.OpenFOAM) and anything else those scripts load.",
            );
            let mut forget = None;
            if app.prefs.trusted_environments.is_empty() {
                note(ui, "No environment files have been allowed yet.");
            }
            for (index, trusted) in app.prefs.trusted_environments.iter().enumerate() {
                kit::row(ui, "Allowed file", |ui| {
                    ui.horizontal(|ui| {
                        ui.label(&trusted.path);
                        let button = kit::button(ui, "Forget", kit::Button::Normal);
                        named(ui, &button, &format!("Forget {}", trusted.path));
                        if button.clicked() {
                            forget = Some(index);
                        }
                    })
                });
            }
            if let Some(index) = forget {
                app.prefs.trusted_environments.remove(index);
            }
        });
        kit::settings_section(ui, "downloads", "Downloads", |ui| {
            kit::row(ui, "Example case downloads", |ui| {
                note(
                    ui,
                    "Planned (#85, #96): example cases will be checked against a SHA-256 checksum built into Fluidcraft before they are opened, and nothing in them will run. This version does not download examples.",
                )
            });
        });
        kit::settings_section(ui, "reports", "Problem reports", |ui| {
            use fluidcraft::problem_report::Destination;
            const OPTIONS: [(Destination, &str); 2] = [
                (Destination::Private, "Private report (copy it and send it)"),
                (Destination::GithubDraft, "GitHub issue draft"),
            ];
            let mut selected = OPTIONS
                .iter()
                .position(|(d, _)| *d == app.prefs.problem_reports)
                .unwrap_or(0);
            let labels: Vec<&str> = OPTIONS.iter().map(|(_, l)| *l).collect();
            super::pages::choice(
                ui,
                "Send reports to",
                "prefs_reports",
                &mut selected,
                &labels,
            );
            app.prefs.problem_reports = OPTIONS[selected.min(1)].0;
            note(
                ui,
                "Help → Report an issue shows the whole report first: the Fluidcraft and OpenFOAM versions, the system, the last status and the end of the last operation's log, with paths on this computer, your user name, the computer's name and process ids removed. Nothing is sent by Fluidcraft. A private address for reports is not set up yet, so a private report is copied and sent by you; a GitHub issue draft opens the issue form of the Fluidcraft repository in your browser, and who can read it there depends on that repository.",
            );
        });
        kit::settings_section(ui, "updates", "Update checks", |ui| {
            use fluidcraft::problem_report::{server, RELEASE_CHANNEL};
            let channel = RELEASE_CHANNEL;
            let response = ui
                .add_enabled_ui(channel.is_some(), |ui| {
                    kit::checkbox(
                        ui,
                        "Check for updates at start and daily",
                        &mut app.prefs.update_checks,
                    )
                })
                .inner;
            named(ui, &response, "Check for updates at start and daily");
            note(
                ui,
                &match channel {
                    Some(url) => format!(
                        "Server: {}. Off until you turn it on; only the version number of the newest release is asked for.",
                        server(url)
                    ),
                    None => "Server: none. Fluidcraft has no release channel yet, so it never contacts a server to look for updates. The setting stays off until one exists and you turn it on.".to_owned(),
                },
            );
        });
        kit::settings_section(ui, "case_code", "Code in cases", |ui| {
            kit::row(ui, "Case scripts", |ui| {
                note(
                    ui,
                    "Fluidcraft never runs Allrun or Allclean scripts; it runs the OpenFOAM tools itself.",
                )
            });
            kit::row(ui, "Code in case files", |ui| {
                note(
                    ui,
                    "OpenFOAM compiles and runs code written in case files (#codeStream, coded boundary conditions). Fluidcraft does not check for it yet, so only open cases you trust.",
                )
            });
        });
    });
}
