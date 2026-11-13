# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- Adopt Apache-2.0 only for current Fluidcraft code and documentation, replacing
  the previous MIT project license. Align package metadata and contributor guidance;
  preserve third-party licenses and permissions already granted for earlier versions.

### Added

- Project scaffolding (Phase 0).
- CLI subcommands: `check`, `new`, `mesh`, `solve`.
- `geometry convert` subcommand: import a STEP model into a normalized ASCII
  STL via the solidcraft CLI (the solidcore / SMLib Rust-port kernel). Handles
  binary + ASCII STL, solidcraft's 80-byte-header hybrid format, and unit
  scaling (`--scale`, e.g. 0.001 for mm -> m).
- Geometry-import module (`src/geometry.rs`) with STL read/write, bounding-box
  helpers, and solidcraft binary auto-discovery (`--solidcraft` / `$FLUIDCRAFT_SOLIDCRAFT` / PATH).
- OpenFOAM case scaffolding via `fluidcraft new`.
- Project `LICENSE` and dependency-license manifest (`LICENSES/DEPENDENCIES.md`).
- CI workflow (build + clippy on Linux).
- Overwrite guard for `fluidcraft new` (`--overwrite` flag; refuses to clobber
  an existing case).
- Absolute path resolution for OpenFOAM case directories.
- `snappyHexMesh` added to the `fluidcraft mesh` pipeline
  (`blockMesh` → `snappyHexMesh`).
- Admin-bypass merge policy documented in CONTRIBUTING.md.
- Dependency & licensing documentation for the geometry kernel: solidcore
  (Apache-2.0; MIT components) and solidcraft (Apache-2.0) documented in
  `LICENSES/DEPENDENCIES.md` and `licensing.md`, including tangency-labs' explicit
  authorization and the obligation to keep the local forks linked to the
  `tangency-labs` upstream.
- Phase 3 (solver orchestration) completed: transient PIMPLE solver integrated
  with a passing acceptance gate (net mass imbalance ~-1.6e-11 m³/s, max
  Courant 0.0316, 0 NaN, single connected mesh region).
- CUDA toolkit 13.4.3 installed (`nvcc` on PATH) and verified on the development
  workstation's GPU — Phase 4 (GPU backend) toolchain
  ready. OpenFOAM-14 itself has no GPU backend, so GPU work is a parallel
  accelerator path with the CPU solve as baseline.
- Roadmap rewritten (2026-11-07): redefined Phase 4 so completion means the GPU
  backend computes **real fluid scenarios** (usable for complex CFD), not just a
  clean audit-evidence trail. Added a "fully functional" capability definition, a
  canonical-case validation ladder (Poiseuille → Couette → lid-driven cavity →
  Taylor-Green → cylinder → airfoil → turbulent), an explicit GPU route
  (GPU-enabled OpenFOAM primary / wrapped native solver fallback; writing our own
  CUDA Navier-Stokes solver is out of scope), a new Phase 5 validation &
  verification framework, and a multi-month Phase 4 estimate (no GPU backend
  locally in OpenFOAM-14). Architecture spine (Rust shell + OpenFOAM backend +
  GPU accelerator) unchanged.
- Roadmap Phase 4 redrafted (2026-11-08) after locating the real install
  (OpenFOAM-14 at `.../REDACTED/OpenFoam/OpenFOAM-14`, CPU-only) and the cloned
  but differently configured OGL/Ginkgo. Defined staged GPU build gates G0–G3
  (Ginkgo CUDA → OGL against OF14 → cavity case vs CPU baseline → speedup),
  made the accuracy gate a **tolerance band** (GPU runs are non-deterministic),
  and set OGL/CUDA as the primary CUDA path with PETSc fallback.
