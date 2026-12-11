//! Set up solver (docs/adr/0018): install openfoam.org's pinned OpenFOAM
//! with one admin prompt, show its progress, and let it be cancelled.
//!
//! Finding OpenFOAM stays with [`crate::launch`] (Preferences → OpenFOAM,
//! an already loaded environment, or a common install location): this
//! module only says whether the install it selected is supported, and
//! installs the pinned package when the user asks.
//!
//! On Ubuntu the setup installs openfoam.org's apt package; on Arch it
//! builds the solver package (`packaging/aur/openfoam14-bin`) as the user
//! and installs it with pacman.
//!
//! Every system command goes through one seam, [`Host`]: which system this
//! is, which version of the solver package is installed, and the command
//! that runs one script with administrator rights. The whole setup is that
//! one script, so it asks for the admin password once. Tests replace the
//! host and run the real script, unprivileged, against stand-in commands.
//!
//! The script reports to Fluidcraft on its standard output: `fluidcraft:`
//! lines name the step that starts and how it ended; the package manager's
//! own lines are shown as they come. Fluidcraft cancels by closing the
//! script's standard input (it can't signal a process that runs as root):
//! the script then stops the running step, puts back what it changed and
//! exits. The installing step itself is never interrupted.
use crate::launch::Install;
use crate::of::install::{InstallInfo, Support};
use anyhow::Result;
use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;

/// openfoam.org's Ubuntu package of the supported release.
pub const PACKAGE: &str = "openfoam14";
/// The pinned pack: the package version this Fluidcraft installs.
pub const PACK: &str = "20261008";
/// Where the package puts OpenFOAM's environment file; one of the
/// locations [`crate::launch::candidates`] already looks in.
pub const BASHRC: &str = "/opt/openfoam14/etc/bashrc";
/// openfoam.org's apt repository. Plain http: its package files redirect
/// to an http mirror, and apt refuses a redirect from https to http. apt
/// checks every file against the repository's signed index instead.
pub const REPOSITORY: &str = "http://dl.openfoam.org/ubuntu";
/// The key openfoam.org signs its repository with (fingerprint
/// 678184F120A87A475F6569726C0DAC728B29D817), from dl.openfoam.org/gpg.key.
/// It is written into the package source, so apt trusts it for that
/// source only.
pub const SIGNING_KEY: &str = include_str!("../data/openfoam-org.asc");
/// Debian's name for this system's architecture (`dpkg
/// --print-architecture`), the one Fluidcraft was built for. The package
/// source names it: openfoam.org's Release file has no `Architectures`
/// field, so apt would take every architecture as offered, and on an
/// Ubuntu with the amd64v3 architecture variant enabled it would read
/// only the (missing) `binary-amd64v3` lists in place of `binary-amd64`
/// (apt 3.2.0, `apt-pkg/acquire-item.cc`). Named, apt reads the
/// `binary-amd64` lists; amd64 packages install on an amd64v3 system.
pub const ARCHITECTURE: Option<&str> = if cfg!(target_arch = "x86_64") {
    Some("amd64")
} else if cfg!(target_arch = "aarch64") {
    Some("arm64")
} else {
    None
};
/// The package source file the setup writes under `sources.list.d`.
pub const SOURCES_FILE: &str = "fluidcraft-openfoam.sources";
/// About how much the setup downloads and how much space the solver takes
/// (openfoam.org's package index for pack 20261008), for the offer's text.
pub const DOWNLOAD_MB: u32 = 130;
pub const INSTALLED_MB: u32 = 700;

/// The Arch solver package (docs/adr/0018): openfoam.org's Ubuntu 26.04
/// package of the pinned pack, repackaged on the user's machine. Set up
/// solver builds it from this recipe, the same one the AUR has.
pub const ARCH_PACKAGE: &str = "openfoam14-bin";
/// The package's recipe (`packaging/aur/openfoam14-bin`).
pub const PKGBUILD: &str = include_str!("../packaging/aur/openfoam14-bin/PKGBUILD");
/// Its library check, run when it is built.
pub const CHECK_LIBRARIES: &str =
    include_str!("../packaging/aur/openfoam14-bin/check-libraries.sh");
/// The Arch packages the solver needs: the recipe's `depends`. They are
/// installed before the build, so its library check finds them.
pub const ARCH_DEPENDS: [&str; 7] = [
    "bash", "glibc", "gcc-libs", "libgomp", "zlib", "openmpi", "scotch",
];
/// What makepkg needs to build the package that a base system lacks
/// (base-devel's `fakeroot`). Removed again after the build if the setup
/// installed it.
pub const ARCH_BUILD_TOOLS: [&str; 1] = ["fakeroot"];

/// The Linux system Fluidcraft runs on, from `os-release`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Distro {
    /// Ubuntu: its version ("26.04") and code name ("resolute").
    Ubuntu {
        version: String,
        codename: String,
    },
    Arch,
    /// Anything else: its `PRETTY_NAME` or `ID`.
    Other(String),
}

impl Distro {
    /// The system an `os-release` file describes (os-release(5)).
    pub fn parse(os_release: &str) -> Self {
        let field = |name: &str| {
            os_release.lines().find_map(|line| {
                let value = line.trim().strip_prefix(name)?.strip_prefix('=')?;
                Some(
                    value
                        .trim()
                        .trim_matches(|c| c == '"' || c == '\'')
                        .to_owned(),
                )
            })
        };
        match field("ID").as_deref() {
            Some("ubuntu") => Self::Ubuntu {
                version: field("VERSION_ID").unwrap_or_default(),
                codename: field("VERSION_CODENAME")
                    .or_else(|| field("UBUNTU_CODENAME"))
                    .unwrap_or_default(),
            },
            Some("arch") => Self::Arch,
            id => Self::Other(
                field("PRETTY_NAME")
                    .or(id.map(str::to_owned))
                    .unwrap_or_else(|| "this system".into()),
            ),
        }
    }

    /// This computer's system: `/etc/os-release`, else `/usr/lib/os-release`.
    pub fn host() -> Self {
        let text = ["/etc/os-release", "/usr/lib/os-release"]
            .iter()
            .find_map(|path| std::fs::read_to_string(path).ok())
            .unwrap_or_default();
        Self::parse(&text)
    }

    /// Variables to set before the OpenFOAM environment loads on this
    /// system, unless the user set them. Ubuntu 26.04, the newest LTS
    /// today: OpenFOAM hangs while it starts unless hwloc's OpenGL
    /// component is turned off (docs/adr/0018).
    pub fn environment_defaults(&self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Ubuntu { version, .. } if version == "26.04" => {
                &[(crate::launch::HWLOC_VAR, crate::launch::HWLOC_WITHOUT_GL)]
            }
            _ => &[],
        }
    }

    /// Whether Set up solver can install the solver here.
    pub fn can_set_up(&self) -> bool {
        match self {
            Self::Ubuntu { codename, .. } => !codename.is_empty(),
            Self::Arch => true,
            Self::Other(_) => false,
        }
    }
}

/// One step of the setup, as its progress names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub label: &'static str,
    /// Cancel stops this step. The installing step runs to its end.
    pub can_cancel: bool,
    /// The step downloads: a failure may be the server or the network, and
    /// trying again later can pass.
    pub downloads: bool,
}

/// The Ubuntu setup's steps, in order. The script names them by number.
pub const UBUNTU_STEPS: [Step; 5] = [
    Step {
        label: "Adding openfoam.org's package source",
        can_cancel: true,
        downloads: false,
    },
    Step {
        label: "Reading the package lists",
        can_cancel: true,
        downloads: true,
    },
    Step {
        label: "Downloading OpenFOAM 14",
        can_cancel: true,
        downloads: true,
    },
    Step {
        label: "Installing OpenFOAM 14 (this can't be stopped part-way)",
        can_cancel: false,
        downloads: false,
    },
    Step {
        label: "Holding OpenFOAM 14 at this version",
        can_cancel: false,
        downloads: false,
    },
];

/// The Arch setup's steps, in order. The package is built as the user
/// (makepkg refuses root) inside the one admin script.
pub const ARCH_STEPS: [Step; 5] = [
    Step {
        label: "Downloading OpenFOAM 14",
        can_cancel: true,
        downloads: true,
    },
    Step {
        label: "Downloading the libraries OpenFOAM needs",
        can_cancel: true,
        downloads: true,
    },
    Step {
        label: "Installing the libraries OpenFOAM needs (this can't be stopped part-way)",
        can_cancel: false,
        downloads: false,
    },
    Step {
        label: "Building the solver package and checking its libraries",
        can_cancel: true,
        downloads: false,
    },
    Step {
        label: "Installing OpenFOAM 14 (this can't be stopped part-way)",
        can_cancel: false,
        downloads: false,
    },
];

/// The setup step a progress label names, on any system. A label two
/// systems share means the same kind of step on both.
pub fn step_named(label: &str) -> Option<Step> {
    UBUNTU_STEPS
        .iter()
        .chain(ARCH_STEPS.iter())
        .copied()
        .find(|s| s.label == label)
}

/// Where the script works. Fixed on a real system; tests point it at a
/// temporary folder and stand-in commands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paths {
    /// apt's configuration folder.
    pub apt: PathBuf,
    /// `PATH` inside the script (the admin prompt clears the environment).
    pub path: String,
    /// Arch: the folder the package is built in, in a new folder of its
    /// own that the setup removes again.
    pub build: PathBuf,
}

impl Default for Paths {
    fn default() -> Self {
        Self {
            apt: PathBuf::from("/etc/apt"),
            path: "/usr/sbin:/usr/bin:/sbin:/bin".into(),
            // Not /tmp: that is memory on Arch, and the build needs about
            // 1 GB for a few minutes.
            build: PathBuf::from("/var/tmp"),
        }
    }
}

/// The deb822 package source for openfoam.org's repository on `codename`,
/// for this system's [`ARCHITECTURE`], trusting only openfoam.org's key
/// for it (sources.list(5), Signed-By with an embedded key block: an empty
/// line is written as " .").
pub fn sources_entry(codename: &str) -> String {
    let key: String = SIGNING_KEY
        .lines()
        .map(|line| match line.trim_end() {
            "" => " .\n".to_owned(),
            line => format!(" {line}\n"),
        })
        .collect();
    let architectures = ARCHITECTURE
        .map(|arch| format!("Architectures: {arch}\n"))
        .unwrap_or_default();
    format!(
        "# Added by Fluidcraft's Set up solver: openfoam.org's OpenFOAM packages.\n\
         Types: deb\nURIs: {REPOSITORY}\nSuites: {codename}\nComponents: main\n\
         {architectures}Signed-By:\n{key}"
    )
}

/// `text` as one single-quoted shell word.
fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// The one script the Ubuntu setup runs as root.
///
/// 1. Adds openfoam.org's package source, unless the system already has
///    one for dl.openfoam.org (a second entry with another key would make
///    apt refuse both). A source this run added is removed again if the
///    setup is cancelled or fails before installing.
/// 2. `apt-get update`.
/// 3. Lifts a hold on the package (an upgrade), put back on cancel or
///    failure, then downloads the pinned version without installing it.
/// 4. Installs the pinned version without recommended packages.
/// 5. Holds it with `apt-mark hold`.
pub fn ubuntu_script(codename: &str, paths: &Paths) -> String {
    let apt = paths.apt.to_string_lossy();
    let install = format!(
        "apt-get -y --no-install-recommends -o APT::Status-Fd=1 -o DPkg::Lock::Timeout=120 install {PACKAGE}={PACK}"
    );
    format!(
        r#"set -u
# Fluidcraft may quit while this runs; writing to its closed output must
# not stop the setup (an ignored signal stays ignored in apt-get and dpkg).
trap '' PIPE
PATH={path}; export PATH
DEBIAN_FRONTEND=noninteractive; export DEBIAN_FRONTEND
LC_ALL=C.UTF-8; export LC_ALL
apt_dir={apt}
sources="$apt_dir/sources.list.d/{SOURCES_FILE}"
entry={entry}
created=0; unheld=0; cancelled=0; busy=0; child=; step=0
say() {{ printf 'fluidcraft:%s\n' "$*"; }}
stop() {{
  if [ "$busy" = 1 ]; then say "cannot-cancel"; return; fi
  cancelled=1
  if [ -n "$child" ]; then kill "$child" 2>/dev/null; fi
}}
trap stop TERM
# Fluidcraft closes this script's input to cancel it. A background job's
# input is /dev/null unless redirected, so the watcher gets it as fd 3.
exec 3<&0 0</dev/null
( cat <&3 >/dev/null; kill -TERM $$ ) >/dev/null 2>&1 &
watcher=$!
exec 3<&-
put_back() {{
  if [ "$unheld" = 1 ]; then apt-mark hold {PACKAGE} >/dev/null 2>&1; fi
  if [ "$created" = 1 ]; then rm -f "$sources"; say "removed-source"; fi
}}
finish() {{ kill "$watcher" 2>/dev/null; exit "$1"; }}
check() {{
  if [ "$cancelled" = 1 ]; then put_back; say "cancelled"; finish 130; fi
}}
run() {{
  "$@" &
  child=$!
  wait "$child"; status=$?
  while kill -0 "$child" 2>/dev/null; do wait "$child"; status=$?; done
  child=
  check
  if [ "$status" != 0 ]; then
    if [ "$busy" = 0 ]; then put_back; fi
    say "failed $step"; finish 1
  fi
}}
begin() {{ step=$1; check; say "step $1"; }}
write_source() {{
  umask 022
  printf '%s' "$entry" > "$sources.new" && mv -f "$sources.new" "$sources"
}}
say "started"

begin 1
if [ -e "$sources" ] || ! grep -rqsE '^[^#]*dl\.openfoam\.org/ubuntu' "$apt_dir/sources.list" "$apt_dir/sources.list.d"; then
  [ -e "$sources" ] || created=1
  run write_source
else
  echo "openfoam.org's package source is already set up."
fi

begin 2
run apt-get -o DPkg::Lock::Timeout=120 update

begin 3
if apt-mark showhold | grep -qx {PACKAGE}; then
  unheld=1
  run apt-mark unhold {PACKAGE}
fi
run {install} --download-only

# Installing cannot be stopped: from the start of this step a cancel
# takes no effect until the install and the hold are done. Setting busy
# before the step is announced closes the window where a quit asked for
# as step 4 begins would still abort after the install had run.
busy=1
begin 4
run {install}

begin 5
run apt-mark hold {PACKAGE}
say "done"
finish 0
"#,
        path = quote(&paths.path),
        apt = quote(&apt),
        entry = quote(&sources_entry(codename)),
    )
}

/// The one script the Arch setup runs as root. makepkg runs as the user
/// (`setpriv`), in a new folder under [`Paths::build`] that only the script
/// writes the recipe into; every other step is pacman's.
///
/// 1. Downloads openfoam.org's package and checks its pinned SHA-256
///    (`makepkg --verifysource`).
/// 2. Downloads the Arch packages the solver needs and the build tools,
///    if any are missing (`pacman -T`, then `pacman -Sw`). It never
///    refreshes the package lists: `-Sy` without `-u` is a partial upgrade.
/// 3. Installs them as dependencies.
/// 4. Builds the package and runs its library check. If this fails or is
///    cancelled, the packages step 3 installed are removed again.
/// 5. Installs it with `pacman -U`, then removes build tools step 3
///    installed.
///
/// The build folder is removed however it ends. Commands run in their own
/// process group, so cancel stops makepkg's download too.
pub fn arch_script(paths: &Paths) -> String {
    format!(
        r#"set -u
# Fluidcraft may quit while this runs; writing to its closed output must
# not stop the setup.
trap '' PIPE
umask 022
PATH={path}; export PATH
LC_ALL=C.UTF-8; export LC_ALL
parent={parent}
recipe={recipe}
check_libraries={check_libraries}
needs={needs}
tools={tools}
package_name={package_name}; package_version={package_version}
build=; copy=; missing=; installed=; built_with=
cancelled=0; pending=0; busy=0; child=; step=0
say() {{ printf 'fluidcraft:%s\n' "$*"; }}
stop() {{
  if [ "$busy" = 1 ]; then pending=1; say "cannot-cancel"; return; fi
  cancelled=1
  if [ -n "$child" ]; then
    kill -s TERM -- "-$child" 2>/dev/null || kill -s TERM "$child" 2>/dev/null
  fi
}}
trap stop TERM
# Fluidcraft closes this script's input to cancel it. A background job's
# input is /dev/null unless redirected, so the watcher gets it as fd 3.
exec 3<&0 0</dev/null
( cat <&3 >/dev/null; kill -TERM $$ ) >/dev/null 2>&1 &
watcher=$!
exec 3<&-
put_back() {{
  if [ -n "$installed" ]; then
    # shellcheck disable=SC2086
    pacman -Rs --noconfirm $installed >/dev/null 2>&1
    installed=
    say "removed-packages"
  fi
}}
finish() {{
  cd /
  if [ -n "$build" ]; then rm -rf "$build"; fi
  if [ -n "$copy" ]; then rm -rf "$copy"; fi
  kill "$watcher" 2>/dev/null
  exit "$1"
}}
check() {{
  if [ "$cancelled" = 1 ]; then put_back; say "cancelled"; finish 130; fi
}}
fail() {{
  if [ "$busy" = 0 ]; then put_back; fi
  say "failed $step"; finish 1
}}
# Runs a command; cancel stops its process group (see in_group).
run() {{
  "$@" &
  child=$!
  wait "$child"; status=$?
  while kill -0 "$child" 2>/dev/null; do wait "$child"; status=$?; done
  child=
  check
  if [ "$status" != 0 ]; then fail; fi
}}
# Runs a command in a process group of its own, the background job's own
# process (exec), so cancel stops it and what it started, such as
# makepkg's download.
in_group() {{ exec setsid "$@"; }}
# Runs makepkg as nobody (makepkg refuses root), in the build folder, with
# only makepkg's system configuration and everything it writes in the build
# folder. The user's account never builds: a process of the user's could
# change the recipe or the sources while makepkg runs.
makepkg_as_builder() {{
  exec setsid setpriv --reuid="$builder" --regid="$builder_group" --clear-groups --reset-env -- \
    env -i PATH="$PATH" HOME="$build" LC_ALL=C.UTF-8 TMPDIR="$build" \
    XDG_CONFIG_HOME="$build/.config" XDG_CACHE_HOME="$build/.cache" GNUPGHOME="$build/.gnupg" \
    BUILDDIR="$build" PKGDEST="$build" SRCDEST="$build" SRCPKGDEST="$build" LOGDEST="$build" \
    makepkg --nocolor "$@"
}}
begin() {{ step=$1; check; say "step $1"; }}
# The end of a part that can't be stopped: a cancel asked for during it
# takes effect now.
unbusy() {{ busy=0; if [ "$pending" = 1 ]; then cancelled=1; check; fi; }}
say "started"

begin 1
builder=$(id -u nobody) && builder_group=$(id -g nobody) || fail
# A new folder (mktemp -d: mode 0700) that only nobody can open, with this
# Fluidcraft's own recipe and library check in it, written by root.
build=$(mktemp -d "$parent/fluidcraft-solver.XXXXXX") || fail
chmod 700 "$build" || fail
printf '%s' "$recipe" > "$build/PKGBUILD" || fail
printf '%s' "$check_libraries" > "$build/check-libraries.sh" || fail
chown "$builder:$builder_group" "$build" || fail
cd "$build" || fail
run makepkg_as_builder --verifysource --nodeps

begin 2
# shellcheck disable=SC2086
missing=$(pacman -T $needs $tools)
if [ -n "$missing" ]; then
  # shellcheck disable=SC2086
  run in_group pacman -Sw --noconfirm --needed $missing
fi

begin 3
if [ -n "$missing" ]; then
  busy=1
  installed=$missing
  # shellcheck disable=SC2086
  run pacman -S --noconfirm --needed --asdeps $missing
  unbusy
fi

begin 4
run makepkg_as_builder --check --nosign --noconfirm
package=$(makepkg_as_builder --packagelist | head -n 1) || fail
if [ ! -f "$package" ]; then
  echo "makepkg didn't make $package" >&2
  fail
fi
# Root installs only its own copy, in a folder only root can change, and
# only once that copy's .PKGINFO names the pinned solver package.
copy=$(mktemp -d "$parent/fluidcraft-package.XXXXXX") || fail
case "${{package##*/}}" in
  "$package_name"-*) copied="$copy/${{package##*/}}" ;;
  *) echo "makepkg named its package $package" >&2; fail ;;
esac
run cp -- "$package" "$copied"
found=$(pacman -Qp "$copied" 2>/dev/null)
if [ "$found" != "$package_name $package_version" ]; then
  echo "The built package is ${{found:-unreadable}}, not $package_name $package_version, so it wasn't installed." >&2
  fail
fi
for tool in $tools; do
  case " $(echo $missing) " in *" $tool "*) built_with="$built_with $tool" ;; esac
done

begin 5
busy=1
run pacman -U --noconfirm "$copied"
installed=
if [ -n "$built_with" ]; then
  # shellcheck disable=SC2086
  pacman -Rs --noconfirm $built_with >/dev/null 2>&1 || echo "Couldn't remove the build tools:$built_with" >&2
fi
say "done"
finish 0
"#,
        path = quote(&paths.path),
        parent = quote(&paths.build.to_string_lossy()),
        recipe = quote(PKGBUILD),
        check_libraries = quote(CHECK_LIBRARIES),
        needs = quote(&ARCH_DEPENDS.join(" ")),
        tools = quote(&ARCH_BUILD_TOOLS.join(" ")),
        package_name = quote(ARCH_PACKAGE),
        package_version = quote(&arch_package_version()),
    )
}

/// The solver package's full version, `pkgver-pkgrel`, as its recipe
/// gives it and its `.PKGINFO` names it.
pub fn arch_package_version() -> String {
    let field = |name: &str| {
        PKGBUILD
            .lines()
            .find_map(|l| l.strip_prefix(name)?.strip_prefix('='))
            .unwrap_or_default()
    };
    let pkgver = field("pkgver").replace("${_pack}", PACK);
    format!("{pkgver}-{}", field("pkgrel"))
}

/// The script that sets up the solver on `distro`, if Fluidcraft can.
pub fn script(distro: &Distro, paths: &Paths) -> Option<(String, &'static [Step])> {
    match distro {
        Distro::Ubuntu { codename, .. } if distro.can_set_up() => {
            Some((ubuntu_script(codename, paths), &UBUNTU_STEPS))
        }
        Distro::Arch => Some((arch_script(paths), &ARCH_STEPS)),
        _ => None,
    }
}

/// The seam between the setup and the system: the system's name, the
/// installed solver package, and the admin prompt. Everything the setup
/// runs on the system goes through it.
pub trait Host: Send + Sync {
    fn distro(&self) -> Distro;
    /// The installed version of the solver package, if it is installed.
    /// Runs without admin rights.
    fn installed_pack(&self) -> Option<String>;
    /// The command that runs `sh -c script` with administrator rights,
    /// asking for them once.
    fn as_admin(&self, script: &str) -> std::process::Command;
    /// Where the script works.
    fn paths(&self) -> Paths {
        Paths::default()
    }
}

/// How the real host gets administrator rights.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Elevation {
    /// The desktop's password prompt (polkit's `pkexec`): the dialog
    /// names the program to run, here `/bin/sh`.
    Pkexec,
    /// `sudo -n`: never asks; for headless runs where sudo needs no password.
    Sudo,
    /// Fluidcraft already runs as root.
    AlreadyRoot,
}

impl Elevation {
    /// pkexec, or nothing when already root.
    pub fn for_this_process() -> Self {
        // SAFETY: geteuid has no preconditions.
        if unsafe { libc::geteuid() } == 0 {
            Self::AlreadyRoot
        } else {
            Self::Pkexec
        }
    }
}

/// This computer.
#[derive(Clone, Debug)]
pub struct System {
    pub elevation: Elevation,
}

impl Default for System {
    fn default() -> Self {
        Self {
            elevation: Elevation::for_this_process(),
        }
    }
}

impl Host for System {
    fn distro(&self) -> Distro {
        Distro::host()
    }

    fn installed_pack(&self) -> Option<String> {
        /// What `program args` prints, without its errors.
        fn output(program: &str, args: &[&str]) -> Option<String> {
            let mut command = std::process::Command::new(program);
            command.args(args).stdin(Stdio::null());
            let output = crate::run_log::output(&mut command).ok()?;
            Some(String::from_utf8_lossy(&output.stdout).into_owned())
        }
        match self.distro() {
            Distro::Ubuntu { .. } => installed_version(&output(
                "dpkg-query",
                &["-W", "-f", "${db:Status-Abbrev}|${Version}", PACKAGE],
            )?),
            Distro::Arch => arch_installed_pack(&output("pacman", &["-Q", ARCH_PACKAGE])?),
            Distro::Other(_) => None,
        }
    }

    fn as_admin(&self, script: &str) -> std::process::Command {
        let shell = ["/bin/sh", "-c", script, "fluidcraft-solver-setup"];
        let mut command = match self.elevation {
            // No text prompt of pkexec's own: without the desktop's
            // password dialog it fails rather than waiting for input.
            Elevation::Pkexec => {
                let mut command = std::process::Command::new("pkexec");
                command.arg("--disable-internal-agent");
                command
            }
            Elevation::Sudo => {
                let mut command = std::process::Command::new("sudo");
                command.args(["-n", "--"]);
                command
            }
            Elevation::AlreadyRoot => {
                let mut command = std::process::Command::new(shell[0]);
                command.args(&shell[1..]);
                return command;
            }
        };
        command.args(shell);
        command
    }
}

/// The version in `dpkg-query -f '${db:Status-Abbrev}|${Version}'`
/// output, when the package is installed ("ii ").
pub fn installed_version(output: &str) -> Option<String> {
    let (status, version) = output.trim().split_once('|')?;
    (status.trim() == "ii" && !version.is_empty()).then(|| version.to_owned())
}

/// The pack of the Arch solver package in `pacman -Q openfoam14-bin`
/// output ("openfoam14-bin 14.20261008-1" → "20261008").
pub fn arch_installed_pack(output: &str) -> Option<String> {
    let version = output
        .trim()
        .strip_prefix(ARCH_PACKAGE)?
        .strip_prefix(' ')?;
    let pkgver = version.rsplit_once('-').map_or(version, |(v, _)| v);
    let pack = pkgver.split_once(':').map_or(pkgver, |(_, v)| v);
    let pack = pack.strip_prefix("14.")?;
    (!pack.is_empty()).then(|| pack.to_owned())
}

/// Whether pack `installed` is older than `pinned`. Packs are dates
/// (YYYYMMDD); anything else is not compared.
pub fn is_older(installed: &str, pinned: &str) -> bool {
    fn date(v: &str) -> bool {
        v.len() == 8 && v.bytes().all(|b| b.is_ascii_digit())
    }
    date(installed) && date(pinned) && installed < pinned
}

/// What Fluidcraft has to solve with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Solver {
    /// A supported OpenFOAM is selected.
    Ready,
    /// None is selected, or the selected one is missing.
    Missing,
    /// The selected OpenFOAM isn't supported; the text says why.
    Unsupported(String),
    /// The pinned package is installed and selected, at an older pack than
    /// this Fluidcraft pins. It keeps working until the user upgrades it.
    Outdated { installed: String },
}

impl Solver {
    /// Whether Set up solver should be offered at start.
    pub fn needs_setup(&self) -> bool {
        matches!(self, Self::Missing | Self::Unsupported(_))
    }
}

/// The state of the OpenFOAM [`crate::launch`] selected. `installed` is the
/// installed pack of the solver package ([`Host::installed_pack`]); it is
/// only asked for when the selected install is that package.
pub fn status(install: &Install, installed: impl FnOnce() -> Option<String>) -> Solver {
    let bashrc = match install {
        Install::Preferred(path) | Install::Detected(path) => path.clone(),
        Install::Inherited => match std::env::var_os(crate::launch::PROJECT_DIR_VAR) {
            Some(dir) => PathBuf::from(dir).join("etc/bashrc"),
            None => return Solver::Missing,
        },
        Install::None => return Solver::Missing,
    };
    let Some(info) = InstallInfo::read(&bashrc) else {
        return Solver::Missing;
    };
    match info.support() {
        Support::Supported if bashrc == Path::new(BASHRC) => match installed() {
            Some(pack) if is_older(&pack, PACK) => Solver::Outdated { installed: pack },
            _ => Solver::Ready,
        },
        Support::Supported => Solver::Ready,
        Support::NotVerified(text) | Support::Unsupported(text) => Solver::Unsupported(text),
    }
}

/// How a setup ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The pinned solver is installed and held.
    Installed,
    /// Cancelled before installing; what the setup changed was put back.
    Cancelled,
    /// The admin password prompt was closed: nothing ran.
    Dismissed,
    /// No admin rights could be had (no password prompt available, or
    /// this account may not install software): nothing ran.
    NotAllowed(String),
    /// Fluidcraft can't set up the solver on this system.
    Unsupported(Distro),
    /// A step failed. `installing` says whether it failed while the
    /// package was being installed (the system may need the setup again);
    /// before that, what the setup changed was put back.
    Failed {
        step: Option<&'static str>,
        installing: bool,
        /// It failed while downloading ([`Step::downloads`]).
        downloading: bool,
        detail: String,
    },
    /// The package lists were read, but openfoam.org's package source
    /// doesn't list the pinned package for this system: trying again
    /// won't help. Nothing was installed, and what the setup changed was
    /// put back. apt's own words.
    NotOffered(String),
}

impl Distro {
    /// The system's name for a sentence: "Ubuntu 26.04", "Arch Linux".
    pub fn name(&self) -> String {
        match self {
            Self::Ubuntu { version, .. } if !version.is_empty() => format!("Ubuntu {version}"),
            Self::Ubuntu { .. } => "Ubuntu".into(),
            Self::Arch => "Arch Linux".into(),
            Self::Other(name) => name.clone(),
        }
    }
}

impl Outcome {
    /// What happened, in one sentence.
    pub fn headline(&self) -> String {
        match self {
            Self::Installed => "OpenFOAM 14 is set up. Meshing and solving use it now.".into(),
            Self::Cancelled => "Set up solver was cancelled.".into(),
            Self::Dismissed => "The admin password prompt was closed, so nothing changed.".into(),
            Self::NotAllowed(_) => {
                "Fluidcraft couldn't get admin rights, so nothing changed.".into()
            }
            Self::Unsupported(distro) => {
                format!(
                    "Set up solver works on Ubuntu and Arch Linux, not on {}.",
                    distro.name()
                )
            }
            Self::Failed {
                step: Some(step), ..
            } => {
                format!("Set up solver failed at this step: {step}.")
            }
            Self::Failed { step: None, .. } => "Set up solver failed.".into(),
            Self::NotOffered(_) => format!(
                "openfoam.org's package source doesn't offer OpenFOAM {} for this system.",
                crate::of::install::SUPPORTED_RELEASE
            ),
        }
    }

    /// What it means for the user, and what to do.
    pub fn explanation(&self) -> Option<String> {
        match self {
            Self::Installed | Self::Dismissed => None,
            Self::Cancelled => Some("Nothing was installed, and what the setup changed was put back.".into()),
            Self::NotAllowed(_) => Some(
                "Set up solver needs the password of an account that may install software.".into(),
            ),
            Self::Unsupported(_) => Some(format!(
                "Install openfoam.org OpenFOAM {} from openfoam.org, then choose it in Preferences → OpenFOAM.",
                crate::of::install::SUPPORTED_RELEASE
            )),
            Self::Failed { installing: true, .. } => Some(
                "The installation stopped part-way. Run Set up solver again to repair it.".into(),
            ),
            Self::Failed { installing: false, .. } => Some(
                "Nothing was installed, and what the setup changed was put back.".into(),
            ),
            Self::NotOffered(_) => Some(format!(
                "Nothing was installed, and what the setup changed was put back. Trying again won't help. Install openfoam.org OpenFOAM {} from openfoam.org, then choose it in Preferences → OpenFOAM.",
                crate::of::install::SUPPORTED_RELEASE
            )),
        }
    }

    /// Whether a download failed (the package lists or the package): the
    /// server or the network, so trying again later can pass. Nothing was
    /// installed, and what the setup changed was put back.
    pub fn download_failed(&self) -> bool {
        matches!(
            self,
            Self::Failed {
                downloading: true,
                ..
            }
        )
    }

    /// The system's own words, if any.
    pub fn detail(&self) -> Option<&str> {
        match self {
            Self::NotAllowed(detail) | Self::Failed { detail, .. } | Self::NotOffered(detail)
                if !detail.is_empty() =>
            {
                Some(detail)
            }
            _ => None,
        }
    }
}

/// Lines of the script's errors kept for a failure's detail.
const DETAIL_LINES: usize = 4;

enum Line {
    Out(String),
    Err(String),
}

/// What the script reported, as it reported it.
#[derive(Default)]
struct Report {
    started: bool,
    done: bool,
    cancelled: bool,
    failed_step: Option<usize>,
    step: Option<usize>,
    errors: std::collections::VecDeque<String>,
    /// apt said the package source doesn't list the package
    /// ([`not_offered`]).
    not_offered: bool,
}

/// Whether an apt error line says the package (or its pinned version)
/// isn't in the package lists: apt 3.2.0's `apt-pkg/cacheset.cc` and
/// `apt-private/private-cacheset.cc` (English: the script sets
/// `LC_ALL=C.UTF-8`).
fn not_offered(line: &str) -> bool {
    let Some(error) = line.trim().strip_prefix("E: ") else {
        return false;
    };
    error.starts_with("Unable to locate package ")
        || (error.starts_with("Version '") && error.ends_with("' was not found"))
        || (error.starts_with("Package '") && error.ends_with("' has no installation candidate"))
}

impl Report {
    fn take(&mut self, line: Line, steps: &[Step]) {
        match line {
            Line::Out(line) => match line.strip_prefix("fluidcraft:") {
                Some("started") => self.started = true,
                Some("done") => self.done = true,
                Some("cancelled") => self.cancelled = true,
                Some("removed-source") => {
                    crate::progress::feed(b"Removed the package source this setup added.\n")
                }
                Some("removed-packages") => {
                    crate::progress::feed(b"Removed the packages this setup installed.\n")
                }
                Some("cannot-cancel") => crate::progress::feed(
                    b"The installation can't be stopped part-way; it continues to its end.\n",
                ),
                Some(other) => {
                    let number = |prefix| {
                        other
                            .strip_prefix(prefix)
                            .and_then(|n: &str| n.trim().parse::<usize>().ok())
                            .filter(|n| (1..=steps.len()).contains(n))
                    };
                    if let Some(n) = number("step ") {
                        self.step = Some(n);
                        crate::progress::begin_step(steps[n - 1].label);
                    } else if let Some(n) = number("failed ") {
                        self.failed_step = Some(n);
                    }
                }
                None => crate::progress::feed(format!("{}\n", status_line(&line)).as_bytes()),
            },
            Line::Err(line) => {
                self.not_offered |= not_offered(&line);
                if !line.trim().is_empty() {
                    if self.errors.len() == DETAIL_LINES {
                        self.errors.pop_front();
                    }
                    self.errors.push_back(line.trim().to_owned());
                }
                crate::progress::feed(format!("{line}\n").as_bytes());
            }
        }
    }

    fn outcome(self, code: Option<i32>, steps: &[Step]) -> Outcome {
        let detail = self.errors.iter().cloned().collect::<Vec<_>>().join(" / ");
        if self.done && code == Some(0) {
            return Outcome::Installed;
        }
        if self.cancelled {
            return Outcome::Cancelled;
        }
        if !self.started {
            // The script reports first, so nothing of it ran: the admin
            // prompt ended it. pkexec(1): 126 when the user dismissed the
            // dialog, 127 when not authorised or no authorisation could be
            // had; `sudo -n` exits 1 when it would have to ask.
            return match code {
                Some(126) => Outcome::Dismissed,
                _ => Outcome::NotAllowed(detail),
            };
        }
        let number = self.failed_step.or(self.step);
        let step = number.map(|n| steps[n - 1]);
        // Only before installing: then nothing was installed.
        if self.not_offered && step.is_some_and(|s| s.can_cancel) {
            return Outcome::NotOffered(detail);
        }
        Outcome::Failed {
            step: step.map(|s| s.label),
            installing: step.is_some_and(|s| !s.can_cancel),
            downloading: step.is_some_and(|s| s.downloads),
            detail: if detail.is_empty() {
                match code {
                    Some(code) => format!("exit status {code}"),
                    None => "stopped by a signal".into(),
                }
            } else {
                detail
            },
        }
    }
}

/// apt's `APT::Status-Fd` lines as plain progress ("dlstatus:1:9.05:
/// Downloading file 1 of 3" → "9% · Downloading file 1 of 3"); other
/// lines as they are.
pub fn status_line(line: &str) -> String {
    let mut parts = line.splitn(4, ':');
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some("dlstatus" | "pmstatus"), Some(_), Some(percent), Some(text)) => {
            match percent.trim().parse::<f64>() {
                Ok(p) if p.is_finite() => format!("{:.0}% · {}", p.clamp(0.0, 100.0), text.trim()),
                _ => line.to_owned(),
            }
        }
        _ => line.to_owned(),
    }
}

/// Runs the setup on `host`: one admin prompt, then every step, reporting
/// into the operation's progress ([`crate::progress::with_sink`]) and
/// stopping when the operation is cancelled ([`crate::cancellation`]).
pub async fn run(host: &dyn Host) -> Result<Outcome> {
    crate::cancellation::check()?;
    let distro = host.distro();
    let Some((script, steps)) = script(&distro, &host.paths()) else {
        return Ok(Outcome::Unsupported(distro));
    };
    let mut command = host.as_admin(&script);
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    crate::progress::begin_step("Asking for the admin password");
    let (mut child, mut log) = match crate::run_log::spawn(&mut command) {
        Ok(started) => started,
        Err(error) => {
            return Ok(Outcome::NotAllowed(format!(
                "{} could not start: {error}",
                command.get_program().to_string_lossy()
            )))
        }
    };
    let mut input = child.stdin.take();
    let (send, mut lines) = tokio::sync::mpsc::unbounded_channel();
    let mut readers = Vec::new();
    let stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take().expect("piped stderr");
    for (pipe, out) in [
        (Box::new(stdout) as Box<dyn std::io::Read + Send>, true),
        (Box::new(stderr), false),
    ] {
        let send = send.clone();
        readers.push(std::thread::spawn(move || {
            for line in std::io::BufReader::new(pipe).lines() {
                let Ok(line) = line else { break };
                let line = if out {
                    Line::Out(line)
                } else {
                    Line::Err(line)
                };
                if send.send(line).is_err() {
                    break;
                }
            }
        }));
    }
    drop(send);
    let mut report = Report::default();
    loop {
        tokio::select! {
            line = lines.recv() => match line {
                Some(line) => {
                    match &line {
                        Line::Out(text) => log.out(format!("{text}\n").as_bytes()),
                        Line::Err(text) => log.err(format!("{text}\n").as_bytes()),
                    }
                    report.take(line, steps)
                }
                None => break,
            },
            // Closing the script's input is how it is cancelled.
            _ = crate::cancellation::cancelled(), if input.is_some() => {
                input.take();
            }
        }
    }
    drop(input);
    for reader in readers {
        let _ = reader.join();
    }
    let status = tokio::task::spawn_blocking(move || child.wait()).await??;
    log.end(&status);
    Ok(report.outcome(status.code(), steps))
}

/// A setup running on its own thread, for a window that polls it.
pub struct Running {
    progress: crate::progress::Sink,
    cancel: tokio::sync::watch::Sender<bool>,
    result: std::sync::mpsc::Receiver<Outcome>,
}

impl Running {
    pub fn start(host: Arc<dyn Host>) -> std::io::Result<Self> {
        let progress = crate::progress::Sink::default();
        let sink = progress.clone();
        let (cancel, receiver) = tokio::sync::watch::channel(false);
        let (send, result) = std::sync::mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("solver-setup".into())
            .spawn(crate::run_log::inherit(move || {
                let outcome = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(anyhow::Error::from)
                    .and_then(|runtime| {
                        runtime.block_on(crate::cancellation::with_receiver(
                            receiver,
                            crate::progress::with_sink(sink, run(&*host)),
                        ))
                    });
                let _ = send.send(match outcome {
                    Ok(outcome) => outcome,
                    Err(error) if error.is::<crate::cancellation::Cancelled>() => {
                        Outcome::Cancelled
                    }
                    Err(error) => Outcome::Failed {
                        step: None,
                        installing: false,
                        downloading: false,
                        detail: error.to_string(),
                    },
                });
            }))?;
        Ok(Self {
            progress,
            cancel,
            result,
        })
    }

    /// What the setup is doing now.
    pub fn progress(&self) -> crate::progress::Progress {
        self.progress.lock().map(|p| p.clone()).unwrap_or_default()
    }

    /// Asks the setup to stop. It stops at once unless it is installing.
    pub fn cancel(&self) {
        let _ = self.cancel.send(true);
    }

    /// The outcome, once the setup has ended.
    pub fn poll(&self) -> Option<Outcome> {
        match self.result.try_recv() {
            Ok(outcome) => Some(outcome),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(Outcome::Failed {
                step: None,
                installing: false,
                downloading: false,
                detail: "the setup stopped unexpectedly".into(),
            }),
        }
    }
}

impl Drop for Running {
    /// Closing the window cancels the setup; it is not waited for (the
    /// installing step runs to its end on its own).
    fn drop(&mut self) {
        self.cancel();
    }
}

#[cfg(test)]
#[path = "solver_setup_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "solver_setup_arch_tests.rs"]
mod arch_tests;
