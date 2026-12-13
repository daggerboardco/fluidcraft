//! The Solve dialog (#183, ADR 0013): the Control tab's run mode (#48),
//! the transient run control (Time step size, Stop time, Time steps to
//! run, Save interval), the steady run's iterations and convergence (#48),
//! and Solution control → Advection.
use super::{commands, egui, kit, Workspace};
use fluidcraft::run_control::{RunControl, SaveInterval};
use fluidcraft::solve_settings::{Advection, RunMode, SolveSettings};

/// An Advection choice's name in the dialog.
pub(super) fn advection_name(advection: Advection) -> &'static str {
    match advection {
        Advection::FirstOrder => "First order",
        Advection::SecondOrder => "Second order",
    }
}

/// What a status, Undo and Redo say the Solve settings are: "Solve
/// settings: Second order advection; time step 0.0005 s, stop time 2.5 s,
/// saved every 10 time steps."
pub(super) fn describe(settings: &SolveSettings) -> String {
    let mode = match settings.run_mode {
        RunMode::Transient => "transient run".to_owned(),
        RunMode::Steady => format!("steady run of {} iterations", settings.steady_iterations()),
    };
    let run = if settings.is_steady() {
        format!(
            "convergence {}",
            convergence_name(settings.convergence_position())
        )
    } else {
        match &settings.run_control {
            // No run control set: Fixed time step off (GENERATED_TEXT).
            None => "the time step follows the flow, for the default run length".to_owned(),
            Some(run) => {
                let mut parts = vec![
                    format!("time step {} s", run.time_step),
                    format!("stop time {} s", run.stop_time),
                ];
                if let Some(steps) = run.time_steps {
                    parts.push(format!("at most {steps} time steps"));
                }
                parts.push(match run.save_interval {
                    SaveInterval::Seconds(s) => format!("saved every {s} s"),
                    SaveInterval::TimeSteps(1) => "saved every time step".to_owned(),
                    SaveInterval::TimeSteps(n) => format!("saved every {n} time steps"),
                });
                parts.join(", ")
            }
        }
    };
    format!(
        "Solve settings: {} advection; {mode}; {run}.",
        advection_name(settings.advection)
    )
}

/// The convergence setting at slider position `t` (0.0 = Loose, 1.0 =
/// Tight), as the status says it (#48).
fn convergence_name(t: f64) -> String {
    if t <= 0.0 {
        "Loose".to_owned()
    } else if t >= 1.0 {
        "Tight".to_owned()
    } else {
        format!("{t:.2} of the way from Loose to Tight")
    }
}

impl Workspace {
    /// Edit solve settings: the Solve dialog's run control and advection as
    /// one named command (ADR 0015). Returns false, recording nothing, when
    /// nothing changes or the run control is refused (the status says why).
    pub(super) fn apply_solve_settings(&mut self, settings: SolveSettings) -> bool {
        if let Err(why) = settings.validate() {
            self.status = why.to_string();
            return false;
        }
        let changed = self.execute(
            commands::EDIT_SOLVE_SETTINGS,
            commands::Change::Solve(settings),
        );
        if changed {
            self.status = describe(&settings);
        }
        changed
    }

    /// Open the Solve dialog on its Control tab with the Scenario's
    /// settings; focus returns to `back` when it closes.
    pub(super) fn open_solve_dialog(&mut self, back: Option<egui::Id>) {
        if !self.case_editable() {
            return self.announce_unavailable("Solve dialog");
        }
        self.commit_drafts();
        let settings = self.solve_settings.settings;
        self.solve_dialog = Some(SolveDialog {
            tab: Tab::Control,
            fields: ControlFields::of(settings.run_control),
            advection: settings.advection,
            mode: settings.run_mode,
            iterations: settings
                .iterations
                .map(|n| n.to_string())
                .unwrap_or_default(),
            convergence: settings.convergence.unwrap_or(0.0) as f32,
            report: None,
            first: true,
            back,
        });
    }

    /// The Solve branch's right-click menu: Solve….
    pub(super) fn solve_menu_items(&self) -> Vec<kit::menu::Item> {
        vec![kit::menu::Item::action(SOLVE_DIALOG_ACTION, SOLVE_ITEM, "")]
    }

    /// What the Control tab says under its fields for `run`: the
    /// save-interval warning and the estimate `fluidcraft new` prints, from
    /// the case's background mesh when the case is written; then the
    /// Courant number the typed time step gives at the setup's inflow speed
    /// and smallest cell (#241). The External volume can change while the
    /// dialog is open, so that warning is not cached.
    fn control_report(&self, dialog: &mut SolveDialog, run: RunControl) -> Vec<String> {
        let mut lines = match &dialog.report {
            Some(report) if report.run == run && report.case == self.case => report.lines.clone(),
            _ => {
                let case = std::path::Path::new(&self.case);
                let case = (!self.case.trim().is_empty()).then_some(case);
                let lines = run.report_in(case);
                dialog.report = Some(ControlReport {
                    run,
                    case: self.case.clone(),
                    lines: lines.clone(),
                });
                lines
            }
        };
        lines.extend(fluidcraft::plausibility::courant_warning(
            &run,
            &self.domain.setup,
            fluidcraft::units::Unit::from(self.unit_system.length()),
        ));
        lines
    }

    /// The Solve dialog, while it is open.
    pub(super) fn solve_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.solve_dialog.clone() else {
            return;
        };
        let (reverse, tab) = super::material_dialogs::modal_tab(ctx);
        let typed = dialog.typed_settings();
        let changed = typed
            .as_ref()
            .is_ok_and(|t| *t != self.solve_settings.settings);
        // The run report is a transient-run thing (#48): the steady run's
        // hint is static.
        let report = match dialog.mode {
            RunMode::Transient => match dialog.fields.parse() {
                Ok(Some(run)) => self.control_report(&mut dialog, run),
                _ => Vec::new(),
            },
            RunMode::Steady => Vec::new(),
        };
        let (mut apply, mut solve, mut close) = (false, false, false);
        let modal = egui::Modal::new(egui::Id::unique("solve-dialog")).show(ctx, |ui| {
            ui.set_max_width(520.0);
            ui.heading(TITLE);
            ui.ctx().accesskit_node_builder(ui.scope_id(), |node| {
                node.set_role(egui::accesskit::Role::Dialog);
                node.set_label(TITLE);
            });
            let mut stops = Vec::new();
            // The tabs: Control now; Physics comes with #30.
            ui.scope_builder(
                egui::UiBuilder::new()
                    .id_salt("solve_tabs")
                    .accessibility_role(egui::accesskit::Role::TabList),
                |ui| {
                    ui.ctx()
                        .accesskit_node_builder(ui.unique_id(), |n| n.set_label("Solve tabs"));
                    ui.horizontal(|ui| {
                        for each in Tab::ALL {
                            let on = dialog.tab == each;
                            let response = ui.add(egui::Button::selectable(on, each.name()));
                            ui.ctx().accesskit_node_builder(response.id, |n| {
                                n.set_role(egui::accesskit::Role::Tab);
                                n.set_label(each.name());
                                n.set_selected(on);
                            });
                            if response.clicked() {
                                dialog.tab = each;
                            }
                            stops.push(response.id);
                        }
                    });
                },
            );
            ui.separator();
            // The tabs end here; control_tab adds the two run mode radios
            // and then the run mode's own fields. Remember where the tabs
            // end so the initial focus can skip the tabs and those radios.
            let tab_stops = stops.len();
            match dialog.tab {
                Tab::Control => {
                    control_tab(ui, &mut dialog, &typed, &report, &mut stops);
                }
            }
            ui.separator();
            let (reset, apply_button, solve_button, close_button) = ui
                .horizontal(|ui| {
                    let defaults = ControlFields::of(None);
                    let at_defaults = dialog.fields == defaults
                        && dialog.advection == Advection::default()
                        && dialog.mode == RunMode::default()
                        && dialog.iterations.trim().is_empty()
                        && dialog.convergence == 0.0;
                    let r = ui.add_enabled(!at_defaults, egui::Button::new("Reset to defaults"));
                    let a = ui.add_enabled(changed, egui::Button::new("Apply"));
                    let s = ui.add_enabled(typed.is_ok(), egui::Button::new("Solve"));
                    ui.ctx()
                        .accesskit_node_builder(s.id, |n| n.set_label(SOLVE_BUTTON_NAME));
                    let c = ui.button("Close");
                    (r, a, s, c)
                })
                .inner;
            if reset.clicked() {
                dialog.fields = ControlFields::of(None);
                dialog.advection = Advection::default();
                dialog.mode = RunMode::default();
                dialog.iterations = String::new();
                dialog.convergence = 0.0;
            }
            apply = apply_button.clicked();
            solve = solve_button.clicked();
            close = close_button.clicked();
            for button in [&reset, &apply_button, &solve_button] {
                if button.enabled() {
                    stops.push(button.id);
                }
            }
            stops.push(close_button.id);
            // Focus starts on the run mode's first field — the Fixed time
            // step check box in Transient, the Iterations field in Steady
            // State — not on the run mode radios, which stay in the Tab
            // order and are reached with Shift+Tab. Skip the tabs and the
            // two run mode radios.
            let first = std::mem::take(&mut dialog.first);
            let skip = tab_stops + 2;
            if first && stops.len() > skip {
                stops.rotate_left(skip);
            }
            super::material_dialogs::cycle_focus(ui, &stops, first, tab, reverse);
        });
        let refocus = |app: &mut Self, dialog: &SolveDialog| {
            if dialog.back.is_some() {
                let inside = ctx.memory(|m| m.focused());
                app.commands_return = Some((3, inside, dialog.back));
            }
        };
        if (apply || solve) && changed {
            if let Ok(settings) = typed {
                self.apply_solve_settings(settings);
            }
        }
        if solve && typed.is_ok() {
            self.solve_dialog = None;
            refocus(self, &dialog);
            self.start_solve();
        } else if close || modal.should_close() {
            refocus(self, &dialog);
            self.solve_dialog = None;
        } else {
            self.solve_dialog = Some(dialog);
        }
    }
}

/// The Control tab: the run mode (#48) and its fields — a steady run's
/// iterations and convergence, or Fixed time step and the transient run
/// control — then the refusal or the warning and estimate, then Solution
/// control → Advection.
fn control_tab(
    ui: &mut egui::Ui,
    dialog: &mut SolveDialog,
    typed: &Result<SolveSettings, String>,
    report: &[String],
    stops: &mut Vec<egui::Id>,
) {
    ui.strong(RUN_MODE);
    ui.horizontal(|ui| {
        for mode in [RunMode::Steady, RunMode::Transient] {
            let radio = ui.radio_value(&mut dialog.mode, mode, mode_name(mode));
            ui.ctx().accesskit_node_builder(radio.id, |n| {
                n.set_label(format!("{RUN_MODE}: {}", mode_name(mode)))
            });
            stops.push(radio.id);
        }
    });
    ui.add_space(4.0);
    match dialog.mode {
        RunMode::Steady => steady_fields(ui, dialog, stops),
        RunMode::Transient => transient_fields(ui, dialog, stops),
    }
    match typed {
        Err(why) => super::accessibility::status(ui, why),
        Ok(_) => {
            for line in report {
                super::accessibility::status(ui, line);
            }
        }
    }
    ui.add_space(6.0);
    ui.strong(SOLUTION_CONTROL);
    ui.label(ADVECTION);
    ui.horizontal(|ui| {
        for choice in [Advection::FirstOrder, Advection::SecondOrder] {
            let radio = ui.radio_value(&mut dialog.advection, choice, advection_name(choice));
            ui.ctx().accesskit_node_builder(radio.id, |n| {
                n.set_label(format!("{ADVECTION}: {}", advection_name(choice)))
            });
            stops.push(radio.id);
        }
    });
    ui.label(ADVECTION_TEXT);
}

/// The transient run's fields: Fixed time step and its four fields (#160).
fn transient_fields(ui: &mut egui::Ui, dialog: &mut SolveDialog, stops: &mut Vec<egui::Id>) {
    let fixed = ui.checkbox(&mut dialog.fields.fixed, FIXED_TIME_STEP);
    stops.push(fixed.id);
    if !dialog.fields.fixed {
        ui.label(GENERATED_TEXT);
    }
    let enabled = dialog.fields.fixed;
    let fields = &mut dialog.fields;
    egui::Grid::new("solve_control_fields")
        .num_columns(3)
        .spacing([8.0, 6.0])
        .show(ui, |ui| {
            let mut field =
                |ui: &mut egui::Ui, name: &str, unit: &str, text: &mut String, hint: &str| {
                    let label = ui.add_enabled(enabled, egui::Label::new(name));
                    // A grid cell sizes a text field to its column: give
                    // it room for a value like 0.0005.
                    let edit = ui
                        .add_enabled_ui(enabled, |ui| {
                            ui.add_sized(
                                [110.0, ui.spacing().interact_size.y],
                                egui::TextEdit::singleline(text).hint_text(hint),
                            )
                        })
                        .inner
                        .labelled_by(label.id);
                    let accessible = if unit.is_empty() {
                        name.to_owned()
                    } else {
                        format!("{name} [{unit}]")
                    };
                    ui.ctx()
                        .accesskit_node_builder(edit.id, |n| n.set_label(accessible));
                    if enabled {
                        stops.push(edit.id);
                    }
                    edit
                };
            field(ui, TIME_STEP_SIZE, "s", &mut fields.time_step, "");
            ui.add_enabled(enabled, egui::Label::new("s"));
            ui.end_row();
            field(ui, STOP_TIME, "s", &mut fields.stop_time, "");
            ui.add_enabled(enabled, egui::Label::new("s"));
            ui.end_row();
            field(ui, TIME_STEPS_TO_RUN, "", &mut fields.time_steps, NO_LIMIT);
            ui.add_enabled(enabled, egui::Label::new("time steps"));
            ui.end_row();
            let unit = if fields.save_in_steps {
                "time steps"
            } else {
                "s"
            };
            field(ui, SAVE_INTERVAL, unit, &mut fields.save_interval, "");
            ui.horizontal(|ui| {
                for (in_steps, text) in [(false, "s"), (true, "time steps")] {
                    let radio = ui.add_enabled(
                        enabled,
                        egui::RadioButton::new(fields.save_in_steps == in_steps, text),
                    );
                    let name = format!(
                        "{SAVE_INTERVAL} in {}",
                        if in_steps { "time steps" } else { "seconds" }
                    );
                    ui.ctx()
                        .accesskit_node_builder(radio.id, |n| n.set_label(name));
                    if radio.clicked() {
                        fields.save_in_steps = in_steps;
                    }
                    if enabled {
                        stops.push(radio.id);
                    }
                }
            });
            ui.end_row();
        });
}

/// The steady run's fields (#48): iterations and the convergence slider.
fn steady_fields(ui: &mut egui::Ui, dialog: &mut SolveDialog, stops: &mut Vec<egui::Id>) {
    ui.horizontal(|ui| {
        let label = ui.label(ITERATIONS);
        let edit = ui
            .add_sized(
                [110.0, ui.spacing().interact_size.y],
                egui::TextEdit::singleline(&mut dialog.iterations).hint_text(DEFAULT_ITERATIONS),
            )
            .labelled_by(label.id);
        ui.ctx()
            .accesskit_node_builder(edit.id, |n| n.set_label(ITERATIONS));
        ui.label("iterations");
        stops.push(edit.id);
    });
    ui.horizontal(|ui| {
        ui.label(CONVERGENCE);
        ui.label(LOOSE);
        let slider =
            ui.add(egui::Slider::new(&mut dialog.convergence, 0.0..=1.0).show_value(false));
        ui.ctx().accesskit_node_builder(slider.id, |n| {
            n.set_label(format!("{CONVERGENCE}: {LOOSE} to {TIGHT}"));
        });
        ui.label(TIGHT);
        stops.push(slider.id);
    });
    ui.label(STEADY_TEXT);
}

/// The dialog's title and accessible name.
pub(super) const TITLE: &str = "Solve";
/// The Solve branch's menu item that opens the dialog (CONTEXT.md).
pub(super) const SOLVE_ITEM: &str = "Solve…";
/// The menu item's action id.
pub(super) const SOLVE_DIALOG_ACTION: &str = "solve_dialog";
/// The dialog's Solve button's accessible name: it is not the toolbar's.
pub(super) const SOLVE_BUTTON_NAME: &str = "Solve with these settings";
/// The check box that sets run control.
pub(super) const FIXED_TIME_STEP: &str = "Fixed time step";
pub(super) const TIME_STEP_SIZE: &str = "Time step size";
pub(super) const STOP_TIME: &str = "Stop time";
pub(super) const TIME_STEPS_TO_RUN: &str = "Time steps to run";
pub(super) const SAVE_INTERVAL: &str = "Save interval";
pub(super) const SOLUTION_CONTROL: &str = "Solution control";
pub(super) const ADVECTION: &str = "Advection";
/// The run mode (#48): Steady State or Transient.
pub(super) const RUN_MODE: &str = "Run mode";
pub(super) const MODE_STEADY: &str = "Steady State";
pub(super) const MODE_TRANSIENT: &str = "Transient";
pub(super) const ITERATIONS: &str = "Iterations";
pub(super) const CONVERGENCE: &str = "Convergence";
pub(super) const LOOSE: &str = "Loose";
pub(super) const TIGHT: &str = "Tight";
/// The steady run's iterations hint: the default run length (#48).
const DEFAULT_ITERATIONS: &str = "1000";
const STEADY_TEXT: &str = "A steady run iterates up to Iterations and stops early when the residual controls are met: Loose stops sooner, Tight runs longer.";

/// A run mode's name in the dialog (#48).
fn mode_name(mode: RunMode) -> &'static str {
    match mode {
        RunMode::Steady => MODE_STEADY,
        RunMode::Transient => MODE_TRANSIENT,
    }
}
/// Time steps to run left empty.
const NO_LIMIT: &str = "No limit";
/// What the Control tab says while Fixed time step is off.
pub(super) const GENERATED_TEXT: &str = "Off: the time step follows the flow, and the run length is generated (External flow runs to 1 s, Internal flow for three flow-through times).";
const ADVECTION_TEXT: &str = "Second order keeps vortices and shear layers sharp. First order smears them but rarely diverges: use it for a run that will not converge.";

/// The Solve dialog's tabs. Physics comes with #30; the run modes (#48)
/// are in the Control tab, and Continue from with #164.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tab {
    Control,
}

impl Tab {
    const ALL: [Tab; 1] = [Tab::Control];

    fn name(self) -> &'static str {
        match self {
            Tab::Control => "Control",
        }
    }
}

/// The Solve dialog's state: the values being typed and chosen, which
/// become the Scenario's only with Apply or Solve.
#[derive(Clone, Debug)]
pub(super) struct SolveDialog {
    pub(super) tab: Tab,
    pub(super) fields: ControlFields,
    pub(super) advection: Advection,
    /// The run mode (#48): Steady State or Transient.
    pub(super) mode: RunMode,
    /// The steady run's iterations, as typed; empty: the default (1000).
    pub(super) iterations: String,
    /// The convergence slider (#48), 0.0 = Loose to 1.0 = Tight.
    pub(super) convergence: f32,
    /// The last report, kept while the run control and case are the same.
    report: Option<ControlReport>,
    first: bool,
    back: Option<egui::Id>,
}

/// Why a typed iteration count is refused (#48).
const STEADY_REFUSED: &str = "Steady run: the iterations must be a whole number, at least 1";

impl SolveDialog {
    /// The settings the dialog's fields say, or why they are refused (#48:
    /// a steady run takes iterations and convergence, a transient run the
    /// run control).
    pub(super) fn typed_settings(&self) -> Result<SolveSettings, String> {
        let run_control = match self.mode {
            RunMode::Transient => self.fields.parse()?,
            RunMode::Steady => None,
        };
        let (iterations, convergence) = match self.mode {
            RunMode::Steady => {
                let iterations = match self.iterations.trim() {
                    "" => None,
                    text => {
                        let n = text.parse::<u64>().map_err(|_| STEADY_REFUSED.to_owned())?;
                        if n < 1 {
                            return Err(STEADY_REFUSED.to_owned());
                        }
                        Some(n)
                    }
                };
                (iterations, Some(self.convergence as f64))
            }
            RunMode::Transient => (None, None),
        };
        Ok(SolveSettings {
            run_mode: self.mode,
            advection: self.advection,
            iterations,
            convergence,
            run_control,
        })
    }
}

/// What the Control tab last said under its fields, and what it was made
/// for: the run control typed and the case folder (as the Workspace names
/// it, empty before a case is written).
#[derive(Clone, Debug)]
struct ControlReport {
    run: RunControl,
    case: String,
    lines: Vec<String>,
}

/// What the fields start at while run control is not set: a 1 s run of
/// 1 ms time steps saved every 10 ms, the generated External flow run's
/// length (docs/solve-settings.md).
const STARTING: RunControl = RunControl {
    time_step: 0.001,
    stop_time: 1.0,
    time_steps: None,
    save_interval: SaveInterval::Seconds(0.01),
};

/// The Control tab's run-control fields, as typed.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ControlFields {
    /// Run control is set (a fixed time step); otherwise the generated one.
    pub(super) fixed: bool,
    pub(super) time_step: String,
    pub(super) stop_time: String,
    /// Empty: no limit.
    pub(super) time_steps: String,
    pub(super) save_interval: String,
    /// The save interval counts time steps, not seconds.
    pub(super) save_in_steps: bool,
}

impl ControlFields {
    /// The fields for `run`; for run control not set, starting values a
    /// short transient run can use once Fixed time step is checked.
    pub(super) fn of(run: Option<RunControl>) -> Self {
        let shown = run.unwrap_or(STARTING);
        let (save_interval, save_in_steps) = match shown.save_interval {
            SaveInterval::Seconds(s) => (format!("{s}"), false),
            SaveInterval::TimeSteps(n) => (format!("{n}"), true),
        };
        Self {
            fixed: run.is_some(),
            time_step: format!("{}", shown.time_step),
            stop_time: format!("{}", shown.stop_time),
            time_steps: shown.time_steps.map(|n| n.to_string()).unwrap_or_default(),
            save_interval,
            save_in_steps,
        }
    }

    /// The run control typed, `None` when it is not set, or why it is
    /// refused.
    pub(super) fn parse(&self) -> Result<Option<RunControl>, String> {
        if !self.fixed {
            return Ok(None);
        }
        let seconds = |text: &str, what: &str| {
            (text.trim().parse::<f64>())
                .map_err(|_| format!("Run control: the {what} must be a number of seconds"))
        };
        // A whole number of `unit` (" of time steps", or nothing), at least 1.
        let count = |text: &str, what: &str, unit: &str| {
            (text.trim().parse::<u64>()).map_err(|_| {
                format!("Run control: the {what} must be a whole number{unit}, at least 1")
            })
        };
        let time_step = seconds(&self.time_step, "time step size")?;
        let stop_time = seconds(&self.stop_time, "stop time")?;
        let time_steps = match self.time_steps.trim() {
            "" => None,
            text => Some(count(text, "time steps to run", "")?),
        };
        let save_interval = if self.save_in_steps {
            SaveInterval::TimeSteps(count(
                &self.save_interval,
                "save interval",
                " of time steps",
            )?)
        } else {
            SaveInterval::Seconds(seconds(&self.save_interval, "save interval")?)
        };
        let run = RunControl {
            time_step,
            stop_time,
            time_steps,
            save_interval,
        };
        run.validate().map_err(|e| e.to_string())?;
        Ok(Some(run))
    }
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "solve_dialog_tests.rs"]
mod gui_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(step: &str, stop: &str, steps: &str, save: &str, in_steps: bool) -> ControlFields {
        ControlFields {
            fixed: true,
            time_step: step.into(),
            stop_time: stop.into(),
            time_steps: steps.into(),
            save_interval: save.into(),
            save_in_steps: in_steps,
        }
    }

    /// Typed values become run control, or are refused with the reason.
    #[test]
    fn typed_values_become_run_control_or_are_refused_with_the_reason() {
        let run = |step, stop, steps, save| RunControl {
            time_step: step,
            stop_time: stop,
            time_steps: steps,
            save_interval: save,
        };
        type Case = (ControlFields, Result<Option<RunControl>, &'static str>);
        let cases: Vec<Case> = vec![
            (
                fields("0.0005", "2.5", "4000", "0.005", false),
                Ok(Some(run(0.0005, 2.5, Some(4000), SaveInterval::Seconds(0.005)))),
            ),
            (
                fields(" 0.001 ", "1", "", "10", true),
                Ok(Some(run(0.001, 1., None, SaveInterval::TimeSteps(10)))),
            ),
            (
                fields("1e-3", "2", "  ", "0.1", false),
                Ok(Some(run(0.001, 2., None, SaveInterval::Seconds(0.1)))),
            ),
            (
                fields("0", "1", "", "0.1", false),
                Err("Run control: the time step must be more than 0 s"),
            ),
            (
                fields("-0.1", "1", "", "0.1", false),
                Err("Run control: the time step must be more than 0 s"),
            ),
            (
                fields("abc", "1", "", "0.1", false),
                Err("Run control: the time step size must be a number of seconds"),
            ),
            (
                fields("", "1", "", "0.1", false),
                Err("Run control: the time step size must be a number of seconds"),
            ),
            (
                fields("inf", "1", "", "0.1", false),
                Err("Run control: the time step must be more than 0 s"),
            ),
            (
                fields("0.1", "0", "", "0.1", false),
                Err("Run control: the stop time must be after the start (0 s)"),
            ),
            (
                fields("0.1", "-2", "", "0.1", false),
                Err("Run control: the stop time must be after the start (0 s)"),
            ),
            (
                fields("0.1", "x", "", "0.1", false),
                Err("Run control: the stop time must be a number of seconds"),
            ),
            (
                fields("0.1", "1", "0", "0.1", false),
                Err("Run control: the number of time steps must be at least 1"),
            ),
            (
                fields("0.1", "1", "-3", "0.1", false),
                Err("Run control: the time steps to run must be a whole number, at least 1"),
            ),
            (
                fields("0.1", "1", "2.5", "0.1", false),
                Err("Run control: the time steps to run must be a whole number, at least 1"),
            ),
            (
                fields("0.1", "1", "", "0", false),
                Err("Run control: the save interval must be more than 0 s"),
            ),
            (
                fields("0.1", "1", "", "0", true),
                Err("Run control: the save interval must be at least 1 time step"),
            ),
            (
                fields("0.1", "1", "", "1.5", true),
                Err("Run control: the save interval must be a whole number of time steps, at least 1"),
            ),
            (
                fields("0.1", "1", "", "", false),
                Err("Run control: the save interval must be a number of seconds"),
            ),
        ];
        for (typed, expected) in cases {
            assert_eq!(typed.parse(), expected.map_err(str::to_owned), "{typed:?}");
        }
        // Not set: nothing to refuse, whatever the fields hold.
        let generated = ControlFields {
            fixed: false,
            ..fields("abc", "", "", "", false)
        };
        assert_eq!(generated.parse(), Ok(None));
    }

    /// The fields show the run control set, and read it back exactly; run
    /// control not set shows starting values that are valid once Fixed
    /// time step is checked.
    #[test]
    fn the_fields_show_the_run_control_and_read_it_back() {
        for run in [
            RunControl {
                time_step: 0.0005,
                stop_time: 2.5,
                time_steps: Some(4000),
                save_interval: SaveInterval::Seconds(0.005),
            },
            RunControl {
                time_step: 0.1 + 0.2,
                stop_time: 1e-7,
                time_steps: None,
                save_interval: SaveInterval::TimeSteps(7),
            },
        ] {
            let shown = ControlFields::of(Some(run));
            assert!(shown.fixed);
            assert_eq!(shown.parse(), Ok(Some(run)), "{shown:?}");
        }
        let unset = ControlFields::of(None);
        assert!(!unset.fixed);
        assert_eq!(unset.parse(), Ok(None));
        let fixed = ControlFields {
            fixed: true,
            ..unset
        };
        assert_eq!(
            fixed.parse(),
            Ok(Some(RunControl {
                time_step: 0.001,
                stop_time: 1.0,
                time_steps: None,
                save_interval: SaveInterval::Seconds(0.01),
            }))
        );
    }
}
