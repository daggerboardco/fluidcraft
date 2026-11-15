# Saved field inspection

Results can load an explicitly selected numeric time and named volume field from a
saved case without OpenFOAM or conversion tools. The source label is captured with
the loaded data (canonical case, exact time and field), not inferred from later setup
edits. Case/time/field changes clear the previous view. The current case is explicitly labelled as unsnapshotted. Selecting a retained
simulation binds inspection to its materialized immutable output and simulation
identity, independently of the editable scenario. Reopened self-contained documents
supply retained output without the original case or solver tools. Failed retained
selection leaves inspection unavailable until a successful selection or an explicit
Use current case results action; it never falls back silently to the mutable case.
Document/case changes discard cached fields; scenario variation preserves the
explicit retained result identity while discarding the displayed field.

## Supported subset

- Static single-region, reconstructed ASCII constant/polyMesh: vectorField points,
  faceList faces, labelList owner and neighbour.
- ASCII volScalarField and volVectorField internalField, uniform or nonuniform
  List<scalar>/List<vector>. Vector values are displayed as magnitude.
- Seven dimension exponents are displayed without silently interpreting kinematic
  pressure as Pa. The legend range includes all internal cells.
- A rotatable orthographic exterior wireframe uses each face's owner-cell value.
  This is not boundary-patch data, interpolated contours, slices or volume rendering.
  Concave polygon connectivity is retained; no unsafe triangle-fan fill is assumed.

Binary/compressed fields, directives/substitutions, moving/time-local meshes,
non-reconstructed decompositions, other classes and multi-region layout are not
supported. Unsupported data returns an error, never invokes a converter or solver.
Boundaries are checked for balanced syntax but their values are not interpreted.
This inspection does not validate CFD accuracy or mesh quality.

## Bounds and consistency

Each file is limited to 16 MiB; counts to 100000; faces to 256 vertices each and
600000 total vertices; tokens to 2000000; boundary nesting to 64; case directory
entries to 4096. Numeric values must be finite and no larger than 1e100 in magnitude.
Paths must resolve within the selected case. Counts and addressing are checked before
association. Active case operations disable inspection. External tools must not
mutate a case during loading: the current reader is not a transactional filesystem
snapshot, and cannot detect every concurrent external rewrite. Loading is bounded
but synchronous; slow/network filesystems can pause the UI. These limitations are
not a claim of general OpenFOAM support.

## Reuse preflight

The maintained VTK vtkOpenFOAMReader was inspected: it provides much broader format,
region and decomposed-case coverage, but requires a C++ VTK integration absent from
this Rust/egui application. The crates.io OpenFOAM search returned primitive-function
libraries (including a yanked predecessor), not a demonstrated bounded standalone
saved mesh/field reader. No new dependency is added. The deliberately restricted
reader uses the existing anyhow dependency and std; VTK remains the preferred
candidate when broader visualization is scoped. Sources:

- https://github.com/Kitware/VTK/blob/master/IO/Geometry/vtkOpenFOAMReader.h
- https://crates.io/search?q=openfoam

## Verification

Run cargo test --locked --lib fields::tests and the regular GUI checks. Tests cover
scalar association/source metadata, vector magnitude, malformed field and mesh
counts, addressing, directives, nonfinite numbers, nesting syntax, resource bounds,
path traversal, symlink escape, case locks and moving-mesh rejection. Synthetic
fixtures are implementation checks, not numerical or experimental validation.
Native interaction and real saved OpenFOAM output remain separate readiness gates.
