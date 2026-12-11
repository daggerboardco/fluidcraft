//! Set up solver without root: the real script runs unprivileged against
//! stand-in `apt-get` and `apt-mark` commands that log what they were asked
//! to do, in a temporary apt folder. The admin prompt is the [`Host`] seam.
use super::*;

const UBUNTU: &str = "PRETTY_NAME=\"Ubuntu 26.04 LTS\"\nNAME=\"Ubuntu\"\nVERSION_ID=\"26.04\"\nVERSION_CODENAME=resolute\nID=ubuntu\nID_LIKE=debian\nUBUNTU_CODENAME=resolute\n";

const APT_GET: &str = r#"#!/bin/sh
echo "apt-get $*" >> "$FAKE/log"
case "$*" in
  *update*) what=update ;;
  *--download-only*) what=download ;;
  *) what=install ;;
esac
echo "dlstatus:1:42.5:Working on $what"
if [ "$(cat "$FAKE/fail" 2>/dev/null)" = "$what" ]; then
  if [ -e "$FAKE/fail-text" ]; then cat "$FAKE/fail-text" >&2
  else echo "E: stand-in $what failure" >&2; fi
  exit 100
fi
case "$(cat "$FAKE/block" 2>/dev/null)" in
  "$what") : > "$FAKE/blocked"; exec sleep 30 ;;
  "$what-briefly") : > "$FAKE/blocked"; sleep 1 ;;
esac
exit 0
"#;

const APT_MARK: &str = r#"#!/bin/sh
echo "apt-mark $*" >> "$FAKE/log"
case "$1" in
  showhold) cat "$FAKE/held" 2>/dev/null ;;
  hold) echo "$2" > "$FAKE/held" ;;
  unhold) rm -f "$FAKE/held" ;;
esac
"#;

#[derive(Clone, Copy)]
enum Admin {
    /// Runs the script as this user.
    Runs,
    /// The prompt ends with this status before anything runs.
    Exits(i32),
    /// The prompt program doesn't exist.
    Missing,
    /// Must not be asked.
    Never,
}

struct Fake {
    dir: tempfile::TempDir,
    distro: Distro,
    admin: Admin,
}

impl Fake {
    fn new() -> Self {
        let dir = crate::test_dirs::tempdir().unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(dir.path().join("apt/sources.list.d")).unwrap();
        for (name, body) in [("apt-get", APT_GET), ("apt-mark", APT_MARK)] {
            let path = bin.join(name);
            crate::test_scripts::write(&path, body);
        }
        Self {
            dir,
            distro: Distro::parse(UBUNTU),
            admin: Admin::Runs,
        }
    }
    fn file(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }
    fn set(&self, name: &str, value: &str) {
        std::fs::write(self.file(name), value).unwrap();
    }
    fn log(&self) -> Vec<String> {
        std::fs::read_to_string(self.file("log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
    fn sources(&self) -> PathBuf {
        self.file("apt/sources.list.d").join(SOURCES_FILE)
    }
    fn held(&self) -> bool {
        std::fs::read_to_string(self.file("held")).is_ok_and(|h| h.trim() == PACKAGE)
    }
}

impl Host for Fake {
    fn distro(&self) -> Distro {
        self.distro.clone()
    }
    fn installed_pack(&self) -> Option<String> {
        None
    }
    fn as_admin(&self, script: &str) -> std::process::Command {
        match self.admin {
            Admin::Runs => {
                let mut command = std::process::Command::new("sh");
                command
                    .args(["-c", script, "fluidcraft-solver-setup"])
                    .env("FAKE", self.dir.path());
                command
            }
            Admin::Exits(code) => {
                let mut command = std::process::Command::new("sh");
                command.args(["-c", &format!("exit {code}")]);
                command
            }
            Admin::Missing => std::process::Command::new(self.file("no-such-prompt")),
            Admin::Never => panic!("the admin prompt was asked for"),
        }
    }
    fn paths(&self) -> Paths {
        Paths {
            apt: self.file("apt"),
            path: format!("{}:/usr/bin:/bin", self.file("bin").display()),
            ..Paths::default()
        }
    }
}

const UPDATE: &str = "apt-get -o DPkg::Lock::Timeout=120 update";
const SHOWHOLD: &str = "apt-mark showhold";
const INSTALL: &str = "apt-get -y --no-install-recommends -o APT::Status-Fd=1 -o DPkg::Lock::Timeout=120 install openfoam14=20261008";
const HOLD: &str = "apt-mark hold openfoam14";
const UNHOLD: &str = "apt-mark unhold openfoam14";

fn download() -> String {
    format!("{INSTALL} --download-only")
}

/// Runs the setup; once `cancel_when` exists, cancels it.
async fn set_up(fake: &Fake, cancel_when: Option<&str>) -> (Outcome, crate::progress::Progress) {
    let sink = crate::progress::Sink::default();
    let (cancel, receiver) = tokio::sync::watch::channel(false);
    let trigger = async {
        if let Some(name) = cancel_when {
            let started = std::time::Instant::now();
            while !fake.file(name).exists() {
                assert!(started.elapsed().as_secs() < 20, "{name} never appeared");
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            cancel.send(true).unwrap();
        }
    };
    let work = crate::cancellation::with_receiver(
        receiver,
        crate::progress::with_sink(sink.clone(), run(fake)),
    );
    let (outcome, ()) = tokio::join!(work, trigger);
    let progress = sink.lock().unwrap().clone();
    (outcome.unwrap(), progress)
}

#[tokio::test]
async fn a_fresh_setup_installs_the_pinned_pack_without_recommends_and_holds_it() {
    let fake = Fake::new();
    let (outcome, progress) = set_up(&fake, None).await;
    assert_eq!(outcome, Outcome::Installed);
    assert_eq!(
        fake.log(),
        [UPDATE, SHOWHOLD, &download(), INSTALL, HOLD].map(String::from)
    );
    assert!(fake.held());
    // The source trusts openfoam.org's key for this source only.
    let entry = std::fs::read_to_string(fake.sources()).unwrap();
    assert_eq!(entry, sources_entry("resolute"));
    assert!(entry.contains("URIs: http://dl.openfoam.org/ubuntu\nSuites: resolute\n"));
    // One progress step per setup step, after the admin prompt.
    assert_eq!(progress.steps_started, 1 + UBUNTU_STEPS.len());
    assert_eq!(progress.step.as_deref(), Some(UBUNTU_STEPS[4].label));
}

#[test]
fn the_source_embeds_the_key_block_as_deb822_needs() {
    let entry = sources_entry("resolute");
    let key = entry.split_once("Signed-By:\n").unwrap().1;
    assert!(key.starts_with(" -----BEGIN PGP PUBLIC KEY BLOCK-----\n"));
    assert!(key.ends_with(" -----END PGP PUBLIC KEY BLOCK-----\n"));
    // Every line of the field is indented; an empty line is " .".
    assert!(key.lines().all(|l| l.starts_with(' ') && l.trim() != ""));
    assert!(key.lines().any(|l| l == " ."));
}

#[tokio::test]
async fn an_existing_openfoam_org_source_is_used_as_it_is() {
    let fake = Fake::new();
    let theirs = fake.file("apt/sources.list.d/openfoam.list");
    std::fs::write(&theirs, "deb http://dl.openfoam.org/ubuntu resolute main\n").unwrap();
    let (outcome, _) = set_up(&fake, None).await;
    assert_eq!(outcome, Outcome::Installed);
    assert!(!fake.sources().exists(), "a second source was added");
    // A commented-out line is not a source.
    let fake = Fake::new();
    std::fs::write(
        fake.file("apt/sources.list"),
        "# deb http://dl.openfoam.org/ubuntu resolute main\n",
    )
    .unwrap();
    assert_eq!(set_up(&fake, None).await.0, Outcome::Installed);
    assert!(fake.sources().exists());
}

#[test]
fn only_reading_the_package_lists_and_downloading_download() {
    // A failure there may be openfoam.org's server or the network, and
    // trying again can pass (the install test retries it, docs/adr/0020).
    let downloads: Vec<bool> = UBUNTU_STEPS.iter().map(|s| s.downloads).collect();
    assert_eq!(downloads, [false, true, true, false, false]);
}

#[tokio::test]
async fn a_failed_download_is_a_download_failure() {
    for step in ["update", "download"] {
        let fake = Fake::new();
        fake.set("fail", step);
        let (outcome, _) = set_up(&fake, None).await;
        assert!(outcome.download_failed(), "{step}: {outcome:?}");
    }
    for outcome in [
        Outcome::Installed,
        Outcome::Cancelled,
        Outcome::Dismissed,
        Outcome::NotAllowed("sudo: a password is required".into()),
    ] {
        assert!(!outcome.download_failed(), "{outcome:?}");
    }
}

/// What apt said on Ubuntu 26.04 with the amd64v3 variant enabled and a
/// source without `Architectures:` (#108): the lists were read, but the
/// package isn't in them.
const NOT_LOCATED: &str = "W: Skipping acquire of configured file 'main/binary-amd64v3/Packages' as repository 'http://dl.openfoam.org/ubuntu resolute InRelease' does not seem to provide it (sources.list entry misspelt?)\nE: Unable to locate package openfoam14\n";

#[tokio::test]
async fn a_package_the_source_doesnt_offer_is_not_a_download_failure() {
    // Trying again can't pass, so it must not be reported as a download
    // failure (the install test would retry it and blame the network).
    for (said, apt_line) in [
        (NOT_LOCATED, "E: Unable to locate package openfoam14"),
        (
            "E: Version '20261008' for 'openfoam14' was not found\n",
            "E: Version '20261008' for 'openfoam14' was not found",
        ),
        (
            "E: Package 'openfoam14' has no installation candidate\n",
            "E: Package 'openfoam14' has no installation candidate",
        ),
    ] {
        let fake = Fake::new();
        fake.set("fail", "download");
        fake.set("fail-text", said);
        let (outcome, _) = set_up(&fake, None).await;
        let Outcome::NotOffered(detail) = &outcome else {
            panic!("{apt_line}: {outcome:?}");
        };
        assert!(detail.ends_with(apt_line), "{detail}");
        assert!(!outcome.download_failed());
        assert_eq!(
            outcome.headline(),
            "openfoam.org's package source doesn't offer OpenFOAM 14 for this system."
        );
        let explanation = outcome.explanation().unwrap();
        assert!(
            explanation.starts_with(
                "Nothing was installed, and what the setup changed was put back. Trying again won't help."
            ),
            "{explanation}"
        );
        for blame in ["download", "network", "server", "connection"] {
            assert!(
                !format!("{} {explanation}", outcome.headline()).contains(blame),
                "{blame}"
            );
        }
        assert!(!fake.sources().exists(), "the added source was left");
        assert!(!fake.log().contains(&INSTALL.to_owned()));
    }
}

#[tokio::test]
async fn other_apt_errors_while_downloading_stay_download_failures() {
    let fake = Fake::new();
    fake.set("fail", "download");
    fake.set(
        "fail-text",
        "E: Failed to fetch http://dl.openfoam.org/ubuntu/dists/resolute/main/binary-amd64/Packages  Could not connect\n",
    );
    let (outcome, _) = set_up(&fake, None).await;
    assert!(outcome.download_failed(), "{outcome:?}");
}

#[test]
fn the_source_names_this_systems_architecture() {
    // Without it, apt on an amd64v3 system (Ubuntu 26.04's architecture
    // variant) looks only for openfoam.org's binary-amd64v3 lists, which
    // don't exist: openfoam.org's Release file has no Architectures field,
    // so apt takes every architecture as offered (#108).
    #[cfg(target_arch = "x86_64")]
    assert_eq!(ARCHITECTURE, Some("amd64"));
    #[cfg(target_arch = "aarch64")]
    assert_eq!(ARCHITECTURE, Some("arm64"));
    let entry = sources_entry("resolute");
    match ARCHITECTURE {
        Some(arch) => assert!(
            entry.contains(&format!(
                "\nComponents: main\nArchitectures: {arch}\nSigned-By:\n"
            )),
            "{entry}"
        ),
        None => assert!(!entry.contains("Architectures:")),
    }
}

#[tokio::test]
async fn a_failed_update_says_which_step_and_removes_the_source_it_added() {
    let fake = Fake::new();
    let theirs = fake.file("apt/sources.list.d/other.list");
    std::fs::write(&theirs, "deb http://example.invalid/ubuntu resolute main\n").unwrap();
    fake.set("fail", "update");
    let (outcome, _) = set_up(&fake, None).await;
    assert_eq!(
        outcome,
        Outcome::Failed {
            step: Some(UBUNTU_STEPS[1].label),
            installing: false,
            downloading: true,
            detail: "E: stand-in update failure".into(),
        }
    );
    assert!(!fake.sources().exists(), "the added source was left");
    assert!(theirs.exists(), "a source the user had was removed");
    assert_eq!(fake.log(), [UPDATE]);
}

#[tokio::test]
async fn a_repair_keeps_its_own_source_when_it_fails() {
    // A source an earlier setup wrote is not this run's to remove.
    let fake = Fake::new();
    std::fs::write(fake.sources(), "earlier").unwrap();
    fake.set("fail", "download");
    let (outcome, _) = set_up(&fake, None).await;
    assert!(
        matches!(outcome, Outcome::Failed { step: Some(s), installing: false, downloading: true, .. } if s == UBUNTU_STEPS[2].label),
        "{outcome:?}"
    );
    assert_eq!(
        std::fs::read_to_string(fake.sources()).unwrap(),
        sources_entry("resolute")
    );
}

#[tokio::test]
async fn a_failed_installation_says_so_and_keeps_the_source() {
    let fake = Fake::new();
    fake.set("fail", "install");
    let (outcome, _) = set_up(&fake, None).await;
    assert_eq!(
        outcome,
        Outcome::Failed {
            step: Some(UBUNTU_STEPS[3].label),
            installing: true,
            downloading: false,
            detail: "E: stand-in install failure".into(),
        }
    );
    assert!(!outcome.download_failed());
    assert!(fake.sources().exists());
    assert!(!fake.log().contains(&HOLD.to_owned()));
}

#[tokio::test]
async fn cancel_during_the_download_puts_everything_back() {
    // An upgrade: the older pack is held. Cancel restores the hold and
    // removes the source this run added; nothing is installed.
    let fake = Fake::new();
    fake.set("held", PACKAGE);
    fake.set("block", "download");
    let (outcome, progress) = set_up(&fake, Some("blocked")).await;
    assert_eq!(outcome, Outcome::Cancelled);
    assert!(fake.held(), "the hold was not put back");
    assert!(!fake.sources().exists());
    assert_eq!(
        fake.log(),
        [UPDATE, SHOWHOLD, UNHOLD, &download(), HOLD].map(String::from)
    );
    assert!(progress
        .tail
        .iter()
        .any(|l| l == "Removed the package source this setup added."));
}

#[tokio::test]
async fn cancel_during_the_installation_lets_it_finish() {
    let fake = Fake::new();
    fake.set("block", "install-briefly");
    let (outcome, _) = set_up(&fake, Some("blocked")).await;
    assert_eq!(outcome, Outcome::Installed);
    assert!(fake.held());
    assert_eq!(
        fake.log(),
        [UPDATE, SHOWHOLD, &download(), INSTALL, HOLD].map(String::from)
    );
}

#[tokio::test]
async fn cancel_before_the_first_step_changes_nothing() {
    let fake = Fake::new();
    let sink = crate::progress::Sink::default();
    let (cancel, receiver) = tokio::sync::watch::channel(false);
    cancel.send(true).unwrap();
    let outcome =
        crate::cancellation::with_receiver(receiver, crate::progress::with_sink(sink, run(&fake)))
            .await;
    assert!(outcome.unwrap_err().is::<crate::cancellation::Cancelled>());
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn a_closed_or_refused_admin_prompt_runs_nothing() {
    let mut fake = Fake::new();
    fake.admin = Admin::Exits(126);
    assert_eq!(set_up(&fake, None).await.0, Outcome::Dismissed);
    // pkexec without authorisation; sudo -n that would have to ask.
    for code in [127, 1] {
        fake.admin = Admin::Exits(code);
        let (outcome, _) = set_up(&fake, None).await;
        assert!(matches!(outcome, Outcome::NotAllowed(_)), "{outcome:?}");
    }
    fake.admin = Admin::Missing;
    let (outcome, _) = set_up(&fake, None).await;
    assert!(
        matches!(&outcome, Outcome::NotAllowed(text) if text.contains("could not start")),
        "{outcome:?}"
    );
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn other_systems_are_not_set_up() {
    for os in [
        "ID=fedora\nPRETTY_NAME=\"Fedora Linux 43\"\n",
        "ID=ubuntu\nVERSION_ID=\"26.04\"\n",
    ] {
        let mut fake = Fake::new();
        fake.admin = Admin::Never;
        fake.distro = Distro::parse(os);
        let (outcome, _) = set_up(&fake, None).await;
        assert_eq!(outcome, Outcome::Unsupported(Distro::parse(os)));
    }
}

#[test]
fn a_setup_on_its_own_thread_reports_its_outcome() {
    let fake: Arc<dyn Host> = Arc::new(Fake::new());
    let running = Running::start(fake).unwrap();
    let started = std::time::Instant::now();
    let outcome = loop {
        if let Some(outcome) = running.poll() {
            break outcome;
        }
        assert!(started.elapsed().as_secs() < 20);
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    assert_eq!(outcome, Outcome::Installed);
    assert_eq!(
        running.progress().step.as_deref(),
        Some(UBUNTU_STEPS[4].label)
    );
}

#[test]
fn the_real_host_asks_for_admin_rights_once_for_the_whole_script() {
    let argv = |elevation| {
        let command = System { elevation }.as_admin("SCRIPT");
        std::iter::once(command.get_program())
            .chain(command.get_args())
            .map(|a| a.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        argv(Elevation::Pkexec),
        [
            "pkexec",
            "--disable-internal-agent",
            "/bin/sh",
            "-c",
            "SCRIPT",
            "fluidcraft-solver-setup"
        ]
    );
    assert_eq!(
        argv(Elevation::Sudo),
        [
            "sudo",
            "-n",
            "--",
            "/bin/sh",
            "-c",
            "SCRIPT",
            "fluidcraft-solver-setup"
        ]
    );
    assert_eq!(
        argv(Elevation::AlreadyRoot),
        ["/bin/sh", "-c", "SCRIPT", "fluidcraft-solver-setup"]
    );
}

#[test]
fn systems_are_read_from_os_release() {
    assert_eq!(
        Distro::parse(UBUNTU),
        Distro::Ubuntu {
            version: "26.04".into(),
            codename: "resolute".into()
        }
    );
    assert!(Distro::parse(UBUNTU).can_set_up());
    assert_eq!(Distro::parse("ID=arch\nBUILD_ID=rolling\n"), Distro::Arch);
    assert_eq!(
        Distro::parse("ID=debian\nPRETTY_NAME='Debian GNU/Linux 13'\n"),
        Distro::Other("Debian GNU/Linux 13".into())
    );
    assert_eq!(Distro::parse(""), Distro::Other("this system".into()));
    // Only the newest LTS gets the start-up workaround.
    assert_eq!(
        Distro::parse(UBUNTU).environment_defaults(),
        &[("HWLOC_COMPONENTS", "-gl")]
    );
    let older = UBUNTU
        .replace("26.04", "24.04")
        .replace("resolute", "noble");
    assert!(Distro::parse(&older).environment_defaults().is_empty());
    assert!(Distro::Arch.environment_defaults().is_empty());
}

#[test]
fn package_versions_and_packs() {
    assert_eq!(installed_version("ii |20261008"), Some("20261008".into()));
    // Removed but configured, or not installed: not installed.
    assert_eq!(installed_version("rc |20260714"), None);
    assert_eq!(installed_version("un |"), None);
    assert_eq!(installed_version(""), None);
    assert!(is_older("20260714", PACK));
    assert!(!is_older(PACK, PACK));
    assert!(!is_older("20270101", PACK));
    assert!(!is_older("dev", PACK));
}

#[test]
fn apt_status_lines_read_as_progress() {
    assert_eq!(
        status_line("dlstatus:1:9.05654:Downloading file 1 of 3 (4m40s remaining)"),
        "9% · Downloading file 1 of 3 (4m40s remaining)"
    );
    assert_eq!(
        status_line("pmstatus:openfoam14:60:Preparing to configure openfoam14"),
        "60% · Preparing to configure openfoam14"
    );
    assert_eq!(status_line("Get:1 http://x y"), "Get:1 http://x y");
    assert_eq!(status_line("dlstatus:1:nan:x"), "dlstatus:1:nan:x");
}

/// A fake OpenFOAM install whose bashrc names `version`.
fn bashrc(dir: &Path, version: &str) -> PathBuf {
    let etc = dir.join(format!("OpenFOAM-{version}/etc"));
    std::fs::create_dir_all(&etc).unwrap();
    let bashrc = etc.join("bashrc");
    std::fs::write(
        &bashrc,
        format!("# openfoam.org\nexport WM_PROJECT_VERSION={version}\n"),
    )
    .unwrap();
    bashrc
}

#[test]
fn the_solver_status_follows_the_selected_install() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let never = || -> Option<String> { panic!("asked for the package version") };
    assert_eq!(status(&Install::None, never), Solver::Missing);
    let missing = Install::Preferred(dir.path().join("gone/etc/bashrc"));
    assert_eq!(status(&missing, never), Solver::Missing);
    assert!(Solver::Missing.needs_setup());
    let fourteen = Install::Detected(bashrc(dir.path(), "14"));
    assert_eq!(status(&fourteen, never), Solver::Ready);
    assert!(!Solver::Ready.needs_setup());
    let twelve = Install::Preferred(bashrc(dir.path(), "12"));
    let older = status(&twelve, never);
    assert!(matches!(&older, Solver::Unsupported(t) if t.contains("older")));
    assert!(older.needs_setup());
    let outdated = Solver::Outdated {
        installed: "20260714".into(),
    };
    assert!(!outdated.needs_setup());
}

#[test]
fn quitting_during_the_installation_lets_it_finish_and_hold() {
    // Fluidcraft quits: the script's input closes and nobody reads its
    // output any more. The installation and the hold still complete.
    use std::io::BufRead;
    let fake = Fake::new();
    fake.set("block", "install-briefly");
    let (script, _) = script(&fake.distro, &fake.paths()).unwrap();
    let mut child = fake
        .as_admin(&script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut lines = std::io::BufReader::new(child.stdout.take().unwrap()).lines();
    while let Some(Ok(line)) = lines.next() {
        if line == "fluidcraft:step 4" {
            break;
        }
    }
    drop(lines);
    drop(child.stdin.take());
    let status = child.wait().unwrap();
    assert!(status.success(), "{status:?}");
    assert!(fake.held(), "the hold was not set");
    assert_eq!(fake.log().last().map(String::as_str), Some(HOLD));
}

/// The elevation is pkexec unless Fluidcraft already runs as root: the
/// answer follows this process's real user id, whichever that is.
#[test]
fn the_elevation_is_pkexec_unless_already_root() {
    let expected = if unsafe { libc::geteuid() } == 0 {
        Elevation::AlreadyRoot
    } else {
        Elevation::Pkexec
    };
    assert_eq!(Elevation::for_this_process(), expected);
}

/// Only two 8-digit dates are compared as packs: anything else is not
/// compared, whatever its order, so a non-date pack is never "older".
#[test]
fn only_two_eight_digit_dates_are_compared() {
    assert!(is_older("20261007", PACK));
    assert!(!is_older(PACK, PACK));
    assert!(!is_older("20261009", PACK));
    // Not dates: not compared, whatever their order.
    assert!(!is_older("123", PACK));
    assert!(!is_older("2026100", PACK));
    assert!(!is_older("20261008", "2026100"));
    assert!(!is_older("abc", "xyz"));
}

/// The system's name for a sentence: the Ubuntu version when there is
/// one, "Ubuntu" when there is not, and the other distros as themselves.
#[test]
fn the_distro_names_itself_for_a_sentence() {
    let ubuntu = Distro::Ubuntu {
        version: "26.04".into(),
        codename: "resolute".into(),
    };
    assert_eq!(ubuntu.name(), "Ubuntu 26.04");
    let bare = Distro::Ubuntu {
        version: String::new(),
        codename: String::new(),
    };
    assert_eq!(bare.name(), "Ubuntu");
    assert_eq!(Distro::Arch.name(), "Arch Linux");
    assert_eq!(
        Distro::Other("Fedora Linux 43".into()).name(),
        "Fedora Linux 43"
    );
}

/// The detail is the system's own words, when there are any: an empty
/// detail is no detail at all, and an outcome without words has none.
#[test]
fn the_detail_is_the_system_words_when_there_are_any() {
    let failed = |detail: &str| Outcome::Failed {
        step: None,
        installing: false,
        downloading: false,
        detail: detail.into(),
    };
    assert_eq!(failed("").detail(), None);
    assert_eq!(
        failed("E: stand-in failure").detail(),
        Some("E: stand-in failure")
    );
    assert_eq!(Outcome::NotAllowed(String::new()).detail(), None);
    assert_eq!(
        Outcome::NotOffered("apt's words".into()).detail(),
        Some("apt's words")
    );
    assert_eq!(Outcome::Installed.detail(), None);
}

/// Only apt's real "not offered" words match, in full: half of a pattern
/// — one side of an `&&` — matches nothing.
#[test]
fn only_the_real_not_offered_apt_words_match() {
    assert!(not_offered("E: Unable to locate package openfoam14"));
    assert!(not_offered("E: Version '20261008' was not found"));
    assert!(not_offered(
        "E: Package 'openfoam14' has no installation candidate"
    ));
    // Half-matches: one side of each pattern without the other.
    assert!(!not_offered(
        "E: Version '20261008' is unavailable elsewhere"
    ));
    assert!(!not_offered("E: Package 'openfoam14' was not found"));
    assert!(!not_offered(
        "E: Something else has no installation candidate"
    ));
    // Without the error prefix: not an apt error at all.
    assert!(!not_offered("Unable to locate package openfoam14"));
}

/// The report maps what the script said: a clean exit without "done" is
/// not a success, and "not offered" names the package source only at a
/// step that could be cancelled.
#[test]
fn the_report_needs_done_and_a_cancellable_step_to_name_the_source() {
    let steps = UBUNTU_STEPS;
    // Exited 0 without reporting done: not installed.
    let mut report = Report::default();
    report.take(Line::Out("fluidcraft:started".into()), &steps);
    let outcome = report.outcome(Some(0), &steps);
    assert!(!matches!(outcome, Outcome::Installed), "{outcome:?}");
    assert!(
        matches!(outcome, Outcome::Failed { step: None, .. }),
        "{outcome:?}"
    );
    // The package not in the lists, at a step that could be cancelled:
    // the source is named.
    let mut report = Report::default();
    report.take(Line::Out("fluidcraft:started".into()), &steps);
    report.take(Line::Out("fluidcraft:step 2".into()), &steps);
    report.take(
        Line::Err("E: Unable to locate package openfoam14".into()),
        &steps,
    );
    let outcome = report.outcome(Some(1), &steps);
    assert!(matches!(outcome, Outcome::NotOffered(_)), "{outcome:?}");
    // The same words with no step reported: a plain failure.
    let mut report = Report::default();
    report.take(Line::Out("fluidcraft:started".into()), &steps);
    report.take(
        Line::Err("E: Unable to locate package openfoam14".into()),
        &steps,
    );
    let outcome = report.outcome(Some(1), &steps);
    assert!(
        matches!(outcome, Outcome::Failed { step: None, .. }),
        "{outcome:?}"
    );
}

/// A setup cancelled before it starts reports itself cancelled, not
/// failed: the thread's own error path maps the cancellation error to
/// Outcome::Cancelled. The cancel is sent right after the start, so it
/// lands before the setup begins; the spawn races the cancel, so try
/// until one lands before the start.
#[test]
fn a_setup_cancelled_before_it_starts_is_not_a_failure() {
    let fake = Arc::new(Fake::new());
    // The setup never completes on its own: a trial can only end
    // cancelled, never installed.
    fake.set("block", "update");
    for _ in 0..20 {
        let running = Running::start(fake.clone()).unwrap();
        running.cancel();
        let started = std::time::Instant::now();
        let outcome = loop {
            if let Some(outcome) = running.poll() {
                break outcome;
            }
            assert!(started.elapsed().as_secs() < 20, "the setup never ended");
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert_eq!(outcome, Outcome::Cancelled, "{outcome:?}");
    }
}

/// Cancelling a running setup stops it: the outcome arrives as cancelled
/// while the setup is blocked, instead of the setup running on.
#[test]
fn cancelling_a_running_setup_stops_it() {
    let fake = Fake::new();
    // The download blocks until the setup is cancelled.
    fake.set("block", "download");
    let fake = Arc::new(fake);
    let running = Running::start(fake.clone()).unwrap();
    let started = std::time::Instant::now();
    while !fake.file("blocked").exists() {
        assert!(
            started.elapsed().as_secs() < 20,
            "the setup never reached the download"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    running.cancel();
    let started = std::time::Instant::now();
    let outcome = loop {
        if let Some(outcome) = running.poll() {
            break outcome;
        }
        assert!(
            started.elapsed().as_secs() < 10,
            "the cancel did not stop the setup"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    assert_eq!(outcome, Outcome::Cancelled, "{outcome:?}");
}

/// Dropping the running setup cancels it: a setup dropped before it
/// installs never reaches the hold.
#[test]
fn dropping_a_running_setup_cancels_it() {
    let fake = Fake::new();
    // The first step pauses briefly, then the setup would run on to the
    // hold.
    fake.set("block", "update-briefly");
    let fake = Arc::new(fake);
    let running = Running::start(fake.clone()).unwrap();
    let started = std::time::Instant::now();
    while !fake.file("blocked").exists() {
        assert!(started.elapsed().as_secs() < 20, "the setup never started");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    drop(running);
    // A setup that was not cancelled finishes in about a second and holds
    // the package; one that was cancelled never gets there.
    std::thread::sleep(std::time::Duration::from_secs(8));
    assert!(!fake.held(), "the dropped setup installed anyway");
}
