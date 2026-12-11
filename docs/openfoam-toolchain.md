# Supported OpenFOAM tool contract

The tested baseline is OpenFOAM Foundation 14, build 14-a4a8a1eff092, in its
sourced shell environment. Other distributions and releases are not qualified by
these checks. Version discovery reports the product banner, not dictionary format 2.0.
It accepts only successful probes and reads both output streams.

- Mesh validation uses checkMesh -latestTime.
- Generated cases use system/decomposeParDict, numberOfSubdomains and scotch.
- Parallel solves update only the rank entry using foamDictionary, preserving
  custom methods and coefficients. Decomposition uses no unsupported rank flag.
- The default solver is foamRun; the generated controlDict selects incompressibleFluid.
  Explicit solver executables remain supported.
- One rank uses the serial path. Zero ranks fail. Two or more ranks use
  mpirun -np N with the solver's -parallel flag, then reconstructPar over every
  saved time.
- `solve` chooses its rank count for this computer when `--parallel` is not
  given (#289): every physical core but one, so the computer stays responsive —
  the same rule as the app's Preferences → Hardware → "Cores to use for solving"
  on Automatic — and at least one. The count is also capped by the case's domain
  size (#290): a mesh too small to split efficiently gets fewer ranks, read from
  the cell count OpenFOAM writes into the mesh header, so an unmeshed or
  unreadable case falls back to the hardware default rather than guess. A mesh
  below the cells-per-rank floor runs serially. `--parallel auto` says the same
  explicitly; a number fixes the count and `--parallel 1` runs serially. The
  `parallel` command keeps its own default of two ranks.
- Reconstruction failure is fatal. Existing processor directories are not forcibly
  deleted; use a fresh case or manage prior decomposition explicitly.
- Standard solver residual lines and legacy diagnostic blocks are parsed. Residual
  parsing is not physical convergence, conservation or experimental validation.

Old generated cases with only decomposeDict must be regenerated or migrated to the
supported dictionary contract before parallel solving. No destructive migration is
performed. Reconstruction reconstructs every saved time the solver wrote, so the
case root holds the same time history a serial solve would have written (#291).

## OpenFOAM environment

The app (`fluidcraft-gui`) runs Check OpenFOAM tools, meshing and solving in the
OpenFOAM chosen in Preferences → OpenFOAM, in this order:

1. The `etc/bashrc` named there.
2. An OpenFOAM already sourced in the app's own environment (`WM_PROJECT_DIR` set).
3. The first existing `etc/bashrc` among common openfoam.org install locations,
   newest release (14, 13, 12) first: `/opt/openfoamN`, `~/OpenFOAM/OpenFOAM-N`
   and `/opt/OpenFOAM/OpenFOAM-N`.

For 1 and 3 each operation first sources the file ("Loading the OpenFOAM
environment…", announced for at least 1.5 s; see [accessibility](accessibility.md)) in a separate non-interactive `bash` with `BASH_ENV` cleared, and
gives the variables it sets to every tool the operation starts. The path must be
absolute; the file must source without error and set `WM_PROJECT_DIR`, and a
failure names the file with the last lines it wrote to stderr. That shell's
output is the environment itself, so it is never shown in the status, the task
pane or the accessibility tree; each tool's step shows only its own output. The
app's own environment is never changed. Help → About reports the version of the
same selected OpenFOAM.
The command-line program (`fluidcraft`) runs `check`, `mesh`, `solve`, `parallel` and
`example build` the same way (the same launch code), with no Preferences: an OpenFOAM
already sourced in its environment, else the first common install location. Its other
commands, `setup-solver` included, don't load OpenFOAM. Choosing among several installed
versions, and installing them, is the OpenFOAM version manager (#71).

System workaround: on Ubuntu 26.04 (the newest LTS) OpenFOAM hangs while it starts
unless hwloc's OpenGL component is off. There the shell that sources the `etc/bashrc`,
and every tool an operation starts, get `HWLOC_COMPONENTS=-gl` unless the user's
environment sets it (docs/adr/0018). Other systems get nothing.

## Set up solver

Set up solver (docs/adr/0018) installs the OpenFOAM this Fluidcraft is tested with, on
Ubuntu and Arch. It doesn't find installs itself: the selection above decides whether a
supported OpenFOAM is in use (openfoam.org release 14), so the pinned package lands in
`/opt/openfoam14`, one of the common locations, and is found like any other install.

On Ubuntu it runs one script as root, after one admin password prompt (`pkexec
/bin/sh -c …`; polkit's dialog names `/bin/sh`):

1. Adds `/etc/apt/sources.list.d/fluidcraft-openfoam.sources` for
   `http://dl.openfoam.org/ubuntu` and the system's code name, with openfoam.org's key
   (fingerprint `678184F120A87A475F6569726C0DAC728B29D817`, `data/openfoam-org.asc`) in
   its `Signed-By` field, so the key is trusted for that source only. A system that
   already has a source for dl.openfoam.org keeps it and gets none added (two entries
   with different keys make apt refuse both). The repository is plain http because its
   package files redirect to an http mirror and apt refuses an https-to-http redirect;
   apt checks every file against the repository's signed index.
2. `apt-get update`.
3. Lifts a hold on `openfoam14` if there is one (an upgrade), then downloads
   `openfoam14=20261008` without installing it.
4. Installs it with `--no-install-recommends` (no ParaView).
5. `apt-mark hold openfoam14`.

Cancel closes the script's input (Fluidcraft can't signal a process that runs as root).
Before step 4 the script stops the running command, removes a source it added, puts
back a hold it lifted and exits; step 4 is never interrupted. Afterwards Preferences →
OpenFOAM names `/opt/openfoam14/etc/bashrc`. When an app release pins a newer pack than
the installed one (`dpkg-query`), the app asks before upgrading at start; "Not now"
keeps the installed solver and isn't asked again for that pin.

On Arch it builds the solver package `openfoam14-bin`
(`packaging/aur/openfoam14-bin`, the same recipe as the AUR's) and installs it with
pacman, in one script as root after one admin password prompt. makepkg refuses to run
as root, so the script runs it as `nobody` (`setpriv --reuid --regid --clear-groups
--reset-env`), never as the user who started Fluidcraft: a process of the user's could
otherwise change the recipe or the sources while makepkg runs, and root would install
the result. Root makes a new folder under `/var/tmp` (`mktemp -d`, mode 0700), writes
this Fluidcraft's own recipe and library check into it, and gives the folder to
`nobody`, so the user can't open it. makepkg runs there with a cleared environment:
`HOME`, `TMPDIR`, `XDG_CONFIG_HOME`, `XDG_CACHE_HOME`, `GNUPGHOME`, `BUILDDIR`,
`SRCDEST`, `PKGDEST`, `SRCPKGDEST` and `LOGDEST` all point into that folder, so it
reads only `/etc/makepkg.conf` and writes nowhere else. The script removes the folder
when it ends:

1. Downloads openfoam.org's Ubuntu 26.04 package of pack 20261008 and checks its
   pinned SHA-256 (`makepkg --verifysource`).
2. Asks pacman which of the solver's libraries (`openmpi`, `scotch`, `zlib`, `libgomp`,
   `gcc-libs`, `glibc`, `bash`) and makepkg's `fakeroot` are missing (`pacman -T`), and
   downloads them (`pacman -Sw`). It never refreshes the package lists: `pacman -Sy`
   without `-u` is a partial upgrade. A system whose lists are too old to download
   from fails here; update the system, then try again.
3. Installs them as dependencies.
4. Builds the package (`makepkg --check`): its library check runs `ldd` over every
   program and library with the OpenFOAM `etc/bashrc` library path, and fails the
   build if one is missing. Root then copies the built package into a new folder
   only root can change and checks that the copy's `.PKGINFO` names `openfoam14-bin`
   at the recipe's version (`pacman -Qp`). If this step fails or is cancelled, the packages step 3 installed
   are removed again.
5. Installs that copy with `pacman -U`, then removes `fakeroot` if step 3 installed it.

The package installs `/opt/openfoam14`, so it is found like the Ubuntu package.
Steps 3 and 5 are never interrupted; a cancel asked for during step 3 takes effect
after it. Cancel stops makepkg's own download too: each step runs in a process
group of its own. The installed pack is read with `pacman -Q openfoam14-bin`.
The AUR's source-built `openfoam-org` package installs to
`/opt/OpenFOAM/OpenFOAM-14`, another common location, so it is found and used
as it is, and Set up solver isn't offered.

`fluidcraft setup-solver` runs the same setup from the command line; `--admin sudo`
uses `sudo -n` for headless runs, `--admin none` runs it directly as root, and
`--status` exits 0 only when a supported solver is selected. It exits 0 when the solver
is set up, 75 (`EX_TEMPFAIL`) when a download failed (reading the package lists or
downloading the package: openfoam.org's server or the network, so trying again later
can pass; what the setup changed was put back; on Arch also downloading the libraries
it needs), and 1 for any other failure.

Host-compatibility default: every tool an operation starts gets
`OMPI_MCA_accelerator=null` unless the user's environment or the sourced
OpenFOAM environment sets `OMPI_MCA_accelerator`. The shell that sources the
`etc/bashrc` does not get the default, so a bashrc that chooses a value
conditionally (`${OMPI_MCA_accelerator:-cuda}`) sees only the user's own. It keeps Open MPI from initialising CUDA and ROCm
accelerator components on hosts that have both, which can stop `mpirun` before
the solver starts; the CPU solvers do not use accelerator memory. To let Open MPI
choose, set the variable yourself (any value, including empty, is kept).

## Reproduce tool compatibility checks

After sourcing Foundation 14 and building Fluidcraft, run:

    python3 scripts/test_openfoam14.py <fluidcraft-binary> --scratch <scratch-directory>

The opt-in harness creates fresh cases and retains private raw evidence in the supplied
scratch directory. It shortens the generated run to 0.0002 and writes each 0.0001; it is
not a full-duration or unedited-default numerical acceptance test. It checks serial/two-rank
execution, actual rank counts, finite saved U/p/phi fields, reconstruction and mesh verdicts.
It also checks zero ranks, missing tools/cases/solver and forced mesh-check, decomposition
and reconstruction failures. Unit tests cover banner, dictionary and residual contracts.

Do not upload raw scratch files: logs and generated test wrappers contain local paths.
The Python harness is opt-in and does not run real tools in ordinary hosted CI.
Boundary layers, read-only results, conservation/reference acceptance, arbitrary geometry,
other physics, GPU acceleration and full job cancellation remain separate work.
