# Supported domain and boundary setup

The External volume (Geometry stage, External flow), the inlet velocity and outlet pressure
(Boundary conditions) and the cell size (Mesh) share one explicit setup, enabled with
Set the External volume. Edits apply to the open case: once the case exists, its files are
written again at once (see [GUI](gui.md#stages-in-study-order)). Fit envelope uses
current preview bounds without changing the inlet or pressure. Without Set the External volume
the historical generation defaults are kept.

The companion CLI accepts the same engine settings as JSON:

~~~sh
fluidcraft new case --domain '{"envelope_min":[0,0,0],"envelope_max":[2,1,1],"fluid_point":[0.05,0.05,0.05],"cell_size":0.1,"inlet_velocity":[0.25,0,0],"outlet_pressure_pa":0}'
~~~

Coordinates and cell size are metres, velocity m/s, and `outlet_pressure_pa` the
outlet's static gage pressure in Pa, relative to the Environment pressure. The case's
`0/p` gets it divided by the fluid's density (kinematic pressure, m²/s², as the
incompressible solver takes it): the `--fluid` density, or without one the default
transport properties' 1.225 kg/m³. The older `outlet_pressure` (kinematic m²/s²) is
still accepted on the command line and written as given (not together with
`outlet_pressure_pa`, and only as a number); a document or a `fluidcraft-domain.json`
saved with it is read in Pa, multiplied by the density of the fluid it was written for
(the default transport properties' 1.225 kg/m³ when it has materials but no Scenario
fluid). In the app the field is **Outlet gage pressure**, with its
own unit selector (Pa by default; psi or in H₂O in the foot and inch systems, by the
fluid's phase, docs/units.md). All numbers must be finite. Envelope edges must be positive; the seed must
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
outlet has zeroGradient U and prescribed p. The imported solid has noSlip U and
zeroGradient p. The other faces of the box (y-min lowerWall, y-max upperWall, both
z sideWalls) are Slip/Symmetry unless a wall is chosen ([Outer faces](#outer-faces)). No new physics
or wall models are added. Initial fields use the selected inlet velocity and outlet
pressure. Changing the fluid keeps the outlet pressure in Pa as entered (a static
pressure); the kinematic value in `0/p` follows the new density. With no fluid
assigned, a case is not created while the outlet holds a pressure other than 0 Pa
("Materials: assign a fluid…"), as 0/p needs its density. Existing turbulence settings remain unchanged.

Velocity is carried with second-order advection unless the Scenario's Solve
settings choose first order ([Solve settings](solve-settings.md), docs/adr/0026);
before #158 the box was written with first order.

A successful explicit creation retains fluidcraft-domain.json beside generated
OpenFOAM dictionaries. Explicit setup refuses overwrite; any case with this snapshot
also refuses historical regeneration, preventing a stale snapshot from describing
changed dictionaries. Opening never applies settings or starts tools.

## Refinement regions

A refinement region is a shape in the External volume meshed with smaller cells than the
rest; it never makes cells coarser (#129). The command line takes them in `--domain`
as a `refinement_regions` list, in metres like the rest of it:

~~~json
"refinement_regions": [
  {"name": "wake", "shape": "box", "min": [0.02, 0.01, 0.0], "max": [0.07, 0.03, 0.02], "cell_size": 0.0008}
]
~~~

A box is given by its two opposite corners (`min` below `max` on every axis). The
mesher refines in halving steps of the base `cell_size`, so a region's cells are the
nearest step to its `cell_size`, at least one step: with 1.6 mm base cells, 0.8 mm and
0.6 mm give 0.8 mm cells and 0.4 mm gives 0.4 mm. Where regions overlap, the finer
one wins. Each region becomes a `region_<name>` box in the case's
`system/snappyHexMeshDict` (`geometry`, and `mode inside; level <steps>;` in
`refinementRegions`), with or without an imported solid, and is saved in
`fluidcraft-domain.json`; a setup without regions is written as before. So that a
model can't have a region's name there, a model file named `region` or `region_...`
is written as `importedSurface`, like other names the mesher can't take.

Refused before any file is written: a `cell_size` not smaller than the base cell
size, a region that doesn't overlap the External volume (one partly outside is meshed only
inside it), a box whose minimum is not below its maximum, a number that is not
finite, an empty or repeated name or one with anything but letters, digits and
underscores, an unknown key, a `cell_size` more than 30 halving steps below the base
cell size (the most the mesher's refinement levels hold), and regions with Internal
flow (not available there yet). When a setup is resized to new length units
(`Setup::scaled`, the engine behind Model unit… → Resize the setup with the model), the regions are
scaled with the other lengths; the app's controls for regions arrive with #132.

Without an imported solid, the case's mesher settings already refine the whole Flow
box by one step, so there a region adds cells only from two steps on (a
`cell_size` of 0.35 × the base cell size or smaller); #136 follows this up.

## Outer faces

The study's **External volume** (CONTEXT.md) is a box. Its faces other than the
inlet and the outlet are in three side groups, each Slip/Symmetry or a no-slip wall
(#159). The command line takes them in `--domain` as `outer_faces`, or, for the
External volume generated without `--domain`, as `--outer-faces`; a group left out is Slip/Symmetry:

~~~json
"outer_faces": {"lower": "wall"}
~~~

~~~sh
fluidcraft new case --outer-faces '{"sides":"wall"}'
~~~

The box's inlet is at x minimum and its outlet at x maximum. z is up (gravity is −Z,
CONTEXT.md), so the face below a body is the z-minimum face, one of the two in `sides`;
`lower` and `upper` are the y-minimum and y-maximum faces, beside the flow, not under or
above it.

| Group | Faces (patch) | `slip` (default) | `wall` |
|---|---|---|---|
| `lower` | y minimum (`lowerWall`) | `0/U` `slip`; `0/p`, `0/nut`, `0/nuTilda` `zeroGradient` | `0/U` `noSlip`; `0/p`, `0/nut` `zeroGradient`; `0/nuTilda` `fixedValue` 1e-05 |
| `upper` | y maximum (`upperWall`) | as above | as above |
| `sides` | both z ends (`sideWalls`) | as above | as above |

Slip/Symmetry is a face with no friction and no flow through it, as for Internal flow's
surfaces (docs/adr/0010): the flow passes along it freely, so the box does not hold a
wake like a wind tunnel's walls. A wall is for a side that is a real wall, such as a
tunnel's. `sides` makes both z ends walls together, so the groups can't make only the
ground (z minimum) a wall. The inlet and the outlet keep their conditions whatever is
chosen.

Every External flow study uses Slip/Symmetry sides unless a wall is chosen, including
cases written without `--domain` and studies saved before #159 (docs/adr/0026). Before
#159 the three side groups were always written as no-slip walls, so solving an existing
External flow study again gives different results (no drag from the sides).

Refused before any file is written, with a message that names it: the inlet or the
outlet (`Outer faces: the inlet keeps its condition and can't be chosen`), an unknown
group or value, a group given twice, `--outer-faces` with `--domain` or
`--internal-flow`, and any side group given with Internal flow, even as `slip`, which has
no External volume (its surfaces take Boundary conditions instead). The choices are saved
in `fluidcraft-domain.json` (with `--domain`) and in the study's document (in its setup's
`domain_setup`, only when a group is a wall, with or without "Set the External volume"), and are
kept when the case is written again; a group set back to Slip/Symmetry removes the saved
entry. Without "Set the External volume", the External volume dialog names the generated
box's walls. A document
saved before them opens with Slip/Symmetry sides. Model unit… with Resize the setup
with the model leaves them alone. The face groups are interim: once the External volume is a part (#17), its
faces take Boundary conditions like any other.

## Verification boundaries

Unit tests inspect generated box files, patch fields, snapshot round trip, explicit
snappy seed and invalid values/regions. These are implementation tests, not real
OpenFOAM evidence. Before readiness, run a generated explicit box and imported-solid
case through mesh and serial/two-rank saved-field checks, plus native interactions
and independent review. No arbitrary-geometry or experimental validation is claimed.
