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
    partial: String,
}

impl Progress {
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
        }
        // "smoothSolver:  Solving for Ux, Initial residual = 0.01, Final residual = …"
        if let Some((_, rest)) = trimmed.split_once("Solving for ") {
            if let Some((field, rest)) = rest.split_once(',') {
                if let Some(value) = rest
                    .split_once("Initial residual = ")
                    .and_then(|(_, v)| v.split(',').next())
                {
                    let (field, value) = (field.trim().to_string(), value.trim().to_string());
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

fn step_name(argv: &[String]) -> String {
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
