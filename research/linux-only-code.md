# Linux-only code in the app: an inventory (#86)

Research note for the wayfinder map #83. Throwaway branch; not for merging.

**Scope:** `src/`, `src/bin/`, `tests/`, `scripts/`, `Cargo.toml`, `.github/workflows/` at `origin/main` 546d8e8. Only the local code was read; nothing was built for another target and no OpenFOAM job was run.

**Frame (decided in #84 and #85):**
- **Ubuntu:** tools run natively from the OpenFOAM 14 apt package.
- **Arch and macOS:** tools run inside a rootless Podman container.
- **Windows 11:** tools run inside WSL2 Ubuntu.
- **Packaging:** an AppImage built on the oldest Ubuntu LTS, a notarised dmg and a per-user Windows installer.

The "solver runner" below means the planned layer that starts a tool natively, through `podman exec`, or through `wsl.exe`, and translates paths between the host and the guest.

**How sure each claim is:**
- **Read directly in the code:** every `file:line` in this note.
- **Checked in the source of the pinned `libc` 0.2.191 crate:** `si_pid()`, `waitid`, `WNOWAIT`, `P_PID` and `statfs.f_type` all exist for Apple targets. This is why the macOS build is expected to compile.
- **Inference:** what Podman, WSL, macOS and Windows do at run time, for example signal forwarding through `podman exec`, the cost of WSL access to Windows drives, and Windows `File::open` on a folder. These are marked *(inference)* and should be checked in the solver-runner ADR or by a cross-target build. None of them is documented here as fact.

## Summary

| Area | Findings | Biggest |
|---|---|---|
| A. Build blockers on Windows (unconditional Unix APIs) | 6 | `cancellation.rs` (L) |
| B. Process spawning, cancelling, killing | 7 | process-group cleanup through `/proc` (L) |
| C. OpenFOAM environment (`bash`, `etc/bashrc`, `BASH_ENV`, `PATH`) | 6 | `launch.rs` loader (M) |
| D. Paths: home, config, state, data, temp, `/opt` | 9 | per-OS app folders (M) |
| E. File locks (case lock, My Materials, example sweep) | 5 | owner liveness through `/proc` (M) |
| F. Permissions, modes, symlinks, `O_NOFOLLOW`, directory sync | 8 | document save opens a folder (M) |
| G. Case writing: line endings, names, case sensitivity | 5 | host↔guest paths inside argv (M, via runner) |
| H. Hardware and core counts | 3 | cores and memory of the VM/WSL, not the host (M) |
| I. GUI: opener, dialogs, fonts, clipboard, shortcuts | 6 | `xdg-open` (S) |
| J. Tests and scripts that need sh, bash or Linux | 8 | ~13 `#!/bin/sh` fake tools in Rust tests, ~10 Python suites (L in total) |
| K. CI only on ubuntu | 3 | no macOS/Windows job (M) |
| **Total** | **66** (incl. 12 already fine, size "none") | |

**Headline findings:**
- **Windows does not compile today.**
  - The unconditional Unix imports in A stop the `fluidcraft` library from building for `x86_64-pc-windows-*`, and every binary depends on that library.
- **macOS probably compiles, but cancellation breaks at run time.**
  - Every `cfg(unix)` path also covers macOS, and the libc symbols used exist there. So the build is expected to succeed *(inference; not built)*.
  - The cleanup after every tool walks `/proc`, which macOS does not have. Every tool run would end in `CleanupIncomplete` (B1).
- **One choke point.**
  - Every OpenFOAM tool and `solidcraft-cli` goes through `cancellation::output` (`src/cancellation.rs:143`).
  - That makes it the natural place for the solver runner. It must still keep host tools (`solidcraft-cli`) apart from guest tools (OpenFOAM, `mpirun`).

---

## A. Build blockers on Windows

Production code (not tests) that uses Unix-only APIs without a `cfg`:

| # | Location | macOS | Windows | Runner changes it? | Size |
|---|---|---|---|---|---|
| A1 | `src/cancellation.rs:3` (`std::os::unix::process::CommandExt`, `.process_group(0)` at :161) | compiles | **compile error** | Yes: the Windows path spawns `wsl.exe`. Replace with a per-OS spawn (Job Object on Windows, *inference*). | L (with B) |
| A2 | `src/cancellation.rs:38` (`tokio::signal::unix` in `with_signals`, CLI Ctrl-C/SIGTERM) | ok | **compile error** | No: the CLI's own signals. Use `tokio::signal::ctrl_c` / `windows::ctrl_break` on Windows. | S |
| A3 | `src/cancellation.rs:52-128` (`libc::kill`, `waitid`, `fcntl`, `O_NONBLOCK`, `AsRawFd`) | compiles | **compile error** | Yes, see B. | L (with B) |
| A4 | `src/launch.rs:79` (`std::os::unix::ffi::OsStrExt` in `Environment::from_dump`) | ok | **compile error** | Partly: on Windows the dump comes from WSL as bytes; decode as UTF-8 lossy or keep `Vec<u8>`. | S |
| A5 | `src/domain.rs:218` (`DirBuilderExt::mode(0o700)` in `Staging::new`) | ok | **compile error** | No | S |
| A6 | `src/example_pack.rs:539`, `:707` (`OpenOptionsExt`, `.mode(0o644)`, `libc::O_NOFOLLOW`) and `:814-821` (`libc::pid_t`, `libc::kill(pid, 0)`) | ok | **compile error** | No | M (needs a Windows "no reparse point" open and a liveness check) |

The rest of the Unix-specific production code is already gated: `cfg(unix)` / `cfg(not(unix))` in `my_materials.rs:300`, `document.rs:134,806`, `reports.rs:235,283`, `geometry.rs:452`, `fields.rs:240`, `of/install.rs:248`, `bin/gui/home.rs:142,482`. Those are dealt with by area below.

## B. Process spawning, cancelling and killing

| # | Location | macOS | Windows | Runner changes it? | Size |
|---|---|---|---|---|---|
| B1 | `src/cancellation.rs:87-118` `live_members` reads `/proc/*/stat` to find live group members. It is called on every run's cleanup (`:200`, `:213`). | **Every tool run fails**: `read_dir("/proc")` errors, so cleanup cannot confirm the exit, so `CleanupIncomplete` (`:225-227`). | n/a (does not compile) | **Yes.** The processes to watch run in the guest, so the "group is empty" check has to run in the guest: `/proc` inside the container or WSL. A host-side check is still needed for `solidcraft-cli` on macOS (`proc_listpids`/`killpg`+`waitpid`, *inference*). | L |
| B2 | `src/cancellation.rs:52-62`, `:199-205` SIGTERM then SIGKILL to the negative PGID. | ok for host children | no signals; needs Job Objects (`TerminateJobObject`) *(inference)* | **Yes.** Signalling the local `podman exec` or `wsl.exe` client does not reliably reach the tool inside the guest *(inference; check `podman exec` signal proxying and `wsl.exe` termination)*. The runner should start each job in its own session inside the guest (`setsid`, write the PGID to a file) and cancel with `kill -TERM -- -$pgid` run *in the guest*. | L |
| B3 | `src/cancellation.rs:70-86` `waitid(..., WNOWAIT)` to observe without reaping. | ok (symbols present in libc for Apple) | no equivalent; use the process handle | Partly: for guest jobs the host child is the client, so it is fine to reap it. | M |
| B4 | `src/cancellation.rs:119-128` non-blocking pipes via `fcntl`. | ok | **no `fcntl`**; use reader threads or tokio `process` pipes | No | S |
| B5 | `src/of.rs:882-922` retries `raw_os_error() == Some(26)` (ETXTBSY). | ETXTBSY is 26 on macOS too | 26 means something else on Windows (harmless) | Yes: under the runner the error comes back from the guest as an exit status, not a spawn error. | S |
| B6 | `src/of.rs:836-880` argv holds tool names (`checkMesh`, `foamDictionary`, `mpirun`, `foamListTimes`, solver) to be found on the host `PATH`. | not on PATH | not on PATH | **Yes.** This is where the runner wraps the argv (`podman exec … <argv>`, `wsl.exe -d <distro> -- <argv>`). | M |
| B7 | Spawns outside the choke point: `src/bin/gui/menu_bar.rs:383` (`xdg-open`), `src/example_pack.rs:874` (`curl`), `src/hardware.rs:251` (`nvidia-smi`), and `solidcraft-cli` via `src/geometry.rs:497-503`, `src/step_faces.rs:503-512` (through `cancellation::output`, so process groups apply). | `curl` ships with macOS; `xdg-open` missing (see I1); `solidcraft-cli` needs a macOS build | `curl.exe` ships with Windows 10+ *(inference)*; `solidcraft-cli` lookup misses `.exe` (D9) | No: all of these run on the host. The runner has to keep `solidcraft-cli` on the host path, not send it to the guest. | M |

## C. OpenFOAM environment: `bash`, `etc/bashrc`, `BASH_ENV`, `PATH`

| # | Location | macOS | Windows | Runner changes it? | Size |
|---|---|---|---|---|---|
| C1 | `src/launch.rs:122-137` loader argv `env -u BASH_ENV bash --noprofile --norc -c '. "$0" … exec env -0' <bashrc>` | host has bash 3.2 and BSD `env`; `env -0` support unverified *(inference)*; irrelevant once the loader runs in the container | no `env`/`bash` on the host | **Yes.** The loader must run *in the guest* (the bashrc path is a guest path, such as `/opt/openfoam14/etc/bashrc` in the image or in WSL). | M |
| C2 | `src/launch.rs:107-115`, `:171-176` `Environment::apply` sets the dumped variables on the **host** `Command`. | variables never reach the container | variables never reach WSL | **Yes.** Pass them into the guest (`podman exec --env …`; `WSLENV` or an `env …` prefix for WSL *(inference)*). Simpler alternative: source the bashrc inside the guest on every call (`bash -c '. bashrc; exec "$@"'`). That avoids carrying the dump, which holds secrets, across the boundary. | M |
| C3 | `src/launch.rs:242-265` `candidates()`/`detect()` look at `/opt/openfoam{N}/etc/bashrc`, `/opt/OpenFOAM/OpenFOAM-{N}` and `$HOME/OpenFOAM`. `src/of/install.rs:179-181` `scan()` walks `/opt`, `/usr/lib/openfoam` and `$HOME` (3 levels). | nothing found on the host | nothing found; `HOME` is usually unset | **Yes.** On Podman/WSL the install is a property of the guest (fixed path inside the image or distro). Detection becomes "is the runner set up and what version does it report". | M |
| C4 | `src/bin/gui/preferences/openfoam.rs:69-100`, `:213`, `:269-284` the Preferences page: folder picker for `etc/bashrc`, the text "None found in /opt, /usr/lib/openfoam or your home folder", and "in their own shell with BASH_ENV cleared". | page makes no sense with a container | same | **Yes.** Becomes a "Solver" page: runner kind, container/distro name, version check. Native Ubuntu keeps today's page. | M |
| C5 | `src/bin/gui/preferences/security.rs:14-110`, `:227`, `:309-313` trust prompt and SHA-256 over `etc/bashrc`, `etc/prefs.sh` and `etc/config.sh` on the host filesystem. | host path does not exist | same | **Yes.** For an app-built image the trust anchor is the image/package pin, not a host file. Keep the prompt only for a user-chosen native install. | M |
| C6 | `src/launch.rs:11-15`, `:152-159` sets `OMPI_MCA_accelerator=null`. #84 also found that Ubuntu 26.04 needs `HWLOC_COMPONENTS=-gl`; the code does not set it anywhere (`rg HWLOC` finds nothing). | must be set inside the guest | same | Yes: both defaults belong to the runner's guest environment. | S |

## D. Paths: home, config, state, data, temp, `/opt`

| # | Location | macOS | Windows | Runner changes it? | Size |
|---|---|---|---|---|---|
| D1 | `src/bin/gui/preferences.rs:249-270` preferences at `$XDG_CONFIG_HOME` or `$HOME/.config/fluidcraft/preferences.json`. | works, but not `~/Library/Application Support` | `HOME` normally unset, so `None`: preferences are not saved *(inference from `default_path`)* | No | M (one per-OS dirs helper for D1-D3) |
| D2 | `src/bin/gui/material_editor.rs:100` My Materials lives beside the preferences file (inherits D1). | as D1 | as D1 | No | (in D1) |
| D3 | `src/bin/gui/documents.rs:1976-1984` recovery at `$XDG_STATE_HOME` or `$HOME/.local/state/fluidcraft/recovery`. | works, unusual place | fails: "no recovery state directory" | No | (in D1) |
| D4 | `src/example_pack.rs:197-212` examples at `$XDG_DATA_HOME` or `$HOME/.local/share/fluidcraft/examples` (and the sweep at `src/bin/gui.rs:291-293`). | works, unusual place | `None`: no examples | No | (in D1) |
| D5 | Folder pickers start at `$HOME`: `src/bin/gui/preferences/openfoam.rs:21`, `src/bin/gui/preferences/profiles.rs:228`. | ok | no start folder | No | S |
| D6 | `/opt`, `/usr/lib/openfoam` hard-coded (C3) and example values in tests: `src/bin/gui/geometry_import.rs:2476-2686`, `src/launch.rs:286-302`. | see C3 | see C3 | Yes (C3) | (in C3) |
| D7 | Temp folders via `std::env::temp_dir()`: `src/domain.rs:223`, `src/bin/gui/home.rs:136`. | ok | ok on the host | **Yes, if the guest must read them.** `domain.rs` staging feeds a converter on the host (ok). Anything handed to an OpenFOAM tool must sit under a folder the guest can see (the shared home or user folders for Podman, a Windows drive as WSL mounts it). | S |
| D8 | Host paths go straight into tool arguments: `src/of.rs:306` (`-case <host path>`), `:522`, `:723-724` (`foamDictionary <host path>/system/controlDict`), `:753`; `cwd` is a host path (`src/cancellation.rs:162`). | Podman: works only if the case path is bind-mounted at the same path *(inference: Podman machine shares the macOS user folders by default)* | WSL: a `C:` path must become its WSL drive-mount path (`wslpath`) | **Yes**: the runner's path translation, the core of its design. One `to_guest(&Path)` used everywhere a path goes into argv or cwd. | M |
| D9 | `src/geometry.rs:390-420` `locate_solidcraft` looks for `solidcraft-cli` on `PATH` without `.exe`. | ok | not found | No | S |

## E. File locks

| # | Location | macOS | Windows | Runner changes it? | Size |
|---|---|---|---|---|---|
| E1 | Case lock owner record: `src/reports.rs:56-134`, using `/proc/{pid}/stat` start time (`:186-202`), `/proc/sys/kernel/random/boot_id` (`:221`), `/proc/sys/kernel/hostname` (`:225`), `/etc/machine-id` (`:229`), `/proc/self/ns/pid` (`:234-242`). | all `None`: liveness unknown, so **a stale case lock is never cleared automatically** | same | No: the app on the host owns the lock, and guest tools never touch it. | M (per-OS process start time and boot identity) |
| E2 | `src/reports.rs:256-307` `fs_type` via `statfs` magic, `#[cfg(target_os = "linux")]`; `local_fs` is false elsewhere. | `statfs` exists, but the code returns `None` (Apple uses `f_fstypename`, *inference*) | `GetVolumeInformation` *(inference)* | No | S-M |
| E3 | `src/reports.rs:312-328` `case_in_use` reads `/proc/*/cwd`. | `None` | `None` | **Yes.** Tools left running *inside the guest* are invisible from the host anyway. On rootless Podman on Linux they are visible, but their cwd is a container path. The runner should answer "is a job still running for this case" from its own job record in the guest. | M |
| E4 | My Materials lock `src/my_materials.rs:311-419`: hard-link publish (`:367`), with a fallback for file systems without hard links (`:368-378`); liveness from `reports::owner_exited` (E1), with a fallback on age (`:394-401`). | works through the age fallback (slower recovery) | hard links work on NTFS; `rename` over a file that another process holds open fails *(inference)* | No | S |
| E5 | `src/example_pack.rs:795-826` sweep of leftover downloads decides liveness from the PID in the name with `kill(pid, 0)`. | ok | does not compile (A6) | No | (in A6) |

The OpenFOAM tools take no file locks of their own that this code relies on. The only OpenFOAM-related lock is the app's case lock (`.fluidcraft-run.lock`, `src/reports.rs:44`).

## F. Permissions, modes, symlinks, `O_NOFOLLOW`, directory sync

| # | Location | macOS | Windows | Runner changes it? | Size |
|---|---|---|---|---|---|
| F1 | `src/document.rs:597` `File::open(parent)` then `directory.sync_all()` (`:607`) on **every** Save/Save As/snapshot. | ok | Opening a folder with `File::open` fails without `FILE_FLAG_BACKUP_SEMANTICS` *(inference)*, so **saving fails** | No | S-M |
| F2 | `src/case_update.rs:152` the same directory sync, but behind `if let Ok`, so it is skipped quietly. `src/my_materials.rs:299-309` is already gated. | ok | skipped | No | S |
| F3 | `src/document.rs:130-152` `FileStamp` from dev/ino/ctime, with `None` on non-Unix. | ok | no stamps, so recovery reads every file again on each capture (slower, correct) | Partly: guest-written files on WSL drive mounts or virtiofs may carry odd ctimes *(inference)* | S |
| F4 | `src/document.rs:804-820` `immutable_uri`: the non-Unix branch converts `\` to `/` and prefixes `/` (`file:///C:/…`). | ok | looks right; untested | No | S |
| F5 | `0o700` folders: `src/domain.rs:224` (ungated, A5), `src/geometry.rs:452-456`, `src/bin/gui/home.rs:142-146`. `0o644` files: `src/example_pack.rs:543`. | ok | no mode; per-user `%TEMP%` gives similar privacy *(inference)* | No | S |
| F6 | `O_NOFOLLOW`: `src/fields.rs:240-244` (gated; on other OSes the earlier `canonicalize`+`starts_with` check still holds) and `src/example_pack.rs:544`, `:710` (ungated, A6). | ok | needs `FILE_FLAG_OPEN_REPARSE_POINT` or an equivalent check *(inference)* | No | S |
| F7 | Symlink refusal everywhere via `symlink_metadata`/`is_symlink` (`src/study.rs:120-310`, `:520`, `:964`; `src/document_case.rs:38`; `src/pressure.rs:195`; `src/example_pack.rs:261`; `src/bin/gui/start_summary.rs:25-32`). | portable | portable for symlinks; **junctions** are reparse points that `is_symlink()` does not report *(inference)* | No | S |
| F8 | `src/study.rs:846-852` `plain_component` already handles Windows `:`. `src/study.rs:80-101` already rejects Windows reserved names (CON, NUL, COM1…) and `/ \ : * ? " < > |`. | ok | **already handled** | No | none |

## G. Case writing: line endings, file names, case sensitivity

| # | Location | macOS | Windows | Runner changes it? | Size |
|---|---|---|---|---|---|
| G1 | Line endings: case text is built with `"\n"` (`src/internal_flow.rs`, `src/of.rs`), and Rust does no newline translation. `.gitattributes` sets `* text=auto eol=lf`, so fixtures and examples check out with LF on Windows too. | ok | ok | No | none |
| G2 | Case file names written (`0/{U,p,k,omega,nut,nuTilda}`, `constant/…`, `system/…`): none differ only by case. | ok on case-insensitive APFS | ok on NTFS | Note: OpenFOAM in the guest may write names that differ only by case. Folders that WSL creates on a Windows drive are case-sensitive per folder *(inference)*. | S (an audit test) |
| G3 | `#includeEtc "caseDicts/…"` (`src/internal_flow.rs:1157`) and `#includeFunc` (`:1523`) resolve through `$FOAM_ETC` in the guest. | fine under the runner | fine under the runner | Yes: the guest environment must be sourced (C2). | none |
| G4 | Host paths *inside* the arguments (D8). No host path is written *into* a dictionary file (`rg` found none), so translation is needed only in argv and cwd. | | | **Yes (D8)** | (in D8) |
| G5 | Storage location of the case: running OpenFOAM in WSL on a case on a Windows drive goes through the WSL drive mount (drvfs), which is much slower than ext4 *(inference)*; the same goes for Podman machine shares on macOS. | performance | performance | **Yes**: an owner decision (see the end of this note). | M-L |

## H. Hardware and core counts

| # | Location | macOS | Windows | Runner changes it? | Size |
|---|---|---|---|---|---|
| H1 | `src/hardware.rs:4`, `:78-120`, `:286-295` CPU, memory and GPUs from `/proc/cpuinfo`, `/proc/meminfo`, `/sys/class/drm`, plus `nvidia-smi`. | all empty (only `available_parallelism` survives) | same | **Yes.** The numbers that matter for a solve are those of the Podman machine VM or WSL VM (their CPU and memory limits), so they should be read *in the guest* through the runner. | M |
| H2 | `src/bin/gui/preferences/settings.rs:211-226` recommended cores from `/proc/cpuinfo`, falling back to `available_parallelism`. | logical threads, not physical cores | same | **Yes** (as H1): ranks must not exceed the guest's CPUs. | S |
| H3 | `src/bin/gui.rs:1441` the label says "foamRun on CPU (OpenFOAM Foundation 14)". | | | No | none |

## I. GUI: opener, dialogs, fonts, clipboard, shortcuts

| # | Location | macOS | Windows | Runner changes it? | Size |
|---|---|---|---|---|---|
| I1 | `src/bin/gui/menu_bar.rs:383` `Command::new("xdg-open")`. | not present: "Could not open …" | not present | No. Use `open` / `cmd /c start` or a small crate (`opener`/`webbrowser` are not in `Cargo.lock` today). | S |
| I2 | `Cargo.toml` eframe features `x11`, `wayland`. | these winit backends are compiled only on Linux; harmless *(inference)* | same | No | none |
| I3 | File dialogs: `rfd` 0.18 (`src/bin/gui.rs:304`, `src/bin/gui/geometry_import.rs:169-174`). `Cargo.lock` lists `objc2-app-kit` and `windows-sys` for it. | native panel | native dialog | No. Paths returned are host paths (D8). | none |
| I4 | Fonts: eframe `default_fonts` plus `solidcraft_look::install` (`src/bin/gui.rs:298`). Fluidcraft loads no system fonts itself; the external `solidcraft-look` crate was not inspected (out of scope). | ok as far as this repo goes | ok as far as this repo goes | No | none |
| I5 | Clipboard: `arboard` (in `Cargo.lock`) via egui; Cut/Copy/Paste go through `ViewportCommand` (`src/bin/gui/menu_bar.rs:313-317`). | ok | ok | No | none |
| I6 | Shortcuts are matched with `Modifiers::COMMAND` (`src/bin/gui/menu_bar.rs:250-265`), so Cmd works on macOS. But the labels are hard-coded "Ctrl+…" (`:102-157`), and F11 full screen clashes with a macOS system shortcut *(inference)*. | wrong labels | ok | No | S |

## J. Tests and scripts that need sh, bash or Linux

| # | Location | macOS | Windows | Runner changes it? | Size |
|---|---|---|---|---|---|
| J1 | Rust tests with `#!/bin/sh` fake tools plus `PermissionsExt::set_mode(0o755)` (13 scripts, 15 mode calls): `src/workspace.rs:210-530` (fake OpenFOAM install with fake `etc/bashrc`), `src/bin/gui/geometry_import.rs:2498-2720`, `src/geometry.rs:699-728`, `src/domain.rs:319-330`, `src/step_faces.rs:1112-1124`, `src/step_units.rs:977-980`, `src/of.rs:2628-2790`. | run | cannot spawn a shell script, so they fail or need gating | **Yes.** With a runner trait, tests can inject a fake runner instead of fake executables. That is better on every OS and removes most of these scripts. | L (in total) |
| J2 | `cfg(unix)` tests (symlinks, FIFOs via `libc::mkfifo`, `/proc` checks): `src/study.rs:1182-1535`, `src/fields_tests.rs:447-481`, `src/my_materials.rs:941`, `src/pressure.rs:375`, `src/example_pack_tests.rs:98` (**ungated** `std::os::unix::fs::symlink`), `src/bin/gui/documents.rs:4944`, `:5811-5827`, `src/bin/gui/start_summary.rs:211-217`, `src/bin/gui.rs:2036-2193` (`/proc/sys/kernel/hostname`, `/proc/self/ns/pid`), `src/bin/gui/preferences/tests.rs:146`, `src/document_case.rs:144` (**ungated** `MetadataExt`). | run | skipped where gated; the two ungated ones stop the test build | No | S |
| J3 | `src/study.rs:1517` and `tests/document_process_kill.rs:2` are `cfg(target_os = "linux")` (real SIGKILL test). | skipped | skipped | No; a Windows `TerminateProcess` twin would be needed for the same guarantee | S-M |
| J4 | `src/workspace.rs:276` asserts `!/proc/<pid>` exists. `tests/saved_field_case.rs:66` reads `/proc/self/status` (ignored test). | fails | fails | Yes (B1) | S |
| J5 | Python CLI suites write `#!/bin/sh` fake tools and `chmod 0o755`: `scripts/test_stl.py:29`, `test_surface_names.py:17`, `test_facets.py:32`, `test_results.py:22-145`, `test_export_isolation.py:24-38`, `test_cancellation.py:18-57`, `test_release_example_packs.py:20`. | run | fail | Partly (as J1) | M |
| J6 | `scripts/test_cancellation.py:14-57` uses `os.killpg`, `os.fork`, `start_new_session` and `/proc/<pid>`. | `/proc` asserts fail | fails | Yes (B) | M |
| J7 | OpenFOAM opt-in scripts expect tools on the host `PATH` (`scripts/test_openfoam14.py:2` "Source its environment before running", `:31` `shutil.which('foamRun')`; `scripts/check_cpu_workflow.py:91-95`; `scripts/test_gui_domain14.py`, `check_layers14.py`). Rust `tests/*_openfoam.rs` are `#[ignore]` and say "requires OpenFOAM 14 tools on PATH". | need the container | need WSL | **Yes**: they should go through the runner (or run inside the guest). | M |
| J8 | `examples/` benchmarks and `scripts/release_example_packs.py` (calls `gh`). | ok | ok | No | none |

## K. CI only on ubuntu

| # | Location | macOS | Windows | Runner changes it? | Size |
|---|---|---|---|---|---|
| K1 | `.github/workflows/ci.yml:14`, `:55`, `:97`, `:112` every job is `runs-on: ubuntu-latest`; `pr-base.yml:14` likewise (that one is fine). | not built or tested | not built or tested | No | M |
| K2 | `ci.yml:66-71` GUI job installs apt packages; `ci.yml:40-50` runs the Python suites with `python3` and `test -x`. | needs a per-OS step | needs a per-OS step | No | S |
| K3 | Builds on `ubuntu-latest`, but #85 requires release builds on the **oldest** supported Ubuntu LTS (glibc). | | | No | S |

A cheap first step is a `cargo check` (and `cargo check --features gui`) matrix on `macos-latest` and `windows-latest`, before any tests. It turns section A into a red/green signal.

---

## What the solver runner changes, in one list

The runner design removes or replaces these findings. There is no point fixing them in place first:
- **B1, B2, B3, B5, B6:** cancellation and cleanup of guest jobs, done inside the guest.
- **C1-C6:** the environment is sourced in the guest; detection and trust are tied to the runner.
- **D7, D8, G4, G5:** host↔guest path translation and where the case lives.
- **E3:** "job still running" comes from the runner's own record.
- **H1, H2:** cores and memory are read from the guest.
- **J1, J5, J7:** a fake runner instead of fake executables.

These stay as host problems whatever the runner does: A2, A4-A6, B4, B7, D1-D5, D9, E1, E2, E4, E5, F1-F7, I1, I6, J2-J4, K1-K3.

## Suggested order of work

1. **CI signal first (K1, S).** Add `cargo check` jobs for macOS and Windows, allowed to fail. This makes the rest measurable.
2. **Make Windows compile (A2, A4, A5, A6, J2 ungated tests; S-M).** Gate or replace the Unix-only calls outside `cancellation.rs`. Leave `cancellation.rs` behind a `cfg(unix)` module with a stub for Windows until step 4.
3. **Per-OS app folders (D1-D5, D9, I1; M).** One helper for config, state and data folders (a small maintained crate such as `directories`, or the platform APIs), plus `.exe` lookup and a cross-platform URL opener. This also gets the GUI and preferences working on macOS and Windows with no solver at all.
4. **Solver runner, the main piece (B, C, D8, G4, H1-H2, E3; L).**
   - **Interface:** `run(argv, case, cancel) -> Output`, plus `to_guest(path)` and `describe()`.
   - **Implementations:** native (today's `cancellation.rs` and `launch.rs`, unchanged on Ubuntu), Podman and WSL. Cancellation is done in the guest.
   - **Split:** `solidcraft-cli` keeps a host path.
   - **macOS host processes:** the host-side group cleanup on macOS (B1) only matters for `solidcraft-cli` there.
5. **Tests onto a fake runner (J1, J5, J6; L, can be spread out).** Replace fake shell tools with an in-process fake runner. Gate the few real-process tests per OS.
6. **Data-safety on Windows (F1, F2, F6, F7, E4; S-M).** Directory sync, reparse points, rename over open files, with tests on a Windows runner.
7. **Lock liveness off `/proc` (E1, E2; M).** Per-OS process start time and boot identity. Until then a stale case lock on macOS and Windows needs manual clearing.
8. **Polish (I6, F3, G2, H3; S).** Shortcut labels, an audit for names that differ only by case, recovery stamps.
9. **Release CI on the oldest Ubuntu LTS (K3) and the full per-OS test matrix (K1→required).**

## Decisions for the owner

1. **Where does a case live on Windows?** Under the user's Windows folders (simple, visible in Explorer, slow through the WSL drive mount *(inference)*), or inside the WSL filesystem (fast, shown to Windows as `\\wsl$\…`, harder to back up). Possibly "run in WSL, sync results back". The same question, milder, applies to Podman machine shares on macOS.
2. **Environment carrying.** Keep "dump the bashrc environment and pass it in" (today's design, secrets cross the boundary) or "source the bashrc inside the guest on every call". The second is recommended for Podman and WSL.
3. **Trust prompt scope (C5).** Should the bashrc hash prompt apply only to a user-chosen native install, with the app-built image or pinned package trusted by its pin?
4. **Stale case locks on macOS/Windows (E1).** Until per-OS liveness exists: accept manual clearing, or block those platforms' release on it?
5. **CI cost.** macOS and Windows runners for every PR, or only `cargo check` on PRs with the full matrix nightly or on `main`?
6. **App folder convention.** Platform-native (`~/Library/Application Support`, `%APPDATA%`) with a one-time migration of Linux XDG paths (no change on Linux)? Or XDG everywhere?
