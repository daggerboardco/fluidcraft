//! Example packs on the start page (CONTEXT.md, docs/examples.md#example-packs):
//! the Examples section lists the pinned catalogue; each example's dialog
//! downloads it (with progress and Cancel), opens it at Results, or removes it.
use super::*;
use fluidcraft::example_pack::{self as pack, DownloadError, Entry, Transfer};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;

struct Download {
    index: usize,
    transfer: Arc<Transfer>,
    handle: Option<std::thread::JoinHandle<Result<PathBuf, DownloadError>>>,
    // Last tenth announced, so progress is spoken in steps, not every frame.
    spoken: u64,
}
impl Drop for Download {
    fn drop(&mut self) {
        // Closing the app or replacing the download cancels it and waits for
        // the worker, which removes its partial files.
        self.transfer.cancel.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// Which dialog control takes focus on the next frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Focus {
    /// Download, or Open when the example is downloaded.
    Primary,
    Cancel,
}

pub(super) struct Examples {
    pub(super) catalogue: Vec<Entry>,
    /// Where downloaded examples live; `None` without HOME/XDG_DATA_HOME.
    pub(super) dir: Option<PathBuf>,
    /// The test-only URL override ([`pack::URL_OVERRIDE_ENV`]).
    pub(super) url_base: Option<String>,
    download: Option<Download>,
    /// The example whose dialog is open.
    pub(super) open: Option<usize>,
    /// The dialog's live region: progress, outcomes and errors.
    pub(super) status: String,
    pub(super) error: String,
    pub(super) focus: Option<Focus>,
    // The control that opened the dialog; focus returns there on close.
    opener: Option<egui::Id>,
    // Focus to return, and frames left to try while the modal layer clears.
    pub(super) restore: Option<(egui::Id, u8)>,
    installed: Vec<Option<PathBuf>>,
}
impl Default for Examples {
    fn default() -> Self {
        let mut examples = Self {
            catalogue: pack::Catalogue::pinned().examples,
            dir: pack::examples_dir(),
            url_base: std::env::var(pack::URL_OVERRIDE_ENV).ok(),
            download: None,
            open: None,
            status: String::new(),
            error: String::new(),
            focus: None,
            opener: None,
            restore: None,
            installed: Vec::new(),
        };
        examples.refresh();
        examples
    }
}

impl Examples {
    /// The installed document, as of the last [`Examples::refresh`]; cards
    /// read it every frame, so it never touches the disk itself.
    pub(super) fn installed(&self, index: usize) -> Option<PathBuf> {
        self.installed.get(index).cloned().flatten()
    }
    /// Reads which examples are installed: at start, and after a download,
    /// a removal, or opening the dialog or an example.
    pub(super) fn refresh(&mut self) {
        self.installed = self
            .catalogue
            .iter()
            .map(|entry| pack::document(entry, self.dir.as_deref()?))
            .collect();
    }
    pub(super) fn downloading(&self) -> Option<usize> {
        self.download.as_ref().map(|d| d.index)
    }
    /// Received bytes and whether unpacking has begun.
    fn progress(&self) -> Option<(u64, bool)> {
        self.download.as_ref().map(|d| {
            (
                d.transfer.received.load(Ordering::Relaxed),
                d.transfer.unpacking.load(Ordering::Relaxed),
            )
        })
    }
    /// "Downloaded", "Not downloaded" or the download's progress.
    pub(super) fn state(&self, index: usize) -> String {
        if self.downloading() == Some(index) {
            let (received, unpacking) = self.progress().unwrap_or_default();
            if unpacking {
                return "Verified; unpacking".into();
            }
            return format!(
                "Downloading {} %",
                percent(received, self.catalogue[index].size)
            );
        }
        if self.installed(index).is_some() {
            "Downloaded".into()
        } else {
            "Not downloaded".into()
        }
    }
    /// One line for a card: description, size and state.
    pub(super) fn card_hint(&self, index: usize) -> String {
        let e = &self.catalogue[index];
        format!(
            "{} — {} — {}",
            e.description,
            e.size_label(),
            self.state(index)
        )
    }
}

fn percent(received: u64, size: u64) -> u64 {
    (received.min(size) * 100).checked_div(size).unwrap_or(0)
}

impl Workspace {
    /// Announces in the dialog's live region, or in the page status when the
    /// dialog is closed, so an outcome is spoken once wherever focus is.
    fn example_say(&mut self, text: String) {
        if self.examples.open.is_none() {
            self.status = text.clone();
        }
        self.examples.status = text;
    }
    pub(super) fn open_example_dialog(&mut self, index: usize, ctx: &egui::Context) {
        if index >= self.examples.catalogue.len() {
            return;
        }
        self.examples.refresh();
        self.examples.opener = ctx.memory(|m| m.focused());
        self.examples.open = Some(index);
        self.examples.focus = Some(if self.examples.downloading() == Some(index) {
            Focus::Cancel
        } else {
            Focus::Primary
        });
        self.examples.error.clear();
        self.examples.status = format!(
            "{}: {}, {}",
            self.examples.catalogue[index].title,
            self.examples.catalogue[index].size_label(),
            self.examples.state(index)
        );
    }
    pub(super) fn close_example_dialog(&mut self) {
        self.examples.open = None;
        self.examples.restore = self.examples.opener.take().map(|id| (id, 8));
    }
    pub(super) fn start_example_download(&mut self, index: usize) {
        let Some(entry) = self.examples.catalogue.get(index).cloned() else {
            return;
        };
        if self.examples.download.is_some() {
            return;
        }
        let Some(dir) = self.examples.dir.clone() else {
            self.examples.error =
                "No data directory: set HOME or XDG_DATA_HOME to download examples".into();
            self.example_say(format!("Download failed: {}", self.examples.error));
            return;
        };
        let url = entry.download_url_with(self.examples.url_base.as_deref());
        let transfer = Arc::new(Transfer::default());
        let worker = transfer.clone();
        let handle = std::thread::spawn(fluidcraft::run_log::inherit(move || {
            pack::install(&entry, &dir, &url, &worker)
        }));
        self.examples.error.clear();
        self.examples.download = Some(Download {
            index,
            transfer,
            handle: Some(handle),
            spoken: 0,
        });
        self.examples.focus = Some(Focus::Cancel);
        let e = &self.examples.catalogue[index];
        let text = format!("Downloading {} ({})…", e.title, e.size_label());
        self.example_say(text);
    }
    pub(super) fn cancel_example_download(&mut self) {
        if let Some(d) = &self.examples.download {
            d.transfer.cancel.store(true, Ordering::Relaxed);
        }
    }
    pub(super) fn remove_example(&mut self, index: usize) {
        let (Some(entry), Some(dir)) = (
            self.examples.catalogue.get(index).cloned(),
            self.examples.dir.clone(),
        ) else {
            return;
        };
        let removed = pack::remove(&entry, &dir);
        self.examples.refresh();
        match removed {
            Ok(()) => {
                self.examples.error.clear();
                self.example_say(format!("Removed the downloaded {} example", entry.title));
            }
            Err(e) => {
                self.examples.error = format!("{e:#}");
                self.example_say(format!("Could not remove {}: {e:#}", entry.title));
            }
        }
        self.examples.focus = Some(Focus::Primary);
    }
    /// Opens the downloaded example's document as an unsaved copy, at Results,
    /// and loads the base run's saved field and default section at once.
    pub(super) fn open_example(&mut self, index: usize, ctx: &egui::Context) {
        self.examples.refresh();
        let Some(path) = self.examples.installed(index) else {
            self.example_say("This example is not downloaded".into());
            return;
        };
        self.close_example_dialog();
        self.examples.restore = None;
        self.request_document_action(documents::Action::OpenExample(path), ctx);
    }
    /// Collects progress and the outcome of a running download. Every frame.
    pub(super) fn poll_examples(&mut self, ctx: &egui::Context) {
        let Some(download) = &mut self.examples.download else {
            return;
        };
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        let index = download.index;
        let entry = self.examples.catalogue[index].clone();
        if !download.handle.as_ref().is_some_and(|h| h.is_finished()) {
            let received = download.transfer.received.load(Ordering::Relaxed);
            let tenth = percent(received, entry.size) / 10;
            if tenth > download.spoken && tenth < 10 {
                download.spoken = tenth;
                let text = format!(
                    "Downloading {}: {} % of {}",
                    entry.title,
                    tenth * 10,
                    entry.size_label()
                );
                self.example_say(text);
            }
            return;
        }
        let result = download
            .handle
            .take()
            .unwrap()
            .join()
            .unwrap_or_else(|_| Err(DownloadError::Failed("download worker panicked".into())));
        self.examples.download = None;
        self.examples.refresh();
        self.examples.focus = Some(Focus::Primary);
        match result {
            Ok(_) => {
                self.examples.error.clear();
                self.example_say(format!(
                    "Downloaded {} ({}); checksum verified. Open is ready",
                    entry.title,
                    entry.size_label()
                ));
            }
            Err(DownloadError::Cancelled) => {
                self.examples.error.clear();
                self.example_say(format!(
                    "Download of {} cancelled; nothing was installed",
                    entry.title
                ));
            }
            Err(e) => {
                self.examples.error = e.to_string();
                self.example_say(format!("Download of {} failed: {e}", entry.title));
            }
        }
    }

    /// The example dialog: details, Download with progress and Cancel, Open,
    /// Remove and Close. It owns Tab while open; focus returns to the card
    /// that opened it.
    pub(super) fn example_dialog(&mut self, ctx: &egui::Context) {
        if let Some((id, tries)) = self.examples.restore.take() {
            if ctx.memory(|m| m.focused()) != Some(id) && tries > 0 {
                ctx.memory_mut(|m| m.request_focus(id));
                self.examples.restore = Some((id, tries - 1));
            }
        }
        let Some(index) = self.examples.open else {
            return;
        };
        let reverse = ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab));
        let tab =
            reverse || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab));
        if tab {
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        }
        let entry = self.examples.catalogue[index].clone();
        let installed = self.examples.installed(index).is_some();
        let downloading = self.examples.downloading();
        let busy_here = downloading == Some(index);
        let can_open = installed && self.navigation_enabled() && !busy_here;
        let title = format!("Example: {}", entry.title);
        // A new modal is disabled for its first frame: keep the request
        // until a control can take it.
        let focus = self.examples.focus;
        let mut focused = false;
        let mut clicked = None;
        let modal = egui::Modal::new(egui::Id::unique("example-dialog")).show(ctx, |ui| {
            ui.set_max_width(520.0);
            ui.heading(&title);
            ui.ctx().accesskit_node_builder(ui.scope_id(), |node| {
                node.set_role(egui::accesskit::Role::Dialog);
                node.set_label(title.as_str());
            });
            ui.label(&entry.description);
            ui.label(format!(
                "Size {} · version {} · opens at Results with the base run solved; variants are set up in the simulation history, unsolved.",
                entry.size_label(),
                entry.version
            ));
            ui.label(format!("State: {}", self.examples.state(index)));
            let mut controls: Vec<egui::Response> = Vec::new();
            if busy_here {
                let (received, unpacking) = self.examples.progress().unwrap_or_default();
                let fraction = received.min(entry.size) as f32 / entry.size.max(1) as f32;
                let text = if unpacking {
                    "Checksum verified; unpacking…".to_owned()
                } else {
                    format!(
                        "{} of {}",
                        pack::size_label(received),
                        entry.size_label()
                    )
                };
                let bar = ui.add(egui::ProgressBar::new(fraction).text(text));
                ui.ctx().accesskit_node_builder(bar.id, |node| {
                    node.set_label("Download progress");
                });
            }
            accessibility::status(ui, &self.examples.status);
            if !self.examples.error.is_empty() {
                ui.colored_label(Color32::LIGHT_RED, &self.examples.error);
            }
            ui.horizontal(|ui| {
                let primary = if busy_here {
                    let cancel = ui.button("Cancel download");
                    if focus.is_some() && cancel.enabled() {
                        cancel.request_focus();
                        focused = true;
                    }
                    if cancel.clicked() {
                        clicked = Some("cancel");
                    }
                    cancel
                } else if installed {
                    let open = ui.add_enabled(can_open, egui::Button::new("Open example"));
                    if open.clicked() {
                        clicked = Some("open");
                    }
                    open
                } else {
                    let download = ui.add_enabled(
                        downloading.is_none() && self.examples.dir.is_some(),
                        egui::Button::new(format!("Download ({})", entry.size_label())),
                    );
                    if download.clicked() {
                        clicked = Some("download");
                    }
                    download
                };
                if !busy_here && focus.is_some() && primary.enabled() {
                    primary.request_focus();
                    focused = true;
                }
                controls.push(primary);
                if installed && !busy_here {
                    let remove = ui.button("Remove download");
                    if remove.clicked() {
                        clicked = Some("remove");
                    }
                    controls.push(remove);
                }
                let close = ui.button("Close");
                if close.clicked() {
                    clicked = Some("close");
                }
                if focus.is_some() && !focused && close.enabled() && !controls[0].enabled() {
                    close.request_focus();
                    focused = true;
                }
                controls.push(close);
            });
            let order: Vec<_> = controls.iter().filter(|r| r.enabled()).collect();
            if tab && !order.is_empty() {
                let at = order.iter().position(|r| r.has_focus());
                let next = match (at, reverse) {
                    (Some(i), false) => (i + 1) % order.len(),
                    (Some(i), true) => (i + order.len() - 1) % order.len(),
                    (None, _) => 0,
                };
                order[next].request_focus();
            }
        });
        if focused {
            self.examples.focus = None;
        }
        match clicked {
            Some("download") => self.start_example_download(index),
            Some("cancel") => self.cancel_example_download(),
            Some("open") => self.open_example(index, ctx),
            Some("remove") => self.remove_example(index),
            Some(_) => self.close_example_dialog(),
            None if modal.should_close() => self.close_example_dialog(),
            None => {}
        }
    }
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "examples_tests.rs"]
mod tests;
