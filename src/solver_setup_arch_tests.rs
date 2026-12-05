//! Set up solver on Arch without root: the real script runs unprivileged
//! against stand-in `pacman`, `makepkg`, `setpriv`, `chown` and `id` that
//! log what they were asked to do. The admin prompt is the [`Host`] seam.
use super::*;
use std::os::unix::fs::PermissionsExt;

/// The stand-ins find the test's folder from their own path: makepkg runs
/// with a cleared environment.
const FAKE_DIR: &str = r#"FAKE=$(cd "$(dirname "$0")/.." && pwd)"#;

const PACMAN: &str = r#"
echo "pacman $*" >> "$FAKE/log"
# Another process of the user's swaps the built file for the content of
# "swap" once root looks at it.
swap() {
  if [ -f "$FAKE/swap" ]; then
    for built in "$FAKE"/tmp/fluidcraft-solver.*/*.pkg.tar.zst; do cp "$FAKE/swap" "$built"; done
  fi
}
case "$1" in
  -T) shift
      for need in "$@"; do
        grep -qx "$need" "$FAKE/missing" 2>/dev/null && echo "$need"
      done
      grep -q . "$FAKE/missing" 2>/dev/null && exit 127
      exit 0 ;;
  -Sw) what=download-libraries ;;
  -S) what=install-libraries ;;
  # The package file's own name and version (its .PKGINFO).
  -Qp) cat "$2"; swap; exit 0 ;;
  -U) what=install; swap; cat "$3" > "$FAKE/installed" ;;
  *) exit 0 ;;
esac
if [ "$(cat "$FAKE/fail" 2>/dev/null)" = "$what" ]; then
  echo "error: stand-in $what failure" >&2
  exit 1
fi
case "$(cat "$FAKE/block" 2>/dev/null)" in
  "$what") echo $$ > "$FAKE/blocked"; exec sleep 30 ;;
  "$what-briefly") echo $$ > "$FAKE/blocked"; sleep 1 ;;
esac
exit 0
"#;

const MAKEPKG: &str = r#"
echo "makepkg $* (in $PWD as HOME=$HOME PKGDEST=$PKGDEST)" >> "$FAKE/log"
package="$PKGDEST/openfoam14-bin-14.20261008-1-x86_64.pkg.tar.zst"
case "$*" in
  *--packagelist*) echo "$package"; exit 0 ;;
  *--verifysource*) what=download ;;
  *) what=build ;;
esac
cp PKGBUILD "$FAKE/recipe-$what"
cp check-libraries.sh "$FAKE/check-$what"
if [ "$(cat "$FAKE/fail" 2>/dev/null)" = "$what" ]; then
  echo "check-libraries: 2 of 311 files need libraries this system doesn't have." >&2
  echo "==> ERROR: A failure occurred in check()." >&2
  exit 4
fi
if [ "$(cat "$FAKE/block" 2>/dev/null)" = "$what" ]; then
  # makepkg's download runs as its child: cancel has to stop that too.
  sleep 30 &
  echo $! > "$FAKE/grandchild"
  echo $$ > "$FAKE/blocked"
  wait
fi
if [ "$what" = build ]; then
  cat "$FAKE/pkginfo" > "$package" 2>/dev/null || echo "openfoam14-bin 14.20261008-1" > "$package"
fi
exit 0
"#;

/// Drops the new user and runs the rest, logging who it would run as.
const SETPRIV: &str = r#"
echo "setpriv $*" | sed 's/ -- .*//' >> "$FAKE/log"
while [ "$1" != "--" ]; do shift; done
shift
exec "$@"
"#;

/// Logs the new owner and the folder's mode.
const CHOWN: &str = r#"
echo "chown $1 $(stat -c %a "$2")" >> "$FAKE/log"
"#;

const ID: &str = r#"
[ "$2" = nobody ] && echo 65534
"#;

#[derive(Clone, Copy)]
enum Admin {
    Runs,
    Exits(i32),
}

struct Fake {
    dir: tempfile::TempDir,
    admin: Admin,
}

impl Fake {
    fn new() -> Self {
        let dir = crate::test_dirs::tempdir().unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(dir.path().join("tmp")).unwrap();
        for (name, body) in [
            ("pacman", PACMAN),
            ("makepkg", MAKEPKG),
            ("setpriv", SETPRIV),
            ("chown", CHOWN),
            ("id", ID),
        ] {
            let path = bin.join(name);
            std::fs::write(&path, format!("#!/bin/sh\n{FAKE_DIR}\n{body}")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        Self {
            dir,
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
    /// The log with the build folder's random name replaced by BUILD, and
    /// the root-owned folder's that holds the package's copy by COPY.
    fn steps(&self) -> Vec<String> {
        let tmp = self.file("tmp");
        let folders = [
            (format!("{}/fluidcraft-solver.", tmp.display()), "BUILD"),
            (format!("{}/fluidcraft-package.", tmp.display()), "COPY"),
        ];
        self.log()
            .into_iter()
            .map(|mut line| {
                for (prefix, name) in &folders {
                    while let Some(at) = line.find(prefix.as_str()) {
                        line.replace_range(at..at + prefix.len() + 6, name);
                    }
                }
                line
            })
            .collect()
    }
    /// Whether every build folder is gone.
    fn tmp_is_empty(&self) -> bool {
        std::fs::read_dir(self.file("tmp"))
            .unwrap()
            .next()
            .is_none()
    }
    fn missing(&self, packages: &[&str]) {
        self.set("missing", &(packages.join("\n") + "\n"));
    }
}

impl Host for Fake {
    fn distro(&self) -> Distro {
        Distro::Arch
    }
    fn installed_pack(&self) -> Option<String> {
        None
    }
    fn as_admin(&self, script: &str) -> std::process::Command {
        match self.admin {
            Admin::Runs => {
                let mut command = std::process::Command::new("sh");
                command.args(["-c", script, "fluidcraft-solver-setup"]);
                command
            }
            Admin::Exits(code) => {
                let mut command = std::process::Command::new("sh");
                command.args(["-c", &format!("exit {code}")]);
                command
            }
        }
    }
    fn paths(&self) -> Paths {
        Paths {
            apt: self.file("apt"),
            path: format!("{}:/usr/bin:/bin", self.file("bin").display()),
            build: self.file("tmp"),
        }
    }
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

/// makepkg runs as `nobody`, never as the user: the user's processes
/// can't change what root installs.
const AS_BUILDER: &str = "setpriv --reuid=65534 --regid=65534 --clear-groups --reset-env";
/// The copy root installs: in a folder only root can change.
const PACKAGE_COPY: &str = "COPY/openfoam14-bin-14.20261008-1-x86_64.pkg.tar.zst";
const NEEDS: &str = "pacman -T bash glibc gcc-libs libgomp zlib openmpi scotch fakeroot";

fn makepkg(args: &str) -> String {
    format!("makepkg --nocolor {args} (in BUILD as HOME=BUILD PKGDEST=BUILD)")
}

#[tokio::test]
async fn a_fresh_setup_builds_the_package_as_nobody_and_installs_it_with_pacman() {
    let fake = Fake::new();
    fake.missing(&["openmpi", "scotch", "fakeroot"]);
    let (outcome, progress) = set_up(&fake, None).await;
    assert_eq!(outcome, Outcome::Installed);
    assert_eq!(
        fake.steps(),
        [
            // A new folder only nobody can open.
            "chown 65534:65534 700".to_owned(),
            AS_BUILDER.into(),
            makepkg("--verifysource --nodeps"),
            NEEDS.into(),
            "pacman -Sw --noconfirm --needed openmpi scotch fakeroot".into(),
            "pacman -S --noconfirm --needed --asdeps openmpi scotch fakeroot".into(),
            AS_BUILDER.into(),
            makepkg("--check --nosign --noconfirm"),
            AS_BUILDER.into(),
            makepkg("--packagelist"),
            format!("pacman -Qp {PACKAGE_COPY}"),
            format!("pacman -U --noconfirm {PACKAGE_COPY}"),
            // The build tool goes again; the libraries stay for the solver.
            "pacman -Rs --noconfirm fakeroot".into(),
        ]
    );
    // makepkg was given this Fluidcraft's recipe and library check.
    for what in ["download", "build"] {
        let recipe = std::fs::read_to_string(fake.file(&format!("recipe-{what}"))).unwrap();
        assert_eq!(recipe, PKGBUILD);
        let check = std::fs::read_to_string(fake.file(&format!("check-{what}"))).unwrap();
        assert_eq!(check, CHECK_LIBRARIES);
    }
    assert!(fake.tmp_is_empty(), "the build folder was left");
    assert_eq!(progress.steps_started, 1 + ARCH_STEPS.len());
    assert_eq!(progress.step.as_deref(), Some(ARCH_STEPS[4].label));
}

#[tokio::test]
async fn nothing_missing_installs_no_libraries() {
    let fake = Fake::new();
    let (outcome, _) = set_up(&fake, None).await;
    assert_eq!(outcome, Outcome::Installed);
    let log = fake.steps();
    assert!(log.contains(&NEEDS.to_owned()), "{log:?}");
    assert!(
        !log.iter()
            .any(|l| l.starts_with("pacman -S") || l.starts_with("pacman -R")),
        "{log:?}"
    );
    assert_eq!(
        log.last().map(String::as_str),
        Some(format!("pacman -U --noconfirm {PACKAGE_COPY}").as_str())
    );
}

#[tokio::test]
async fn root_installs_its_own_copy_of_the_package_nobody_built() {
    // Only nobody can change the build folder; even so, root installs the
    // copy it checked, not the file in that folder, which a process of
    // nobody's could swap.
    let fake = Fake::new();
    fake.set("swap", "evil 1-1\n");
    let (outcome, _) = set_up(&fake, None).await;
    assert_eq!(outcome, Outcome::Installed);
    assert_eq!(
        std::fs::read_to_string(fake.file("installed")).unwrap(),
        "openfoam14-bin 14.20261008-1\n"
    );
    assert!(fake.tmp_is_empty(), "a folder was left");
}

#[tokio::test]
async fn a_built_package_that_isnt_the_pinned_solver_is_not_installed() {
    for pkginfo in [
        "something-else 14.20261008-1\n",
        "openfoam14-bin 14.20270101-1\n",
        "openfoam14-bin 14.20261008-2\n",
        "",
    ] {
        let fake = Fake::new();
        fake.missing(&["openmpi"]);
        fake.set("pkginfo", pkginfo);
        let (outcome, _) = set_up(&fake, None).await;
        let Outcome::Failed {
            step,
            installing: false,
            detail,
            ..
        } = &outcome
        else {
            panic!("{pkginfo:?}: {outcome:?}");
        };
        assert_eq!(*step, Some(ARCH_STEPS[3].label), "{pkginfo:?}");
        assert!(
            detail.contains("not openfoam14-bin 14.20261008-1"),
            "{pkginfo:?}: {detail}"
        );
        let log = fake.log();
        assert!(!log.iter().any(|l| l.starts_with("pacman -U")), "{log:?}");
        // The libraries this setup installed go again.
        assert_eq!(
            log.last().map(String::as_str),
            Some("pacman -Rs --noconfirm openmpi")
        );
        assert!(fake.tmp_is_empty(), "a folder was left");
    }
}

#[tokio::test]
async fn the_recipe_and_sources_are_in_a_folder_the_user_cant_change() {
    // makepkg used to run as the user, in a folder the user owned: a process
    // of the user's could change the recipe or the sources while it ran,
    // and root would install what came out.
    let fake = Fake::new();
    let (outcome, _) = set_up(&fake, None).await;
    assert_eq!(outcome, Outcome::Installed);
    let log = fake.log();
    assert!(log.contains(&"chown 65534:65534 700".to_owned()), "{log:?}");
    assert!(
        !log.iter()
            .any(|l| l.contains("1000:1000") || l.contains("--reuid=1000")),
        "the user's account was used: {log:?}"
    );
    let built_as: Vec<&String> = log.iter().filter(|l| l.starts_with("setpriv")).collect();
    assert_eq!(built_as.len(), 3, "{log:?}");
    assert!(built_as.iter().all(|l| *l == AS_BUILDER), "{log:?}");
    // makepkg's configuration, cache and temporary files stay in that folder.
    let makepkg_runs: Vec<&String> = log.iter().filter(|l| l.starts_with("makepkg")).collect();
    assert!(
        makepkg_runs
            .iter()
            .all(|l| l.contains("as HOME=") && l.contains("fluidcraft-solver.")),
        "{log:?}"
    );
}

#[tokio::test]
async fn a_failed_download_is_a_download_failure_and_changes_nothing() {
    for (step, what) in [(0, "download"), (1, "download-libraries")] {
        let fake = Fake::new();
        fake.missing(&["openmpi"]);
        fake.set("fail", what);
        let (outcome, _) = set_up(&fake, None).await;
        assert!(
            matches!(&outcome, Outcome::Failed { step: Some(s), installing: false, downloading: true, .. } if *s == ARCH_STEPS[step].label),
            "{what}: {outcome:?}"
        );
        assert!(outcome.download_failed());
        let log = fake.steps();
        assert!(
            !log.iter()
                .any(|l| l.starts_with("pacman -S ") || l.starts_with("pacman -U")),
            "{what}: {log:?}"
        );
        assert!(fake.tmp_is_empty());
    }
}

#[tokio::test]
async fn a_failed_library_check_says_so_and_removes_the_packages_it_installed() {
    let fake = Fake::new();
    fake.missing(&["openmpi", "scotch"]);
    fake.set("fail", "build");
    let (outcome, progress) = set_up(&fake, None).await;
    assert_eq!(
        outcome,
        Outcome::Failed {
            step: Some(ARCH_STEPS[3].label),
            installing: false,
            downloading: false,
            detail: "check-libraries: 2 of 311 files need libraries this system doesn't have. / ==> ERROR: A failure occurred in check().".into(),
        }
    );
    assert!(!outcome.download_failed());
    let log = fake.steps();
    assert_eq!(
        log.last().map(String::as_str),
        Some("pacman -Rs --noconfirm openmpi scotch"),
        "{log:?}"
    );
    assert!(!log.iter().any(|l| l.starts_with("pacman -U")));
    assert!(progress
        .tail
        .iter()
        .any(|l| l == "Removed the packages this setup installed."));
    assert!(fake.tmp_is_empty());
}

#[tokio::test]
async fn a_failed_installation_says_so() {
    let fake = Fake::new();
    fake.missing(&["openmpi"]);
    fake.set("fail", "install");
    let (outcome, _) = set_up(&fake, None).await;
    assert_eq!(
        outcome,
        Outcome::Failed {
            step: Some(ARCH_STEPS[4].label),
            installing: true,
            downloading: false,
            detail: "error: stand-in install failure".into(),
        }
    );
    // Part-way through pacman: nothing is taken away behind its back.
    assert!(!fake.log().iter().any(|l| l.starts_with("pacman -R")));
    assert!(fake.tmp_is_empty());
}

fn gone(pid_file: &Path) -> bool {
    let pid = std::fs::read_to_string(pid_file).unwrap();
    !Path::new(&format!("/proc/{}", pid.trim())).exists()
}

#[tokio::test]
async fn cancel_during_the_download_stops_makepkg_and_what_it_started() {
    let fake = Fake::new();
    fake.missing(&["openmpi"]);
    fake.set("block", "download");
    let started = std::time::Instant::now();
    let (outcome, _) = set_up(&fake, Some("blocked")).await;
    assert_eq!(outcome, Outcome::Cancelled);
    assert!(
        started.elapsed().as_secs() < 20,
        "cancel waited for the download"
    );
    // The download makepkg started is stopped too.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !gone(&fake.file("grandchild")) {
        assert!(
            std::time::Instant::now() < deadline,
            "the download kept running"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(!fake.log().iter().any(|l| l.starts_with("pacman")));
    assert!(fake.tmp_is_empty());
}

#[tokio::test]
async fn cancel_while_downloading_libraries_installs_nothing() {
    let fake = Fake::new();
    fake.missing(&["openmpi"]);
    fake.set("block", "download-libraries");
    let (outcome, _) = set_up(&fake, Some("blocked")).await;
    assert_eq!(outcome, Outcome::Cancelled);
    let log = fake.log();
    assert!(
        !log.iter()
            .any(|l| l.starts_with("pacman -S ") || l.starts_with("pacman -R")),
        "{log:?}"
    );
    assert!(fake.tmp_is_empty());
}

#[tokio::test]
async fn cancel_during_the_build_removes_the_packages_it_installed() {
    let fake = Fake::new();
    fake.missing(&["openmpi"]);
    fake.set("block", "build");
    let (outcome, progress) = set_up(&fake, Some("blocked")).await;
    assert_eq!(outcome, Outcome::Cancelled);
    let log = fake.log();
    assert_eq!(
        log.last().map(String::as_str),
        Some("pacman -Rs --noconfirm openmpi")
    );
    assert!(!log.iter().any(|l| l.starts_with("pacman -U")));
    assert!(progress
        .tail
        .iter()
        .any(|l| l == "Removed the packages this setup installed."));
    assert!(fake.tmp_is_empty());
}

#[tokio::test]
async fn cancel_while_installing_libraries_waits_then_puts_them_back() {
    // Installing can't be stopped part-way; the cancel takes effect after.
    let fake = Fake::new();
    fake.missing(&["openmpi"]);
    fake.set("block", "install-libraries-briefly");
    let (outcome, _) = set_up(&fake, Some("blocked")).await;
    assert_eq!(outcome, Outcome::Cancelled);
    let log = fake.log();
    assert_eq!(
        log.last().map(String::as_str),
        Some("pacman -Rs --noconfirm openmpi"),
        "{log:?}"
    );
    assert!(!log
        .iter()
        .any(|l| l.starts_with("makepkg --nocolor --check")));
}

#[tokio::test]
async fn cancel_during_the_installation_lets_it_finish() {
    let fake = Fake::new();
    fake.set("block", "install-briefly");
    let (outcome, _) = set_up(&fake, Some("blocked")).await;
    assert_eq!(outcome, Outcome::Installed);
    assert!(fake.tmp_is_empty());
}

#[tokio::test]
async fn a_closed_admin_prompt_runs_nothing() {
    let mut fake = Fake::new();
    fake.admin = Admin::Exits(126);
    assert_eq!(set_up(&fake, None).await.0, Outcome::Dismissed);
    assert!(fake.log().is_empty());
}

#[test]
fn arch_can_be_set_up_with_its_own_steps() {
    assert!(Distro::Arch.can_set_up());
    let (_, steps) = script(&Distro::Arch, &Paths::default()).unwrap();
    assert_eq!(steps, &ARCH_STEPS);
    // Only the two downloads may pass when tried again later.
    let downloads: Vec<bool> = ARCH_STEPS.iter().map(|s| s.downloads).collect();
    assert_eq!(downloads, [true, true, false, false, false]);
    let cancels: Vec<bool> = ARCH_STEPS.iter().map(|s| s.can_cancel).collect();
    assert_eq!(cancels, [true, true, false, true, false]);
    // A label both systems use means the same kind of step.
    for step in UBUNTU_STEPS.iter().chain(&ARCH_STEPS) {
        assert_eq!(step_named(step.label), Some(*step), "{}", step.label);
    }
    assert_eq!(step_named("Asking for the admin password"), None);
}

#[test]
fn the_recipe_is_the_pinned_pack_with_arch_libraries_and_a_library_check() {
    let field = |name: &str| {
        PKGBUILD
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{name}=")))
            .unwrap_or_else(|| panic!("no {name}"))
            .to_owned()
    };
    assert_eq!(field("pkgname"), ARCH_PACKAGE);
    assert_eq!(field("_pack"), PACK);
    assert!(PKGBUILD.contains("/dists/resolute/main/binary-amd64/openfoam14_${_pack}_amd64.deb"));
    // The SHA-256 openfoam.org's signed index gives for that file.
    assert!(PKGBUILD.contains(
        "sha256sums=('a8f00077c7b14054cce2689eb91cdcfb7f7497045b88cc91568fb173dd55fba7'"
    ));
    let depends: Vec<String> = field("depends")
        .trim_matches(|c| c == '(' || c == ')')
        .split_whitespace()
        .map(|d| d.trim_matches('\'').to_owned())
        .collect();
    assert_eq!(depends, ARCH_DEPENDS);
    assert!(PKGBUILD.contains("bash check-libraries.sh"));
    assert!(
        PKGBUILD.contains("lib/paraview-*"),
        "ParaView plugins are kept"
    );
}

#[test]
fn the_installed_pack_is_read_from_pacman() {
    assert_eq!(
        arch_installed_pack("openfoam14-bin 14.20261008-1\n"),
        Some("20261008".into())
    );
    assert_eq!(
        arch_installed_pack("openfoam14-bin 1:14.20270101-3"),
        Some("20270101".into())
    );
    assert_eq!(arch_installed_pack("openfoam14-binx 14.20261008-1"), None);
    assert_eq!(arch_installed_pack(""), None);
    assert!(is_older(
        &arch_installed_pack("openfoam14-bin 14.20260714-1").unwrap(),
        PACK
    ));
}

#[test]
fn the_source_built_aur_package_is_found_where_it_installs() {
    // The AUR's source-built openfoam-org installs OpenFOAM 14 under
    // /opt/OpenFOAM/OpenFOAM-14 (its PKGBUILD's package()); the app
    // already looks there, and finds this setup's package first.
    let candidates = crate::launch::candidates(None);
    let at = |p: &str| candidates.iter().position(|c| c == Path::new(p));
    let source_built = at("/opt/OpenFOAM/OpenFOAM-14/etc/bashrc").expect("not looked for");
    assert!(at(BASHRC).unwrap() < source_built);
}
