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
full-requested-thickness claim. The washer would miss M2 (see Acceptance criteria
below); #1 stays open until M1–M3 are enforced.

## Reproduce without changing layer or quality settings

Source the Foundation 14 environment, build the release binary, then run:

    python3 scripts/check_layers14.py <binary> <washer.step> --solidcraft <solidcraft-cli> --scratch <evidence-directory> --scale 0.001

The harness creates fresh enabled, disabled and missing-key cases. It preserves
logs, checks mesh quality, proves the missing-key failure propagates, and records
binary/geometry/dictionary hashes with measured per-patch histograms and thickness
statistics. Only the enabled diagnostic case adds writeFlags (layerFields), which
requests diagnostics without changing meshing controls. No geometry is distributed
by this harness; use an appropriately licensed fixture.

    python3 scripts/measure_layers.py <enabled-case> --layers 5

The measurement utility reads ASCII boundary values of nSurfaceLayers, thickness
and thicknessFraction, not their zero-initialized internal fields. It reports
face-count and polygon-area-weighted coverage, full-count fractions and unweighted
minimum/percentiles/mean thickness for all and covered faces. Area uses polygon
area-vector magnitude; this is a diagnostic for this mesh, not a general OpenFOAM
file parser. It assumes the requested layer count given by `--layers` (default 3; the
washer above used 5), ASCII constant/polyMesh and fields in time 0. Unexpected counts, nonfinite values and missing patches fail.

## Acceptance criteria

The wall-layer defaults are decided (docs/adr/0012: 3 layers, stack height 0.45 of the
local cell size, gradation 1.2). What a generated layer mesh must reach is M1–M3 of the
[verification contract](verification.md#mesh-acceptance-wall-layers): covered area,
full-layer area and thickness, per wall patch. The thresholds live there only.

These checks are Fluidcraft's own. snappyHexMesh adds layers after snapping and removes
them where they would spoil the mesh, so a wall can end up with partial layers (the washer
above: 81 % covered, 22 % with all five), most often at concave corners and feature edges.
A mesher that builds layers of uniform height over each surface does not need them; this
one does, so the shortfall is measured and shown instead of being invisible.

    python3 scripts/measure_layers.py <case> > measured.json      # 3 layers requested by default
    python3 scripts/layer_criteria.py measured.json --walls wall

`layer_criteria.py` names every shortfall and exits non-zero when a wall fails; the
thresholds can be passed as options for experiments, and default to M1–M3.

Earlier local OpenFOAM 14 snappyHexMesh runs used 3 layers, expansion ratio 1.2 and
`finalLayerThickness 0.45` (relative sizes). They were made **before ADR 0012** fixed the
layer factor as the whole stack's height (these runs set the last layer), so they show
the method and the order of magnitude, not the defaults' results; M1–M3 are enforced only
after a run with ADR 0012's settings is recorded in the contract:

| Mesh (cells across) | Cells | checkMesh | Covered area | Full-layer area | Thickness median | M1–M3 |
|---|---|---|---|---|---|---|
| Circular pipe, 16 | 15 954 | OK | 100 % | 98.9 % | 1.00 | pass |
| Circular pipe, 32 | 102 598 | OK | 100 % | 99.8 % | 1.00 | pass |
| Square duct, 16 | 11 957 | OK | 99.1 % | 70.1 % | 0.87 | misses M2 (corners) |
| Square duct, 32 | 73 935 | OK | 98.6 % | 81.6 % | 1.00 | pass |

The square duct loses full layers in its four corners, more on the coarse mesh; M2 flags
that, which is the intent. Inlets and outlets had no layers, as expected.

Raw logs may contain private paths. Keep them private and sanitize before sharing.
Do not tune quality controls or change M1–M3 to turn a measurement into a pass
(docs/validation.md, ADR 0025).
