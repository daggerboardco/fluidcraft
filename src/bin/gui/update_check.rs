//! Help → Check for updates… (docs/adr/0021): a thin view over
//! `fluidcraft::update`, which reads the signed manifest and says what to
//! offer. This dialog only shows the answer; it never downloads the app.
use super::*;
use fluidcraft::update::{self, Install, Offer, Source, Unreachable};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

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

enum State {
    Closed,
    Checking(Worker),
    Answered(Offer),
}

pub(super) struct UpdateCheck {
    /// Where the check reads the manifest, and the key it trusts.
    pub(super) source: Source,
    /// How this copy was installed.
    pub(super) install: Install,
    /// The running version.
    pub(super) running: String,
    state: State,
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

    /// Starts a check (dropping a running one).
    pub(super) fn start(&mut self) {
        let cancel = Arc::new(AtomicBool::new(false));
        let (source, install, running) = (
            self.source.clone(),
            self.install.clone(),
            self.running.clone(),
        );
        let flag = cancel.clone();
        let handle = std::thread::spawn(move || update::check(&source, &running, &install, &flag));
        self.state = State::Checking(Worker {
            cancel,
            handle: Some(handle),
        });
        self.focus = true;
    }

    fn close(&mut self) {
        self.state = State::Closed;
        self.restore = self.opener.take().map(|id| (id, 8));
    }

    /// Takes the check's answer once it has one.
    fn poll(&mut self, ctx: &egui::Context) {
        let State::Checking(worker) = &mut self.state else {
            return;
        };
        if !worker.handle.as_ref().is_some_and(|h| h.is_finished()) {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
            return;
        }
        let answer = worker.handle.take().and_then(|h| h.join().ok()).flatten();
        self.state = match answer {
            Some(offer) => State::Answered(offer),
            None => State::Closed,
        };
        self.focus = true;
    }
}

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
        Offer::CantCheck(_) => "Couldn't reach GitHub to check for updates.".into(),
        Offer::SignatureFailed { .. } => "The update information didn't pass its signature \
            check, so nothing was downloaded and nothing changed."
            .into(),
    }
}

/// Why the check couldn't answer, as a sentence.
fn reason(why: &Unreachable) -> String {
    match why {
        Unreachable::NotPublished => "No release has been published yet.".into(),
        Unreachable::Http(code) => format!("GitHub answered HTTP {code}."),
        Unreachable::Network(text) | Unreachable::Unreadable(text) => sentence(text),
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
const CANT_REPLACE: &str = "This copy of Fluidcraft can't update itself.";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Clicked {
    Cancel,
    Close,
    TryAgain,
    Report,
    Link(&'static str),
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
    /// to Help when it closes.
    pub(super) fn update_check_dialog(&mut self, ctx: &egui::Context) {
        let check = &mut self.update_check;
        if let Some((id, tries)) = check.restore.take() {
            if ctx.memory(|m| m.focused()) != Some(id) && tries > 0 {
                ctx.memory_mut(|m| m.request_focus(id));
                check.restore = Some((id, tries - 1));
            }
        }
        check.poll(ctx);
        if !check.is_open() {
            return;
        }
        let reverse = ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab));
        let tab =
            reverse || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab));
        if tab {
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        }
        let title = "Check for updates";
        let running = check.running.clone();
        let install = check.install.clone();
        let mut clicked = None;
        let mut focused = false;
        let want_focus = check.focus;
        let modal = egui::Modal::new(egui::Id::unique("update-check-dialog")).show(ctx, |ui| {
            ui.set_max_width(560.0);
            ui.heading(title);
            ui.ctx().accesskit_node_builder(ui.scope_id(), |node| {
                node.set_role(egui::accesskit::Role::Dialog);
                node.set_label(title);
            });
            // Controls in Tab order, and the one that takes focus first.
            let mut controls: Vec<(egui::Response, Clicked)> = Vec::new();
            let mut default = 0;
            match &check.state {
                State::Closed => {}
                State::Checking(_) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        accessibility::status(ui, "Checking for updates…");
                    });
                    ui.add_space(8.0);
                    controls.push((ui.button("Cancel"), Clicked::Cancel));
                }
                State::Answered(offer) => {
                    accessibility::status(ui, &headline(offer, &running));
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
                            match install {
                                Install::AppImage(_) => {}
                                Install::PackageManaged => {
                                    ui.label(PACMAN);
                                }
                                Install::CantReplace => {
                                    ui.label(CANT_REPLACE);
                                    controls.push((
                                        ui.link("Open the release page"),
                                        Clicked::Link(update::RELEASE_PAGE_URL),
                                    ));
                                }
                            }
                            ui.add_space(8.0);
                            default = controls.len();
                            let close = if matches!(install, Install::AppImage(_)) {
                                "Later"
                            } else {
                                "Close"
                            };
                            controls.push((ui.button(close), Clicked::Close));
                        }
                        Offer::CantCheck(why) => {
                            ui.label(reason(why));
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                controls.push((ui.button("Try again"), Clicked::TryAgain));
                                controls.push((ui.button("Close"), Clicked::Close));
                            });
                        }
                        Offer::SignatureFailed { detail } => {
                            ui.label(egui::RichText::new(format!("Details: {detail}.")).weak());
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
        });
        if focused {
            check.focus = false;
        }
        match clicked {
            Some(Clicked::Cancel | Clicked::Close) => self.update_check.close(),
            Some(Clicked::TryAgain) => self.update_check.start(),
            Some(Clicked::Report) => self.open_link(menu_bar::REPORT_URL),
            Some(Clicked::Link(url)) => self.open_link(url),
            None if modal.should_close() => self.update_check.close(),
            None => {}
        }
    }
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "update_check_tests.rs"]
pub(crate) mod tests;
