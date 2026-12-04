# fluidcraft-bin: Fluidcraft on Arch

The AUR package Arch users install Fluidcraft from (docs/adr/0019). It repackages
the release's binary archive, `fluidcraft-<version>-x86_64.tar.gz`
(`packaging/linux/README.md`), checked against its pinned SHA-256, so pacman owns
the files.

| File | What it is |
|---|---|
| `PKGBUILD.in` | The recipe's template. |
| `.SRCINFO.in` | What the AUR reads, as a template: `makepkg --printsrcinfo` of the recipe. |

`scripts/aur_package.py` fills both in for a set of release files and writes
`PKGBUILD` and `.SRCINFO`:

```sh
python3 scripts/aur_package.py --dist <release files> --out <folder>
```

It takes the version from the archive's name, the SHA-256 from the archive itself,
which must be the one `SHA256SUMS` lists, and the download address from `--url`
(default: the archive's download on the GitHub release of that version). The same
templates serve CI and the release: the install test gives the `file://` address
of CI's archive, and the release its GitHub download. It refuses, and writes
nothing, when there isn't exactly one archive, `SHA256SUMS` doesn't list it or
gives another SHA-256, the version is a pre-release (a package version has no
hyphen), or the address isn't `https://` (`file:///` for a test). `--pkgrel N`
raises the package release when only the packaging changes.

## What the recipe says, and why

- **Files under `/usr`:** both programs in `/usr/bin`, the menu entry, the icons and
  the licences. Check for updates… treats a program under `/usr` as installed by the
  package manager and says to update `fluidcraft-bin` with pacman; the app never
  replaces those files and never runs pacman. The licences move to
  `/usr/share/licenses/fluidcraft-bin`, Arch's folder for a package's licences.
- **The solver is optional** (`optdepends`). Set up solver builds and installs
  `openfoam14-bin` itself, from the recipe of the same release, after asking. A
  dependency would also have pacman install or upgrade the solver on its own (the app
  asks before a solver upgrade), and would rule out the source-built `openfoam-org`
  package that the app also finds and uses.
- **Dependencies:** the programs link only `glibc` and `gcc-libs`; the app loads the
  display libraries when it starts (X11 or Wayland, the keyboard maps, EGL and
  Vulkan), D-Bus for the file dialogs, and runs polkit's `pkexec` for Set up
  solver's password prompt. The file dialogs need a desktop portal
  (`xdg-desktop-portal-impl`), which every desktop installs.
- **`provides`/`conflicts` `fluidcraft`:** the name a package built from source
  would have; the two install the same files, so only one can be installed.
- **`!strip`, `!debug`:** the programs are installed as released and tested.
- **`license`:** `Apache-2.0`, Fluidcraft's own licence. The third-party notices
  (`LICENSES/`) are installed with it.

## A release

The release workflow writes the recipe for the published archive. Updating the AUR
is then a copy and a push into a clone of `ssh://aur@aur.archlinux.org/fluidcraft-bin.git`:

```sh
python3 scripts/aur_package.py --dist <the release's files> --out <AUR clone>
cd <AUR clone> && makepkg --printsrcinfo | diff - .SRCINFO
git add PKGBUILD .SRCINFO && git commit -m "<version>" && git push
```

Building it once with `makepkg -si` before pushing checks the download and the
SHA-256.

## Tests

`scripts/test_aur_package.py`: the filled recipe pins the version, the address and
the archive's SHA-256; CI and the release differ only in the address; every refusal.
Where `makepkg` is there: `.SRCINFO` is what `makepkg --printsrcinfo` prints, the
package built from a stand-in archive has every file under `/usr` and its licences
under `fluidcraft-bin`, and makepkg refuses an archive that isn't the pinned one.
The install test (`.github/workflows/install-test.yml`, job `arch`) builds the
package from CI's own archive and installs it with `pacman -U` on a clean Arch.
