<p align="center">
  <img src="packaging/linux/icons/256x256.png" alt="Fluidcraft logo: the letters FC in the swirl of air flowing past them" width="128" height="128">
</p>

# Fluidcraft

*Desktop CFD: from geometry to results, step by step*

`v0.1.0` · Early release: real OpenFOAM meshing and solving, Linux only, laminar external
flow. Not yet validated for engineering decisions ([details](docs/validation.md)).

<p align="center">
  <img src="docs/images/readme/hero.gif" alt="Fluidcraft's Results view: air speed on a Plane through the letters FC, with swirls shedding into the wake behind them" width="100%">
</p>

*Vortex shedding behind the letters, solved with OpenFOAM in Fluidcraft.*

## What it does

- **Bring your geometry.** Import STEP parts for internal flow (through pipes and
  channels) or external flow (around a body in an External volume).
- **Guided setup.** A design-study tree takes you through materials, boundary conditions
  and the mesh, and ticks off each step when it's done.
- **Mesh and solve with OpenFOAM.** Refinement regions where the flow matters, with
  serial or parallel runs from one Solve button.
- **See the results.** Colour-mapped Planes through saved fields, animation over time,
  and export to GIF or MP4.

## Install

### Ubuntu

Paste this command into a terminal. It installs Fluidcraft for you alone, with no
admin rights.

```bash
wget -qO- https://github.com/daggerboardco/fluidcraft/releases/download/v0.1.0/install.sh | sh
```

It puts the app in `~/Applications/Fluidcraft.AppImage` and adds it to your applications
menu. It checks the download against the release's SHA-256 list (and that list's
signature, with OpenSSL 3.5 or newer). Run it again to repair; Help → Check for
updates… keeps the app up to date.

### Arch Linux

Install the AUR package `fluidcraft-bin` with your AUR helper, for example:

```bash
yay -S fluidcraft-bin
```

Or without a helper (you need `base-devel` and `git`):

```bash
git clone https://aur.archlinux.org/fluidcraft-bin.git
cd fluidcraft-bin
makepkg -si
```

pacman owns the files: update Fluidcraft as you update your other AUR packages.

On the first start, Fluidcraft offers to set up the solver.

### Build from source

You need Rust 1.98 or newer and NASM (`nasm`, for the MP4 encoder on x86_64).

```bash
cargo build --locked --release --features gui --bin fluidcraft-gui   # the app
cargo build --locked --release --bin fluidcraft                      # the CLI only
```

At runtime it needs OpenFOAM Foundation 14 (`fluidcraft setup-solver` installs it on
Ubuntu and Arch) and `solidcraft-cli` on `PATH` for STEP import. Display support, tools
and limits: [docs/gui.md](docs/gui.md). Contributing workflow and tests:
[CONTRIBUTING.md](CONTRIBUTING.md).

## Workflow tour

<p align="center">
  <img src="docs/images/readme/home.png" alt="The Home page: start from a template, a new case or a saved document, and the Pipe flow example" width="100%">
</p>

*Start from an example or your own STEP file.*

<table>
  <tr>
    <td width="50%">
      <img src="docs/images/readme/pipe-geometry.png" alt="Geometry: the pipe example's fluid region imported from STEP, its faces named inlet, outlet and wall">
      <br><em>Internal flow: import STEP geometry.</em>
    </td>
    <td width="50%">
      <img src="docs/images/readme/pipe-boundary-conditions.png" alt="Boundary conditions: water assigned, the inlet and outlet coloured on the pipe">
      <br><em>Guided setup: materials, inlets, outlets.</em>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/images/readme/logo-domain.png" alt="Geometry in External flow: the External volume dialog beside the letters FC, which sets the External volume around them">
      <br><em>External flow: the External volume is built around your part.</em>
    </td>
    <td width="50%">
      <img src="docs/images/readme/logo-mesh.png" alt="Results zoomed in on the letters FC: each cell drawn in one colour, small cells at the letters and in their wake, larger cells farther away">
      <br><em>Mesh with OpenFOAM, refined where it matters.</em>
    </td>
  </tr>
</table>

## Example: pipe flow

<p align="center">
  <img src="docs/images/readme/pipe-results.png" alt="Results: velocity magnitude on a Plane through the pipe's bends" width="100%">
</p>

*Water at 20 °C through a bent 10 mm pipe, Re ≈ 1000, laminar. Velocity magnitude on a
Plane through the bends.*

Open it in Fluidcraft from **Home → Examples → Pipe flow**. The base Scenario comes solved,
and a transitional Scenario (Re ≈ 2500) is set up for you to mesh, solve and compare. Details in
[examples/pipe](examples/pipe/README.md).

## Command line

The same engine runs without the window, for scripts and batch runs:

```
fluidcraft check                                             # find and validate OpenFOAM
fluidcraft new ./case --fluid water --temperature-k 293.15   # write an OpenFOAM case
fluidcraft mesh ./case                                       # blockMesh + snappyHexMesh
fluidcraft solve ./case --parallel 4                         # solve on 4 MPI ranks
```

Every command is listed in `fluidcraft --help`.

## Roadmap

Next up, in the order of the [roadmap](roadmap.md): validated turbulent regimes after
laminar verification, then fluids and flooded pumps (M1), rotor–stator and free surfaces
(M2), heat transfer (M3) and phase change (M4). More platforms are planned: Flatpak and
Debian packages, Windows, and eventually macOS.

## Contributing

Contributions are welcome: [CONTRIBUTING.md](CONTRIBUTING.md) covers the workflow, the
tests and the project layout.

## License

Fluidcraft's own code is licensed under the [Apache License, Version 2.0](LICENSE).
OpenFOAM is GPL-3.0 and runs as a separate program; Fluidcraft never links it. Every
tool and excerpt Fluidcraft uses is open source, public domain or used under fair use,
and fair use never covers a compiled runtime dependency. Details in
[licensing.md](licensing.md); the dependency licence matrix is in
[LICENSES/DEPENDENCIES.md](LICENSES/DEPENDENCIES.md).
