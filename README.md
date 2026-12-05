# Fluidcraft

A CFD (Computational Fluid Dynamics) application written in **Rust**, using
**OpenFOAM** as the compute backend.

Fluidcraft orchestrates OpenFOAM's meshing and solving tools as subprocesses —
no FFI. It targets credible, reproducible CFD from geometry through saved results,
with an initial CPU workflow. The native Fluidcraft workspace is the primary application
frontend; the CLI is its companion for automation, scripting and headless use, backed
by the same engine. The application is an early prototype, not production-qualified;
implemented commands do not establish numerical verification or experimental validation.

> **Licensing.** All tools and excerpts Fluidcraft uses are open source,
> public domain, or used under fair use; fair use never extends to a compiled
> runtime dependency (see the runtime-dependency rule in
> [licensing.md](licensing.md)). Details in [licensing.md](licensing.md); the
> dependency license matrix (including solidcore/solidcraft) lives in
> [LICENSES/DEPENDENCIES.md](LICENSES/DEPENDENCIES.md).

---

## Features

- **OpenFOAM backend** — `blockMesh`, `snappyHexMesh`, solvers, and
  `decomposePar` invoked as subprocesses.
- **Geometry import** — STEP → STL via the `solidcraft-cli` binary (the
  solidcore B-rep kernel), run as a subprocess — no FFI.
- **Case scaffolding** — generate a valid OpenFOAM case skeleton with
  `fluidcraft new`.
- **Native workspace** — the primary frontend: Home, guided setup, surface preview,
  explicit mesh/solve and read-only saved results. See [scope and limitations](docs/gui.md);
  documents and field visualization remain incomplete.
- **Companion CLI** — automation and scripting through `check`, `new`, `mesh`, `solve`, `geometry`, `results`, `monitor`,
  `parallel` subcommands.
- **Rust orchestration** — shared native-workspace/CLI engine, geometry import and
  meshing/solver subprocess control.
- **Parallel orchestration** — MPI domain decomposition via OpenFOAM; end-to-end
  acceptance remains part of M0.
- **Planned work** — completion of the native workflow and separately qualified GPU
  acceleration; neither is a
  claim of a currently validated implementation.

## Architecture

```text
Native workspace (primary frontend) ─┐
                                    ├─ Shared Rust engine ─ OpenFOAM mesh/solve
Companion CLI (automation/headless) ─┘                    └─ STEP converter
```

OpenFOAM is treated as a CLI library: Fluidcraft generates case files and runs
the OpenFOAM tools as subprocesses. This keeps Fluidcraft FFI-free. GPU qualification
is a separate performance track, not a first-release prerequisite. It requires CPU
numerical equivalence and paired whole-case speedup; backend selection alone is not
accelerated CFD evidence. See [performance scope](roadmap.md#gui-examples-and-performance).

## Installation

### Ubuntu

Paste this command into a terminal. It installs Fluidcraft for you alone, with no
admin rights.

```bash
wget -qO- https://github.com/daggerboardco/fluidcraft/releases/download/v0.1.0/install.sh | sh
```

The install downloads Fluidcraft with `curl`. Ubuntu's desktop doesn't include it;
if the command says so, add it once with `sudo apt install curl` (this needs admin
rights) and run the command again.

It puts the app in `~/Applications/Fluidcraft.AppImage` and adds Fluidcraft to your
applications menu. It checks the download against the release's SHA-256 list, and
also checks that list's signature when your OpenSSL is 3.5 or newer. Run the same
command again to repair or reinstall; Help → Check for updates… keeps the app up to
date. On the first start, Fluidcraft offers to set up the solver.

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

The package installs the release's own programs, checked against the release's
SHA-256, and pacman owns the files: update Fluidcraft as you update your other AUR
packages. On the first start, Fluidcraft offers to set up the solver.

### Build from source

#### Prerequisites

- Rust toolchain (edition 2021+, tested on 1.98).
- OpenFOAM — install a distro build (`openfoam` / `distro-clean`) and **source
  its `bashrc`** so `blockMesh`, solvers, etc. are on `PATH`.

#### Build

Build and launch the native application:

```bash
cargo build --locked --release --features gui --bin fluidcraft-gui
cargo run --locked --release --features gui --bin fluidcraft-gui
```

The binary is `target/release/fluidcraft-gui`. See [native workspace setup](docs/gui.md)
for display support, external tools and current limitations. The Cargo `gui` feature
is a build/dependency boundary, not an optional-product designation.

For companion CLI automation or headless environments:

```bash
cargo build --locked --release --bin fluidcraft
```

The CLI binary is `target/release/fluidcraft`. Existing Cargo defaults are unchanged.

## Companion CLI usage

```bash
# Verify OpenFOAM is available and report the version
fluidcraft check

# Generate an OpenFOAM case directory
# Refuses to overwrite an existing case; pass --overwrite to replace it
fluidcraft new /path/to/case

# Run the meshing pipeline (blockMesh + snappyHexMesh)
fluidcraft mesh /path/to/case

# Run a solver over a case directory
fluidcraft solve /path/to/case --solver simpleFoam
```

### Example end-to-end

```bash
fluidcraft new ./my-case
# ... populate geometry, boundary conditions, materials ...
fluidcraft mesh ./my-case
fluidcraft solve ./my-case --solver simpleFoam
```

## Project layout

```
Fluidcraft/
├── Cargo.toml        # Rust crate stack
├── roadmap.md        # Approved milestones and acceptance scope
├── LICENSE           # Apache-2.0 (Fluidcraft's own code)
├── licensing.md      # Licensing & copyright-compliance rules
├── LICENSES/         # Dependency license matrix (incl. solidcore/solidcraft)
├── CHANGELOG.md      # Release history
├── src/
│   ├── bin/gui.rs    # Primary native application frontend
│   ├── lib.rs        # Shared execution engine
│   ├── main.rs       # Companion CLI entry point + tokio runtime
│   ├── cli.rs        # clap CLI: check / new / mesh / solve
│   ├── error.rs      # Typed error enum
│   └── of.rs         # OpenFOAM subprocess orchestration
└── .github/          # CI + issue/PR templates (GitHub)
```

## Roadmap

The approved plan lives in [roadmap.md](roadmap.md). All milestones remain incomplete;
M0 has prototypes and bounded checks, not end-to-end acceptance. GitHub Issues owns status.

| Milestone | Outcome |
|---|---|
| M0 — CPU foundation | Pinned tool contracts; geometry/domain → mesh → serial/parallel solve → saved results, with negative tests, conservation and analytical verification |
| M1 — Fluids and flooded pumps | Sourced temperature-aware Newtonian materials and reference-qualified flooded rotating-reference-frame pump cases |
| M2 — Usable application and moving interfaces | GUI/CLI equivalence on the proven engine; separately qualified transient rotor–stator and liquid–gas free surfaces |
| M3 — Thermal systems | Heat exchangers, temperature-dependent transport and required conjugate coupling with energy/reference checks |
| M4 — Phase-change energy | Supported transitions with phase/property consistency, pressure dependence and mass/energy/reference checks |

GPU qualification is separate from these first-release prerequisites. Free surfaces do
not imply cavitation or boiling support. A successful solver run is not engineering
acceptance; see [validation and evidence](docs/validation.md).

## Contributing

Contributions are welcome! See [`CONTRIBUTING.md`](CONTRIBUTING.md).

## License

Fluidcraft's own code is licensed under the [Apache License, Version 2.0](LICENSE). OpenFOAM is
distributed under **GPL-v3** and is used here as an external subprocess — see
[licensing.md](licensing.md) for details.

See [saved-result inspection](docs/results.md) for read-only results and monitoring.
