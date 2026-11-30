# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Removed

- The built-in Therminol 66 fluid. Its property data traces back to the manufacturer's
  datasheet, which the default library does not use (docs/adr/0009). Documents and
  commands that name it now report an unknown fluid.

### Added

- Geometry tree (#107): the Stage list nests the geometry pieces under Geometry: the
  fluid region (internal flow) with its boundary regions under it, or the solid body
  (external flow), each with a show/hide eye. A hidden piece's faces leave the Geometry stage's 3D
  view (a Geometry-stage view; other stages still draw the model) and its picking (faces behind it are drawn and picked instead) and the selection;
  the hidden set is saved with the document view, and a document from before the tree
  shows everything. Right-click a body → Material: the fluid region takes one of the
  Physics fluids and assigning it sets the Physics fluid; a solid body says its
  materials come with the material library (#114). By keyboard, Tab to a row and Enter
  selects it, and the task pane offers Show and Material; Shift+F10 or the Menu key on
  a row selects it and focuses that control.

- Pick boundary regions by clicking faces in the 3D view (#98). A STEP model's faces are
  drawn in their region's colour (inlet blue, outlet orange, wall grey, other names from
  a palette) with a legend, so the guess is corrected visually. Hover highlights a face,
  click selects, Shift or Ctrl+click adds or removes, empty space clears; a toolbar over
  the viewport and a right-click menu assign the selection to a region or a new name.
  The face list stays as the keyboard route, with short names ("Face 3, planar,
  304 mm²"), details in the description, and a selection shared with the view.

### Changed

- Shortcuts (owner decision): F8 solves (guarded, as the toolbar's Solve) and F7
  builds the current stage (Geometry: preview or create the case; Mesh: generate the mesh;
  Solve: solve). F5 no longer solves. Neither key fires while a value is being edited.

- Setup stages in study order: Geometry, Physics, Boundary conditions, Mesh, Solve,
  Results (#100). Domain and Materials are retired: flow type, fluid and temperature
  are on Physics, the Flow box on Geometry, cell size and wall layers on Mesh. Boundary
  conditions apply to the regions named on Geometry (no second region table). The
  Stage list shows each stage's state and marks stages to review or rerun; the New
  case dialog asks for the flow type. Older documents open on the matching stage.
- Temperatures default to °C with a quick °C/K/°F selector beside the Physics temperature field; the fluid is shown as readable
  properties with units, its source and licence behind Details (#103).

### Added

- Top toolbar over the viewport, the same on every setup stage (#105): **Solve** (F8)
  checks each stage's readiness first, including a mesh to generate again; Solve → Start simulation uses the same checks. When something is missing it starts nothing and
  lists what is needed, per stage, as a tooltip and as a keyboard list whose items go to
  their stage; when ready it runs the Solve stage's solve, writing the case files first,
  and shows progress with a Cancel while it runs. The view's orbit, zoom and fit tools
  are kit icon buttons on Geometry and Results (Results' text-button row is gone), and
  **Slice** on Results adds a slice.
- Results: any number of slices (#106). Each is named (Slice 1, Slice 2, …), has its
  own normal (X, Y or Z) and offset, and is listed under Results in the Stage list with
  a show/hide eye; selecting one shows its controls in the task pane, where it can also
  be shown, hidden or removed by keyboard. Every visible slice is drawn with the one
  loaded field on one colour bar, its range shared over the visible slices or taken
  from the selected slice. A slice that misses the fluid says "Doesn't cut the fluid at
  this offset" in its row and the task pane instead of over the view. Slices are saved
  with the document; a document from before slices takes the one default slice it used
  to show when its field loads.

- Example packs (#85, #86): `fluidcraft example pack` writes a reproducible tar.gz of a
  built example and its manifest (size, SHA-256); `examples/catalogue.json` pins each
  pack and is compiled into the app; `scripts/release_example_packs.py` checks packs
  against their pins and uploads them to an existing release only with `--publish`.
  The start page's Examples download a pack on request (progress, Cancel, announced
  failures, including a private repository), verify it, unpack it safely, open it at
  Results with the base run's field and section loaded, and remove it
  (docs/examples.md#example-packs).
- Pipe flow example (#84): `examples/pipe` holds the owner's Apache-2.0 pipe model
  (`fluid.step`, `pipe.step`) and `example.json` (face names with fingerprints, the
  laminar base run, transitional and turbulent variants, reference values).
  `fluidcraft example build examples/pipe --out DIR` imports the STEP faces, creates,
  meshes and solves the base run, checks it against the reference values and writes
  `pipe.flc`, which opens at Results with the variants set up in the simulation
  history (docs/examples.md).
- k-omega SST for internal flow: `momentum` in the internal-flow settings and a
  Momentum model choice on the Physics stage (internal flow), with inlet turbulence intensity and
  mixing length; y+-insensitive wall functions (docs/internal-flow.md#turbulence).
- Opt-in straight-pipe verification against laminar Poiseuille flow and the Blasius
  friction factor (`tests/pipe_verification_openfoam.rs`).
- STEP faces as boundary regions for internal flow: the STEP converter's face-tagged
  export keeps each B-rep face; the Geometry stage lists the faces (area, centre,
  planar normal) and names each one (inlet, outlet, wall or a custom name), guessing
  the open-end caps as inlet (the lower) and outlet. Faces with the same name merge
  into one region and feed the same internal-flow path as a named-region STL.
  `fluidcraft geometry faces` writes the face-tagged surface.

### Fixed

- Setup edits apply to the open case: its files are written again at once, and an
  existing mesh or results are marked to rerun or stale, never deleted (#104).
- Recovery snapshots no longer block the UI (#93): they write in the background without
  disabling controls, reuse unchanged case files and skip identical snapshots, and a
  case lock left by a killed process is recognised by its owner record and cleared.
- "Loading the OpenFOAM environment…" and other short step announcements stay at least
  1.5 s, so a screen reader speaks them; the operation itself never waits. The
  published status changes at most every 0.15 s, so Orca's filter for announcements
  less than 0.1 s apart no longer drops the last status of a burst.

- Results: section-plane view for internal flow at real mesh sizes (#89). A native,
  streaming, read-only reader for reconstructed `constant/polyMesh` and volume
  fields in ASCII or binary, optionally gzip-compressed, bounded by documented
  limits (about five million cells), run off the UI thread with progress and
  cancel. A section plane (default: through the centre, normal to the smallest
  extent; X/Y/Z normal and offset controls) is cut exactly through the cells and
  coloured by |U| or p with a colour bar, units and range; boundary patches are
  drawn for context by kind, or optionally coloured by the field; orbit, zoom, pan and fit; a spoken text summary of min, max
  and area-weighted mean on the plane. Replaces the 100,000-item / 16 MiB exterior
  wireframe viewer.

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
