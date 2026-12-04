# openfoam14-bin: the solver package on Arch

The recipe Set up solver builds on Arch (docs/adr/0018), and the one the AUR gets.
It downloads openfoam.org's own Ubuntu 26.04 package of OpenFOAM 14 at the pinned
pack, checks it against a pinned SHA-256, and repackages it on the user's machine
into `/opt/openfoam14`, the path the Ubuntu package uses and the app already looks
in. The project never publishes OpenFOAM itself.

| File | What it is |
|---|---|
| `PKGBUILD` | The recipe. The app builds it into the program (`solver_setup::PKGBUILD`), so Set up solver always builds the recipe of its own release. |
| `check-libraries.sh` | The library check `check()` runs: every program and library must find the libraries it links, on the path the OpenFOAM `etc/bashrc` sets. Pinned by its SHA-256 in the recipe. |
| `.SRCINFO` | What the AUR reads: `makepkg --printsrcinfo > .SRCINFO` after every change to the recipe. |

## Why each part is there

- **Ubuntu 26.04's build:** it links Open MPI 5 (`libmpi.so.40`), as Arch's `openmpi`
  does; the older Ubuntu builds link Open MPI 4.1. Every library it needs comes from
  Arch's own packages: `openmpi`, `scotch`, `zlib`, `libgomp`, `gcc-libs` and `glibc`
  (prototype #95).
- **The pinned SHA-256:** `dl.openfoam.org` redirects to a plain-http mirror, so the
  pin is what makes the download trustworthy. It is the SHA-256 that openfoam.org's
  signed package index (`dists/resolute/InRelease`, then `main/binary-amd64/Packages.gz`)
  gives for the file.
- **The library check when built:** Arch is rolling. If a library changes its name or
  version (an Open MPI soname bump, say), the build fails and names the files and the
  libraries, instead of the solver failing later. A change that keeps the library's
  name and version but changes what is inside it (possible with `scotch`, whose library
  names have no version) is not caught.
- **No ParaView:** the reader plugins in `lib/paraview-*` need Ubuntu's ParaView, and
  Fluidcraft never runs ParaView. Debian's packaging notes (`usr/share/doc`) are dropped.

## A new pack

When an app release pins a newer pack (`solver_setup::PACK`): set `_pack`, reset
`pkgrel=1`, take the new file's SHA-256 from openfoam.org's signed index, rebuild
`.SRCINFO`, and build it once with `makepkg` (the library check runs). The unit tests
check that the recipe's pack is the app's pin.

## Submitting to the AUR

The owner submits this folder's `PKGBUILD`, `check-libraries.sh` and `.SRCINFO` (#118).
Set up solver doesn't use the AUR: it builds this copy, so the two must stay the same.
