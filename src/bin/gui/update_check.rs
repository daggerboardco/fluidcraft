//! Help → Check for updates… (docs/adr/0021): a thin view over
//! `fluidcraft::update`, which reads the signed manifest and says what to
//! offer, and for an AppImage downloads, verifies and installs the update.
//! Restart now closes the app the normal way; `main` then starts the new
//! copy.
use super::*;
use fluidcraft::update::{self, Install, InstallError, Offer, Source, Transfer, Unreachable};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

struct Worker {
    cancel: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<Option<Offer>>>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        // Closing the dialog or the app stops the check; curl is killed
        // within one poll, so this join is short.
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// An update downloading and installing on its own thread.
struct Downloading {
    update: update::Update,
    transfer: Arc<Transfer>,
    handle: Option<std::thread::JoinHandle<Result<(), InstallError>>>,
}
impl Drop for Downloading {
    fn drop(&mut self) {
        // Cancel deletes the partial file; curl is stopped within one poll.
        self.transfer.cancel.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

enum State {
    Closed,
    Checking(Worker),
    Answered(Offer),
    Downloading(Downloading),
    /// Installed; `restarting` while the app closes for Restart now.
    Installed {
        version: String,
        restarting: bool,
    },
    /// Not installed, and nothing changed.
    NotInstalled(update::Update, InstallError),
}

pub(super) struct UpdateCheck {
    /// Where the check reads the manifest, and the key it trusts.
    pub(super) source: Source,
    /// How this copy was installed.
    pub(super) install: Install,
    /// The running version.
    pub(super) running: String,
    state: State,
    /// The AppImage `main` starts once the app has closed (Restart now).
    pub(super) relaunch: Arc<Mutex<Option<PathBuf>>>,
    /// Copy package name was pressed.
    copied: bool,
    // Move focus to the state's default button on the next frame(s).
    focus: bool,
    // The control that opened the dialog; focus returns there on close.
    opener: Option<egui::Id>,
    restore: Option<(egui::Id, u8)>,
}

impl Default for UpdateCheck {
    fn default() -> Self {
        Self {
            source: Source::release(),
            install: Install::detect(),
            running: env!("CARGO_PKG_VERSION").into(),
            state: State::Closed,
            relaunch: Arc::default(),
            copied: false,
            focus: false,
            opener: None,
            restore: None,
        }
    }
}

impl UpdateCheck {
    pub(super) fn is_open(&self) -> bool {
        !matches!(self.state, State::Closed)
    }

    #[cfg(test)]
    pub(super) fn checking(&self) -> bool {
        matches!(self.state, State::Checking(_))
    }

    #[cfg(test)]
    pub(super) fn downloading(&self) -> bool {
        matches!(self.state, State::Downloading(_))
    }

    /// Bytes of the update downloaded so far.
    #[cfg(test)]
    pub(super) fn received(&self) -> u64 {
        match &self.state {
            State::Downloading(d) => d.transfer.received.load(Ordering::Relaxed),
            _ => 0,
        }
    }

    /// The dialog is drawn (it is hidden while the app closes to restart).
    fn shown(&self) -> bool {
        !matches!(
            self.state,
            State::Closed
                | State::Installed {
                    restarting: true,
                    ..
                }
        )
    }

    /// Downloads and installs `update` over the running AppImage.
    fn download(&mut self, update: update::Update) {
        let (Install::AppImage(image), Some(download)) = (&self.install, update.download.clone())
        else {
            return;
        };
        let transfer = Arc::new(Transfer::default());
        let (image, shared) = (image.clone(), transfer.clone());
        let handle = std::thread::spawn(fluidcraft::run_log::inherit(move || {
            update::install(&download, &image, &shared)
        }));
        self.state = State::Downloading(Downloading {
            update,
            transfer,
            handle: Some(handle),
        });
        self.focus = true;
    }

    /// Restart now: `main` starts the new copy if the app closes.
    fn restart(&mut self) {
        if let (State::Installed { restarting, .. }, Install::AppImage(image)) =
            (&mut self.state, &self.install)
        {
            *restarting = true;
            *self.relaunch.lock().unwrap() = Some(image.clone());
        }
    }

    /// The close Restart now started was cancelled (the unsaved-changes
    /// prompt's Cancel): no restart, and the offer shows again (true).
    pub(super) fn restart_cancelled(&mut self) -> bool {
        *self.relaunch.lock().unwrap() = None;
        match &mut self.state {
            State::Installed { restarting, .. } if *restarting => {
                *restarting = false;
                self.focus = true;
                true
            }
            _ => false,
        }
    }

    /// Starts a check (dropping a running one).
    pub(super) fn start(&mut self) {
        let cancel = Arc::new(AtomicBool::new(false));
        let (source, install, running) = (
            self.source.clone(),
            self.install.clone(),
            self.running.clone(),
        );
        let flag = cancel.clone();
        let handle = std::thread::spawn(fluidcraft::run_log::inherit(move || {
            update::check(&source, &running, &install, &flag)
        }));
        self.state = State::Checking(Worker {
            cancel,
            handle: Some(handle),
        });
        self.focus = true;
    }

    fn close(&mut self) {
        self.state = State::Closed;
        self.copied = false;
        self.restore = self.opener.take().map(|id| (id, 8));
    }

    /// Takes the check's answer, or the download's result, once there is one.
    fn poll(&mut self, ctx: &egui::Context) {
        if let State::Downloading(downloading) = &mut self.state {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            if !downloading.handle.as_ref().is_some_and(|h| h.is_finished()) {
                return;
            }
            let result = downloading.handle.take().map(|h| {
                h.join()
                    .unwrap_or_else(|_| Err(InstallError::Failed("the download stopped".into())))
            });
            let update = downloading.update.clone();
            self.state = match result {
                Some(Ok(())) => State::Installed {
                    version: update.version,
                    restarting: false,
                },
                Some(Err(InstallError::Cancelled)) | None => State::Answered(Offer::Update(update)),
                Some(Err(error)) => State::NotInstalled(update, error),
            };
            self.focus = true;
            return;
        }
        let State::Checking(worker) = &mut self.state else {
            return;
        };
        if !worker.handle.as_ref().is_some_and(|h| h.is_finished()) {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
            return;
        }
        let answer = worker.handle.take().and_then(|h| h.join().ok()).flatten();
        if let Some(Offer::SignatureFailed { detail }) = &answer {
            // The technical detail is for the log (and the report), not the dialog.
            eprintln!("Fluidcraft: update check: {detail}");
        }
        self.state = match answer {
            Some(offer) => State::Answered(offer),
            None => State::Closed,
        };
        self.focus = true;
    }
}

/// What a failed signature check may mean, and what to do.
const SIGNATURE_FAILED: &str = "The release files may have been changed after they were \
    signed, or damaged on the way. Report it, so it can be looked into; this copy of \
    Fluidcraft keeps working.";

/// The dialog's text for an answer: its headline, then lines of detail.
fn headline(offer: &Offer, running: &str) -> String {
    match offer {
        Offer::UpToDate { .. } => format!("Fluidcraft {running} is the newest version."),
        Offer::Update(u) => format!(
            "Fluidcraft {} is available. You have {}.",
            u.version, u.running
        ),
        Offer::CantCheck(Unreachable::Unreadable(_)) => {
            "Couldn't read the update information.".into()
        }
        // The server answered; it just has nothing to offer yet.
        Offer::CantCheck(Unreachable::NotPublished) => "No release has been published yet.".into(),
        Offer::CantCheck(_) => "Couldn't reach the release server to check for updates.".into(),
        Offer::SignatureFailed { .. } => "The update information didn't pass its signature \
            check, so nothing was downloaded and nothing changed."
            .into(),
    }
}

/// Why the check couldn't answer, as a sentence, when the headline
/// doesn't already say it.
fn reason(why: &Unreachable) -> Option<String> {
    match why {
        Unreachable::NotPublished => None,
        Unreachable::Http(code) => Some(format!("The release server answered HTTP {code}.")),
        Unreachable::Network(text) | Unreachable::Unreadable(text) => Some(sentence(text)),
    }
}

/// The notes (a CHANGELOG section) as plain text: heading marks dropped
/// and list items shown as bullets. Nothing else is interpreted.
fn plain_notes(notes: &str) -> String {
    notes
        .lines()
        .map(|line| {
            let body = line.trim_start();
            let indent = &line[..line.len() - body.len()];
            if let Some(heading) = body
                .strip_prefix('#')
                .map(|h| h.trim_start_matches('#'))
                .and_then(|h| h.strip_prefix(' '))
            {
                format!("{indent}{heading}")
            } else if let Some(item) = body.strip_prefix("- ").or(body.strip_prefix("* ")) {
                format!("{indent}• {item}")
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn sentence(text: &str) -> String {
    let mut chars = text.trim().chars();
    let mut out: String = chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default();
    if !out.ends_with(['.', '!', '?']) {
        out.push('.');
    }
    out
}

const PACMAN: &str = "Fluidcraft was installed with pacman. Update the fluidcraft-bin package \
    with your AUR helper, then restart Fluidcraft.";
const PACKAGE: &str = "fluidcraft-bin";
const CANT_REPLACE: &str = "This copy of Fluidcraft can't update itself.";
const MISMATCH: &str =
    "The download didn't match the signed checksum, so it was deleted. Nothing changed.";
const WAIT_FOR_RUN: &str = "Wait for the run to finish or stop it first.";

/// Megabytes, as the download progress shows them.
fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1e6)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Clicked {
    Cancel,
    Close,
    TryAgain,
    Report,
    Link(&'static str),
    Download,
    CancelDownload,
    RestartNow,
    CopyPackage,
}

impl Workspace {
    /// Help → Check for updates…: opens the dialog and starts a check.
    pub(super) fn check_for_updates(&mut self, ctx: &egui::Context) {
        if !self.update_check.is_open() {
            self.update_check.opener = self.menu_bar.help.or(ctx.memory(|m| m.focused()));
        }
        self.update_check.start();
    }

    /// The Check for updates dialog. It owns Tab while open; focus returns
    /// to Help when it closes. While the update downloads it is a plain
    /// window instead, so the app keeps working behind it.
    pub(super) fn update_check_dialog(&mut self, ctx: &egui::Context) {
        let running_job = self.job.is_some();
        let check = &mut self.update_check;
        if let Some((id, tries)) = check.restore.take() {
            if ctx.memory(|m| m.focused()) != Some(id) && tries > 0 {
                ctx.memory_mut(|m| m.request_focus(id));
                check.restore = Some((id, tries - 1));
            }
        }
        check.poll(ctx);
        if !check.shown() {
            return;
        }
        let modal = !matches!(check.state, State::Downloading(_));
        let (mut tab, mut reverse) = (false, false);
        if modal {
            reverse = ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab));
            tab =
                reverse || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab));
            if tab {
                ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
            }
        }
        let title = "Check for updates";
        let mut clicked = None;
        let mut focused = false;
        let want_focus = check.focus;
        let mut contents = |ui: &mut egui::Ui| {
            ui.set_max_width(560.0);
            ui.heading(title);
            ui.ctx().accesskit_node_builder(ui.scope_id(), |node| {
                node.set_role(egui::accesskit::Role::Dialog);
                node.set_label(title);
            });
            let (controls, default) = check.body(ui, running_job);
            clicked = controls
                .iter()
                .find(|(r, _)| r.clicked())
                .map(|(_, what)| *what);
            let controls: Vec<egui::Response> = controls.into_iter().map(|(r, _)| r).collect();
            if want_focus {
                if let Some(control) = controls.get(default).filter(|c| c.enabled()) {
                    control.request_focus();
                    focused = true;
                }
            }
            if tab && !controls.is_empty() {
                let at = controls.iter().position(|r| r.has_focus());
                let n = controls.len();
                let next = match (at, reverse) {
                    (Some(i), false) => (i + 1) % n,
                    (Some(i), true) => (i + n - 1) % n,
                    (None, _) => default,
                };
                controls[next].request_focus();
            }
        };
        let should_close = if modal {
            egui::Modal::new(egui::Id::unique("update-check-dialog"))
                .show(ctx, |ui| contents(ui))
                .should_close()
        } else {
            egui::Window::new(title)
                .id(egui::Id::unique("update-check-download"))
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| contents(ui));
            false
        };
        if focused {
            check.focus = false;
        }
        match clicked {
            Some(Clicked::Cancel | Clicked::Close) => self.update_check.close(),
            Some(Clicked::TryAgain) => self.update_check.start(),
            Some(Clicked::Report) => self.open_link(menu_bar::REPORT_URL),
            Some(Clicked::Link(url)) => self.open_link(url),
            Some(Clicked::Download) => {
                let update = match &self.update_check.state {
                    State::Answered(Offer::Update(u)) | State::NotInstalled(u, _) => {
                        Some(u.clone())
                    }
                    _ => None,
                };
                if let Some(update) = update {
                    self.update_check.download(update);
                }
            }
            Some(Clicked::CancelDownload) => {
                if let State::Downloading(downloading) = &self.update_check.state {
                    downloading.transfer.cancel.store(true, Ordering::Relaxed);
                }
            }
            Some(Clicked::RestartNow) if !running_job => {
                self.update_check.restart();
                // The normal close path: unsaved documents get their prompt.
                self.run_menu_command(menu_bar::MenuCommand::Quit, ctx);
            }
            Some(Clicked::RestartNow) => {}
            Some(Clicked::CopyPackage) => {
                ctx.copy_text(PACKAGE.into());
                self.update_check.copied = true;
            }
            None if should_close => self.update_check.close(),
            None => {}
        }
    }
}

impl UpdateCheck {
    /// The dialog's contents for its state: its controls in Tab order, and
    /// which of them takes focus first.
    fn body(
        &self,
        ui: &mut egui::Ui,
        running_job: bool,
    ) -> (Vec<(egui::Response, Clicked)>, usize) {
        let mut controls: Vec<(egui::Response, Clicked)> = Vec::new();
        let mut default = 0;
        match &self.state {
            State::Closed => {}
            State::Checking(_) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    accessibility::status(ui, "Checking for updates…");
                });
                ui.add_space(8.0);
                controls.push((ui.button("Cancel"), Clicked::Cancel));
            }
            State::Downloading(downloading) => {
                let total = downloading.update.download.as_ref().map_or(0, |d| d.size);
                let received = downloading.transfer.received.load(Ordering::Relaxed);
                accessibility::status(
                    ui,
                    &format!("Downloading Fluidcraft {}…", downloading.update.version),
                );
                let text = format!("{} of {}", megabytes(received.min(total)), megabytes(total));
                let fraction = received.min(total) as f32 / total.max(1) as f32;
                let bar = ui.add(egui::ProgressBar::new(fraction).text(text.as_str()));
                ui.ctx().accesskit_node_builder(bar.id, |node| {
                    node.set_label("Download progress");
                    node.set_value(text.as_str());
                });
                ui.add_space(8.0);
                controls.push((ui.button("Cancel"), Clicked::CancelDownload));
            }
            State::Installed { version, .. } => {
                accessibility::status(
                    ui,
                    &format!(
                        "Fluidcraft {version} is installed. It starts the next time you open Fluidcraft."
                    ),
                );
                if running_job {
                    ui.label(WAIT_FOR_RUN);
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    controls.push((
                        ui.add_enabled(!running_job, egui::Button::new("Restart now")),
                        Clicked::RestartNow,
                    ));
                    controls.push((ui.button("Later"), Clicked::Close));
                });
                // A disabled button can't take focus: Later does.
                default = usize::from(running_job);
            }
            State::NotInstalled(_, error) => {
                match error {
                    InstallError::Checksum => accessibility::status(ui, MISMATCH),
                    InstallError::Failed(why) => {
                        accessibility::status(
                            ui,
                            "The update couldn't be downloaded and installed. Nothing changed.",
                        );
                        ui.label(sentence(why));
                    }
                    InstallError::Cancelled => {}
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if matches!(error, InstallError::Checksum) {
                        controls.push((ui.button("Report an issue"), Clicked::Report));
                        default = controls.len();
                    } else {
                        controls.push((ui.button("Try again"), Clicked::Download));
                    }
                    controls.push((ui.button("Close"), Clicked::Close));
                });
            }
            State::Answered(offer) => {
                accessibility::status(ui, &headline(offer, &self.running));
                match offer {
                    Offer::UpToDate { .. } => {
                        ui.add_space(8.0);
                        controls.push((ui.button("Close"), Clicked::Close));
                    }
                    Offer::Update(u) => {
                        ui.add_space(8.0);
                        ui.strong(format!("What's new in {}", u.version));
                        egui::ScrollArea::vertical()
                            .max_height(260.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.label(plain_notes(&u.notes));
                            });
                        controls.push((
                            ui.link("All release notes"),
                            Clicked::Link(update::RELEASES_URL),
                        ));
                        if let Some(download) = &u.download {
                            ui.label(format!(
                                "Download size: {}",
                                fluidcraft::example_pack::size_label(download.size)
                            ));
                        }
                        let replaceable =
                            matches!(self.install, Install::AppImage(_)) && u.download.is_some();
                        match &self.install {
                            _ if replaceable => {}
                            Install::PackageManaged => {
                                ui.label(PACMAN);
                            }
                            Install::AppImage(_) | Install::CantReplace => {
                                ui.label(CANT_REPLACE);
                                controls.push((
                                    ui.link("Open the release page"),
                                    Clicked::Link(update::RELEASE_PAGE_URL),
                                ));
                            }
                        }
                        if self.copied {
                            accessibility::status(ui, "Copied fluidcraft-bin.");
                        }
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            default = controls.len();
                            if replaceable {
                                controls
                                    .push((ui.button("Download and install"), Clicked::Download));
                                controls.push((ui.button("Later"), Clicked::Close));
                            } else {
                                if matches!(self.install, Install::PackageManaged) {
                                    controls.push((
                                        ui.button("Copy package name"),
                                        Clicked::CopyPackage,
                                    ));
                                }
                                controls.push((ui.button("Close"), Clicked::Close));
                            }
                        });
                    }
                    Offer::CantCheck(why) => {
                        if let Some(reason) = reason(why) {
                            ui.label(reason);
                        }
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            controls.push((ui.button("Try again"), Clicked::TryAgain));
                            controls.push((ui.button("Close"), Clicked::Close));
                        });
                    }
                    Offer::SignatureFailed { .. } => {
                        ui.label(SIGNATURE_FAILED);
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            controls.push((ui.button("Report an issue"), Clicked::Report));
                            default = controls.len();
                            controls.push((ui.button("Close"), Clicked::Close));
                        });
                    }
                }
            }
        }
        (controls, default)
    }
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "update_check_tests.rs"]
pub(crate) mod tests;
