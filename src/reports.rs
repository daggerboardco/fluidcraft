//! Persist execution outcomes separately from read-only inspection.
use crate::of::{self, RunResult};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

const REPORT: &str = "fluidcraft-run.json";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedRun {
    version: u32,
    state: String,
    ranks: usize,
    result: Option<RunResult>,
}

pub fn validate_threshold(value: f64) -> Result<()> {
    anyhow::ensure!(
        value.is_finite() && value >= 0.0,
        "threshold must be finite and nonnegative"
    );
    Ok(())
}

fn validate_result(run: &RunResult) -> Result<()> {
    anyhow::ensure!(
        !run.residuals.is_empty(),
        "no parsed residuals in saved output"
    );
    for r in &run.residuals {
        anyhow::ensure!(!r.field.is_empty(), "empty residual field");
        for value in [r.initial_residual, r.final_residual] {
            anyhow::ensure!(
                value.is_some_and(|v| v.is_finite() && v >= 0.0),
                "missing, negative or nonfinite residual"
            );
        }
    }
    Ok(())
}

pub struct RunLock(std::path::PathBuf, bool);
impl RunLock {
    pub fn acquire(case: &Path) -> Result<Self> {
        let lock_path = case.join(".fluidcraft-run.lock");
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock_path)
            .context(
                "case is locked or unavailable; inspect interrupted work before removing its lock",
            )?;
        Ok(Self(lock_path, true))
    }
    pub fn retain_on_uncertain_cleanup<T>(&mut self, result: &Result<T>) {
        if result.as_ref().err().is_some_and(|e| {
            e.downcast_ref::<crate::cancellation::CleanupIncomplete>()
                .is_some()
        }) {
            self.1 = false;
        }
    }
}
impl Drop for RunLock {
    fn drop(&mut self) {
        if self.1 {
            let _ = std::fs::remove_file(&self.0);
        }
    }
}

fn save(case: &Path, value: &SavedRun) -> Result<()> {
    use std::io::Write;
    let bytes = serde_json::to_vec_pretty(value)?;
    let temp = case.join(".fluidcraft-run.tmp");
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .context("cannot create temporary report; inspect stale temporary file")?;
    let result = (|| -> Result<()> {
        file.write_all(&bytes)?;
        file.sync_all()?;
        std::fs::rename(&temp, case.join(REPORT))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(temp);
    }
    result.context("cannot publish run report")
}

pub async fn execute(case: &Path, solver: &str, ranks: usize) -> Result<RunResult> {
    crate::cancellation::check()?;
    anyhow::ensure!(ranks > 0, "rank count must be positive");
    let lock_path = case.join(".fluidcraft-run.lock");
    let _file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock_path)
        .context(
            "case is locked or unavailable; inspect any interrupted run before removing its lock",
        )?;
    let mut lock = RunLock(lock_path, true);
    // A completed report must survive a rejected/no-op continuation. Keep this
    // read under the case lock and before invalidation or any solver mutation.
    if std::fs::read(case.join(REPORT))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<SavedRun>(&bytes).ok())
        .is_some_and(|saved| saved.version == 1 && saved.state == "completed")
        && case.join("system/controlDict").is_file()
    {
        let preflight = of::ensure_time_remaining(case).await;
        lock.retain_on_uncertain_cleanup(&preflight);
        preflight?;
    }
    // Invalidate the previous success before attempting any external tool.
    save(
        case,
        &SavedRun {
            version: 1,
            state: "running".into(),
            ranks,
            result: None,
        },
    )?;
    let result = if ranks == 1 {
        of::run_solver(case, solver).await
    } else {
        of::solve_parallel(case, solver, ranks).await
    };
    let result = result.and_then(|run| {
        crate::cancellation::check()?;
        validate_result(&run)?;
        Ok(run)
    });
    lock.1 = !result.as_ref().err().is_some_and(|e| {
        e.downcast_ref::<crate::cancellation::CleanupIncomplete>()
            .is_some()
    });
    match result {
        Ok(run) => {
            let saved = SavedRun {
                version: 1,
                state: "completed".into(),
                ranks,
                result: Some(run),
            };
            save(case, &saved)?;
            Ok(saved.result.unwrap())
        }
        Err(error) => {
            save(
                case,
                &SavedRun {
                    version: 1,
                    state: "failed".into(),
                    ranks,
                    result: None,
                },
            )?;
            Err(error)
        }
    }
}

pub fn inspect(case: &Path, log: Option<&Path>) -> Result<RunResult> {
    anyhow::ensure!(
        !case.join(".fluidcraft-run.lock").exists(),
        "case has an active or interrupted run lock"
    );
    let run = if let Some(log) = log {
        let text = std::fs::read_to_string(log).context("cannot read selected solver log")?;
        anyhow::ensure!(
            text.lines().rfind(|line| !line.trim().is_empty()).is_some_and(|line| line.trim() == "End")
                && text.lines().filter(|line| line.trim() == "End").count() == 1,
            "log must contain one completed run ending with End; appended or incomplete logs are ambiguous"
        );
        anyhow::ensure!(
            !text.contains("FOAM FATAL") && !text.contains("Floating point exception"),
            "log contains a solver failure"
        );
        anyhow::ensure!(
            !text
                .split(|c: char| !c.is_alphanumeric() && c != '-')
                .any(|v| matches!(
                    v.to_ascii_lowercase().as_str(),
                    "nan" | "-nan" | "inf" | "-inf" | "infinity" | "-infinity"
                )),
            "log contains nonfinite values"
        );
        of::validate_residual_records(&text)?;
        // Logs do not certify process exit status or reconstruction success.
        println!("External log: exit status and reconstruction are unverified.");
        RunResult {
            residuals: of::parse_residuals(&text),
        }
    } else {
        let bytes = std::fs::read(case.join(REPORT))
            .context("no readable saved run report; solve explicitly or select --log")?;
        let saved: SavedRun = serde_json::from_slice(&bytes).context("invalid saved run report")?;
        anyhow::ensure!(
            saved.version == 1 && saved.ranks > 0,
            "unsupported or invalid run report"
        );
        anyhow::ensure!(saved.state == "completed", "saved run is not completed");
        saved.result.context("saved report contains no result")?
    };
    validate_result(&run)?;
    anyhow::ensure!(
        !case.join(".fluidcraft-run.lock").exists(),
        "run started during inspection; retry after completion"
    );
    Ok(run)
}
