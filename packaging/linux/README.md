# Linux release files

How the Linux release files are built (ADR 0019). CI builds them in
`.github/workflows/package.yml` on every pull request and every push to `main`;
`bash packaging/linux/build.sh` builds the same files locally into `dist/`.

| File | What it is |
|---|---|
| `Fluidcraft-<version>-x86_64.AppImage` | The app (`fluidcraft-gui`) with its icon and menu entry, built by cargo-packager. Also holds the `fluidcraft` command-line program. |
| `fluidcraft-<version>-x86_64.tar.gz` | Both programs, the menu entry and the icons, for the AUR `fluidcraft-bin` package. |
| `install.sh` | The install script the README's Ubuntu command runs (below). |
| `SHA256SUMS` | The SHA-256 of the files above. |

`<version>` is the `[package]` version in `Cargo.toml`.

## Build host

The files are built on the oldest Ubuntu LTS that GitHub's hosted runners offer
(`ubuntu-22.04` until it is retired on 2027-04-17), so the programs need no
newer C library than that release has, and run on every newer one. The label is
fixed: the release pull request moves it by hand before the retirement
(CONTRIBUTING.md, Releases). CI then starts
the same AppImage on that runner and on `ubuntu-latest`.

## What the build needs

- Rust (the `rust-version` in `Cargo.toml` or newer).
- cargo-packager 0.11.8, a cargo subcommand: `cargo install cargo-packager --version 0.11.8 --locked`.
  It is a build tool, not a dependency of the app. Its settings are
  `[package.metadata.packager]` in `Cargo.toml`.
- eframe's build headers: `libxkbcommon-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev`, and `file`.
- `nasm`: the AV1 encoder Export video's MP4 files use assembles its x86_64 code with it.
- Network access: cargo-packager downloads its AppImage tools (`AppRun`,
  `linuxdeploy` and `linuxdeploy-plugin-appimage`) on first use.

## Files in this folder

- `fluidcraft-gui.desktop`: the menu entry, used as it is in the AppImage and the archive.
- `fluidcraft.svg`: the icon. `icons/<size>.png` are drawn from it with
  `rsvg-convert -w <n> -h <n> fluidcraft.svg -o icons/<n>x<n>.png`
  for n = 32, 64, 128, 256 and 512.
- `build.sh`: builds everything into `dist/`.
- `install.sh`: the install script's template (below).

The icon name and the menu entry's file name are `fluidcraft-gui`, the name of
the main program: cargo-packager names the AppImage's icon after it.

## The binary archive

`scripts/linux_archive.py` writes it; the same input always gives the same bytes
(fixed times, owner root, sorted entries), so a PKGBUILD can pin its SHA-256.

```text
fluidcraft-<version>-x86_64/
  usr/bin/fluidcraft                                        0755
  usr/bin/fluidcraft-gui                                    0755
  usr/share/applications/fluidcraft-gui.desktop
  usr/share/icons/hicolor/<n>x<n>/apps/fluidcraft-gui.png   n = 32, 64, 128, 256, 512
  usr/share/icons/hicolor/scalable/apps/fluidcraft-gui.svg
  usr/share/licenses/fluidcraft/LICENSE
  usr/share/licenses/fluidcraft/LICENSES/...                the third-party notices
```

The AUR package `fluidcraft-bin` installs it as it is, with `cp -a`
(`packaging/aur/fluidcraft-bin/README.md`).

## Inside the AppImage

```text
AppRun                 starts usr/bin/fluidcraft-gui
fluidcraft-gui.desktop the menu entry (link)
fluidcraft-gui.png     the icon (link), and .DirIcon
usr/bin/fluidcraft-gui
usr/bin/fluidcraft
usr/share/applications/fluidcraft-gui.desktop
usr/share/icons/hicolor/<n>x<n>/apps/fluidcraft-gui.png
usr/share/licenses/fluidcraft/
```

The display libraries (X11, Wayland, Vulkan and OpenGL) come from the system,
as for a build from source; the AppImage doesn't carry them.

## Checking that it starts

`scripts/check_app_starts.py` starts a program, checks that it is still running
after a number of seconds, keeps a screenshot, then stops it:

```sh
xvfb-run -a -s "-screen 0 1280x800x24" \
  python3 scripts/check_app_starts.py --seconds 15 --screenshot shots/starts.png \
  -- dist/Fluidcraft-<version>-x86_64.AppImage
```

Without a graphics card the app draws with Mesa's CPU drivers
(`mesa-vulkan-drivers`, `libgl1-mesa-dri`). Without FUSE, set
`APPIMAGE_EXTRACT_AND_RUN=1` to run the AppImage without mounting it.

## The install script

The README's Ubuntu install is one command (docs/adr/0019):

```sh
wget -qO- https://github.com/daggerboardco/fluidcraft/releases/download/v<version>/install.sh | sh
```

It uses `wget` because Ubuntu's desktop installs it and not `curl`. The script
itself downloads with `curl` when it is there, else with `wget`. Either way it
follows at most 5 redirects, each only to the same kind of address (https stays
https), and stops a download one byte past the size `latest.json` lists. curl does
this with `--max-redirs`, `--proto-redir` and `--max-filesize`. GNU Wget can't be
told either for a single file (its `--https-only` applies only to recursive
downloads and `--quota` never limits a single file), so the script asks wget for
one address at a time (`--max-redirect=0 --server-response`), reads the
`Location` of a redirect from the answer's headers, checks it and asks again,
and pipes the download through `head -c` with the listed size plus one byte. It is POSIX `sh`
(Ubuntu's `/bin/sh` is dash), reads nothing from its own input, and runs only
once it has been read to the end. It needs no admin rights and refuses to run as
root. In order, it:

1. reads the newest release's `latest.json` (GitHub's `releases/latest/download`,
   which skips pre-releases);
2. checks `latest.json.sig` with ML-DSA-87 against the key built into it, when the
   system's OpenSSL lists ML-DSA-87 (3.5 or newer); a bad or missing signature
   stops it. With an older OpenSSL it says, before the download and again at the
   end, that the signature wasn't checked and why, and that the download was checked
   against the SHA-256 in the release's file list, which came over HTTPS. A script
   with no key refuses to install;
3. downloads the first `*.AppImage` that `latest.json` lists (https only) to a hidden
   file in `~/Applications`, checks its size and SHA-256, and only then marks it
   executable and renames it to `~/Applications/Fluidcraft.AppImage`, the file
   Help → Check for updates… replaces. Nothing is left behind on a refusal;
4. writes `fluidcraft.desktop` (Exec = the AppImage's absolute path) and
   `icons/hicolor/scalable/apps/fluidcraft.svg` (its absolute path is the Icon)
   under `$XDG_DATA_HOME`, else `~/.local/share`;
5. looks on `PATH` for a `fusermount3` or `fusermount` owned by root and setuid, as
   the AppImage runtime does, and explains `sudo apt install fuse3` and
   `--appimage-extract-and-run` when there is none.

`packaging/linux/install.sh` is a template: `scripts/install_script.py` puts in
GitHub's latest-release address, the public key block of `data/update-key.pem` and
`fluidcraft.svg` from the same commit, and writes `dist/install.sh` (`build.sh` runs
it). It refuses to write a release script while `data/update-key.pem` holds no key.
A new release key therefore reaches the script with the next release.

The script reads no variables that change where it downloads from or which key it
trusts. Tests write a test script instead:
`install_script.py --test-key public.pem [--release-url URL] --out install.sh` puts
in a throwaway key and another release folder (https, or http on this computer).
Until the release key is in `data/update-key.pem`, `build.sh` writes such a test
script with `tests/fixtures/update/public.pem` (its private half was deleted, so it
can't check a real release); the release workflow refuses a commit without the
key, and its `files` step refuses an `install.sh` that doesn't hold that key and
GitHub's address.

Tests: `scripts/test_install_script.py` (unit tests against a local web server).
The install test (the `ubuntu` and `arch` jobs of `.github/workflows/package.yml`; the
Arch job is described in `packaging/aur/fluidcraft-bin/README.md`), running
`scripts/install_test.py`, installs CI's own build with the README's command on
the newest Ubuntu LTS, signed with a throwaway key, refuses a tampered AppImage
and a tampered `latest.json`, and starts the installed app on a virtual display.
Then `scripts/install_solve.py` takes the installed AppImage's own command-line
program (`--appimage-extract usr/bin/fluidcraft`) and runs, as a user's clicks would:
`fluidcraft setup-solver --status` (the solver must be missing), `fluidcraft
setup-solver --admin sudo` (Set up solver; a failed download, exit status 75, is tried
again up to 3 times, 2 minutes apart), `--status` again (now ready), and `fluidcraft
example build tests/fixtures/install-pipe --ranks 1`, which meshes and solves a small
test case (the pipe on a coarse 2 mm mesh, about 6,600 cells; about a minute on one
desktop core) in the OpenFOAM the app finds and checks that it is steady and within its
loose ranges (the case's README.md gives each range and why); the script then checks
`reference.json` against those ranges itself. The STEP converter the build reads the
case's faces with is not part of the app: the workflow downloads upstream's pinned
`solidcraft-cli` release and checks its SHA-256 (LICENSES/DEPENDENCIES.md).

The start check and the install test reuse the files the same run built, so nothing is
built twice. On pull requests and pushes they run only when the change touches
packaging, the install script, the test case, solver setup (`src/solver_setup*.rs`,
`src/launch.rs`, the openfoam.org key) or workflows: the list is
`scripts/install_test_paths.py`. `.github/workflows/install-test.yml` runs them all
whatever changed: start it by hand for any branch, and the release workflow calls it.
The full pipe example and its reference check, on 4 ranks, belong to the release
workflow.

## Release workflow

`.github/workflows/release.yml` (docs/adr/0022, step 2) is started by hand on `main`
(Actions → Release → Run workflow) with the release commit's full SHA. Its run is named
`Release <commit>`. It checks that the commit's `Cargo.toml` version is a release
version with a CHANGELOG section and that neither the tag `v<version>` nor a release of
that name exists (`scripts/release_workflow.py check`), then builds and tests that commit:
the install test above (`install-test.yml`), the full pipe example with its reference
check on 4 ranks (`scripts/install_solve.py --example examples/pipe --ranks 4`) and the
laminar straight-pipe verification test on 4 ranks
(`tests/pipe_verification_openfoam.rs`; the turbulent 60 D test takes hours and stays
out of the release). It writes the unsigned `latest.json` with that version's CHANGELOG
section and the `fluidcraft-bin` PKGBUILD and .SRCINFO, which it keeps as the workflow
artifact `fluidcraft-bin` for the AUR push (`release_workflow.py files`). Only when every
job passed does it create the draft release `v<version>` for that commit, with
`latest.json` and exactly the downloads it lists (`release_workflow.py draft`); a draft
it can't finish is deleted again. It never signs, publishes or creates a tag. Its
successful run is what the pre-publish check accepts as the release commit's install
test, but only a run started by hand on `main`: a run from another branch runs that
branch's workflow files.

## Download check

`.github/workflows/download-check.yml` (docs/adr/0022, steps 6 and 7) checks a release
once it is published, the way a user gets it. It runs by itself when the owner publishes
a release (not for a pre-release), on the release's own commit:

- `ubuntu`, on `ubuntu-latest`: `scripts/download_check.py install` runs the README's
  Ubuntu command exactly as the README writes it (the README must name the released
  version) with only `HOME`, `PATH` and `LANG`: no GitHub token and no `FLUIDCRAFT_*`
  test variable, so the install script reads GitHub's latest release and checks its
  signature with the public key built into it. It fails unless the install says it
  checked the signature and installed that version, the AppImage and menu entry are in
  place, and the installed app's `fluidcraft --version` says that version. The app then
  starts from its menu entry on a virtual display (screenshot in the artifact
  `download-check-ubuntu`), and `scripts/install_solve.py` sets up the solver and solves
  and checks the install test's small case, as the install test does. The full pipe
  example already ran on the release commit in the release workflow.
- `release-files`: `scripts/check_pack_downloads.py --strict` asks each catalogue
  pack's address for its headers without credentials and passes only at HTTP 200 with
  the pinned size (#73's check; `--strict` also fails a pack whose size the server
  doesn't say). `gh release verify v<version>` (GitHub CLI 2.81 or newer) checks the
  attestation GitHub records when an immutable release is published; this job's token
  has `contents: read` and `attestations: read` and nothing else.

After pushing `fluidcraft-bin` to the AUR, the owner starts the Arch check by hand
(Actions → Download check → Run workflow, with the version). In a clean
`archlinux:latest` container, as a normal user, it runs the README's Arch commands
without a helper (`git clone https://aur.archlinux.org/fluidcraft-bin.git`, then
`makepkg -si`), after `download_check.py aur` has checked that the AUR's `.SRCINFO` is
that version. It then checks the installed version, starts the app on a virtual display
(artifact `download-check-arch`), sets up the solver and solves the small case.

A failed download check is not run again quietly: the release is marked as a
pre-release and the fix ships as the next patch version (ADR 0022).

## Nightly install test

`.github/workflows/nightly.yml` runs the whole install test (`install-test.yml`) on
`main` every night at 03:17 UTC, but only when `main` has new commits since the last
nightly run that passed: `scripts/nightly.py changes` compares `main`'s commit with the
head commit of the newest successful scheduled run of `nightly.yml` on `main` (`gh run
list --event schedule --branch main --status success`). A failed run is never taken as
tested, so after a failure the test runs again every night until it passes. When a
scheduled run fails, `scripts/nightly.py report` (the only job with `issues: write`)
comments with the run's address on the open issue titled "The nightly install test fails
on main", reopens the newest closed one if there is no open one, or opens it. Close the
issue once `main` passes again. Started by hand, the workflow decides and tests the same
way but leaves the issue alone.

GitHub runs scheduled workflows only on the default branch, from the workflow file
there, and in a public repository turns them off after 60 days without any repository
activity: turn it on again under Actions → Nightly.
