# Boundary-layer compatibility and current limits

Foundation OpenFOAM 14 requires nSmoothSurfaceNormals in addLayersControls. The
generator now supplies 1, matching the supplied Foundation dictionary. The canonical
minMedialAxisAngle spelling replaces its supported historical alias; the alias was
not the failure cause. Other layer settings and mesh quality limits are unchanged.

## Bounded washer experiment

SolidCraft 0.40.1 washer STEP export, scale 0.001 (millimetres to metres), generated
case defaults, five requested layers, expansion ratio 1.2 and finalLayerThickness 0.5.
The last parameter is relative to the undistorted outside-cell size, not metres or
the total layer stack. This experiment does not qualify wall treatment or CFD accuracy.

- Without the required smoothing entry, meshing fails and the CLI returns nonzero.
- With the entry, both enabled and disabled cases pass checkMesh.
- Enabled case: 34,463 cells, one region, positive volumes, maximum nonorthogonality
  62.2074 degrees, maximum skewness 3.20021, maximum aspect ratio 10.5567.
- Outer walls: all faces have five layers; mean total thickness 0.00350913 m.
- Washer: 2,944 faces; histogram for 0/1/2/3/4/5 layers is
  599/502/434/406/396/607. Covered faces: 79.65%; covered area: 80.82%;
  area with five layers: 22.04%. Mean thickness across all faces: 0.00116907 m.
- Inlet and outlet: zero layers.

The log's layers column is a face-count mean, not coverage. Its percent column is
mean actual/requested thickness, not covered area. Mean fractions are 50% for outer
walls and 66.7% for the washer. These observations do not meet a full-five-layer or
full-requested-thickness claim. No engineering coverage/thickness thresholds have
been agreed; issue #8 remains open and the repair stays draft pending that decision.

## Reproduce without changing layer or quality settings

Source the Foundation 14 environment, build the release binary, then run:

    python3 scripts/check_layers14.py <binary> <washer.step> --solidcraft <solidcraft-cli> --scratch <evidence-directory> --scale 0.001

The harness creates fresh enabled, disabled and missing-key cases. It preserves
logs, checks mesh quality, proves the missing-key failure propagates, and records
binary/geometry/dictionary hashes with measured per-patch histograms and thickness
statistics. Only the enabled diagnostic case adds writeFlags (layerFields), which
requests diagnostics without changing meshing controls. No geometry is distributed
by this harness; use an appropriately licensed fixture.

    python3 scripts/measure_layers.py <enabled-case>

The measurement utility reads ASCII boundary values of nSurfaceLayers, thickness
and thicknessFraction, not their zero-initialized internal fields. It reports
face-count and polygon-area-weighted coverage, full-count fractions and unweighted
minimum/percentiles/mean thickness for all and covered faces. Area uses polygon
area-vector magnitude; this is a diagnostic for this mesh, not a general OpenFOAM
file parser. It assumes five requested layers, ASCII constant/polyMesh and fields
in time 0. Unexpected counts, nonfinite values and missing patches fail.

## Proposed acceptance criteria (#8, for the owner to decide)

The wall-layer defaults are decided (docs/adr/0012: 3 layers, stack height 0.45 of the
local cell size, gradation 1.2). What a generated layer mesh must reach is not. This is a
proposal; nothing in the app or CI enforces it until the owner accepts it. For each wall
patch (inlets, outlets and the far sides of an external box take no layers and are not
checked):

| Quantity (from `measure_layers.py`) | Proposed minimum | Why |
|---|---|---|
| Covered area: share of the wall's area with at least one layer | 95 % | gaps leave cells with no wall resolution; corners and sharp edges may lose layers |
| Full-layer area: share with every requested layer | 80 % | snappyHexMesh collapses layers near concave corners and feature edges first |
| Thickness: median over covered faces of the actual / requested stack height | 0.75 | a stack much thinner than asked moves the first cell and the y+ the wall treatment sees |

`scripts/layer_criteria.py` applies them to a measurement (thresholds are parameters,
the proposal is the default; it names every shortfall and exits non-zero when a wall
fails):

    python3 scripts/measure_layers.py <case> --layers 3 > measured.json
    python3 scripts/layer_criteria.py measured.json --walls wall

Measured on earlier local OpenFOAM 14 snappyHexMesh runs with 3 layers, expansion ratio
1.2 and `finalLayerThickness 0.45` (relative sizes). These meshes come from a parameter
study made before ADR 0012 fixed its definition of the factor (the whole stack relative
to the cell, where these runs set the final layer), so they show the method and the
order of magnitude, not the defaults' final numbers; rerun on meshes from the current
writer (#152) before deciding:

| Mesh (cells across) | Cells | checkMesh | Covered area | Full-layer area | Thickness median | Proposal |
|---|---|---|---|---|---|---|
| Circular pipe, 16 | 15 954 | OK | 100 % | 98.9 % | 1.00 | pass |
| Circular pipe, 32 | 102 598 | OK | 100 % | 99.8 % | 1.00 | pass |
| Square duct, 16 | 11 957 | OK | 99.1 % | 70.1 % | 0.87 | fails full-layer area |
| Square duct, 32 | 73 935 | OK | 98.6 % | 81.6 % | 1.00 | pass |

The square duct loses full layers in its four corners, more on the coarse mesh: the
proposal would flag that, which is the intent (a coarse mesh of a cornered duct is the
case where wall layers are least complete). Inlets and outlets had no layers, as
expected.

What the owner decides: the three minimums (or others), whether they apply per wall
patch or to all walls together, and whether a failing mesh blocks Solve, warns in the
Output bar, or is a CI check on the examples only.

Raw logs may contain private paths. Keep them private and sanitize before sharing.
Engineering acceptance still needs owner-agreed per-patch coverage/thickness and
wall-resolution criteria; do not tune quality controls or invent thresholds to
turn these measurements into a pass.
