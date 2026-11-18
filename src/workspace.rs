//! GUI-independent, single-job application host. Uses the same CLI command dispatcher.
use crate::{cancellation, cli};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use tokio::sync::watch;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum JobFailure {
    #[error("operation cancelled; owned process cleanup completed")]
    Cancelled,
    #[error("process cleanup incomplete: {0}")]
    CleanupIncomplete(String),
    #[error("{0}")]
    Operation(String),
    #[error("operation worker panicked; cleanup could not be confirmed")]
    Panicked,
    #[error("operation worker disconnected; cleanup could not be confirmed")]
    Disconnected,
}
impl JobFailure {
    pub fn cleanup_uncertain(&self) -> bool {
        matches!(
            self,
            Self::CleanupIncomplete(_) | Self::Panicked | Self::Disconnected
        )
    }
}
fn terminal(result: anyhow::Result<()>) -> Result<(), JobFailure> {
    result.map_err(|error| {
        if error
            .downcast_ref::<cancellation::CleanupIncomplete>()
            .is_some()
        {
            JobFailure::CleanupIncomplete(format!("{error:#}"))
        } else if error.downcast_ref::<cancellation::Cancelled>().is_some() {
            JobFailure::Cancelled
        } else {
            JobFailure::Operation(format!("{error:#}"))
        }
    })
}
pub struct Job {
    cancel: watch::Sender<bool>,
    result: Receiver<Result<(), JobFailure>>,
    thread: Option<std::thread::JoinHandle<()>>,
    terminal: Option<Result<(), JobFailure>>,
}
impl Job {
    pub fn start(command: cli::Command) -> std::io::Result<Self> {
        Self::spawn(move |receiver| {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()?;
            runtime.block_on(cancellation::with_receiver(
                receiver,
                cli::run(cli::Args { command }),
            ))
        })
    }
    fn spawn(
        work: impl FnOnce(watch::Receiver<bool>) -> anyhow::Result<()> + Send + 'static,
    ) -> std::io::Result<Self> {
        let (cancel, receiver) = watch::channel(false);
        let (send, result) = mpsc::sync_channel(1);
        let thread = std::thread::Builder::new()
            .name("case-operation".into())
            .spawn(move || {
                let _ = send.send(terminal(work(receiver)));
            })?;
        Ok(Self {
            cancel,
            result,
            thread: Some(thread),
            terminal: None,
        })
    }
    fn finish(&mut self, mut outcome: Result<(), JobFailure>) -> Result<(), JobFailure> {
        if let Some(thread) = self.thread.take() {
            if thread.join().is_err() {
                outcome = Err(JobFailure::Panicked);
            }
        }
        self.terminal = Some(outcome.clone());
        outcome
    }
    /// Wait for cleanup and retain its typed outcome, even after polling consumed it.
    /// Normal cancellation is returned distinctly from incomplete cleanup.
    pub fn shutdown_and_join(&mut self) -> Result<(), JobFailure> {
        self.cancel();
        if let Some(outcome) = &self.terminal {
            return outcome.clone();
        }
        let outcome = self.result.recv().unwrap_or(Err(JobFailure::Disconnected));
        self.finish(outcome)
    }
    pub fn cancel(&self) {
        let _ = self.cancel.send(true);
    }
    pub fn poll(&mut self) -> Option<Result<(), JobFailure>> {
        if self.terminal.is_some() {
            return None;
        }
        let outcome = match self.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(JobFailure::Disconnected),
        };
        Some(self.finish(outcome))
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        if let Err(error) = self.shutdown_and_join() {
            if error.cleanup_uncertain() {
                eprintln!(
                    "{error}; preserve the case lock and inspect owned processes before recovery"
                );
            }
        }
    }
}
#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn cancellation_is_sticky_and_scoped() {
        let (send, receive) = tokio::sync::watch::channel(false);
        send.send(true).unwrap();
        let result =
            crate::cancellation::with_receiver(receive, async { crate::cancellation::check() })
                .await;
        assert!(result.is_err());
        assert!(crate::cancellation::check().is_ok());
    }
    #[test]
    fn creation_cancel_joins_owned_converter_and_preserves_partial_case() {
        converter_cleanup("poll");
    }
    #[test]
    fn active_shutdown_joins_owned_converter() {
        converter_cleanup("shutdown");
    }
    #[test]
    fn drop_joins_owned_converter() {
        converter_cleanup("drop");
    }
    fn converter_cleanup(mode: &str) {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("gui-cancel-{}-{mode}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let source = root.join("source.step");
        std::fs::write(&source, "fixture").unwrap();
        let converter = root.join("converter");
        let pid_file = root.join("pid");
        std::fs::write(
            &converter,
            format!(
                "#!/bin/sh\necho $$ > '{}'\nexec sleep 60\n",
                pid_file.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&converter, std::fs::Permissions::from_mode(0o700)).unwrap();
        let case = root.join("case");
        let mut job = super::Job::start(crate::cli::Command::New {
            domain: None,
            internal_flow: None,
            path: case.clone(),
            fluid: None,
            fluid_file: None,
            temperature_k: None,
            fluid_overrides: None,
            overwrite: false,
            geometry: Some(source),
            scale: 1.0,
            layers: false,
            solidcraft: Some(converter),
        })
        .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !pid_file.exists() {
            assert!(
                std::time::Instant::now() < deadline,
                "converter failed to start"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let pid = std::fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .to_string();
        if mode == "drop" {
            drop(job);
        } else if mode == "shutdown" {
            assert_eq!(job.shutdown_and_join(), Err(super::JobFailure::Cancelled));
        } else {
            job.cancel();
            let outcome = loop {
                if let Some(result) = job.poll() {
                    break result;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "cancel did not finish"
                );
                std::thread::sleep(std::time::Duration::from_millis(10));
            };
            assert!(outcome.is_err());
            assert_eq!(job.shutdown_and_join(), Err(super::JobFailure::Cancelled));
        }
        assert!(!std::path::Path::new("/proc").join(pid).exists());
        assert!(!case.join(".fluidcraft-run.lock").exists());
        assert!(!case.join("system/controlDict").exists());
        assert!(
            case.exists(),
            "partial case is retained, never silently removed"
        );
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn cleanup_failure_survives_poll_and_repeated_shutdown() {
        for poll_first in [false, true] {
            let (ready, wait) = std::sync::mpsc::sync_channel(0);
            let mut job = super::Job::spawn(move |_| {
                wait.recv().unwrap();
                Err(
                    anyhow::Error::new(crate::cancellation::CleanupIncomplete("fixture".into()))
                        .context("converter"),
                )
            })
            .unwrap();
            ready.send(()).unwrap();
            let first = if poll_first {
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
                loop {
                    if let Some(outcome) = job.poll() {
                        break outcome;
                    }
                    assert!(std::time::Instant::now() < deadline);
                    std::thread::yield_now();
                }
            } else {
                job.shutdown_and_join()
            };
            assert!(matches!(
                &first,
                Err(super::JobFailure::CleanupIncomplete(_))
            ));
            assert_eq!(job.shutdown_and_join(), first);
            assert_eq!(job.shutdown_and_join(), first);
            assert!(job.poll().is_none());
        }
        assert!(
            matches!(
                super::terminal(Err(anyhow::anyhow!("execution cancelled"))),
                Err(super::JobFailure::Operation(_))
            ),
            "classification must not use strings"
        );
    }
}
