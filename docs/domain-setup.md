# Supported domain and boundary setup

The Flow box (Geometry stage, External flow), the inlet velocity and outlet pressure
(Boundary conditions) and the cell size (Mesh) share one explicit setup, enabled with
Set the flow box. Edits apply to the open case: once the case exists, its files are
written again at once (see [GUI](gui.md#stages-in-study-order)). Fit envelope uses
current preview bounds without changing the inlet or pressure. Without Set the flow box
the historical generation defaults are kept.

The companion CLI accepts the same engine settings as JSON:

~~~sh
fluidcraft new case --domain '{"envelope_min":[0,0,0],"envelope_max":[2,1,1],"fluid_point":[0.05,0.05,0.05],"cell_size":0.1,"inlet_velocity":[0.25,0,0],"outlet_pressure":0}'
~~~

Coordinates and cell size are metres, velocity m/s, and pressure kinematic m²/s²,
not Pa. All numbers must be finite. Envelope edges must be positive; the seed must
be strictly inside. Background cells use the existing rounded divisions (minimum
three per axis) with a 500000-cell cap. Positive inlet x velocity preserves existing
inlet/outlet roles. This does not qualify any flow regime or accuracy.

Without geometry the entire envelope is fluid. With one imported solid, its bounds
must lie strictly inside the envelope and the retained-fluid seed must lie outside
its bounding box. This conservative check does not establish solid closedness,
orientation, connectivity or mesh quality. In this box mode, internal extraction,
arbitrary topology, multiple regions and individual face assignment are unsupported;
Internal flow, which meshes a named-region fluid region, is described in
[internal-flow.md](internal-flow.md).

Patch roles remain fixed: x-min inlet has prescribed U and zeroGradient p; x-max
outlet has zeroGradient U and prescribed p. y-min lowerWall, y-max upperWall, both
z sideWalls and the imported solid have noSlip U and zeroGradient p. No new physics
or wall models are added. Initial fields use the selected inlet velocity and outlet
pressure. Existing turbulence settings remain unchanged.

A successful explicit creation retains fluidcraft-domain.json beside generated
OpenFOAM dictionaries. Explicit setup refuses overwrite; any case with this snapshot
also refuses historical regeneration, preventing a stale snapshot from describing
changed dictionaries. Opening never applies settings or starts tools.

## Verification boundaries

Unit tests inspect generated box files, patch fields, snapshot round trip, explicit
snappy seed and invalid values/regions. These are implementation tests, not real
OpenFOAM evidence. Before readiness, run a generated explicit box and imported-solid
case through mesh and serial/two-rank saved-field checks, plus native interactions
and independent review. No arbitrary-geometry or experimental validation is claimed.
