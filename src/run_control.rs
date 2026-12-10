//! Transient run control (#160), part of the Scenario's Solve settings
//! (`solve_settings.run_control`): a fixed time step, a stop time, an
//! optional cap on the number of time steps (the first limit met stops the
//! run) and a save interval in seconds or in time steps. Times are in
//! seconds, stored in SI (docs/adr/0007, docs/adr/0016); the Unit system
//! has no time unit yet. Left unset, the case writer's generated run
//! control is used unchanged (docs/adr/0026).
use serde::{Deserialize, Serialize};

/// The run control of a transient run.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunControl {
    /// Time step size, s. Fixed: the time step is never adjusted.
    pub time_step: f64,
    /// Stop time, s; the run starts at 0.
    pub stop_time: f64,
    /// At most this many time steps; whichever limit is met first stops
    /// the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_steps: Option<u64>,
    /// How often the flow is saved.
    pub save_interval: SaveInterval,
}

/// How often a run saves the flow. Saved times are never deleted.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum SaveInterval {
    /// Every so many seconds of simulated time.
    Seconds(f64),
    /// Every so many time steps.
    TimeSteps(u64),
}

/// The times a run saves (see [`RunControl::saved_times`]).
#[derive(Clone, Debug, PartialEq)]
pub struct SavedTimes {
    /// How many time steps the run takes.
    pub steps: u64,
    /// How many times are saved.
    pub count: u64,
    /// The first saved times, s (at most [`SavedTimes::FIRST`]).
    pub first: Vec<f64>,
    /// The last saved time, s, if any is saved.
    pub last: Option<f64>,
}

impl SavedTimes {
    /// How many of the first saved times are listed.
    pub const FIRST: usize = 6;

    /// One more saved time, `time` s, after the others.
    fn add(&mut self, time: f64) {
        self.count += 1;
        if self.first.len() < Self::FIRST {
            self.first.push(time);
        }
        self.last = Some(time);
    }
}

/// Bytes a saved time takes per value per cell, written in ASCII: an
/// OpenFOAM 14 case of 8000 cells saved U, p and the face fluxes phi (7
/// values a cell: 3, 1 and about 3 faces) in 611 758 bytes. An estimate,
/// not a limit.
const BYTES_PER_VALUE: f64 = 11.;

/// Runs of up to this many time steps are stepped through as the solver
/// steps them; longer ones are counted with the same rule in closed form.
const LONGEST_STEPPED_RUN: u64 = 20_000_000;

/// The marker first line of a controlDict written with run control, so a
/// case written again without it goes back to the generated one.
pub const MARKER: &str = "/* Fluidcraft controlDict: run control from the Solve settings */";

impl RunControl {
    /// Refuse a run that cannot work, before anything is written.
    pub fn validate(&self) -> anyhow::Result<()> {
        use anyhow::ensure;
        ensure!(
            self.time_step > 0. && self.time_step.is_finite(),
            "Run control: the time step must be more than 0 s"
        );
        ensure!(
            self.stop_time > 0. && self.stop_time.is_finite(),
            "Run control: the stop time must be after the start (0 s)"
        );
        ensure!(
            self.time_steps != Some(0),
            "Run control: the number of time steps must be at least 1"
        );
        match self.save_interval {
            SaveInterval::Seconds(s) => ensure!(
                s > 0. && s.is_finite(),
                "Run control: the save interval must be more than 0 s"
            ),
            SaveInterval::TimeSteps(n) => ensure!(
                n > 0,
                "Run control: the save interval must be at least 1 time step"
            ),
        }
        Ok(())
    }

    /// The time the run stops at, s: the stop time, or the last of the
    /// capped number of time steps if that comes first.
    pub fn end_time(&self) -> f64 {
        match self.time_steps {
            Some(steps) => self.stop_time.min(steps_time(steps, self.time_step)),
            None => self.stop_time,
        }
    }

    /// The times the run saves, as OpenFOAM 14 picks them with a fixed time
    /// step (`Time::operator++`, `Time::running`): time steps are taken while
    /// the time is more than half a step before the end time. With an
    /// interval in seconds (`runTime`) a time step is saved when
    /// `(t + Δt/2) / interval` passes the next whole number, so each save is
    /// at the time step nearest a multiple of the interval; in time steps,
    /// every so many steps. The last time step is saved only if it is one.
    pub fn saved_times(&self) -> SavedTimes {
        let steps = self.steps();
        if steps <= LONGEST_STEPPED_RUN {
            self.stepped()
        } else {
            self.counted(steps)
        }
    }

    /// How many time steps the run takes: while the time is more than half
    /// a step before the end time.
    fn steps(&self) -> u64 {
        ((self.end_time() / self.time_step) - 0.5).ceil().max(0.) as u64
    }

    /// [`Self::saved_times`] stepping through the run as the solver does.
    ///
    /// OpenFOAM starts the save index at `floor((Δt/2) / interval)`. That is
    /// 0 unless the interval is at most half a time step, and then every
    /// time step's index passes it by at least 2, so every step is saved
    /// whatever it starts at: starting at 0 saves the same times.
    fn stepped(&self) -> SavedTimes {
        let dt = self.time_step;
        let end = self.end_time();
        let mut saved = SavedTimes {
            steps: 0,
            count: 0,
            first: Vec::new(),
            last: None,
        };
        let mut t = 0f64;
        let mut index = 0f64;
        // Bounded: a run stepped here takes at most LONGEST_STEPPED_RUN + 1 time steps,
        // the last when the summed time falls short of the product.
        for step in 1..=LONGEST_STEPPED_RUN + 1 {
            if t >= end - 0.5 * dt {
                break;
            }
            t += dt;
            saved.steps = step;
            let save = match self.save_interval {
                SaveInterval::Seconds(w) => {
                    let now = ((t + 0.5 * dt) / w).floor();
                    let passed = now > index;
                    index = index.max(now);
                    passed
                }
                SaveInterval::TimeSteps(n) => step % n == 0,
            };
            if save {
                saved.add(steps_time(step, dt));
            }
        }
        saved
    }

    /// [`Self::saved_times`] of a run of `steps` time steps in closed form:
    /// the m-th multiple of an interval in seconds is saved at the time step
    /// `ceil(m interval / Δt - 1/2)`.
    fn counted(&self, steps: u64) -> SavedTimes {
        let dt = self.time_step;
        let mut saved = SavedTimes {
            steps,
            count: 0,
            first: Vec::new(),
            last: None,
        };
        let (count, step_of): (u64, Box<dyn Fn(u64) -> u64>) = match self.save_interval {
            SaveInterval::Seconds(w) if w > dt => (
                (((steps as f64 + 0.5) * dt) / w).floor() as u64,
                Box::new(move |m| ((m as f64 * w / dt) - 0.5).ceil() as u64),
            ),
            // At most a time step: every time step is saved.
            SaveInterval::Seconds(_) => (steps, Box::new(|m| m)),
            SaveInterval::TimeSteps(n) => (steps / n, Box::new(move |m| m * n)),
        };
        for m in 1..=count.min(SavedTimes::FIRST as u64) {
            saved.add(steps_time(step_of(m), dt));
        }
        saved.count = count;
        saved.last = (count > 0).then(|| steps_time(step_of(count), dt));
        saved
    }

    /// What the command line reports for the case written at `case` with
    /// this run control: a warning naming the saved times when a save
    /// interval in seconds is not a whole number of time steps, then the
    /// number of time steps and saved times and roughly the disk they take,
    /// from the case's background mesh and the fields its model saves.
    pub fn report(&self, case: &std::path::Path) -> Vec<String> {
        self.report_in(Some(case))
    }

    /// [`Self::report`] for the case at `case`, or without the disk
    /// estimate when there is no case yet.
    pub fn report_in(&self, case: Option<&std::path::Path>) -> Vec<String> {
        let saved = self.saved_times();
        let mut lines = Vec::new();
        if let SaveInterval::Seconds(w) = self.save_interval {
            if !whole_steps(w, self.time_step) {
                let mut times: Vec<String> = saved.first.iter().map(|t| format!("{t}")).collect();
                if saved.count > saved.first.len() as u64 {
                    times.push(format!("… {}", saved.last.unwrap_or_default()));
                }
                let at = if times.is_empty() {
                    "nothing is saved before the run ends".to_owned()
                } else {
                    format!("the flow is saved at {} s", times.join(", "))
                };
                lines.push(format!(
                    "Warning: the save interval ({w} s) is not a whole number of time steps ({} s), \
                     so each save is at the time step nearest a multiple of it: {at}.",
                    self.time_step
                ));
            }
        }
        let saves = match saved.last {
            Some(last) if saved.count == 1 => format!("1 saved time, at {last} s"),
            Some(last) => format!("{} saved times, the last at {last} s", saved.count),
            None => "no saved times (the run ends before the first save)".to_owned(),
        };
        let disk = match case.and_then(|case| background_cells(case).map(|c| (case, c))) {
            Some((case, cells)) => {
                let each = cells as f64 * saved_values(case) as f64 * BYTES_PER_VALUE;
                format!(
                    ", roughly {} on disk ({} each for the {cells}-cell background mesh; \
                     the meshed cells differ, so it is rough)",
                    bytes(each * saved.count as f64),
                    bytes(each)
                )
            }
            None => String::new(),
        };
        lines.push(format!(
            "Run control: {} time steps of {} s to {} s; {saves}{disk}.",
            saved.steps,
            self.time_step,
            self.end_time()
        ));
        lines
    }

    /// `generated` (a controlDict the case writer generates) with this run
    /// control's time step, end time and save interval: a fixed time step,
    /// starting at 0, and saved times kept.
    pub fn control_dict(&self, generated: &str) -> String {
        let end = self.end_time();
        let (control, interval, interval_s) = match self.save_interval {
            SaveInterval::Seconds(s) => ("runTime", format!("{s}"), s),
            SaveInterval::TimeSteps(n) => {
                ("timeStep", format!("{n}"), steps_time(n, self.time_step))
            }
        };
        let precision = crate::internal_flow::time_precision(
            &format!("{end}"),
            &format!("{interval_s}"),
            self.time_step,
        );
        let entries = [
            ("startTime", "0".to_owned()),
            ("stopAt", "endTime".to_owned()),
            ("endTime", format!("{end}")),
            ("deltaT", format!("{}", self.time_step)),
            ("writeControl", control.to_owned()),
            ("writeInterval", interval),
            ("purgeWrite", "0".to_owned()),
            ("timePrecision", precision.to_string()),
            ("adjustTimeStep", "no".to_owned()),
        ];
        // The generated dictionaries open with a comment naming their source.
        let first = generated.find('\n').expect("a controlDict has lines");
        assert!(generated.starts_with("/*"), "a controlDict opens with /*");
        let mut dict = format!("{MARKER}{}", &generated[first..]);
        for (key, value) in entries {
            // Each entry is a line of its own: `key`, spaces, its value.
            let pad = 16usize.saturating_sub(key.len() + 1);
            dict = crate::of::replace_entry(
                &dict,
                &format!("\n{key} "),
                ";\n",
                &format!("{:pad$}{value}", ""),
                key,
            );
        }
        dict
    }
}

/// Whether `interval` is a whole number of time steps of `time_step`, to a
/// relative 1e-9 (the rounding of the two decimals typed).
fn whole_steps(interval: f64, time_step: f64) -> bool {
    let steps = interval / time_step;
    (steps - steps.round()).abs() <= 1e-9 * steps.max(1.)
}

/// The cells of the case's background mesh (`system/blockMeshDict`'s
/// blocks), if it has one.
fn background_cells(case: &std::path::Path) -> Option<u64> {
    let dict = std::fs::read_to_string(case.join("system/blockMeshDict")).ok()?;
    let mut cells = 0;
    for line in dict.lines().filter(|l| l.trim_start().starts_with("hex ")) {
        // hex (0 1 2 3 4 5 6 7) (nx ny nz) simpleGrading (1 1 1)
        let counts = line.split('(').nth(2)?.split(')').next()?;
        let product: Option<u64> = counts
            .split_whitespace()
            .map(|n| n.parse::<u64>().ok())
            .product();
        cells += product?;
    }
    (cells > 0).then_some(cells)
}

/// Values a saved time holds per cell: U, p and the face fluxes, and k,
/// omega and nut with a turbulence model.
fn saved_values(case: &std::path::Path) -> u64 {
    let model =
        std::fs::read_to_string(case.join("constant/momentumTransport")).unwrap_or_default();
    let laminar = model
        .lines()
        .any(|l| l.split_whitespace().collect::<Vec<_>>() == ["simulationType", "laminar;"]);
    if laminar {
        7
    } else {
        10
    }
}

/// `n` bytes to two significant digits in decimal units (770 kB, 1.2 GB).
pub(crate) fn bytes(n: f64) -> String {
    const UNITS: [&str; 5] = ["B", "kB", "MB", "GB", "TB"];
    // Rounded first, so 999 B is 1.0 kB rather than 1000 B.
    let rounded = if n > 0. {
        let digits = 10f64.powi(n.log10().floor() as i32 - 1);
        (n / digits).round() * digits
    } else {
        0.
    };
    let mut value = rounded;
    let mut unit = 0;
    while value >= 1000. && unit < UNITS.len() - 1 {
        value /= 1000.;
        unit += 1;
    }
    if value >= 10. {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// The time `steps` time steps of `time_step` take, s, rounded to 12
/// significant digits so that the product's rounding error (3 × 0.1 =
/// 0.30000000000000004) is not written.
fn steps_time(steps: u64, time_step: f64) -> f64 {
    let exact = steps as f64 * time_step;
    format!("{exact:.11e}").parse().unwrap_or(exact)
}

#[cfg(test)]
#[path = "run_control_tests.rs"]
mod tests;
