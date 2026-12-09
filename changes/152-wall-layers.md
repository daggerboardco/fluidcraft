### Added

- After a mesh, Messages warns for each wall whose wall layers miss the coverage or thickness aims, naming the measure and the value against its aim; the warning opens Wall layers in the Mesh dialog, and Solve stays available (#152, #153).

### Repository

- The mesher asks for its layer fields when it meshes (a write-level flag; no meshing control changes), and an opt-in OpenFOAM 14 test measures wall layers M1–M3 on a circular pipe, a square duct and an imported STEP part meshed through the app's writer; the measured run is recorded in docs/verification.md and the measures are enforced there (#152).