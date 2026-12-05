//! Preferences → OpenFOAM: which installation meshing and solving use.
//! Choose its folder with Browse… (Fluidcraft finds `etc/bashrc` in it) or
//! pick one Fluidcraft found; the page names the version and says whether
//! this Fluidcraft supports it.
use super::*;
use fluidcraft::of::install::{self, InstallInfo, Support};

impl Workspace {
    /// Browse… for the installation folder, on the platform's folder chooser.
    fn browse_openfoam(&mut self, ctx: &egui::Context) {
        if self.prefs_dialog.pick.is_some() {
            return;
        }
        let mut dialog = self
            .folder_dialog
            .clone()
            .set_title("Choose the OpenFOAM installation folder");
        let start = self
            .selected_install()
            .map(|info| info.root)
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from));
        if let Some(start) = start {
            dialog = dialog.set_directory(start);
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("openfoam-folder-picker".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map(|runtime| {
                            runtime
                                .block_on(dialog.pick_folder())
                                .map(|folder| folder.path().to_owned())
                        })
                        .map_err(|error| error.to_string())
                }))
                .unwrap_or_else(|_| Err("native chooser failed".into()));
                let _ = sender.send(result);
                ctx.request_repaint();
            });
        match spawned {
            Ok(_) => self.prefs_dialog.pick = Some(receiver),
            Err(error) => self.finish_openfoam_pick(Err(error.to_string())),
        }
    }

    pub(in crate::preferences) fn poll_openfoam_pick(&mut self) {
        let Some(receiver) = &self.prefs_dialog.pick else {
            return;
        };
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Err("worker disconnected".into()),
        };
        self.prefs_dialog.pick = None;
        self.finish_openfoam_pick(result);
    }

    /// Take up the chosen folder: its `etc/bashrc` becomes the setting.
    pub(super) fn finish_openfoam_pick(&mut self, result: Result<Option<PathBuf>, String>) {
        self.prefs_dialog.pick_note = match result {
            Ok(None) => None,
            Err(error) => Some(format!("The folder chooser is not available: {error}")),
            Ok(Some(folder)) => match install::bashrc_in(&folder) {
                Some(bashrc) => {
                    self.prefs.openfoam_bashrc = bashrc.to_string_lossy().into_owned();
                    None
                }
                None => Some(format!(
                    "No OpenFOAM installation in {}. Choose the folder that holds etc/bashrc, such as OpenFOAM-14.",
                    folder.display()
                )),
            },
        };
    }

    /// The installation the current setting selects, read from its bashrc.
    pub(super) fn selected_install(&self) -> Option<InstallInfo> {
        use fluidcraft::launch::Install;
        let bashrc = match self.openfoam.get(&self.prefs.openfoam_bashrc).0 {
            Install::Preferred(path) | Install::Detected(path) => path,
            Install::Inherited => {
                PathBuf::from(std::env::var_os(fluidcraft::launch::PROJECT_DIR_VAR)?)
                    .join("etc/bashrc")
            }
            Install::None => return None,
        };
        let cache = &self.prefs_dialog.install_info;
        if let Some((path, info)) = &*cache.borrow() {
            if *path == bashrc {
                return info.clone();
            }
        }
        let info = InstallInfo::read(&bashrc);
        *cache.borrow_mut() = Some((bashrc, info.clone()));
        info
    }
}

fn support_text(info: &InstallInfo) -> (String, bool) {
    match info.support() {
        Support::Supported => (
            format!(
                "Supported: this Fluidcraft is built and tested for OpenFOAM {}.",
                install::SUPPORTED_RELEASE
            ),
            false,
        ),
        Support::NotVerified(text) | Support::Unsupported(text) => (text, true),
    }
}

/// The OpenFOAM page.
pub(super) fn page(ui: &mut egui::Ui, app: &mut Workspace) {
    let ctx = ui.ctx().clone();
    app.prefs_dialog.installs.start(&ctx, "openfoam-scan", || {
        install::scan(std::env::var_os("HOME").map(PathBuf::from).as_deref())
    });
    kit::settings_page(ui, |ui| {
        kit::settings_heading(
            ui,
            "OpenFOAM",
            "The OpenFOAM that meshes and solves your cases. This setting stays on this computer.",
        );
        kit::settings_section(ui, "installation", "Installation", |ui| {
            let (selected, missing) = app.openfoam.get(&app.prefs.openfoam_bashrc);
            let info = app.selected_install();
            // Rows clip their control to one line: each value gets its own
            // row, and the buttons and support text sit outside them.
            let folder = match (&info, missing) {
                (_, true) => format!("{} does not exist", app.prefs.openfoam_bashrc),
                (Some(info), false) => info.root.display().to_string(),
                (None, false) => "None found".to_owned(),
            };
            kit::value_row(ui, "OpenFOAM installation folder", &folder);
            kit::row(ui, "Installation actions", |ui| {
                ui.horizontal(|ui| {
                    let browse = kit::button(ui, "Browse…", kit::Button::Normal);
                    named(ui, &browse, "Browse for the OpenFOAM installation folder");
                    if browse.clicked() {
                        app.browse_openfoam(ui.ctx());
                    }
                    if !app.prefs.openfoam_bashrc.is_empty() {
                        let auto = kit::button(ui, "Find automatically", kit::Button::Normal);
                        if auto.clicked() {
                            app.prefs.openfoam_bashrc.clear();
                            app.prefs_dialog.pick_note = None;
                        }
                    }
                })
                .response
            });
            if let Some(note) = &app.prefs_dialog.pick_note {
                kit::text(ui, note, kit::Text::Error("openfoam_pick"));
            }
            match &info {
                Some(info) => {
                    let (text, warn) = support_text(info);
                    kit::value_row(ui, "Version", &info.name());
                    let tone = if warn {
                        kit::StatusTone::Error
                    } else {
                        kit::StatusTone::Dim
                    };
                    kit::status_line(ui, &text, tone);
                }
                None => {
                    kit::value_row(ui, "Version", "Unknown: no OpenFOAM is selected");
                }
            }
            note(ui, &selected.describe());
            if let Some(bashrc) = selected.bashrc().map(Path::to_path_buf) {
                if let security::Verdict::Ask { changed, .. } =
                    security::verdict(&app.prefs, &bashrc)
                {
                    let text = if changed {
                        "Its environment file changed since you allowed it. Fluidcraft will ask before running it."
                    } else {
                        "Fluidcraft will ask before running its environment file the first time."
                    };
                    note(ui, text);
                    let allow =
                        kit::button(ui, "Allow its environment file now", kit::Button::Normal);
                    if allow.clicked() {
                        app.allow_selected_environment();
                    }
                }
            }
        });
        kit::settings_section(ui, "found", "Installations found on this computer", |ui| {
            let mut chosen = None;
            let mut again = false;
            let failure = app.prefs_dialog.installs.failure().map(str::to_owned);
            match app.prefs_dialog.installs.poll() {
                None if failure.is_some() => {
                    kit::status_line(
                        ui,
                        &format!(
                            "The search for installations stopped: {}. Use Look again.",
                            failure.as_deref().unwrap_or_default()
                        ),
                        kit::StatusTone::Error,
                    );
                }
                None => note(ui, "Looking for OpenFOAM installations…"),
                Some(found) if found.is_empty() => note(
                    ui,
                    "None found in /opt, /usr/lib/openfoam or your home folder.",
                ),
                Some(found) => {
                    for (index, info) in found.iter().enumerate() {
                        let current = app.prefs.openfoam_bashrc == info.bashrc.to_string_lossy();
                        let label = format!("{} in {}", info.name(), info.root.display());
                        kit::row(ui, &info.name(), |ui| {
                            ui.horizontal(|ui| {
                                ui.label(info.root.display().to_string());
                                let button = ui.add_enabled_ui(!current, |ui| {
                                    kit::button(
                                        ui,
                                        if current { "In use" } else { "Use this" },
                                        kit::Button::Normal,
                                    )
                                });
                                named(ui, &button.inner, &format!("Use {label}"));
                                if button.inner.clicked() {
                                    chosen = Some(index);
                                }
                            })
                            .response
                        });
                    }
                }
            }
            if kit::button(ui, "Look again", kit::Button::Normal).clicked() {
                again = true;
            }
            if let (Some(index), Pending::Ready(found)) = (chosen, &app.prefs_dialog.installs) {
                if let Some(info) = found.get(index) {
                    app.prefs.openfoam_bashrc = info.bashrc.to_string_lossy().into_owned();
                    app.prefs_dialog.pick_note = None;
                }
            }
            if again {
                app.prefs_dialog.installs = Pending::Idle;
            }
        });
        kit::settings_section(ui, "get", "Set up solver", |ui| {
            let distro = app.solver_setup.host.distro();
            if distro.can_set_up() {
                let text = match &app.solver_setup.solver {
                    Some(fluidcraft::solver_setup::Solver::Outdated { installed }) => format!(
                        "OpenFOAM {} pack {installed} is installed. This Fluidcraft is tested with pack {}: Set up solver upgrades it, asking for your admin password once.",
                        install::SUPPORTED_RELEASE,
                        fluidcraft::solver_setup::PACK
                    ),
                    _ => format!(
                        "Set up solver installs openfoam.org's OpenFOAM {} (pack {}), asking for your admin password once. Run it again to repair the installation.",
                        install::SUPPORTED_RELEASE,
                        fluidcraft::solver_setup::PACK
                    ),
                };
                note(ui, &text);
                let busy = app.solver_setup.is_open();
                let button = ui.add_enabled_ui(!busy, |ui| {
                    kit::button(ui, "Set up solver…", kit::Button::Normal)
                });
                named(ui, &button.inner, "Set up solver…");
                if button.inner.clicked() {
                    app.request_solver_setup(ui.ctx());
                }
            } else {
                note(
                    ui,
                    &format!(
                        "Set up solver works on Ubuntu and Arch Linux. On {}, install openfoam.org OpenFOAM {}, then choose its folder above.",
                        distro.name(),
                        install::SUPPORTED_RELEASE
                    ),
                );
                let link = ui.add(egui::Link::new("Download OpenFOAM from openfoam.org"));
                named(ui, &link, "Download OpenFOAM from openfoam.org");
                if link.clicked() {
                    app.open_link(install::DOWNLOAD_URL);
                }
            }
        });
        kit::settings_section(ui, "advanced", "Environment file", |ui| {
            kit::settings_row_help(
                ui,
                "Environment file (etc/bashrc)",
                "Browse… fills this in. Empty finds OpenFOAM automatically.",
                |ui| {
                    let (_, response) = kit::text_field_reserving(
                        ui,
                        &mut app.prefs.openfoam_bashrc,
                        "Empty: find OpenFOAM automatically",
                        0.0,
                    );
                    named(ui, &response, "Environment file (etc/bashrc)");
                    response
                },
            );
            note(
                ui,
                "Meshing and solving load this file first, in their own shell with BASH_ENV cleared; Fluidcraft's own environment is not changed.",
            );
        });
    });
}
