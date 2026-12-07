//! Transient run control (#160), part of the Scenario's Solve settings
//! (`solve_settings.run_control`): a fixed time step, a stop time, an
//! optional cap on the number of time steps (the first limit met stops the
//! run) and a save interval in seconds or in time steps. Times are in
//! seconds, the time unit of every Unit system, and stored in SI
//! (docs/adr/0007, docs/adr/0016). Left unset, the case writer's generated
//! run settings are used unchanged (docs/adr/0026).
use serde::{Deserialize, Serialize};

/// The run settings of a transient run.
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
}

/// Bytes a saved time takes per value per cell, written in ASCII: an
/// OpenFOAM 14 case of 8000 cells saved U, p and the face fluxes phi (7
/// values a cell: 3, 1 and about 3 faces) in 611 758 bytes. An estimate,
/// not a limit.
const BYTES_PER_VALUE: f64 = 11.;

/// Runs of up to this many time steps are stepped through as the solver
/// steps them; longer ones are counted with the same rule in closed form.
const STEPPED: u64 = 20_000_000;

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
        let dt = self.time_step;
        let end = self.end_time();
        let steps = ((end / dt) - 0.5).ceil().max(0.) as u64;
        let mut saved = SavedTimes {
            steps,
            count: 0,
            first: Vec::new(),
            last: None,
        };
        let mut save = |step: u64| {
            let time = steps_time(step, dt);
            saved.count += 1;
            if saved.first.len() < SavedTimes::FIRST {
                saved.first.push(time);
            }
            saved.last = Some(time);
        };
        if steps <= STEPPED {
            let (mut t, mut step) = (0f64, 0u64);
            let mut index = match self.save_interval {
                SaveInterval::Seconds(w) => (0.5 * dt / w).floor(),
                SaveInterval::TimeSteps(_) => 0.,
            };
            while t < end - 0.5 * dt {
                t += dt;
                step += 1;
                match self.save_interval {
                    SaveInterval::Seconds(w) => {
                        let now = ((t + 0.5 * dt) / w).floor();
                        if now > index {
                            index = now;
                            save(step);
                        }
                    }
                    SaveInterval::TimeSteps(n) => {
                        if step % n == 0 {
                            save(step);
                        }
                    }
                }
            }
            saved.steps = step;
            return saved;
        }
        // In closed form: the step of the m-th multiple of the interval.
        match self.save_interval {
            SaveInterval::Seconds(w) if w > dt => {
                let skipped = (0.5 * dt / w).floor() as u64;
                let total = (((steps as f64 + 0.5) * dt) / w).floor() as u64;
                let step_of = |m: u64| ((m as f64 * w / dt) - 0.5).ceil() as u64;
                for m in skipped + 1..=total.min(skipped + SavedTimes::FIRST as u64) {
                    save(step_of(m));
                }
                saved.count = total - skipped;
                saved.last = (total > skipped).then(|| steps_time(step_of(total), dt));
            }
            SaveInterval::Seconds(_) => {
                for step in 1..=steps.min(SavedTimes::FIRST as u64) {
                    save(step);
                }
                saved.count = steps;
                saved.last = Some(steps_time(steps, dt));
            }
            SaveInterval::TimeSteps(n) => {
                for m in 1..=(steps / n).min(SavedTimes::FIRST as u64) {
                    save(m * n);
                }
                saved.count = steps / n;
                saved.last = (steps >= n).then(|| steps_time(steps / n * n, dt));
            }
        }
        saved
    }

    /// What the command line reports for the case written at `case` with
    /// this run control: a warning naming the saved times when a save
    /// interval in seconds is not a whole number of time steps, then the
    /// number of time steps and saved times and roughly the disk they take,
    /// from the case's background mesh and the fields its model saves.
    pub fn report(&self, case: &std::path::Path) -> Vec<String> {
        let saved = self.saved_times();
        let mut lines = Vec::new();
        if let SaveInterval::Seconds(w) = self.save_interval {
            let steps = w / self.time_step;
            if (steps - steps.round()).abs() > 1e-9 * steps.max(1.) {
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
            Some(last) => format!("{} saved times, the last at {last} s", saved.count),
            None => "no saved times (the run ends before the first save)".to_owned(),
        };
        let disk = match background_cells(case) {
            Some(cells) => {
                let each = cells as f64 * saved_values(case) as f64 * BYTES_PER_VALUE;
                format!(
                    ", roughly {} on disk ({} each for the {cells}-cell background mesh; \
                     refinement and wall layers add cells, and so disk)",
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
        let mut lines: Vec<String> = generated.lines().map(str::to_owned).collect();
        // The generated dictionaries open with a comment naming their source.
        assert!(lines[0].starts_with("/*"), "a controlDict opens with /*");
        lines[0] = MARKER.to_owned();
        for (key, value) in entries {
            let at: Vec<_> = lines
                .iter()
                .enumerate()
                .filter(|(_, l)| l.split_whitespace().next() == Some(key))
                .map(|(i, _)| i)
                .collect();
            // The templates are the app's own: anything but one entry is a bug.
            assert_eq!(at.len(), 1, "the controlDict template has no single {key}");
            lines[at[0]] = format!("{key:<16}{value};");
        }
        lines.join("\n") + "\n"
    }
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
fn bytes(n: f64) -> String {
    let mut value = n;
    let mut unit = 0;
    const UNITS: [&str; 5] = ["B", "kB", "MB", "GB", "TB"];
    while value >= 999.5 && unit < UNITS.len() - 1 {
        value /= 1000.;
        unit += 1;
    }
    if value >= 9.95 {
        let digits = 10f64.powi(value.log10().floor() as i32 - 1);
        format!("{} {}", (value / digits).round() * digits, UNITS[unit])
    } else {
        format!("{:.1} {}", value, UNITS[unit])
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
