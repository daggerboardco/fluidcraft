//! The Output bar (#32, CONTEXT.md): the panel along the bottom with a
//! **Messages** tab (plain-English progress, the summary before solving,
//! warnings and errors linked to the branch that fixes them, and why the
//! operation ended), a **Log** tab (everything in full, `log_tab.rs`) and a
//! **Convergence plot** tab (the initial residual of
//! each solved quantity per iteration, as a plot or a table, saved as CSV).
use super::*;
use fluidcraft::convergence::{self, Series, Verdict};

/// How serious a message is; shown as an icon and said in its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Info,
    Warning,
    Error,
}

impl Kind {
    /// A mark the app's fonts have, in the kind's colour.
    fn icon(self) -> egui::RichText {
        match self {
            Self::Info => egui::RichText::new("•"),
            Self::Warning => egui::RichText::new("!")
                .strong()
                .color(Color32::from_rgb(230, 170, 40)),
            Self::Error => egui::RichText::new("×")
                .strong()
                .color(Color32::from_rgb(230, 80, 70)),
        }
    }
    fn word(self) -> &'static str {
        match self {
            Self::Info => "",
            Self::Warning => "Warning: ",
            Self::Error => "Error: ",
        }
    }
}

/// What a linked message opens: a Setup page (by index in STAGES), or the
/// Mesh sizes dialog where Wall layers live (#153).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Link {
    Stage(usize),
    WallLayers,
}

/// Where a clicked message link goes (#153).
enum Go {
    Stage(usize),
    WallLayers,
}

/// One line in Messages; a warning or error may link to what fixes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Message {
    pub(super) kind: Kind,
    pub(super) text: String,
    pub(super) link: Option<Link>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Tab {
    #[default]
    Messages,
    Log,
    Plot,
}

/// The Output bar's state.
#[derive(Default)]
pub(super) struct State {
    pub(super) tab: Tab,
    pub(super) messages: Vec<Message>,
    /// The open study's log, and the tab that shows it.
    pub(super) log: fluidcraft::run_log::Log,
    pub(super) log_tab: log_tab::State,
    /// Show details: the end of the tool output under the messages.
    pub(super) details: bool,
    /// The last solve's residuals: (iteration, quantity, value).
    pub(super) history: Vec<(usize, String, f64)>,
    /// The step last turned into a message.
    step: Option<String>,
    /// Warnings and errors since the operation started.
    warnings: usize,
    /// The quantity plotted; `None` is All.
    pub(super) quantity: Option<String>,
    pub(super) log_scale: bool,
    pub(super) table: bool,
    /// The iterations shown and saved; `end` 0 is "to the last".
    pub(super) start: usize,
    pub(super) end: usize,
    /// Save (CSV) waiting for the chooser.
    save: Option<std::sync::mpsc::Receiver<Option<std::path::PathBuf>>>,
}

/// A step's name in plain words: "snappyHexMesh" → "Making the mesh around
/// the geometry…".
pub(super) fn plain(step: &str) -> String {
    let tool = step.split_whitespace().next().unwrap_or(step);
    let ranks = step
        .split_once(" on ")
        .map(|(_, rest)| rest.to_owned())
        .unwrap_or_default();
    match tool {
        "blockMesh" => "Making the background mesh…".into(),
        "snappyHexMesh" => "Making the mesh around the geometry…".into(),
        "checkMesh" => "Checking the mesh…".into(),
        "decomposePar" => "Splitting the case for a parallel solve…".into(),
        "reconstructPar" => "Joining the parallel results…".into(),
        "foamRun" | "mpirun" if !ranks.is_empty() => format!("Solving on {ranks}…"),
        "foamRun" | "mpirun" => "Solving…".into(),
        "foamDictionary" => "Updating the case settings…".into(),
        _ if step == fluidcraft::progress::LOADING_ENVIRONMENT => format!("{step}…"),
        _ => format!("Running {step}…"),
    }
}

impl State {
    pub(super) fn push(&mut self, kind: Kind, text: impl Into<String>, link: Option<usize>) {
        self.push_to(kind, text, link.map(Link::Stage));
    }

    /// A message linked to something other than a Setup page (#153).
    pub(super) fn push_to(&mut self, kind: Kind, text: impl Into<String>, link: Option<Link>) {
        if kind != Kind::Info {
            self.warnings += 1;
        }
        let text = text.into();
        self.log.remark(&format!("{}{text}", kind.word()));
        self.messages.push(Message { kind, text, link });
        // A long session keeps the latest messages only.
        if self.messages.len() > 500 {
            self.messages.drain(..100);
        }
    }

    /// Another document is open (opened, new or closed): the residuals of
    /// the last one's run and the messages about it are not the new
    /// document's (#217). The Log restarts beside this, where the open
    /// paths call [`Workspace::restart_document_view`].
    pub(super) fn restart_for_document(&mut self) {
        self.history.clear();
        self.messages.clear();
        // What the plot was showing belonged to the last document's run.
        self.quantity = None;
        self.log_scale = false;
        self.start = 0;
        self.end = 0;
        // A Save (CSV) waiting for the chooser was of the last document's
        // residuals; writing them now would save what the plot no longer shows.
        self.save = None;
        // warnings and step are not per-document state: the next operation's
        // output_started resets them, and nothing shows them in between.
    }

    /// Messages as plain text, for Copy.
    pub(super) fn text(&self) -> String {
        self.messages
            .iter()
            .map(|m| format!("{}{}\n", m.kind.word(), m.text))
            .collect()
    }

    pub(super) fn series(&self) -> Vec<Series> {
        convergence::series(&self.history)
    }

    /// The series shown: All, or the chosen quantity.
    fn shown(&self) -> Vec<Series> {
        let all = self.series();
        match &self.quantity {
            Some(q) => all.into_iter().filter(|s| s.field == *q).collect(),
            None => all,
        }
    }

    /// The last iteration with a residual.
    fn last(&self) -> usize {
        self.history.last().map_or(0, |p| p.0)
    }

    /// The iterations shown: from `start` to `end` (0: the last).
    pub(super) fn range(&self) -> (usize, usize) {
        let last = self.last();
        let end = if self.end == 0 {
            last
        } else {
            self.end.min(last)
        };
        (self.start.min(end), end)
    }
}

impl Workspace {
    /// Another document is open, or none: every per-document view state
    /// starts afresh (#217) — the Log, the Messages and the convergence
    /// plot's residuals and view. The Results source line goes with the new
    /// document's Simulations, which each open path replaces or clears.
    pub(super) fn restart_document_view(&mut self) {
        self.restart_log();
        self.output.restart_for_document();
    }

    /// An operation starts: say so, and for a solve what it solves.
    pub(super) fn output_started(&mut self, operation: Option<Operation>) {
        let state = &mut self.output;
        state.step = None;
        state.warnings = 0;
        match operation {
            Some(Operation::Mesh) => {
                state.push(Kind::Info, "Meshing started.", None);
                // The cell size check (#169), where the mesh is made.
                for (warning, stage) in self.volume_warnings() {
                    if stage == MESH {
                        self.output.push(Kind::Warning, warning, Some(stage));
                    }
                }
            }
            Some(Operation::Solve) => {
                state.history.clear();
                state.quantity = None;
                state.start = 0;
                state.end = 0;
                let fluid = self
                    .materials
                    .scenario_fluid()
                    .map(|m| m.name.clone())
                    .unwrap_or_else(|| "no fluid chosen".into());
                let ranks = match self.ranks {
                    1 => "1 rank".to_owned(),
                    n => format!("{n} ranks"),
                };
                let summary = format!("Solving: {fluid}, laminar, steady, on {ranks}.");
                self.output.push(Kind::Info, summary, None);
                if let Some(warning) = self.material_warning() {
                    self.output.push(Kind::Warning, warning, Some(PHYSICS));
                }
                // The External volume's clearances and cell size (#169).
                for (warning, stage) in self.volume_warnings() {
                    self.output.push(Kind::Warning, warning, Some(stage));
                }
            }
            Some(Operation::Create) => state.push(Kind::Info, "Creating the case.", None),
            None => {}
        }
    }

    /// Each frame of a running operation: new steps become messages and new
    /// residuals join the plot.
    pub(super) fn output_follow(&mut self) {
        let Some(job) = &self.job else {
            return;
        };
        let progress = job.progress();
        let new = job.history_since(self.output.history.len());
        self.output.history.extend(new);
        if let Some(step) = progress.step {
            if self.output.step.as_ref() != Some(&step) {
                self.output.push(Kind::Info, plain(&step), None);
                self.output.step = Some(step);
            }
        }
    }

    /// The wall-layer check after a mesh (#153): one warning per wall patch
    /// that misses M1–M3 of docs/verification.md, linked to Wall layers.
    /// The mesh itself succeeded; a check that cannot run says so in the
    /// Log, not as a warning about the mesh.
    fn wall_layer_warnings(&mut self) {
        let case = std::path::Path::new(&self.case);
        match fluidcraft::wall_layers::warnings(case) {
            Ok(texts) => {
                for text in texts {
                    self.output
                        .push_to(Kind::Warning, text, Some(Link::WallLayers));
                }
            }
            Err(error) => {
                self.output
                    .log
                    .remark(&format!("Wall-layer check skipped: {error}"));
            }
        }
    }

    /// The operation ended: why, in plain words, and the convergence
    /// verdict after a solve.
    pub(super) fn output_finished(&mut self, result: &Result<(), JobFailure>) {
        self.output_follow();
        let solve = self.operation == Some(Operation::Solve);
        match result {
            Err(JobFailure::Cancelled) => {
                self.output.push(Kind::Info, "Stopped by the user.", None)
            }
            Err(error) => self
                .output
                .push(Kind::Error, format!("Failed: {error}"), None),
            Ok(()) if !solve => {
                let what = match self.operation {
                    Some(Operation::Mesh) => "Mesh ready.",
                    Some(Operation::Create) => "Case created.",
                    _ => "Finished.",
                };
                self.output.push(Kind::Info, what, None);
                if self.operation == Some(Operation::Mesh) {
                    self.wall_layer_warnings();
                }
            }
            Ok(()) => {
                // The case's own criterion, never one of Fluidcraft's.
                let criteria = std::fs::read_to_string(
                    std::path::Path::new(&self.case).join("system/fvSolution"),
                )
                .ok()
                .and_then(|text| convergence::residual_control(&text));
                match convergence::verdict(&self.output.series(), criteria.as_ref()) {
                    Verdict::Converged => self.output.push(
                        Kind::Info,
                        "Solve finished: converged by the case's own criterion (residualControl in system/fvSolution).",
                        None,
                    ),
                    Verdict::NotConverged => self.output.push(
                        Kind::Info,
                        "Solve finished before the residuals met the case's residualControl (system/fvSolution): it has not converged by that criterion.",
                        None,
                    ),
                    Verdict::NoCriterion => self.output.push(
                        Kind::Info,
                        "Solve finished. The case sets no convergence criterion (residualControl in system/fvSolution) for what it solves, so no converged verdict is given: judge the residuals in the plot.",
                        None,
                    ),
                }
            }
        }
        let warnings = self.output.warnings;
        if result.is_ok() && warnings > 0 {
            let text = if warnings == 1 {
                "Finished with 1 warning.".to_owned()
            } else {
                format!("Finished with {warnings} warnings.")
            };
            self.output.push(Kind::Info, text, None);
            // The summary line is not itself a warning.
            self.output.warnings = warnings;
        }
    }

    /// The Output bar, under the status line on Setup pages.
    pub(super) fn output_bar(&mut self, ui: &mut egui::Ui) {
        self.poll_csv_save();
        ui.horizontal(|ui| {
            for (tab, name) in [
                (Tab::Messages, "Messages"),
                (Tab::Log, "Log"),
                (Tab::Plot, "Convergence plot"),
            ] {
                let selected = self.output.tab == tab;
                let button = ui.selectable_label(selected, name);
                ui.ctx().accesskit_node_builder(button.id, |node| {
                    node.set_role(egui::accesskit::Role::Tab);
                    node.set_selected(selected);
                });
                if button.clicked() {
                    self.output.tab = tab;
                }
            }
            ui.separator();
            match self.output.tab {
                Tab::Messages => {
                    if ui.button("Copy").clicked() {
                        ui.ctx().copy_text(self.output.text());
                        self.status = "Messages copied".into();
                    }
                    if ui.button("Clear").clicked() {
                        self.output.messages.clear();
                        self.status = "Messages cleared".into();
                    }
                    let mut details = self.output.details;
                    if ui.checkbox(&mut details, "Show details").changed() {
                        self.output.details = details;
                    }
                }
                Tab::Log => self.log_controls(ui),
                Tab::Plot => self.plot_controls(ui),
            }
        });
        match self.output.tab {
            Tab::Messages => self.messages_tab(ui),
            Tab::Log => self.log_tab(ui),
            Tab::Plot => self.plot_tab(ui),
        }
    }

    fn messages_tab(&mut self, ui: &mut egui::Ui) {
        let mut go = None;
        egui::ScrollArea::vertical()
            .id_salt("output-messages")
            .stick_to_bottom(true)
            .show(ui, |ui| {
                if self.output.messages.is_empty() {
                    ui.weak("No messages yet. Meshing and solving report here.");
                }
                for message in &self.output.messages {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(message.kind.icon());
                        let text = format!("{}{}", message.kind.word(), message.text);
                        match message.link {
                            Some(Link::Stage(stage)) => {
                                let name = format!("{text} (go to {})", STAGES[stage]);
                                let link = ui.link(&message.text);
                                ui.ctx()
                                    .accesskit_node_builder(link.id, |node| node.set_label(name));
                                if link.clicked() {
                                    go = Some(Go::Stage(stage));
                                }
                            }
                            Some(Link::WallLayers) => {
                                // Read with its kind; it opens Wall layers (#153).
                                let name = format!("{text} (open Wall layers)");
                                let link = ui.link(&message.text);
                                ui.ctx()
                                    .accesskit_node_builder(link.id, |node| node.set_label(name));
                                if link.clicked() {
                                    go = Some(Go::WallLayers);
                                }
                            }
                            None => {
                                // Read with its kind: "Warning: …".
                                let label = ui.label(&message.text);
                                ui.ctx()
                                    .accesskit_node_builder(label.id, |node| node.set_label(text));
                            }
                        }
                    });
                }
                if self.output.details {
                    let progress = self.job.as_ref().map(Job::progress);
                    let details = match &progress {
                        Some(p) if !p.tail.is_empty() => p
                            .tail
                            .iter()
                            .map(String::as_str)
                            .collect::<Vec<_>>()
                            .join("\n"),
                        _ => self.detail.clone(),
                    };
                    ui.push_id("diagnostics", |ui| ui.monospace(details));
                }
            });
        if let Some(go) = go {
            match go {
                Go::Stage(stage) => {
                    self.navigate(Route::Setup(stage));
                    self.status = format!("{} opened from Messages", STAGES[stage]);
                }
                Go::WallLayers => {
                    self.navigate(Route::Setup(MESH));
                    self.open_mesh_dialog(None);
                    self.status = "Wall layers opened from Messages".into();
                }
            }
        }
    }

    fn plot_controls(&mut self, ui: &mut egui::Ui) {
        let quantities: Vec<String> = std::iter::once("All".to_owned())
            .chain(self.output.series().into_iter().map(|s| s.field))
            .collect();
        let mut chosen = self.output.quantity.clone().unwrap_or_else(|| "All".into());
        let (changed, _) = accessibility::combo_with_id(ui, "Quantity", &mut chosen, &quantities);
        if changed {
            self.output.quantity = (chosen != "All").then_some(chosen);
            if self.output.quantity.is_none() {
                self.output.log_scale = false;
            }
        }
        // Averages, minimums and maximums need monitors (later); residuals
        // are what the solver reports.
        let mut value = "Residual".to_owned();
        accessibility::combo_with_id(ui, "Value", &mut value, &["Residual".to_owned()]);
        let last = self.output.last();
        for (name, value) in [
            ("Start", &mut self.output.start),
            ("End", &mut self.output.end),
        ] {
            ui.label(name);
            let field = ui.add(egui::DragValue::new(value).range(0..=last.max(1)));
            ui.ctx().accesskit_node_builder(field.id, |node| {
                node.set_label(format!("{name} iteration"))
            });
        }
        let single = self.output.quantity.is_some();
        let log = ui.add_enabled(
            single,
            egui::Checkbox::new(&mut self.output.log_scale, "Log scale"),
        );
        if !single {
            log.on_disabled_hover_text(
                "Log scale is for a single quantity: choose one in Quantity.",
            );
        }
        ui.checkbox(&mut self.output.table, "Table");
        let save = ui.add_enabled(
            !self.output.history.is_empty() && self.output.save.is_none(),
            egui::Button::new("Save (CSV)…"),
        );
        if save.clicked() {
            self.start_csv_save();
        }
    }

    fn plot_tab(&mut self, ui: &mut egui::Ui) {
        let shown = self.output.shown();
        let (start, end) = self.output.range();
        let description = plot_description(&shown, start, end);
        if shown.is_empty() {
            ui.weak("No residuals yet. Solve to see them here, live.");
            return;
        }
        if self.output.table {
            egui::ScrollArea::both()
                .id_salt("output-table")
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    egui::Grid::new("output-table-grid")
                        .striped(true)
                        .show(ui, |ui| {
                            ui.strong("Iteration");
                            for s in &shown {
                                ui.strong(&s.field);
                            }
                            ui.end_row();
                            // The last 500 rows of the range.
                            let mut rows: Vec<usize> = shown
                                .iter()
                                .flat_map(|s| s.points.iter().map(|p| p.0))
                                .filter(|i| (start..=end).contains(i))
                                .collect();
                            rows.sort_unstable();
                            rows.dedup();
                            let skip = rows.len().saturating_sub(500);
                            for iteration in rows.into_iter().skip(skip) {
                                ui.label(iteration.to_string());
                                for s in &shown {
                                    match s.points.iter().find(|p| p.0 == iteration) {
                                        Some(p) => ui.label(format!("{:.3e}", p.1)),
                                        None => ui.label(""),
                                    };
                                }
                                ui.end_row();
                            }
                        });
                });
            return;
        }
        let size = egui::vec2(ui.available_width(), ui.available_height().max(80.0));
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_role(egui::accesskit::Role::Image);
            node.set_label("Convergence plot");
            node.set_description(description.clone());
        });
        draw_plot(
            ui,
            rect,
            &shown,
            start,
            end,
            self.output.log_scale && self.output.quantity.is_some(),
        );
    }

    fn start_csv_save(&mut self) {
        let mut dialog = rfd::AsyncFileDialog::new()
            .set_title("Save the convergence table")
            .add_filter("CSV", &["csv"])
            .set_file_name("convergence.csv");
        if let Some((_, root)) = &self.documents.study {
            dialog = dialog.set_directory(root);
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("csv-save-picker".into())
            .spawn(move || {
                let chosen = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .ok()
                        .and_then(|rt| rt.block_on(dialog.save_file()))
                        .map(|f| f.path().to_owned())
                }))
                .ok()
                .flatten();
                let _ = sender.send(chosen);
            });
        match spawned {
            Ok(_) => self.output.save = Some(receiver),
            Err(error) => self.status = format!("The file chooser is not available: {error}"),
        }
    }

    fn poll_csv_save(&mut self) {
        let Some(receiver) = &self.output.save else {
            return;
        };
        let chosen = match receiver.try_recv() {
            Ok(chosen) => chosen,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => None,
        };
        self.output.save = None;
        if let Some(path) = chosen {
            self.save_csv(&path);
        }
    }

    /// Write the table (the shown iterations, every quantity) to `path`, the
    /// file the user chose. A link in its place is refused.
    pub(super) fn save_csv(&mut self, path: &std::path::Path) {
        let (start, end) = self.output.range();
        let text = convergence::csv(&self.output.series(), start, end);
        let refused = std::fs::symlink_metadata(path).is_ok_and(|m| !m.is_file());
        self.status = if refused {
            format!(
                "Not saved: {} is not a regular file (a link or a folder). Choose another name.",
                path.display()
            )
        } else {
            match write_replacing(path, text.as_bytes()) {
                Ok(()) => format!("Convergence table saved to {}", path.display()),
                Err(error) => format!("Could not save {}: {error}", path.display()),
            }
        };
    }
}

/// Write `bytes` to `path` through a new temporary file beside it, renamed
/// over `path` only once it is complete: a failed save leaves the old file
/// as it was.
pub(super) fn write_replacing(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let name = path
        .file_name()
        .ok_or_else(|| std::io::Error::other("no file name"))?
        .to_string_lossy();
    let temp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    let result = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.sync_all()
        })
        .and_then(|()| std::fs::rename(&temp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

/// What the plot shows, for a screen reader: each quantity's first and last
/// residual in the range.
pub(super) fn plot_description(series: &[Series], start: usize, end: usize) -> String {
    let parts: Vec<String> = series
        .iter()
        .filter_map(|s| {
            let inside: Vec<&(usize, f64)> = s
                .points
                .iter()
                .filter(|p| (start..=end).contains(&p.0))
                .collect();
            let (first, last) = (inside.first()?, inside.last()?);
            Some(format!("{} {:.1e} to {:.1e}", s.field, first.1, last.1))
        })
        .collect();
    format!(
        "Initial residuals, iterations {start} to {end}: {}.",
        parts.join("; ")
    )
}

/// Line colours, one per quantity.
const COLOURS: [Color32; 8] = [
    Color32::from_rgb(86, 156, 214),
    Color32::from_rgb(220, 120, 80),
    Color32::from_rgb(120, 200, 120),
    Color32::from_rgb(200, 170, 70),
    Color32::from_rgb(190, 120, 210),
    Color32::from_rgb(90, 200, 200),
    Color32::from_rgb(230, 100, 140),
    Color32::from_rgb(170, 170, 170),
];

fn draw_plot(
    ui: &egui::Ui,
    rect: egui::Rect,
    series: &[Series],
    start: usize,
    end: usize,
    log: bool,
) {
    let painter = ui.painter_at(rect);
    let text = ui.visuals().text_color();
    let frame = rect.shrink2(egui::vec2(48.0, 14.0));
    let frame = egui::Rect::from_min_max(frame.min, frame.max - egui::vec2(60.0, 6.0));
    painter.rect_stroke(
        frame,
        0.0,
        egui::Stroke::new(1.0, text.gamma_multiply(0.4)),
        egui::StrokeKind::Inside,
    );
    let y = |v: f64| if log { v.max(1e-300).log10() } else { v };
    let values: Vec<f64> = series
        .iter()
        .flat_map(|s| {
            s.points
                .iter()
                .filter(|p| (start..=end).contains(&p.0))
                .map(|p| y(p.1))
        })
        .collect();
    let (low, high) = values
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(*v), hi.max(*v))
        });
    if !low.is_finite() || !high.is_finite() {
        return;
    }
    let (low, high) = if high - low < 1e-12 {
        (low - 1.0, high + 1.0)
    } else {
        (low, high)
    };
    let span = (end.max(start + 1) - start) as f32;
    let to_screen = |i: usize, v: f64| {
        egui::pos2(
            frame.left() + frame.width() * (i.saturating_sub(start)) as f32 / span,
            frame.bottom() - frame.height() * ((y(v) - low) / (high - low)) as f32,
        )
    };
    let font = egui::FontId::proportional(11.0);
    let label = |v: f64| {
        if log {
            format!("1e{v:.0}")
        } else {
            format!("{v:.2e}")
        }
    };
    painter.text(
        frame.left_top() - egui::vec2(4.0, 0.0),
        egui::Align2::RIGHT_TOP,
        label(high),
        font.clone(),
        text,
    );
    painter.text(
        frame.left_bottom() - egui::vec2(4.0, 0.0),
        egui::Align2::RIGHT_BOTTOM,
        label(low),
        font.clone(),
        text,
    );
    painter.text(
        frame.left_bottom() + egui::vec2(0.0, 2.0),
        egui::Align2::LEFT_TOP,
        start.to_string(),
        font.clone(),
        text,
    );
    painter.text(
        frame.right_bottom() + egui::vec2(0.0, 2.0),
        egui::Align2::RIGHT_TOP,
        end.to_string(),
        font.clone(),
        text,
    );
    for (index, s) in series.iter().enumerate() {
        let colour = COLOURS[index % COLOURS.len()];
        let points: Vec<egui::Pos2> = s
            .points
            .iter()
            .filter(|p| (start..=end).contains(&p.0))
            .map(|p| to_screen(p.0, p.1))
            .collect();
        painter.add(egui::Shape::line(points, egui::Stroke::new(1.5, colour)));
        painter.text(
            egui::pos2(frame.right() + 8.0, frame.top() + 14.0 * index as f32),
            egui::Align2::LEFT_TOP,
            &s.field,
            font.clone(),
            colour,
        );
    }
}

#[cfg(test)]
#[path = "output_bar_tests.rs"]
pub(crate) mod tests;
