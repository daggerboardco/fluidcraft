//! Live progress of one operation: the tool running now, the solver's time
//! and latest initial residuals, and the last lines of tool output. The job
//! host owns a [`Sink`]; every tool Fluidcraft launches reports into it.
//! Progress is display only: it never decides success or failure.
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// Lines of tool output kept for display.
pub const TAIL_LINES: usize = 12;
/// The step while the operation sources OpenFOAM's `etc/bashrc`. That child's
/// output is the environment itself, so it is never shown.
pub const LOADING_ENVIRONMENT: &str = "Loading the OpenFOAM environment";

tokio::task_local! { static SINK: Sink; }

/// Shared progress of one operation.
pub type Sink = Arc<Mutex<Progress>>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress {
    /// What runs now, e.g. "snappyHexMesh" or "foamRun on 4 ranks".
    pub step: Option<String>,
    /// Tools started so far in this operation.
    pub steps_started: usize,
    /// The solver's latest `Time = …` value, as printed.
    pub time: Option<String>,
    /// Latest initial residual per solved field, in first-seen order.
    pub residuals: Vec<(String, String)>,
    /// The last [`TAIL_LINES`] complete lines of output.
    pub tail: VecDeque<String>,
    /// Every initial residual of the solve so far, for the convergence
    /// plot: (iteration, field, value). The iteration is the solver's
    /// `Time = ` when it is a whole number past the last one (a steady
    /// solve, continued or not), otherwise the count of `Time = ` lines; at
    /// most [`MAX_HISTORY`] points are kept.
    pub history: Vec<(usize, String, f64)>,
    /// Iterations seen (`Time = ` lines).
    pub iterations: usize,
    partial: String,
}

/// Most residual points kept for the convergence plot of one solve.
pub const MAX_HISTORY: usize = 500_000;

impl Progress {
    /// This progress without its residual history.
    pub fn without_history(&self) -> Self {
        Self {
            step: self.step.clone(),
            steps_started: self.steps_started,
            time: self.time.clone(),
            residuals: self.residuals.clone(),
            tail: self.tail.clone(),
            history: Vec::new(),
            iterations: self.iterations,
            partial: String::new(),
        }
    }

    /// A tool starts: name the step from its argv.
    pub fn begin(&mut self, argv: &[String]) {
        self.begin_step(step_name(argv));
    }

    /// A step starts: the previous step's output is no longer shown.
    pub fn begin_step(&mut self, step: String) {
        self.step = Some(step);
        self.steps_started += 1;
        self.partial.clear();
        self.tail.clear();
    }

    /// The status line for the current step: "Running blockMesh…".
    pub fn announcement(&self) -> Option<String> {
        let step = self.step.as_ref()?;
        Some(if step == LOADING_ENVIRONMENT {
            format!("{step}…")
        } else {
            format!("Running {step}…")
        })
    }

    /// Output arrived (either stream).
    pub fn feed(&mut self, bytes: &[u8]) {
        self.partial.push_str(&String::from_utf8_lossy(bytes));
        while let Some(end) = self.partial.find('\n') {
            let line: String = self.partial.drain(..=end).collect();
            self.line(line.trim_end());
        }
    }

    fn line(&mut self, line: &str) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Some(time) = trimmed.strip_prefix("Time = ") {
            self.time = Some(time.trim().to_string());
            // A steady solve's time is its iteration: continued from
            // iteration 100, the next is 101. Times that are not whole
            // numbers (or go back) are counted instead.
            self.iterations = match time.trim().parse::<f64>() {
                Ok(t)
                    if t.fract() == 0.0
                        && (1.0..1e15).contains(&t)
                        && t as usize > self.iterations =>
                {
                    t as usize
                }
                _ => self.iterations + 1,
            };
        }
        // "smoothSolver:  Solving for Ux, Initial residual = 0.01, Final residual = …"
        if let Some((_, rest)) = trimmed.split_once("Solving for ") {
            if let Some((field, rest)) = rest.split_once(',') {
                if let Some(value) = rest
                    .split_once("Initial residual = ")
                    .and_then(|(_, v)| v.split(',').next())
                {
                    let (field, value) = (field.trim().to_string(), value.trim().to_string());
                    if let (Ok(number), true) =
                        (value.parse::<f64>(), self.history.len() < MAX_HISTORY)
                    {
                        // A field solved more than once per iteration (outer
                        // correctors) keeps the first value of the iteration.
                        let seen = self
                            .history
                            .iter()
                            .rev()
                            .take_while(|(i, ..)| *i == self.iterations)
                            .any(|(_, f, _)| *f == field);
                        if number.is_finite() && !seen {
                            self.history.push((self.iterations, field.clone(), number));
                        }
                    }
                    match self.residuals.iter_mut().find(|(f, _)| *f == field) {
                        Some(entry) => entry.1 = value,
                        None => self.residuals.push((field, value)),
                    }
                }
            }
        }
        if self.tail.len() == TAIL_LINES {
            self.tail.pop_front();
        }
        self.tail.push_back(trimmed.to_string());
    }

    /// One line: the step, the solver time and the residuals, if known.
    pub fn summary(&self) -> Option<String> {
        let mut out = self.announcement()?;
        out.pop(); // the ellipsis
        if let Some(time) = &self.time {
            out.push_str(&format!(" · Time = {time}"));
        }
        if !self.residuals.is_empty() {
            let list: Vec<String> = self
                .residuals
                .iter()
                .map(|(field, value)| format!("{field} {value}"))
                .collect();
            out.push_str(&format!(" · initial residuals: {}", list.join(", ")));
        }
        Some(out)
    }
}

/// How long a step's announcement stays in the status before the next one
/// replaces it, so a screen reader speaks a short step (such as loading the
/// OpenFOAM environment) before the next step's text replaces it.
pub const MIN_ANNOUNCEMENT: std::time::Duration = std::time::Duration::from_millis(1500);

/// Paces step announcements in the status. The operation never waits for it:
/// it only decides when the status shows each step. A step that starts while
/// the shown one is younger than [`MIN_ANNOUNCEMENT`] waits; steps waiting
/// together are shown as one announcement ("Loading the OpenFOAM environment…
/// then Running blockMesh…"), so none is dropped and the status never lags
/// more than one interval behind the operation.
#[derive(Clone, Debug, Default)]
pub struct Announcer {
    shown: Option<std::time::Instant>,
    waiting: Vec<String>,
    // The status this announcer last set.
    last: Option<String>,
}

impl Announcer {
    /// A new step's announcement: what to show now, if anything.
    pub fn step(&mut self, announcement: String, now: std::time::Instant) -> Option<String> {
        self.waiting.push(announcement);
        self.due(now)
    }

    /// The waiting announcements, once the shown one has had its time.
    pub fn due(&mut self, now: std::time::Instant) -> Option<String> {
        if self.waiting.is_empty()
            || self
                .shown
                .is_some_and(|t| now.duration_since(t) < MIN_ANNOUNCEMENT)
        {
            return None;
        }
        self.shown = Some(now);
        let text = std::mem::take(&mut self.waiting).join(" then ");
        self.last = Some(text.clone());
        Some(text)
    }

    /// [`due`](Self::due), but only while `status` is still what this
    /// announcer last set: a status set by anything else meanwhile (a save,
    /// a refusal, a rename) is not replaced by steps that were waiting. They
    /// keep waiting, for the next step or the outcome to name.
    pub fn due_over(&mut self, status: &str, now: std::time::Instant) -> Option<String> {
        if self.replaced(status) {
            return None;
        }
        self.due(now)
    }

    /// Whether something other than this announcer set `status`.
    fn replaced(&self, status: &str) -> bool {
        self.last.as_deref().is_some_and(|last| last != status)
    }

    /// When the next waiting announcement is due, if one waits.
    pub fn next_due(&self) -> Option<std::time::Instant> {
        (!self.waiting.is_empty())
            .then(|| self.shown.map(|t| t + MIN_ANNOUNCEMENT))
            .flatten()
    }

    /// [`next_due`](Self::next_due) for [`due_over`](Self::due_over): none
    /// while another status stands.
    pub fn next_due_over(&self, status: &str) -> Option<std::time::Instant> {
        self.next_due().filter(|_| !self.replaced(status))
    }

    /// The operation ended: its outcome replaces the status at once. Steps
    /// still waiting are not shown after it; they are returned for the
    /// outcome to name ("last step: blockMesh"), so none goes unannounced.
    pub fn finish(&mut self) -> Option<String> {
        let waiting = std::mem::take(self).waiting;
        let steps: Vec<&str> = waiting
            .iter()
            .flat_map(|a| a.split(" then "))
            .map(|a| a.strip_prefix("Running ").unwrap_or(a))
            .map(|a| a.trim_end_matches('\u{2026}'))
            .collect();
        match steps.as_slice() {
            [] => None,
            [step] => Some(format!("last step: {step}")),
            steps => Some(format!("last steps: {}", steps.join(", "))),
        }
    }
}

/// Least time between two changes of the published status. Orca ignores an
/// announcement that comes less than 0.1 s after the previous one from the
/// same application, and keeps ignoring a burst of them, so the last of a
/// burst (often the outcome) would go unspoken.
pub const MIN_STATUS_GAP: std::time::Duration = std::time::Duration::from_millis(150);

/// The status as published to assistive technology: it follows the app's
/// status, but changes at most once per [`MIN_STATUS_GAP`]. A status replaced
/// within the gap is skipped and the newest one is published when the gap
/// ends, so a burst ends in one announcement of its last status.
#[derive(Clone, Debug, Default)]
pub struct StatusPacer {
    shown: String,
    at: Option<std::time::Instant>,
}

impl StatusPacer {
    /// Say the status again even if its text is unchanged: the region is
    /// emptied for one [`MIN_STATUS_GAP`], then shows the status again.
    pub fn repeat(&mut self, now: std::time::Instant) {
        self.shown.clear();
        self.at = Some(now);
    }

    /// The status to publish for `latest`, and when to look again if it
    /// still has to wait.
    pub fn publish(
        &mut self,
        latest: &str,
        now: std::time::Instant,
    ) -> (&str, Option<std::time::Instant>) {
        if latest != self.shown {
            match self.at {
                Some(at) if now.duration_since(at) < MIN_STATUS_GAP => {
                    return (&self.shown, Some(at + MIN_STATUS_GAP));
                }
                _ => {
                    self.shown = latest.to_string();
                    self.at = Some(now);
                }
            }
        }
        (&self.shown, None)
    }
}

pub(crate) fn step_name(argv: &[String]) -> String {
    let base = |s: &str| {
        std::path::Path::new(s)
            .file_name()
            .map_or_else(|| s.to_string(), |n| n.to_string_lossy().into_owned())
    };
    match argv {
        [launcher, np, ranks, program, ..] if base(launcher) == "mpirun" && np == "-np" => {
            format!("{} on {ranks} ranks", base(program))
        }
        [program, ..] => base(program),
        [] => "tool".into(),
    }
}

/// Run `work` reporting every launched tool into `sink`.
pub async fn with_sink<T>(sink: Sink, work: impl std::future::Future<Output = T>) -> T {
    SINK.scope(sink, work).await
}

/// Start a named step that launches no reported tool.
pub(crate) fn begin_step(step: &str) {
    let _ = SINK.try_with(|sink| {
        if let Ok(mut progress) = sink.lock() {
            progress.begin_step(step.to_string());
        }
    });
}

pub(crate) fn begin(argv: &[String]) {
    let _ = SINK.try_with(|sink| {
        if let Ok(mut progress) = sink.lock() {
            progress.begin(argv);
        }
    });
}

pub(crate) fn feed(bytes: &[u8]) {
    if bytes.is_empty() {
        return;
    }
    let _ = SINK.try_with(|sink| {
        if let Ok(mut progress) = sink.lock() {
            progress.feed(bytes);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_time_and_residuals_from_solver_output() {
        let mut p = Progress::default();
        assert_eq!(p.summary(), None);
        p.begin(&["mpirun", "-np", "4", "foamRun", "-parallel"].map(String::from));
        assert_eq!(p.step.as_deref(), Some("foamRun on 4 ranks"));
        // Lines may arrive split across reads.
        p.feed(b"Time = 0.0");
        assert_eq!(p.time, None);
        p.feed(b"25\n\nsmoothSolver:  Solving for Ux, Initial residual = 0.5, Final residual = 1e-6, No Iterations 3\n");
        p.feed(b"GAMG:  Solving for p, Initial residual = 1, Final residual = 0.001, No Iterations 9\n");
        p.feed(b"smoothSolver:  Solving for Ux, Initial residual = 0.25, Final residual = 1e-7, No Iterations 2\n");
        assert_eq!(p.time.as_deref(), Some("0.025"));
        assert_eq!(
            p.residuals,
            [("Ux".into(), "0.25".into()), ("p".into(), "1".into())]
        );
        assert_eq!(
            p.summary().unwrap(),
            "Running foamRun on 4 ranks · Time = 0.025 · initial residuals: Ux 0.25, p 1"
        );
        for i in 0..20 {
            p.feed(format!("line {i}\n").as_bytes());
        }
        assert_eq!(p.tail.len(), TAIL_LINES);
        assert_eq!(p.tail.back().map(String::as_str), Some("line 19"));
        // The next step shows only its own output.
        p.begin(&["reconstructPar".to_string()]);
        assert!(p.tail.is_empty(), "{:?}", p.tail);
        p.feed(b"Reconstructing\n");
        assert_eq!(p.tail, ["Reconstructing"]);
        assert_eq!(p.announcement().unwrap(), "Running reconstructPar…");
        p.begin_step(LOADING_ENVIRONMENT.into());
        assert_eq!(
            p.announcement().unwrap(),
            "Loading the OpenFOAM environment…"
        );
        assert!(p.tail.is_empty());
    }

    /// Waiting steps come back only over the announcer's own status: a
    /// status set meanwhile by something else stays, and the outcome names
    /// the steps instead.
    #[test]
    fn waiting_steps_never_replace_a_status_set_by_something_else() {
        use std::time::Instant;
        let t0 = Instant::now();
        let later = t0 + MIN_ANNOUNCEMENT;
        let mut a = Announcer::default();
        let loading = "Loading the OpenFOAM environment…".to_string();
        assert_eq!(a.step(loading.clone(), t0), Some(loading.clone()));
        assert_eq!(a.step("Running blockMesh…".into(), t0), None);
        let saved = "Document saved";
        assert_eq!(a.next_due_over(saved), None);
        assert_eq!(a.due_over(saved, later), None);
        assert_eq!(a.finish().as_deref(), Some("last step: blockMesh"));
        // Over its own status the waiting step comes back.
        assert_eq!(a.step(loading.clone(), t0), Some(loading.clone()));
        assert_eq!(a.step("Running blockMesh…".into(), t0), None);
        assert_eq!(a.next_due_over(&loading), Some(later));
        assert_eq!(
            a.due_over(&loading, later).as_deref(),
            Some("Running blockMesh…")
        );
    }

    #[test]
    fn each_step_announcement_stays_long_enough_and_waiting_steps_merge() {
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut a = Announcer::default();
        // The first step shows at once.
        let loading = "Loading the OpenFOAM environment…".to_string();
        assert_eq!(a.step(loading.clone(), t0), Some(loading));
        // The next step 0.4 s later waits for the minimum time.
        assert_eq!(a.step("Running blockMesh…".into(), ms(400)), None);
        assert_eq!(a.next_due(), Some(t0 + MIN_ANNOUNCEMENT));
        assert_eq!(a.due(ms(1000)), None);
        assert_eq!(
            a.due(t0 + MIN_ANNOUNCEMENT).as_deref(),
            Some("Running blockMesh…")
        );
        assert_eq!(a.next_due(), None);
        // Two quick steps behind it become one announcement.
        let later = t0 + MIN_ANNOUNCEMENT;
        assert_eq!(
            a.step(
                "Running snappyHexMesh…".into(),
                later + Duration::from_millis(10)
            ),
            None
        );
        assert_eq!(
            a.step(
                "Running checkMesh…".into(),
                later + Duration::from_millis(20)
            ),
            None
        );
        assert_eq!(
            a.due(later + MIN_ANNOUNCEMENT).as_deref(),
            Some("Running snappyHexMesh… then Running checkMesh…")
        );
        // A step after a long one shows at once.
        let much_later = later + MIN_ANNOUNCEMENT * 3;
        assert_eq!(
            a.step("Running foamRun…".into(), much_later).as_deref(),
            Some("Running foamRun…")
        );
        // The end of the operation names what still waits, for its outcome.
        a.step("Running reconstructPar…".into(), much_later);
        assert_eq!(a.finish().as_deref(), Some("last step: reconstructPar"));
        assert_eq!(a.due(much_later + MIN_ANNOUNCEMENT), None);
        assert_eq!(a.next_due(), None);
        assert_eq!(a.finish(), None);
        // A new operation's first step shows at once.
        let first = "Loading the OpenFOAM environment…".to_string();
        assert_eq!(a.step(first.clone(), much_later), Some(first.clone()));
        a.step("Running blockMesh…".into(), much_later);
        a.step("Running snappyHexMesh…".into(), much_later);
        assert_eq!(
            a.finish().as_deref(),
            Some("last steps: blockMesh, snappyHexMesh")
        );
    }

    #[test]
    fn a_burst_of_status_changes_publishes_its_last_one_after_the_gap() {
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut p = StatusPacer::default();
        assert_eq!(
            p.publish("Capturing document…", t0),
            ("Capturing document…", None)
        );
        // Unchanged: nothing to do.
        assert_eq!(
            p.publish("Capturing document…", ms(5)),
            ("Capturing document…", None)
        );
        // Two quick changes wait; the newest is published when the gap ends.
        assert_eq!(
            p.publish("Operation completed", ms(10)),
            ("Capturing document…", Some(t0 + MIN_STATUS_GAP))
        );
        assert_eq!(
            p.publish("Geometry imported", ms(30)).0,
            "Capturing document…"
        );
        assert_eq!(
            p.publish("Geometry imported", t0 + MIN_STATUS_GAP),
            ("Geometry imported", None)
        );
        // A change after a quiet spell is published at once.
        assert_eq!(p.publish("Ready", ms(1000)), ("Ready", None));
    }

    #[test]
    fn step_names() {
        let name =
            |argv: &[&str]| step_name(&argv.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(name(&["blockMesh", "-case", "x"]), "blockMesh");
        assert_eq!(name(&["/usr/bin/snappyHexMesh"]), "snappyHexMesh");
        assert_eq!(name(&[]), "tool");
    }

    #[tokio::test]
    async fn launched_tools_report_into_the_scoped_sink() {
        let sink = Sink::default();
        let argv = ["sh", "-c", "echo 'Time = 0.5'; echo done >&2"].map(String::from);
        with_sink(sink.clone(), crate::cancellation::output(&argv, None))
            .await
            .unwrap();
        let progress = sink.lock().unwrap().clone();
        assert_eq!(progress.step.as_deref(), Some("sh"));
        assert_eq!(progress.time.as_deref(), Some("0.5"));
        assert!(progress.tail.contains(&"done".to_string()));
    }
}

#[cfg(test)]
mod history_tests {
    use super::*;

    #[test]
    fn residuals_are_kept_per_iteration_for_the_plot() {
        let mut p = Progress::default();
        p.feed(b"Time = 1\n\nsmoothSolver:  Solving for Ux, Initial residual = 1, Final residual = 0.01, No Iterations 2\nGAMG:  Solving for p, Initial residual = 0.5, Final residual = 1e-3, No Iterations 4\nGAMG:  Solving for p, Initial residual = 0.4, Final residual = 1e-3, No Iterations 4\n");
        p.feed(b"Time = 2\nsmoothSolver:  Solving for Ux, Initial residual = 0.1, Final residual = 1e-3, No Iterations 2\nsmoothSolver:  Solving for Uy, Initial residual = nan, Final residual = nan, No Iterations 0\n");
        assert_eq!(p.iterations, 2);
        assert_eq!(
            p.history,
            [
                (1, "Ux".to_owned(), 1.0),
                (1, "p".to_owned(), 0.5),
                (2, "Ux".to_owned(), 0.1),
            ],
            "one value per quantity and iteration (the first); not-a-number left out"
        );
        // The latest values (the status line) are unchanged.
        assert_eq!(p.residuals[1], ("p".to_owned(), "0.4".to_owned()));
    }

    #[test]
    fn a_continued_solve_counts_on_from_where_it_starts() {
        // Continue from the results at iteration 100: the next is 101.
        let mut p = Progress::default();
        p.feed(
            b"Time = 101
smoothSolver:  Solving for Ux, Initial residual = 0.1, Final residual = 1e-3, No Iterations 2
Time = 102
smoothSolver:  Solving for Ux, Initial residual = 0.05, Final residual = 1e-3, No Iterations 2
",
        );
        let iterations: Vec<usize> = p.history.iter().map(|h| h.0).collect();
        assert_eq!(iterations, [101, 102]);
        // Times that are not whole numbers (a transient run) are counted.
        let mut t = Progress::default();
        t.feed(
            b"Time = 0.5
Time = 1
Time = 1.5
Time = 2
",
        );
        assert_eq!(t.iterations, 4);
    }

    /// The history stops at its cap: with MAX_HISTORY points already kept,
    /// the next residual is dropped, not appended past the cap.
    #[test]
    fn the_residual_history_stops_at_its_cap() {
        let mut p = Progress {
            history: vec![(0, String::new(), 0.0); MAX_HISTORY],
            ..Default::default()
        };
        p.feed(b"smoothSolver:  Solving for Ux, Initial residual = 0.1, Final residual = 1e-3, No Iterations 2\n");
        assert_eq!(p.history.len(), MAX_HISTORY, "the cap holds");
    }
}
