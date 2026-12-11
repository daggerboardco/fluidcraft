//! The environment Fluidcraft launches external tools in.
//!
//! OpenFOAM's tools only run after its `etc/bashrc` has been sourced. A user
//! who installed OpenFOAM but does not source it in their shell (or who starts
//! Fluidcraft from a desktop launcher) can name that file in Preferences →
//! OpenFOAM, or let Fluidcraft find it in a common install location. The job
//! host then sources it once per operation, in a separate `bash`, and gives
//! the variables it sets to every tool the operation runs. Fluidcraft's own
//! environment is never changed.
//!
//! Host-compatibility default: on hosts where Open MPI initialises both the
//! CUDA and the ROCm accelerator components, `mpirun` can fail before the
//! solver starts. Child processes therefore get `OMPI_MCA_accelerator=null`
//! (CPU buffers only; the CPU solvers do not use accelerator memory) unless the
//! user's environment or the sourced OpenFOAM environment already sets it.
//!
//! System workaround: on Ubuntu 26.04, the newest LTS today, OpenFOAM hangs
//! while it starts unless `HWLOC_COMPONENTS=-gl` is set (docs/adr/0018). On
//! that system the variable is set before the OpenFOAM environment loads,
//! and on every tool, unless the user's environment sets it.
use anyhow::{Context, Result};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Open MPI's accelerator framework selection.
pub const ACCELERATOR_VAR: &str = "OMPI_MCA_accelerator";
/// The value set when nobody has chosen one.
pub const ACCELERATOR_DEFAULT: &str = "null";
/// Set by every OpenFOAM `etc/bashrc`; its presence means OpenFOAM is sourced.
pub const PROJECT_DIR_VAR: &str = "WM_PROJECT_DIR";
/// hwloc's component selection, and the value that turns off its OpenGL
/// component (the newest Ubuntu LTS's start-up hang).
pub const HWLOC_VAR: &str = "HWLOC_COMPONENTS";
pub const HWLOC_WITHOUT_GL: &str = "-gl";

/// Variables this system needs before OpenFOAM loads, read once
/// ([`crate::solver_setup::Distro::environment_defaults`]).
pub fn host_defaults() -> &'static [(&'static str, &'static str)] {
    static DEFAULTS: std::sync::OnceLock<&'static [(&'static str, &'static str)]> =
        std::sync::OnceLock::new();
    DEFAULTS.get_or_init(|| crate::solver_setup::Distro::host().environment_defaults())
}

tokio::task_local! { static ENVIRONMENT: Arc<Environment>; }

/// Variables to set on every child process of one operation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Environment {
    vars: Vec<(OsString, OsString)>,
}

impl Environment {
    /// The variables `bashrc` sets or changes, found by sourcing it in a
    /// separate non-interactive `bash`. Fails unless `bashrc` is an absolute
    /// path to a file that sources without error and sets `WM_PROJECT_DIR`.
    ///
    /// The child's output is the environment itself (secrets included), so it
    /// runs unreported and without the operation defaults: a bashrc that
    /// chooses `OMPI_MCA_accelerator` conditionally sees the user's own value.
    pub async fn from_bashrc(bashrc: &Path) -> Result<Self> {
        Self::from_bashrc_with(bashrc, host_defaults()).await
    }

    /// [`from_bashrc`](Self::from_bashrc) with `defaults` set before the
    /// bashrc loads, each unless the user's environment sets it.
    pub async fn from_bashrc_with(bashrc: &Path, defaults: &[(&str, &str)]) -> Result<Self> {
        anyhow::ensure!(
            bashrc.is_absolute(),
            "OpenFOAM environment file must be an absolute path: {} (Preferences → OpenFOAM)",
            bashrc.display()
        );
        anyhow::ensure!(
            bashrc.is_file(),
            "OpenFOAM environment file not found: {} (Preferences → OpenFOAM)",
            bashrc.display()
        );
        let argv = loader_argv(bashrc, &unset_defaults(defaults));
        let output = crate::cancellation::output_unreported(&argv, None)
            .await
            .context("cannot run bash to load the OpenFOAM environment")?;
        let errors = stderr_tail(&output.stderr);
        anyhow::ensure!(
            output.status.success(),
            "loading the OpenFOAM environment from {} failed ({}){errors}",
            bashrc.display(),
            output.status
        );
        let current: Vec<(OsString, OsString)> = std::env::vars_os().collect();
        let env = Self::from_dump(&output.stdout, &current);
        anyhow::ensure!(
            env.get(PROJECT_DIR_VAR).is_some(),
            "{} is not an OpenFOAM etc/bashrc: it did not set {PROJECT_DIR_VAR}{errors}",
            bashrc.display()
        );
        Ok(env)
    }

    /// The entries of an `env -0` dump that differ from `current`, without
    /// the shell's own bookkeeping variables.
    pub fn from_dump(dump: &[u8], current: &[(OsString, OsString)]) -> Self {
        use std::os::unix::ffi::OsStrExt;
        let vars = dump
            .split(|b| *b == 0)
            .filter_map(|entry| {
                let at = entry.iter().position(|b| *b == b'=')?;
                let (name, value) = (&entry[..at], &entry[at + 1..]);
                (!name.is_empty()).then(|| {
                    (
                        OsStr::from_bytes(name).to_os_string(),
                        OsStr::from_bytes(value).to_os_string(),
                    )
                })
            })
            .filter(|(name, _)| !matches!(name.to_str(), Some("_" | "SHLVL" | "PWD" | "OLDPWD")))
            .filter(|(name, value)| !current.iter().any(|(n, v)| n == name && v == value))
            .collect();
        Self { vars }
    }

    pub fn get(&self, name: &str) -> Option<&OsStr> {
        self.vars
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_os_str())
    }

    /// Set these variables, then the accelerator default and this system's
    /// defaults, on `command`.
    pub fn apply(&self, command: &mut std::process::Command) {
        self.apply_with(command, host_defaults());
    }

    /// [`apply`](Self::apply) with `defaults` for this system's.
    pub fn apply_with(&self, command: &mut std::process::Command, defaults: &[(&str, &str)]) {
        command.envs(self.vars.iter().map(|(n, v)| (n, v)));
        for (name, value) in unset_defaults(defaults) {
            if self.get(name).is_none() {
                command.env(name, value);
            }
        }
        if let Some(value) = accelerator_default(
            std::env::var_os(ACCELERATOR_VAR).as_deref(),
            self.get(ACCELERATOR_VAR),
        ) {
            command.env(ACCELERATOR_VAR, value);
        }
    }
}

/// `bash` sourcing `bashrc`: `$0` is the file, so OpenFOAM's bashrc finds its
/// own install from BASH_SOURCE. Its stdout is discarded and its stderr kept
/// for the error; `env -0` reports the result. BASH_ENV would run another file
/// first, so it is cleared.
/// `defaults` (NAME=VALUE) are set for the bashrc and so reach the dump.
fn loader_argv(bashrc: &Path, defaults: &[(&str, &str)]) -> Vec<String> {
    let start = ["env", "-u", "BASH_ENV"].map(String::from);
    let set = defaults
        .iter()
        .map(|(name, value)| format!("{name}={value}"));
    let shell = [
        "bash",
        "--noprofile",
        "--norc",
        "-c",
        ". \"$0\" >/dev/null </dev/null || exit $?; exec env -0",
    ]
    .map(String::from);
    start
        .into_iter()
        .chain(set)
        .chain(shell)
        .chain([bashrc.to_string_lossy().into_owned()])
        .collect()
}

/// The `defaults` the user's own environment doesn't set.
fn unset_defaults<'a>(defaults: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    defaults
        .iter()
        .copied()
        .filter(|(name, _)| std::env::var_os(name).is_none())
        .collect()
}

/// The last lines the bashrc wrote to stderr, as ": …" for an error message.
fn stderr_tail(stderr: &[u8]) -> String {
    const LINES: usize = 5;
    let text = String::from_utf8_lossy(stderr);
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() {
        return String::new();
    }
    let tail = lines[lines.len().saturating_sub(LINES)..].join(" / ");
    let tail: String = tail.chars().take(600).collect();
    format!(": {tail}")
}

/// `OMPI_MCA_accelerator` to set on a child: the default only when neither
/// the user's environment nor the sourced OpenFOAM environment chose one.
pub fn accelerator_default(
    inherited: Option<&OsStr>,
    configured: Option<&OsStr>,
) -> Option<&'static str> {
    (inherited.is_none() && configured.is_none()).then_some(ACCELERATOR_DEFAULT)
}

/// Run `work` with `environment` applied to every child process it starts.
pub async fn with_environment<T>(
    environment: Environment,
    work: impl std::future::Future<Output = T>,
) -> T {
    ENVIRONMENT.scope(Arc::new(environment), work).await
}

/// A variable as the operation's child processes see it: the loaded
/// OpenFOAM environment's value, else the app's own.
pub fn current_var(name: &str) -> Option<std::ffi::OsString> {
    ENVIRONMENT
        .try_with(|environment| environment.get(name).map(ToOwned::to_owned))
        .ok()
        .flatten()
        .or_else(|| std::env::var_os(name))
}

/// Prepare a child process: the operation's environment, if any, and the
/// accelerator default. Called for every tool Fluidcraft launches.
pub(crate) fn prepare(command: &mut std::process::Command) {
    match ENVIRONMENT.try_with(Arc::clone) {
        Ok(environment) => environment.apply(command),
        Err(_) => Environment::default().apply(command),
    }
}

/// Which OpenFOAM the app's operations use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Install {
    /// Source this `etc/bashrc`, named in Preferences.
    Preferred(PathBuf),
    /// OpenFOAM is already sourced in the app's own environment.
    Inherited,
    /// Source this `etc/bashrc`, found in a common install location.
    Detected(PathBuf),
    /// Nothing found: tools run only if they are on `PATH`.
    None,
}

impl Install {
    /// The file to source for an operation, if any.
    pub fn bashrc(&self) -> Option<&Path> {
        match self {
            Self::Preferred(path) | Self::Detected(path) => Some(path),
            Self::Inherited | Self::None => None,
        }
    }
    /// One line for Preferences and the Solve stage.
    pub fn describe(&self) -> String {
        match self {
            Self::Preferred(path) => format!("Using {} (from Preferences)", path.display()),
            Self::Inherited => {
                "Using the OpenFOAM already loaded in Fluidcraft's environment".into()
            }
            Self::Detected(path) => format!("Using {} (found automatically)", path.display()),
            Self::None => {
                "No OpenFOAM found. Name its etc/bashrc in Preferences → OpenFOAM.".into()
            }
        }
    }
}

/// The OpenFOAM to use: the Preferences file first (even if it is missing, so
/// the error names it), then an already-sourced environment, then the first
/// detected install.
pub fn select(preferred: Option<&Path>, inherited: bool, detected: &[PathBuf]) -> Install {
    match preferred.filter(|p| !p.as_os_str().is_empty()) {
        Some(path) => Install::Preferred(path.to_path_buf()),
        None if inherited => Install::Inherited,
        None => detected
            .first()
            .map_or(Install::None, |path| Install::Detected(path.clone())),
    }
}

/// [`select`] for this process: its environment and the common locations.
pub fn select_for_host(preferred: Option<&Path>) -> Install {
    let inherited = std::env::var_os(PROJECT_DIR_VAR).is_some();
    let detected = if preferred.is_some_and(|p| !p.as_os_str().is_empty()) || inherited {
        Vec::new()
    } else {
        detect(std::env::var_os("HOME").map(PathBuf::from).as_deref())
    };
    select(preferred, inherited, &detected)
}

/// OpenFOAM Foundation releases searched for, newest first.
const RELEASES: [u32; 3] = [14, 13, 12];

/// Common `etc/bashrc` locations of openfoam.org releases: the Ubuntu
/// packages' `/opt/openfoamN`, and `OpenFOAM-N` source builds under
/// `~/OpenFOAM` or `/opt/OpenFOAM`. Newest release first.
pub fn candidates(home: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for release in RELEASES {
        out.push(PathBuf::from(format!("/opt/openfoam{release}/etc/bashrc")));
        if let Some(home) = home {
            out.push(home.join(format!("OpenFOAM/OpenFOAM-{release}/etc/bashrc")));
        }
        out.push(PathBuf::from(format!(
            "/opt/OpenFOAM/OpenFOAM-{release}/etc/bashrc"
        )));
    }
    out
}

/// The [`candidates`] that exist.
pub fn detect(home: Option<&Path>) -> Vec<PathBuf> {
    candidates(home)
        .into_iter()
        .filter(|p| p.is_file())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(s: &str) -> OsString {
        s.into()
    }

    #[test]
    fn accelerator_default_only_when_nobody_chose_one() {
        assert_eq!(accelerator_default(None, None), Some("null"));
        assert_eq!(accelerator_default(Some(OsStr::new("cuda")), None), None);
        assert_eq!(accelerator_default(None, Some(OsStr::new("rocm"))), None);
        // An empty value is still the user's choice.
        assert_eq!(accelerator_default(Some(OsStr::new("")), None), None);
    }

    #[test]
    fn dump_keeps_only_what_the_bashrc_changed() {
        let current = vec![
            (os("PATH"), os("/usr/bin")),
            (os("HOME"), os("/var/empty/u")),
        ];
        let dump = b"PATH=/of/bin:/usr/bin\0HOME=/var/empty/u\0WM_PROJECT_DIR=/of\0_=/usr/bin/env\0SHLVL=1\0PWD=/x\0EMPTY=\0weird\0";
        let env = Environment::from_dump(dump, &current);
        assert_eq!(env.get("PATH"), Some(OsStr::new("/of/bin:/usr/bin")));
        assert_eq!(env.get("WM_PROJECT_DIR"), Some(OsStr::new("/of")));
        assert_eq!(env.get("EMPTY"), Some(OsStr::new("")));
        for absent in ["HOME", "_", "SHLVL", "PWD", "weird"] {
            assert_eq!(env.get(absent), None, "{absent}");
        }
    }

    #[test]
    fn install_selection_prefers_preferences_then_sourced_then_detected() {
        let preferred = PathBuf::from("/chosen/etc/bashrc");
        let found = vec![PathBuf::from("/opt/openfoam14/etc/bashrc")];
        assert_eq!(
            select(Some(&preferred), true, &found),
            Install::Preferred(preferred.clone())
        );
        assert_eq!(
            select(Some(Path::new("")), true, &found),
            Install::Inherited
        );
        assert_eq!(select(None, true, &found), Install::Inherited);
        assert_eq!(
            select(None, false, &found),
            Install::Detected(found[0].clone())
        );
        assert_eq!(select(None, false, &[]), Install::None);
        assert_eq!(Install::Inherited.bashrc(), None);
        assert_eq!(
            Install::Detected(found[0].clone()).bashrc(),
            Some(found[0].as_path())
        );
        assert!(Install::None.describe().contains("Preferences → OpenFOAM"));
    }

    #[test]
    fn detection_finds_a_source_build_under_home_newest_first() {
        let home = crate::test_dirs::tempdir().unwrap();
        for release in [12, 14] {
            let etc = home.path().join(format!("OpenFOAM/OpenFOAM-{release}/etc"));
            std::fs::create_dir_all(&etc).unwrap();
            std::fs::write(etc.join("bashrc"), "").unwrap();
        }
        let found: Vec<_> = detect(Some(home.path()))
            .into_iter()
            .filter(|p| p.starts_with(home.path()))
            .collect();
        assert_eq!(
            found,
            [14, 12].map(|r| home
                .path()
                .join(format!("OpenFOAM/OpenFOAM-{r}/etc/bashrc")))
        );
        assert!(candidates(None).iter().all(|p| p.is_absolute()));
    }

    fn fake_bashrc(dir: &Path, body: &str) -> PathBuf {
        let etc = dir.join("OpenFOAM-14/etc");
        std::fs::create_dir_all(&etc).unwrap();
        let bashrc = etc.join("bashrc");
        std::fs::write(&bashrc, body).unwrap();
        bashrc
    }

    async fn child_env(env: Environment, name: &str) -> String {
        let argv = ["sh", "-c", &format!("printf %s \"${{{name}-unset}}\"")].map(String::from);
        let out = with_environment(env, crate::cancellation::output(&argv, None))
            .await
            .unwrap();
        String::from_utf8(out.stdout).unwrap()
    }

    #[tokio::test]
    async fn sourced_environment_reaches_children_with_the_accelerator_default() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let bashrc = fake_bashrc(
            dir.path(),
            "export WM_PROJECT_DIR=\"$(cd \"$(dirname \"${BASH_SOURCE[0]}\")/..\" && pwd)\"\nexport FLUIDCRAFT_TEST_SOURCED=yes\necho noise\n",
        );
        let env = Environment::from_bashrc(&bashrc).await.unwrap();
        assert!(env
            .get(PROJECT_DIR_VAR)
            .unwrap()
            .to_string_lossy()
            .ends_with("OpenFOAM-14"));
        assert_eq!(
            child_env(env.clone(), "FLUIDCRAFT_TEST_SOURCED").await,
            "yes"
        );
        if std::env::var_os(ACCELERATOR_VAR).is_none() {
            assert_eq!(child_env(env, ACCELERATOR_VAR).await, "null");
            // No operation environment: the default still applies.
            assert_eq!(
                child_env(Environment::default(), ACCELERATOR_VAR).await,
                "null"
            );
        }
        // Fluidcraft's own environment is unchanged.
        assert!(std::env::var_os("FLUIDCRAFT_TEST_SOURCED").is_none());
    }

    #[tokio::test]
    async fn a_sourced_accelerator_choice_is_kept() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let bashrc = fake_bashrc(
            dir.path(),
            "export WM_PROJECT_DIR=/of\nexport OMPI_MCA_accelerator=cuda\n",
        );
        let env = Environment::from_bashrc(&bashrc).await.unwrap();
        assert_eq!(child_env(env, ACCELERATOR_VAR).await, "cuda");
    }

    #[tokio::test]
    async fn loading_the_environment_reports_nothing() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let bashrc = fake_bashrc(
            dir.path(),
            "export WM_PROJECT_DIR=/of\nexport FLUIDCRAFT_TEST_TOKEN='a\nfake-secret-0d1e\nb'\n",
        );
        let sink = crate::progress::Sink::default();
        let env = crate::progress::with_sink(sink.clone(), Environment::from_bashrc(&bashrc))
            .await
            .unwrap();
        assert!(env
            .get("FLUIDCRAFT_TEST_TOKEN")
            .is_some_and(|v| v.to_string_lossy().contains("fake-secret-0d1e")));
        let progress = sink.lock().unwrap().clone();
        assert_eq!(progress, crate::progress::Progress::default());
    }

    #[tokio::test]
    async fn a_conditional_accelerator_in_the_bashrc_sees_the_users_choice() {
        // `${OMPI_MCA_accelerator:-cuda}` keeps its own fallback unless the
        // user chose one: the env-loading child gets no operation default.
        let dir = crate::test_dirs::tempdir().unwrap();
        let bashrc = fake_bashrc(
            dir.path(),
            "export WM_PROJECT_DIR=/of\nexport OMPI_MCA_accelerator=\"${OMPI_MCA_accelerator:-cuda}\"\n",
        );
        let env = Environment::from_bashrc(&bashrc).await.unwrap();
        let expected = std::env::var(ACCELERATOR_VAR).unwrap_or_else(|_| "cuda".into());
        assert_eq!(child_env(env, ACCELERATOR_VAR).await, expected);
    }

    #[tokio::test]
    async fn a_failing_bashrc_fails_with_its_errors_and_bash_env_is_not_run() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let bashrc = fake_bashrc(
            dir.path(),
            "export WM_PROJECT_DIR=/of\necho 'first problem' >&2\necho 'compiler not found' >&2\nfalse\n",
        );
        let error = Environment::from_bashrc(&bashrc)
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("failed"), "{error}");
        assert!(error.contains("compiler not found"), "{error}");
        // Not an OpenFOAM bashrc: the error also carries what it printed.
        let other = fake_bashrc(dir.path(), "echo 'no such release' >&2\n");
        let error = Environment::from_bashrc(&other)
            .await
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("did not set WM_PROJECT_DIR: no such release"),
            "{error}"
        );
        // A relative path is refused rather than resolved against the cwd.
        let error = Environment::from_bashrc(Path::new("OpenFOAM-14/etc/bashrc"))
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("absolute path"), "{error}");
        // BASH_ENV names a file bash runs first; the loader must not run it.
        let marker = dir.path().join("bash_env_ran");
        let hook = dir.path().join("hook.sh");
        std::fs::write(&hook, format!("touch \"{}\"\n", marker.display())).unwrap();
        let good = fake_bashrc(dir.path(), "export WM_PROJECT_DIR=/of\n");
        let run = |argv: &[String]| {
            std::process::Command::new(&argv[0])
                .args(&argv[1..])
                .env("BASH_ENV", &hook)
                .stdout(std::process::Stdio::null())
                .status()
                .unwrap()
        };
        assert!(run(&["bash", "-c", "true"].map(String::from)).success());
        assert!(marker.exists(), "bash runs BASH_ENV");
        std::fs::remove_file(&marker).unwrap();
        assert!(run(&loader_argv(&good, &[])).success());
        assert!(
            !marker.exists(),
            "BASH_ENV ran while loading the environment"
        );
    }

    /// The newest LTS's workaround is set before the bashrc runs (the
    /// bashrc sees it) and reaches every tool; a sourced choice is kept.
    #[tokio::test]
    async fn a_system_default_is_set_before_the_environment_loads() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let name = "FLUIDCRAFT_TEST_HWLOC";
        let bashrc = fake_bashrc(
            dir.path(),
            &format!("export WM_PROJECT_DIR=/of\nexport SEEN=\"${{{name}-unset}}\"\n"),
        );
        let defaults = [(name, "-gl")];
        let env = Environment::from_bashrc_with(&bashrc, &defaults)
            .await
            .unwrap();
        assert_eq!(env.get("SEEN"), Some(OsStr::new("-gl")));
        assert_eq!(child_env(env, name).await, "-gl");
        // No OpenFOAM loaded (already sourced, or none): tools still get it.
        let mut command = std::process::Command::new("sh");
        command.args(["-c", &format!("printf %s \"${{{name}-unset}}\"")]);
        Environment::default().apply_with(&mut command, &defaults);
        assert_eq!(command.output().unwrap().stdout, b"-gl");
        // A bashrc that chooses its own value keeps it.
        let other = crate::test_dirs::tempdir().unwrap();
        let own = fake_bashrc(
            other.path(),
            &format!("export WM_PROJECT_DIR=/of\nexport {name}=all\n"),
        );
        let env = Environment::from_bashrc_with(&own, &defaults)
            .await
            .unwrap();
        let mut command = std::process::Command::new("sh");
        command.args(["-c", &format!("printf %s \"${{{name}-unset}}\"")]);
        env.apply_with(&mut command, &defaults);
        assert_eq!(command.output().unwrap().stdout, b"all");
        // Without the default (other systems) nothing is set.
        let env = Environment::from_bashrc_with(&bashrc, &[]).await.unwrap();
        assert_eq!(env.get("SEEN"), Some(OsStr::new("unset")));
    }

    #[tokio::test]
    async fn a_file_that_is_not_an_openfoam_bashrc_is_refused() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let bashrc = fake_bashrc(dir.path(), "export SOMETHING=else\n");
        let error = Environment::from_bashrc(&bashrc)
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("did not set WM_PROJECT_DIR"), "{error}");
        let missing = dir.path().join("missing/etc/bashrc");
        let error = Environment::from_bashrc(&missing)
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("not found"), "{error}");
    }

    /// host_defaults are the host distro's environment defaults, read once:
    /// the system workaround reaches the tools on the system that needs it,
    /// and nothing else does.
    #[test]
    fn host_defaults_are_the_distro_environment_defaults() {
        assert_eq!(
            host_defaults(),
            crate::solver_setup::Distro::host().environment_defaults()
        );
    }
}
