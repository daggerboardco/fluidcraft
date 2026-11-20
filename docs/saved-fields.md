# Saved results: section-plane view

The Results stage shows the flow inside the **Fluid region** (or the box of an
external-flow case) natively: a section plane through the saved mesh, coloured by a
chosen volume field, with the boundary patches drawn for context. Fluidcraft reads the
OpenFOAM files itself; no OpenFOAM, converter or external viewer is used or offered.

The source label is captured with the loaded data (canonical case, exact time and
field), not inferred from later setup edits. Case, time and field changes clear the
previous view. The current case is explicitly labelled as unsnapshotted. Selecting a
retained simulation binds inspection to its materialized immutable output and
simulation identity, independently of the editable scenario. Reopened self-contained
documents supply retained output without the original case or solver tools. Failed
retained selection leaves inspection unavailable until a successful selection or an
explicit Use current case results action; it never falls back silently to the mutable
case. Document/case changes and case-changing operations discard the loaded mesh and
field and cancel a running load; a document write alone keeps them.

## Workflow

1. **Discover saved times** lists the numeric time directories and, for the selected
   time, the volume fields saved there (only each file's header is read).
2. Choose **Saved time** and **Field**, then **Load saved field**. The mesh and field
   load on a worker thread with a named progress bar and **Cancel loading**; the UI
   stays responsive. Loading another field or time at the same case reuses the mesh.
3. The default section is the plane through the centre of the mesh bounding box,
   normal to its smallest extent (the first axis on a tie). For a pipe bent in the
   x–z plane this is the y-normal midplane, which shows both bends. A centre within a
   billionth of the extent of 0 (rounding residue of a symmetric region) is exactly 0.
4. **Section normal** (X, Y or Z) and **Section offset [m]** (a slider over the mesh
   extent) move the plane; **Default section** restores it. Meshes with 200,000 faces
   or more are cut on a worker thread; a newer plane cancels an older cut.
5. **Show boundary surfaces** draws the patches: inlets blue, outlets orange (both
   semi-transparent), walls and other patches translucent grey. Patches are inlets or
   outlets by name (`inlet`/`outlet` in the name) and walls by type or `wall` group.
   Boundaries above 400,000 triangles are thinned evenly, and the view says so.
   **Colour boundary by field** (off by default) colours each boundary face, still
   translucent, by its owner cell's value instead: cell-centred like the section, not
   the patch value, on one scale shared with the section ("section and boundary
   range" under the colour bar). The patch-kind colours remain the default context.
6. The view orbits (drag, or the toolbar's Orbit view left/right/up/down icons), zooms
   (wheel, or Zoom view in/out), pans (middle drag) and fits (Fit view). The toolbar's
   Slice focuses the section's controls. Changing the section normal turns the view to
   face the new plane.

The text summary, also announced politely once when a section settles (not on every
slider step, and not again when a document write briefly locks the controls), names
the plane, field, time, minimum, maximum and area-weighted mean on the section with
units, and the number of cells cut, for example
`Section Y = 0 m, |U| at time 7.862826: min 2.531e-4 m/s, max 0.1849 m/s,
area-weighted mean 0.1078 m/s, over 15714 cells`. The same outcome again (for
example Default section pressed twice) is announced again.

## What the colours mean

Each section polygon is the exact intersection of the plane with one cell and is
filled with that cell's value: cell-centred, flat, not interpolated. Vectors are shown
as magnitude (|U|). The colour scale is viridis over the section's own minimum and
maximum, with the field, units and range on the colour bar. Units come from the
field's dimension exponents: `m/s`, `m²/s²` for kinematic pressure (never relabelled
as Pa), `Pa` for `[1 -1 -2 0 0 0 0]`.

## Supported files

- Static, single-region, reconstructed `constant/polyMesh`: `points` (vectorField),
  `faces` (faceList, or faceCompactList as OpenFOAM writes binary faces), `owner`,
  `neighbour` (labelList) and `boundary` (polyBoundaryMesh).
- `volScalarField` and `volVectorField` `internalField`: `uniform`, or `nonuniform
  List<scalar>`/`List<vector>`, including the `N{value}` uniform-list form.
- ASCII and binary (`arch "LSB;label=32|64;scalar=32|64"`), each optionally
  gzip-compressed (`name.gz`, used when `name` is absent).

Reading is streaming and read-only. `#` directives and `$` substitutions are refused
wherever they are met, so no dictionary is ever executed. A field file is read only up
to the end of its `internalField`: boundary entries (which may hold directives) are
never read or interpreted. Paths must resolve within the case; the final file is opened
without following symlinks and must be a regular file (a FIFO is refused). Time
directories with their own `polyMesh` (moving meshes) and `processor` patches
(decomposed meshes) are refused. A case with `.fluidcraft-run.lock` is refused, before
and after reading, unless the lock is a document capture's, which only reads the case. External tools must not rewrite a case while it is read: the reader
is not a transactional filesystem snapshot.

## Limits

| Limit | Default |
|---|---|
| Bytes read from one file (after decompression) | 4 GiB |
| Points | 6,000,000 |
| Faces | 16,000,000 |
| Point labels over all faces | 64,000,000 |
| Cells | 5,000,000 |
| Patches | 10,000 |
| Points per face | 3 to 1024 |
| Entries in a case or time directory | 4096 |
| Numeric values | finite, magnitude at most 1e100 |

Counts are checked against the limits before reading the list; a count past a limit
fails. Up-front reservations are capped at 64 Ki items and lists grow as items are
read, so a count within the limits that the data does not back costs little; memory is
bounded by the limits.
Binary lists are decoded in 64 Ki-item chunks, so the raw bytes are never held next to
the decoded list. The defaults admit meshes of about five million cells. At the limits
the mesh and one field hold about 650 MB: points 24 B each, faces 4 B per point label
plus 4 B per offset, owner and neighbour 4 B per face, field values 8 B per cell. A
two-million-cell hex mesh (about 6.1 M faces, 24.4 M face labels, 2.1 M points) needs
about 250 MB. The limits are `fluidcraft::fields::Limits`.

Measured on the solved laminar pipe case (250,346 cells, 762,886 faces, 264,328
points, ASCII; release build): mesh 0.28 s, U 0.064 s, midplane cut 7.6 ms, mesh
arrays 27.6 MB, test-process peak RSS 42 MB. The y = 0 midplane is 15,730 polygons in
15,714 cells with an area of 2.6195e-3 m².

## Section geometry

For each face the plane crosses, the crossing points are found on its edges and paired
in order along the cut line (so non-convex faces pair correctly); each pair is a
segment of the owner's and the neighbour's section. A point's identity is its mesh
edge, so a cell's segments chain into closed loops without floating-point matching.
A point lying exactly on the plane counts as on its positive side, so a plane through
a layer of mesh nodes is reported once, by one layer of cells. A concave cell can give
two loops. A cell whose segments do not close (a damaged or open cell) is counted and
skipped. A cell that only touches the plane, at a vertex or along an edge, gives a
degenerate loop (area at most 1e-9 of its squared perimeter); it is not cut and is
left out of the polygons, the cell count and the statistics. Polygon areas come from the Newell sum projected on the plane normal; the
mean in the summary is weighted by them.

## Reuse preflight

The maintained VTK `vtkOpenFOAMReader` provides much broader format, region and
decomposed-case coverage, but requires a C++ VTK integration absent from this
Rust/egui application. A crates.io search for OpenFOAM readers found primitive-function
libraries, not a bounded standalone mesh/field reader. No new dependency is added: the
reader uses std, anyhow and the existing flate2 (gzip). The viridis colour stops are
nine samples of the CC0 matplotlib colormap by Nathaniel J. Smith, Stéfan van der Walt
and Eric Firing (credit requested, no restrictions).

- https://github.com/Kitware/VTK/blob/master/IO/Geometry/vtkOpenFOAMReader.h
- https://crates.io/search?q=openfoam
- https://github.com/BIDS/colormap

## Verification

`cargo test --locked --lib fields:: section::` covers: ASCII, ASCII faceCompactList,
binary (32- and 64-bit labels) and gzip reading the same generated mesh and fields;
uniform fields and uniform lists; units; volume-field discovery; read-only reading;
reading stopping before boundary entries; malformed fields and meshes (counts, NaN,
overflow, directives, substitutions, classes, truncated binary, out-of-range labels,
repeated vertices, hostile faceCompactList offsets, addressing, patch ranges,
processor patches); unknown header entries skipped; every limit (ASCII and binary) and
forged counts; cancellation before and during a read; progress; path traversal, symlink
escape, FIFOs, locks and moving meshes. Section tests check analytic shapes: a unit
square, the regular hexagon (area 3√3/4) of a cube cut through its centre normal to
(1,1,1), a tetrahedron's triangle, an L-shaped cell giving two loops from every starting vertex of its caps, cells that
only touch the plane left out, grid totals for
axis and oblique planes, a plane through mesh nodes counted once, area-weighted
statistics, the default plane and cancellation.

`cargo test --locked --features gui-tests --bin fluidcraft-gui fields::` covers the
default plane and summary on load, re-cutting and a plane that misses, a stale cut
dropped, scene colours, boundary patches by kind and by field, the off-thread load with progress and announcements, Cancel
loading, accessible names and values of every Results control, the polite summary,
and keyboard reach of the view buttons at 900×600 and 1280×800.

`tests/saved_field_case.rs` holds opt-in checks against a real case
(`FLUIDCRAFT_SAVED_FIELD_CASE`, `FLUIDCRAFT_SECTION_CASE`); the pipe check expects the
inlet- and outlet-adjacent mean |U| near 0.1 m/s, a midplane peak |U| of 0.15–0.2 m/s
and a cell-adjacent Δp near 0.0195 m²/s². On the solved laminar pipe it measured
0.0993 and 0.1004 m/s, 0.1849 m/s and 0.01955 m²/s². These are implementation and
sanity checks, not numerical or experimental validation.
