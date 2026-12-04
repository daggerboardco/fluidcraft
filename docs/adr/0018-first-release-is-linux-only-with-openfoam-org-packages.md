# The first release is Linux-only and installs openfoam.org's own packages

openfoam.org publishes OpenFOAM 14 binaries only as Ubuntu packages. The supported ways to run them on macOS and Windows go through a virtual machine (Multipass, a Podman machine or WSL2). We plan to run a native solver on macOS and Windows later, so building that virtual-machine layer now would mean a solver runner, path translation, setup steps and virtualisation checks that get thrown away. So the first release supports **Linux only**: Arch and the newest Ubuntu LTS. The promise names no Ubuntu version numbers; it moves to each new LTS release as it comes out. macOS and Windows follow in a later release, together with a native solver there.

- **Ubuntu (the newest LTS):** openfoam.org's apt package `openfoam14`, pinned to pack 20261008, installed without recommended packages (Fluidcraft never calls ParaView) and held with `apt-mark hold`. On 26.04, the newest LTS today, the app sets `HWLOC_COMPONENTS=-gl` before loading the OpenFOAM environment, because it hangs otherwise. Older LTS releases that openfoam.org still packages are likely to work, but they aren't tested or promised.
- **Arch:** an AUR `-bin` package that downloads the same pinned pack from openfoam.org, as its Ubuntu 26.04 build, and repackages it on the user's machine. That build links Open MPI 5, as Arch does, and its other libraries come from Arch's own packages (`openmpi`, `scotch`, `zlib`, `libgomp`). The prototype (#95) ran the pipe example on Arch: meshing, a serial solve and a 4-rank solve, passing the reference check. Because Arch is rolling, the package checks its libraries when it is built. The existing source-built `openfoam-org` AUR package is the documented fallback, and the app already finds it. Fluidcraft itself is also offered as an AUR `-bin` package.
- **Built locally, never published:** Fluidcraft doesn't distribute OpenFOAM binaries, images or root file systems. The user's machine downloads them from openfoam.org and builds anything that needs building. That keeps GPL-3 §6 source-offer duties off the project.
- **The app installs the solver:** a first-run "Set up solver" step asks for admin once, shows its progress, and can be re-run from Preferences to repair an install.
- **Solver updates:** the update button updates only the app. A newer pinned pack arrives only with an app release, and the app asks before upgrading the solver. The old solver keeps working until the user accepts.
- **Re-qualification:** the tested build `14-a4a8a1eff092` is not a released pack. Pack 20261008 contains it plus 9 commits, and the examples are re-run on 20261008 before release.

## Considered options

- **macOS and Windows through a virtual machine in the first release** (a Podman machine on macOS, a dedicated WSL2 distro on Windows): rejected for now. It's temporary work that a native solver replaces. If macOS needs it before then, a Podman machine is the chosen route, and Apple `container` on macOS 26+ is tracked separately (#93).
- **Promising named Ubuntu releases (22.04, 24.04 and 26.04):** rejected. Each release would need its own tests and its own solver package, and the list would go stale as releases come and go. One moving target, the newest LTS, keeps the promise and the tests simple.
- **Podman on Arch:** rejected in favour of a native package.
- **Docker Desktop:** rejected, because its licence binds larger organisations.
- **Shipping our own OpenFOAM build or a published image:** rejected, because of the GPL-3 source duties and the rebuild work, and because there's no upstream macOS or Windows target.
- **The source-built AUR package as the main Arch route:** rejected, because it compiles for hours and its pins belong to a third-party maintainer.

## Consequences

- The release criterion "Linux, macOS and Windows" becomes "Linux (Arch and the newest Ubuntu LTS)".
- The platform-gap work for macOS and Windows moves to the native-solver release. The case-folder decisions already made for Windows still hold for that release: cases live in the user's normal folders and run in place, with a scratch folder only if running in place is more than 10% slower.
