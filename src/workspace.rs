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
/// Where an operation's tools come from: the OpenFOAM `etc/bashrc` to source
/// first, if any (see [`crate::launch`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Launch {
    pub bashrc: Option<std::path::PathBuf>,
}
impl Launch {
    /// The launch for `command`: OpenFOAM operations (Check, Mesh, Solve,
    /// Parallel, and building an example, which meshes and solves) source
    /// `bashrc`; case creation, geometry conversion and Set up solver do not.
    pub fn for_command(command: &cli::Command, bashrc: Option<std::path::PathBuf>) -> Self {
        let openfoam = matches!(
            command,
            cli::Command::Check
                | cli::Command::Mesh { .. }
                | cli::Command::Solve { .. }
                | cli::Command::Parallel { .. }
                | cli::Command::Example {
                    command: cli::ExampleCommand::Build { .. }
                }
        );
        Self {
            bashrc: bashrc.filter(|_| openfoam),
        }
    }

    /// The launch for `command` run from the command line: the OpenFOAM the
    /// app finds when Preferences names none (an already-loaded OpenFOAM,
    /// else the first common install location, [`crate::launch::select_for_host`]).
    pub fn for_this_process(command: &cli::Command) -> Self {
        let install = crate::launch::select_for_host(None);
        Self::for_command(command, install.bashrc().map(Into::into))
    }

    /// Runs `command`, first loading the OpenFOAM environment this launch
    /// names; every tool it starts gets that environment.
    pub async fn run(self, command: cli::Command) -> anyhow::Result<()> {
        let environment = match &self.bashrc {
            Some(bashrc) => {
                crate::progress::begin_step(crate::progress::LOADING_ENVIRONMENT);
                crate::launch::Environment::from_bashrc(bashrc).await?
            }
            None => crate::launch::Environment::default(),
        };
        crate::launch::with_environment(environment, cli::run(cli::Args { command })).await
    }
}
pub struct Job {
    progress: crate::progress::Sink,
    cancel: watch::Sender<bool>,
    result: Receiver<Result<(), JobFailure>>,
    thread: Option<std::thread::JoinHandle<()>>,
    terminal: Option<Result<(), JobFailure>>,
}
impl Job {
    pub fn start(command: cli::Command) -> std::io::Result<Self> {
        Self::start_with(command, Launch::default())
    }
    /// Run `command`, first loading the OpenFOAM environment `launch` names;
    /// every tool it starts gets that environment and reports its progress.
    pub fn start_with(command: cli::Command, launch: Launch) -> std::io::Result<Self> {
        let progress = crate::progress::Sink::default();
        let sink = progress.clone();
        Self::spawn_with(progress, move |receiver| {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()?;
            runtime.block_on(cancellation::with_receiver(
                receiver,
                crate::progress::with_sink(sink, launch.run(command)),
            ))
        })
    }
    /// GUI tests: an operation that runs, launching nothing, until it is
    /// cancelled, so a test sees it running however long its frames take.
    #[cfg(feature = "gui-tests")]
    pub fn until_cancelled() -> std::io::Result<Self> {
        Self::spawn_with(Default::default(), |mut receiver| {
            tokio::runtime::Builder::new_current_thread()
                .build()?
                .block_on(receiver.wait_for(|cancelled| *cancelled))
                .ok();
            Err(cancellation::Cancelled.into())
        })
    }
    /// What the operation is doing now (display only).
    /// The progress to show, without the residual history (see
    /// [`Job::history_since`]): copying it every frame would grow with the run.
    pub fn progress(&self) -> crate::progress::Progress {
        self.progress
            .lock()
            .map(|p| p.without_history())
            .unwrap_or_default()
    }
    /// The residuals recorded after the first `from`, for the convergence plot.
    pub fn history_since(&self, from: usize) -> Vec<(usize, String, f64)> {
        self.progress
            .lock()
            .ok()
            .and_then(|p| p.history.get(from..).map(<[_]>::to_vec))
            .unwrap_or_default()
    }
    #[cfg(test)]
    fn spawn(
        work: impl FnOnce(watch::Receiver<bool>) -> anyhow::Result<()> + Send + 'static,
    ) -> std::io::Result<Self> {
        Self::spawn_with(Default::default(), work)
    }
    fn spawn_with(
        progress: crate::progress::Sink,
        work: impl FnOnce(watch::Receiver<bool>) -> anyhow::Result<()> + Send + 'static,
    ) -> std::io::Result<Self> {
        let (cancel, receiver) = watch::channel(false);
        let (send, result) = mpsc::sync_channel(1);
        let thread = std::thread::Builder::new()
            .name("case-operation".into())
            .spawn(crate::run_log::inherit(move || {
                let _ = send.send(terminal(work(receiver)));
            }))?;
        Ok(Self {
            progress,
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
        let test_dir = crate::test_dirs::tempdir().unwrap();
        let root = test_dir.path().join(format!("gui-cancel-{mode}"));
        std::fs::create_dir_all(&root).unwrap();
        let source = root.join("source.step");
        std::fs::write(&source, "fixture").unwrap();
        let converter = root.join("converter");
        let pid_file = root.join("pid");
        crate::test_scripts::write(
            &converter,
            format!(
                "#!/bin/sh\necho $$ > \"{}\"\nexec sleep 60\n",
                pid_file.display()
            ),
        );
        let case = root.join("case");
        let mut job = super::Job::start(crate::cli::Command::New {
            domain: None,
            internal_flow: None,
            faces: None,
            initial: None,
            solve_settings: None,
            environment_pressure_pa: None,
            path: case.clone(),
            fluid: None,
            fluid_file: None,
            temperature_k: None,
            fluid_overrides: None,
            material: None,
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
    fn finish(job: &mut super::Job) -> Result<(), super::JobFailure> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        loop {
            if let Some(outcome) = job.poll() {
                return outcome;
            }
            assert!(std::time::Instant::now() < deadline, "job did not finish");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    /// A fake OpenFOAM install whose tools record their argv and the
    /// `WM_PROJECT_DIR` they see; `mpirun` records itself, then runs the rest.
    fn fake_install(root: &std::path::Path) -> (std::path::PathBuf, std::path::PathBuf) {
        let home = root.join("OpenFOAM-14");
        let bin = home.join("platforms/bin");
        std::fs::create_dir_all(&bin).unwrap();
        let log = root.join("tools.log");
        let record =
            "echo \"$(basename \"$0\") $* | $WM_PROJECT_DIR\" >> \"$FLUIDCRAFT_TEST_TOOL_LOG\"\n";
        for (tool, body) in [
            ("blockMesh", ""),
            ("snappyHexMesh", ""),
            ("checkMesh", "echo '    cells:            8'\necho 'Mesh OK.'\n"),
            ("foamRun", "echo 'smoothSolver:  Solving for Ux, Initial residual = 0.5, Final residual = 1e-06, No Iterations 3'\n"),
            ("foamDictionary", ""),
            ("decomposePar", ""),
            ("reconstructPar", ""),
            ("mpirun", "shift 2\nexec \"$@\"\n"),
        ] {
            let path = bin.join(tool);
            crate::test_scripts::write(&path, format!("#!/bin/sh\n{record}{body}"));
        }
        std::fs::create_dir_all(home.join("etc")).unwrap();
        let bashrc = home.join("etc/bashrc");
        std::fs::write(
            &bashrc,
            format!(
                "export WM_PROJECT_DIR=\"{}\"\nexport PATH=\"{}:$PATH\"\nexport FLUIDCRAFT_TEST_TOOL_LOG=\"{}\"\n",
                home.display(),
                bin.display(),
                log.display()
            ),
        )
        .unwrap();
        (bashrc, log)
    }

    #[test]
    fn mesh_and_solve_dispatch_through_the_selected_openfoam() {
        let root = crate::test_dirs::tempdir().unwrap();
        let (bashrc, log) = fake_install(root.path());
        let home = root.path().join("OpenFOAM-14").display().to_string();
        let case = root.path().join("case");
        std::fs::create_dir(&case).unwrap();
        let run = |command: crate::cli::Command| {
            let launch = super::Launch::for_command(&command, Some(bashrc.clone()));
            let mut job = super::Job::start_with(command, launch).unwrap();
            assert_eq!(finish(&mut job), Ok(()));
            let text = std::fs::read_to_string(&log).unwrap_or_default();
            std::fs::remove_file(&log).ok();
            text.lines()
                .map(|l| {
                    let (argv, dir) = l.split_once(" | ").unwrap();
                    assert_eq!(dir, home, "{l}");
                    // Asking OpenFOAM its version, recorded with a solve (#71).
                    if argv == "blockMesh -help" || argv == "blockMesh -version" {
                        return "version".to_string();
                    }
                    argv.split_whitespace().next().unwrap().to_string()
                        + if argv.contains(" -np 2 foamRun") {
                            " -np 2 foamRun"
                        } else {
                            ""
                        }
                })
                .collect::<Vec<_>>()
        };
        let solve = |parallel| crate::cli::Command::Solve {
            path: case.clone(),
            solver: "foamRun".into(),
            backend: crate::of::Backend::Cpu,
            parallel: crate::cli::ParallelSpec::Count(parallel),
        };
        assert_eq!(
            run(crate::cli::Command::Mesh { path: case.clone() }),
            ["blockMesh", "snappyHexMesh", "checkMesh"]
        );
        // This fake blockMesh prints no version: both ways of asking are
        // tried, then the solve goes on with the OpenFOAM left unknown.
        assert_eq!(run(solve(1)), ["version", "version", "foamRun"]);
        std::fs::remove_file(case.join("fluidcraft-run.json")).unwrap();
        assert_eq!(
            run(solve(2)),
            [
                "version",
                "version",
                "foamDictionary",
                "decomposePar",
                "mpirun -np 2 foamRun",
                "foamRun",
                "reconstructPar"
            ]
        );
        // Case creation and geometry conversion never source OpenFOAM.
        let new = crate::cli::Command::Geometry {
            command: crate::cli::GeometryCommand::Convert {
                input: "a.step".into(),
                out: "a.stl".into(),
                scale: 1.0,
                solidcraft: None,
            },
        };
        assert_eq!(super::Launch::for_command(&new, Some(bashrc)).bashrc, None);
    }

    /// #251: a mesh and a parallel solve leave every command in the log, in
    /// order, with its arguments, ranks, output, exit status and duration;
    /// so does a tool that fails.
    #[test]
    fn the_log_shows_every_command_of_a_mesh_and_a_solve() {
        let root = crate::test_dirs::tempdir().unwrap();
        let (bashrc, _) = fake_install(root.path());
        let case = root.path().join("my case");
        std::fs::create_dir(&case).unwrap();
        let log = crate::run_log::Log::default();
        log.set_case(Some(&case));
        let run = |command: crate::cli::Command| {
            let from = log.read(|lines, _| lines.len());
            let launch = super::Launch::for_command(&command, Some(bashrc.clone()));
            let mut job = crate::run_log::scope_sync(&log, || {
                super::Job::start_with(command, launch).unwrap()
            });
            let outcome = finish(&mut job);
            let lines: Vec<String> = log.read(|lines, _| {
                let new = lines.iter().skip(from);
                new.map(|l| l.split_once(" [").unwrap().1.to_owned())
                    .collect()
            });
            (outcome, lines)
        };
        let commands = |lines: &[String]| -> Vec<String> {
            // As a shell takes it: the test folder's name has a quote.
            let case = case.display().to_string().replace('\'', r"'\''");
            (lines.iter())
                .filter_map(|l| l.split_once("] $ "))
                .map(|(tool, line)| format!("{tool}: {}", line.replace(&case, "CASE")))
                .filter(|l| !l.starts_with("env: "))
                .collect()
        };
        let mesh = || crate::cli::Command::Mesh { path: case.clone() };
        let (outcome, lines) = run(mesh());
        assert_eq!(outcome, Ok(()));
        assert_eq!(
            commands(&lines),
            [
                "blockMesh: blockMesh -case 'CASE'",
                "snappyHexMesh: snappyHexMesh -case 'CASE' -overwrite",
                "checkMesh: checkMesh -case 'CASE' -latestTime",
            ]
        );
        let at = |text: &str| {
            (lines.iter())
                .position(|l| l.starts_with(text))
                .unwrap_or_else(|| panic!("{text}: {lines:?}"))
        };
        assert!(at("checkMesh] Mesh OK.") < at("checkMesh] Ended: exit status 0, after "));
        assert!(at("blockMesh] Ended: exit status 0") < at("snappyHexMesh] $"));

        let (outcome, lines) = run(crate::cli::Command::Solve {
            path: case.clone(),
            solver: "foamRun".into(),
            backend: crate::of::Backend::Cpu,
            parallel: crate::cli::ParallelSpec::Count(2),
        });
        assert_eq!(outcome, Ok(()));
        assert_eq!(
            commands(&lines),
            [
                // The solve first asks OpenFOAM its version (#71): the same
                // probe as About and Check OpenFOAM tools, in the log.
                "blockMesh: blockMesh -help",
                "foamVersion: foamVersion",
                "blockMesh: blockMesh -version",
                "which: which blockMesh",
                "foamDictionary: foamDictionary -case 'CASE' system/decomposeParDict -entry numberOfSubdomains -set 2",
                "decomposePar: decomposePar -case 'CASE'",
                "foamRun: mpirun -np 2 foamRun -case 'CASE' -parallel",
                // Every saved time is reconstructed, not only the latest
                // (#291): the case root must hold the same history a serial
                // solve writes.
                "reconstructPar: reconstructPar -case 'CASE'",
            ]
        );
        for line in ["foamRun] on 2 ranks", "app] Case lock released"] {
            assert!(lines.iter().any(|l| l == line), "{line}: {lines:?}");
        }

        // A failing tool: all it printed, on both streams.
        let tool = root.path().join("OpenFOAM-14/platforms/bin/snappyHexMesh");
        crate::test_scripts::write(
            &tool,
            "#!/bin/sh\nseq 1 300\necho 'FOAM FATAL ERROR' >&2\nexit 1\n",
        );
        let (outcome, lines) = run(mesh());
        assert!(outcome.is_err());
        for number in 1..=300 {
            assert!(lines.contains(&format!("snappyHexMesh] {number}")));
        }
        assert!(lines.contains(&"snappyHexMesh] FOAM FATAL ERROR".to_owned()));
        assert!(lines
            .iter()
            .any(|l| l.starts_with("snappyHexMesh] Ended: exit status 1, after ")));

        let saved = std::fs::read_to_string(case.join(crate::run_log::LOG_FILE)).unwrap();
        log.read(|lines, _| assert!(saved.lines().eq(lines.iter())));
    }

    #[test]
    fn building_an_example_sources_openfoam_and_setting_up_the_solver_does_not() {
        let bashrc = std::path::PathBuf::from("/opt/openfoam14/etc/bashrc");
        let build = crate::cli::Command::Example {
            command: crate::cli::ExampleCommand::Build {
                dir: "examples/pipe".into(),
                out: "out".into(),
                ranks: Some(1),
                solidcraft: None,
                no_check: false,
                keep_work: false,
            },
        };
        assert_eq!(
            super::Launch::for_command(&build, Some(bashrc.clone())).bashrc,
            Some(bashrc.clone())
        );
        let setup = crate::cli::Command::SetupSolver {
            admin: None,
            status: false,
            bashrc: None,
        };
        assert_eq!(
            super::Launch::for_command(&setup, Some(bashrc)).bashrc,
            None
        );
    }

    /// The command line runs an operation as the app does (`main.rs`): in
    /// the OpenFOAM the launch names, without a job or a progress sink.
    #[tokio::test]
    async fn the_command_line_meshes_in_the_selected_openfoam() {
        let root = crate::test_dirs::tempdir().unwrap();
        let (bashrc, log) = fake_install(root.path());
        let case = root.path().join("case");
        std::fs::create_dir(&case).unwrap();
        let mesh = crate::cli::Command::Mesh { path: case };
        super::Launch::for_command(&mesh, Some(bashrc))
            .run(mesh)
            .await
            .unwrap();
        let tools: Vec<String> = std::fs::read_to_string(&log)
            .unwrap()
            .lines()
            .map(|l| l.split_whitespace().next().unwrap().to_string())
            .collect();
        assert_eq!(tools, ["blockMesh", "snappyHexMesh", "checkMesh"]);
    }

    /// The environment the bashrc produces (here a multi-line variable with a
    /// fake secret, as bash functions and `module` exports are) never reaches
    /// the operation's progress.
    #[test]
    fn the_loaded_environment_never_reaches_progress() {
        const SECRET: &str = "fake-secret-0d1e";
        let root = crate::test_dirs::tempdir().unwrap();
        let bin = root.path().join("OpenFOAM-14/platforms/bin");
        std::fs::create_dir_all(&bin).unwrap();
        let tool = bin.join("blockMesh");
        crate::test_scripts::write(&tool, "#!/bin/sh\necho 'foamVersion : 14'\n");
        let etc = root.path().join("OpenFOAM-14/etc");
        std::fs::create_dir_all(&etc).unwrap();
        let bashrc = etc.join("bashrc");
        std::fs::write(
            &bashrc,
            format!(
                "export WM_PROJECT_DIR=\"{}\"\nexport PATH=\"{}:$PATH\"\nexport FLUIDCRAFT_TEST_TOKEN='line one\n{SECRET}\nline three'\n",
                root.path().join("OpenFOAM-14").display(),
                bin.display()
            ),
        )
        .unwrap();
        let mut job = super::Job::start_with(
            crate::cli::Command::Check,
            super::Launch {
                bashrc: Some(bashrc),
            },
        )
        .unwrap();
        let mut seen = Vec::new();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        let outcome = loop {
            let progress = job.progress();
            seen.extend(progress.tail.iter().cloned());
            seen.extend(progress.summary());
            if let Some(outcome) = job.poll() {
                break outcome;
            }
            assert!(std::time::Instant::now() < deadline, "job did not finish");
            std::thread::sleep(std::time::Duration::from_millis(1));
        };
        assert_eq!(outcome, Ok(()));
        let progress = job.progress();
        seen.extend(progress.tail.iter().cloned());
        seen.extend(progress.summary());
        assert!(
            !seen
                .iter()
                .any(|line| line.contains(SECRET) || line.contains("WM_PROJECT_DIR")),
            "{seen:?}"
        );
        assert_eq!(progress.steps_started, 2, "loading, then blockMesh");
    }
    #[test]
    fn jobs_run_tools_from_the_selected_openfoam_environment() {
        let root = crate::test_dirs::tempdir().unwrap();
        let bin = root.path().join("OpenFOAM-14/platforms/bin");
        std::fs::create_dir_all(&bin).unwrap();
        let tool = bin.join("blockMesh");
        crate::test_scripts::write(&tool,
            "#!/bin/sh\necho \"foamVersion : 14\"\necho \"accelerator=$OMPI_MCA_accelerator\" >&2\n",
        );
        let etc = root.path().join("OpenFOAM-14/etc");
        std::fs::create_dir_all(&etc).unwrap();
        let bashrc = etc.join("bashrc");
        std::fs::write(
            &bashrc,
            format!(
                "export WM_PROJECT_DIR=\"{}\"\nexport PATH=\"{}:$PATH\"\n",
                root.path().join("OpenFOAM-14").display(),
                bin.display()
            ),
        )
        .unwrap();
        let mut job = super::Job::start_with(
            crate::cli::Command::Check,
            super::Launch {
                bashrc: Some(bashrc),
            },
        )
        .unwrap();
        assert_eq!(finish(&mut job), Ok(()));
        let progress = job.progress();
        assert_eq!(progress.step.as_deref(), Some("blockMesh"));
        assert!(progress.steps_started >= 2, "loading, then blockMesh");
        if std::env::var_os(crate::launch::ACCELERATOR_VAR).is_none() {
            assert!(progress.tail.contains(&"accelerator=null".to_string()));
        }
        // A missing environment file fails the operation and names the file.
        let mut job = super::Job::start_with(
            crate::cli::Command::Check,
            super::Launch {
                bashrc: Some(root.path().join("absent/etc/bashrc")),
            },
        )
        .unwrap();
        let error = finish(&mut job).unwrap_err().to_string();
        assert!(error.contains("Preferences → OpenFOAM"), "{error}");
    }
}
