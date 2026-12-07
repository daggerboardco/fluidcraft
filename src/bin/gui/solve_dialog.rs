//! The Solve dialog (#183, ADR 0013), first part: the Control tab's run
//! control (Time step size, Stop time, Time steps to run, Save interval)
//! and Solution control → Advection.
use super::{commands, Workspace};
use fluidcraft::run_control::{RunControl, SaveInterval};
use fluidcraft::solve_settings::{Advection, SolveSettings};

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
    let run = match &settings.run_control {
        None => "run control generated".to_owned(),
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
    };
    format!(
        "Solve settings: {} advection; {run}.",
        advection_name(settings.advection)
    )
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
        let count = |text: &str, what: &str| {
            (text.trim().parse::<u64>()).map_err(|_| {
                format!("Run control: the {what} must be a whole number{}, at least 1", {
                    if what == "save interval" {
                        " of time steps"
                    } else {
                        ""
                    }
                })
            })
        };
        let time_step = seconds(&self.time_step, "time step size")?;
        let stop_time = seconds(&self.stop_time, "stop time")?;
        let time_steps = match self.time_steps.trim() {
            "" => None,
            text => Some(count(text, "time steps to run")?),
        };
        let save_interval = if self.save_in_steps {
            SaveInterval::TimeSteps(count(&self.save_interval, "save interval")?)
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
            assert_eq!(
                typed.parse(),
                expected.map_err(str::to_owned),
                "{typed:?}"
            );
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
