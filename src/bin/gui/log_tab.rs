//! The Output bar's **Log** tab (#251, CONTEXT.md): every command the app
//! runs with its output, and the app's own messages in full
//! ([`fluidcraft::run_log`]), as the log file in the Case folder has them.
use super::*;
use fluidcraft::run_log;

/// Most characters of a line drawn; Copy, Export… and the file have it whole.
const DRAWN: usize = 500;
const VIEW: &str = "output-log";
/// Fewest lines in view: the panel is as low as a short Messages leaves it.
const LEAST_ROWS: f32 = 8.0;

/// The tab's state.
pub(super) struct State {
    /// Keep the newest line in view.
    pub(super) follow: bool,
    /// The number of the first line shown: Clear moves it to the end.
    pub(super) from: u64,
    /// The number of the first line kept when last drawn, so the view stays
    /// on its lines while older ones are trimmed.
    first: u64,
    offset: f32,
    /// How far the view is scrolled to the right.
    across: f32,
    /// The view's height, as last drawn.
    height: f32,
    /// Export… waiting for the chooser and the copy.
    export: Option<std::sync::mpsc::Receiver<Exported>>,
    /// What was last recorded of the app's own texts.
    said: [String; 5],
}

/// The file written (None: cancelled), or why not.
type Exported = Result<Option<std::path::PathBuf>, String>;

impl Default for State {
    fn default() -> Self {
        Self {
            follow: true,
            from: 0,
            first: 0,
            offset: 0.0,
            across: 0.0,
            height: 0.0,
            export: None,
            said: Default::default(),
        }
    }
}

/// `line` as drawn: cut when very long, without control characters.
fn drawn(line: &str) -> String {
    let mut text: String = (line.chars().take(DRAWN))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if line.chars().nth(DRAWN).is_some() {
        text.push_str("… (cut here; Copy and Export… have the whole line)");
    }
    text
}

/// Write the log to the file chosen; a name without an extension gets `.log`.
fn export(log: &run_log::Log, answer: file_chooser::Answer) -> Exported {
    let Some(mut path) = answer? else {
        return Ok(None);
    };
    if path.extension().is_none() {
        path.set_extension("log");
        // The chooser asked only about the name as typed.
        if std::fs::symlink_metadata(&path).is_ok() {
            return Err(format!(
                "{} already exists. Choose it, or another name.",
                path.display()
            ));
        }
    }
    log.export(&path).map_err(|e| format!("{e:#}"))?;
    Ok(Some(path))
}

impl Workspace {
    /// Another study is opened, or none: its log starts empty.
    pub(super) fn restart_log(&mut self) {
        // What was said last, such as that the study was saved, is the old
        // log's.
        self.record_said();
        self.output.log.retire();
        self.output.log = run_log::Log::default();
        run_log::replace(&self.output.log);
        let tab = &mut self.output.log_tab;
        tab.said = Default::default();
        (tab.from, tab.first) = (0, 0);
        (tab.offset, tab.across) = (0.0, 0.0);
    }

    /// The log goes to the Case folder of the open Scenario.
    pub(super) fn place_log(&self) {
        let case = std::path::Path::new(&self.case);
        (self.output.log).set_case((!self.case.is_empty()).then_some(case));
    }

    /// Record what the app said since the last frame: the status, details
    /// and errors, which Messages shows short or not at all.
    pub(super) fn record_said(&mut self) {
        let now = [
            self.status.as_str(),
            &self.detail,
            &self.documents.error,
            self.simulations.error(),
            self.recovery.as_ref().unwrap_or(&self.documents.error),
        ];
        let mut new: Vec<&str> = Vec::new();
        for (now, said) in now.into_iter().zip(&mut self.output.log_tab.said) {
            if now != said {
                now.clone_into(said);
                if !now.is_empty() && !new.contains(&now) {
                    new.push(now);
                }
            }
        }
        for text in new {
            self.output.log.remark(text);
        }
    }

    /// Set the status without recording it: it only says what is in the
    /// log already, or what was done to the tab.
    pub(super) fn say_unrecorded(&mut self, status: String) {
        self.record_said();
        self.output.log_tab.said[0].clone_from(&status);
        self.status = status;
    }

    pub(super) fn log_controls(&mut self, ui: &mut egui::Ui) {
        if ui.button("Copy").clicked() {
            let from = self.output.log_tab.from;
            let text = self.output.log.read(|lines, first| {
                let skip = from.saturating_sub(first) as usize;
                let mut text = String::new();
                for line in lines.iter().skip(skip) {
                    text.push_str(line);
                    text.push('\n');
                }
                text
            });
            ui.ctx().copy_text(text);
            self.say_unrecorded("Log copied".into());
        }
        let clear = ui.button("Clear").on_hover_text(
            "Empties this view only. The log file in the Case folder and Export… keep every line.",
        );
        if clear.clicked() {
            let end = (self.output.log).read(|lines, first| first + lines.len() as u64);
            self.output.log_tab.from = end;
            self.output.log_tab.offset = 0.0;
            self.say_unrecorded("Log view cleared; the log file keeps every line".into());
        }
        ui.checkbox(&mut self.output.log_tab.follow, "Follow")
            .on_hover_text("Keep the newest line in view");
        let waiting = self.output.log_tab.export.is_some();
        let save = ui
            .add_enabled(!waiting, egui::Button::new("Export…"))
            .on_hover_text("Save the whole log as a .log file");
        if save.clicked() {
            self.start_log_export(ui.ctx());
        }
    }

    fn start_log_export(&mut self, ctx: &egui::Context) {
        let study = self.documents.study.as_ref();
        let name = study.map_or("fluidcraft-export", |(study, _)| study.name.as_str());
        let ask = file_chooser::Ask::new(file_chooser::Kind::Save)
            .title("Export the log")
            .directory(study.map(|(_, root)| root.clone()))
            .file_name(format!("{name}.log"))
            .filter("Log", &["log"]);
        let log = self.output.log.clone();
        // A long log is copied on the chooser's worker, not in a frame.
        let receiver = (self.files).ask(ask, "log-export", ctx, move |a| export(&log, a));
        self.output.log_tab.export = Some(receiver);
    }

    pub(super) fn poll_log_export(&mut self) {
        let Some(receiver) = &self.output.log_tab.export else {
            return;
        };
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("the export stopped unexpectedly".into()),
        };
        self.output.log_tab.export = None;
        match result {
            Ok(Some(path)) => self.status = format!("Log exported to {}", path.display()),
            Ok(None) => {}
            Err(error) => self.status = format!("The log was not exported: {error}"),
        }
    }

    pub(super) fn log_tab(&mut self, ui: &mut egui::Ui) {
        if let Some(problem) = self.output.log.problem() {
            let text = format!("The log is not being saved in the Case folder: {problem}");
            ui.colored_label(Color32::from_rgb(230, 170, 40), text);
        }
        let tab = &mut self.output.log_tab;
        let (first, end) =
            (self.output.log).read(|lines, first| (first, first + lines.len() as u64));
        let start = first.max(tab.from);
        if first > tab.from {
            ui.weak(format!(
                "{} earlier lines are not shown here; the log file and Export… have them.",
                first - tab.from
            ));
        }
        let rows = (end - start) as usize;
        let row = ui.text_style_height(&egui::TextStyle::Monospace);
        let pitch = row + ui.spacing().item_spacing.y;
        // Lines trimmed above the view move what it shows up with them.
        let trimmed = start.saturating_sub(tab.first.max(tab.from));
        tab.offset = (tab.offset - trimmed as f32 * pitch).max(0.0);
        tab.first = first;

        // The view takes the keyboard: the arrows, Page Up/Down, Home and End.
        let least = LEAST_ROWS * pitch;
        let mut room = ui.available_rect_before_wrap();
        room.max.y = room.max.y.max(room.min.y + least);
        let id = egui::Id::unique(VIEW);
        let view = ui.interact(room, id, Sense::focusable_noninteractive());
        let last = (rows as f32 * pitch - tab.height).max(0.0);
        if view.has_focus() {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    id,
                    egui::EventFilter {
                        vertical_arrows: true,
                        horizontal_arrows: true,
                        ..Default::default()
                    },
                );
            });
            let page = (tab.height - pitch).max(pitch);
            let before = tab.offset.min(last);
            let mut to = before;
            ui.input(|i| {
                for (key, by) in [
                    (egui::Key::ArrowUp, -pitch),
                    (egui::Key::ArrowDown, pitch),
                    (egui::Key::PageUp, -page),
                    (egui::Key::PageDown, page),
                    (egui::Key::Home, f32::NEG_INFINITY),
                    (egui::Key::End, f32::INFINITY),
                ] {
                    if i.key_pressed(key) {
                        to = (to + by).clamp(0.0, last);
                    }
                }
            });
            let (left, right) = ui.input(|i| {
                let pressed = |key| i.key_pressed(key);
                (
                    pressed(egui::Key::ArrowLeft),
                    pressed(egui::Key::ArrowRight),
                )
            });
            let side = room.width() / 2.0;
            match (left, right) {
                (true, false) => tab.across = (tab.across - side).max(0.0),
                (false, true) => tab.across += side,
                _ => {}
            }
            if to < before {
                tab.follow = false;
            }
            tab.offset = to;
            ui.painter().rect_stroke(
                room,
                2.0,
                ui.visuals().selection.stroke,
                egui::StrokeKind::Inside,
            );
        }
        if tab.follow {
            tab.offset = last;
        }
        tab.offset = tab.offset.min(last);
        let offset = tab.offset;
        if rows == 0 {
            ui.weak("Nothing since the view was cleared.");
        }
        let log = &self.output.log;
        let mut seen = 0..0;
        let area = egui::ScrollArea::both()
            .id_salt(VIEW)
            .auto_shrink(false)
            .min_scrolled_height(least)
            .vertical_scroll_offset(offset)
            .horizontal_scroll_offset(tab.across)
            .show_rows(ui, row, rows, |ui, range| {
                seen = range.clone();
                let lines: Vec<String> = log.read(|lines, first| {
                    let skip = (start.saturating_sub(first) as usize) + range.start;
                    lines
                        .iter()
                        .skip(skip)
                        .take(range.len())
                        .map(|l| drawn(l))
                        .collect()
                });
                for line in lines {
                    ui.add(
                        egui::Label::new(egui::RichText::new(line).monospace())
                            .wrap_mode(egui::TextWrapMode::Extend),
                    );
                }
            });
        // Scrolling up with the pointer lets go of the newest line; a view
        // that only became taller is still at the end.
        tab.across = area.state.clamped_offset().x;
        let now = area.state.clamped_offset().y;
        let bottom = area.content_size.y - area.inner_rect.height();
        if now < offset - 0.5 && now < bottom - 0.5 {
            tab.follow = false;
        }
        tab.offset = now;
        if tab.height != area.inner_rect.height() {
            tab.height = area.inner_rect.height();
            ui.ctx().request_repaint();
        }
        ui.ctx().accesskit_node_builder(id, |node| {
            node.set_role(egui::accesskit::Role::ScrollView);
            node.set_label("Log lines");
            node.set_description(format!(
                "Lines {} to {} of {rows}",
                (seen.start + 1).min(rows),
                seen.end
            ));
        });
    }
}

#[cfg(test)]
#[path = "log_tab_tests.rs"]
mod tests;
