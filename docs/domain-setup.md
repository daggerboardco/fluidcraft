# Supported domain and boundary setup

The External volume (Geometry, External flow), the Boundary conditions of its six
faces (Boundary conditions) and the cell size (Mesh) share one explicit setup.

**In the app.** External flow always has an External volume (#169). It is a row under
Geometry in the Design study tree, drawn in the 3D view on every Setup branch: its faces,
coloured by condition, on Boundary conditions, and a light outline elsewhere. Selecting it
(its row, or a click on the box on Geometry) shows its settings in the panel beside the 3D
view, and its
handles in the view; the Ribbon's **External volume**, Enter or a double-click on its row,
and the Geometry row's right-click menu open the same settings as a dialog. They hold:

- **Clearance from the model**, once the model's size is known: one field per face, named
  by where the flow goes ("Upstream (x-min)", "Downstream (x-max)", "Side (y-min)",
  "Side (y-max)", "Above (z-max)", "Below (z-min)"), in the study's length unit. The
  downstream face is the one holding the Pressure condition (x-max when none does), the
  upstream face the one opposite. With them, H, the model's height (its z extent; z is
  up).
- **Envelope minimum** and **Envelope maximum**, the box's exact extents.

The mesher's seed point (the setup's retained exterior fluid point, `fluid_point`, which
tells the mesher which side of the model is fluid) is not a field (#198): the app keeps it
inside the box and outside the model's bounds. After any change to the box or the model
(a clearance or extent typed, a handle dragged, Fit to model, an import, Undo or Redo,
opening a document) a point that still fits is kept, so the case files of a valid study
don't change; one that no longer fits is placed again, midway across the widest gap
between the model's bounds and a face of the box, level with the model's centre. Documents
still save and read `fluid_point`.
- **Fit to model**: #17's clearances, 15 H beyond the downstream face and 5 H on every
  other side (upstream, the sides, above and below). A 4 × 80 × 120 mm plate gets 600 mm
  upstream, to the sides, above and below and 1800 mm downstream. Fit sets the cell size
  to half the model's smallest extent, no coarser than a tenth of its largest, made
  coarser where the mesh would pass its 500000-cell cap. When the cap leaves the cell
  larger than half the smallest extent, Fit refines near the model instead (#192, below),
  so the cell size warning stays quiet. A new External flow study is fitted this way
  around its first model.

On Geometry the selected box has a handle on each face (none on a face seen face-on, where
it would sit on another handle; its clearance is typed). Dragging one moves that face along
its normal; the clearance snaps to round values in the study's length unit (a power of ten
about a fiftieth of the view's size). While the box is selected its clearances are shown
as dimensions, a line from the model to each face with its role and length ("Upstream
600 mm"): all six when they fit clear of each other, the handles and the view compass,
else upstream, downstream and the side facing the viewer; the face being
dragged also gives its multiple of H. Typing the same clearance gives the same box. Each change is a named
command that Undo and Redo reverse (docs/adr/0015): **Edit External volume** for a typed
or stepped value (one per edit, when it ends), **Move External volume face** for each
drag and **Fit External volume to model**. Edits apply to the open case: once the case
exists, its files are written again at once (see [GUI](gui.md#stages-in-study-order)).

Solve warns in Messages, without blocking, when a clearance is smaller than #17's ("External
volume: the downstream clearance (x-max) is 60 mm, less than the 1800 mm recommended …"),
linked to Geometry, and when the cell size is larger than half the model's
smallest extent, naming both lengths in the study's unit ("Mesh: the cell size (12 mm) is larger than half the model's smallest extent (2 mm); …"), linked to Mesh. The
Mesh settings and Generate mesh's Messages say the second too. The settings list the short
clearances as well.

A document saved before #169 without the box's size ("Set the External volume" off) opens
with the box its case was generated with: once the model's size is known (its preview), the
box half the model's largest size clear on every side, with cells a tenth of it,
becomes the explicit box, and the case's mesh dictionaries and fields are written as
before. Until the model's size is known the box can't be drawn, and the view says "Preview
geometry to draw the External volume". With no model the box keeps the values the case
was generated with (the one-metre cube with 0.1 m cells) until it is edited.

The Boundary conditions branch shows each face that lets flow in with its value in its
field's unit, then the faces holding the pressure ("x-min 0.1 m/s → x-max"), so a new
study's 0.1 m/s is always on screen.

**On the command line.** `fluidcraft new --domain` takes the same settings as JSON, the
box's corners:

~~~sh
fluidcraft new case --domain '{"envelope_min":[0,0,0],"envelope_max":[2,1,1],"fluid_point":[0.05,0.05,0.05],"cell_size":0.1,"faces":{"x-min":{"type":"velocity_inlet","speed":0.25}}}'
~~~

or `"fit": true` instead of the corners, the retained fluid point and the cell size, for
the app's **Fit to model** (#190):

~~~sh
fluidcraft new case --geometry plate.stl --scale 0.001 --domain '{"fit":true}'
~~~

The model's size is known only during case creation (once a STEP model is converted,
or the STL read and scaled), so the box is fitted then, before any of the case's files
is written, by the same Fit as the app's: #17's clearances (the downstream face is the
one `faces` gives the Pressure, x-max when none does), its cell size and, when the cell
cap makes the cells coarser than half the model's smallest extent, its `near_model`
refinement region ([below](#fits-refinement-region-near-the-model)). The plate above
gets the box, cells and region the app gives it, and the same `blockMeshDict` and
`snappyHexMeshDict`; `fluidcraft-domain.json` records the fitted box. `new` says what Fit
did as the app's status does, in metres, and when the mesher's limit keeps the cells near
the model coarser than half its smallest extent (the 2 × 200 × 300 mm sheet below), it
prints the app's cell size warning to standard error; the case is still written. `faces`,
`refinement_regions` and `refine_near_model` are taken with `fit`, and the regions are
checked against the fitted box; with `"refine_near_model": false` Fit adds no region and
says none. The `fluidcraft-domain.json` a fitted case records, given back to `--domain`
without `fit`, writes the same case. Refused by name before anything is written: `fit`
with `envelope_min`, `envelope_max`, `fluid_point` or `cell_size` (Fit sets them; the
message names both), `fit` with a region named `near_model` (Fit makes that region
itself and would replace it),
`fit` without `--geometry`, `fit` in `--internal-flow`'s JSON (Internal flow has no
External volume) and a `fit` that is not `true` or `false`; `"fit": false` asks for the
corners as before. A refinement region that lies outside the fitted box, or a model
that does not fit in it, is refused once the model is read, before the case's files
are written.

Coordinates and cell size are metres, speeds m/s and pressures Pa. A Pressure is a
static (or total) gage pressure relative to the Environment pressure, or an absolute
one. The case's `0/p` gets it divided by the fluid's density (kinematic pressure,
m²/s², as the incompressible solver takes it): the `--fluid` density, or without one the
default transport properties' 1.225 kg/m³. The keys before #182 are still read for a
face `faces` leaves out: `inlet_velocity` (x-min, a Velocity of its x component),
`outlet_pressure_pa` (x-max) and the older kinematic `outlet_pressure` (m²/s², written
as given, not together with `outlet_pressure_pa`, and only as a number); a document or
a `fluidcraft-domain.json` saved with it is read in Pa, multiplied by the density of the
fluid it was written for (the default transport properties' 1.225 kg/m³ when it has
materials but no Scenario fluid). All numbers must be finite. Envelope edges must be
positive; the seed point must be strictly inside, and a message names its axis, its value
and the face it is past ("The mesher's seed point (z -0.3 m) is below the External
volume's bottom (z -0.29 m); …", in the study's unit in the app). Background cells use the existing rounded
divisions (minimum three per axis) with a 500000-cell cap. This does not qualify any
flow regime or accuracy.

Without geometry the entire envelope is fluid. With one imported solid, its bounds
must lie strictly inside the envelope and the retained-fluid seed must lie outside
its bounding box on at least one axis (the message gives the point, the bounds and the
nearest way out). This conservative check does not establish solid closedness,
orientation, connectivity or mesh quality. In this box mode, internal extraction,
arbitrary topology, multiple regions and individual face assignment are unsupported;
Internal flow, which meshes a named-region fluid region, is described in
[internal-flow.md](internal-flow.md).

The box's patches are its six faces, `xMin`, `xMax`, `yMin`, `yMax`, `zMin` and `zMax`,
each written with its face's condition ([Faces](#faces)); the imported solid has noSlip U
and zeroGradient p. No new physics or wall models are added. The fluid starts at rest
unless Initial conditions say otherwise. Changing the fluid keeps a Pressure in Pa as
entered (a static pressure); the kinematic value in `0/p` follows the new density. With
no fluid assigned, a case is not created while a face holds a pressure other than 0 Pa
or a Mass flow rate ("Materials: assign a fluid…"), as 0/p needs its density.

Velocity is carried with second-order advection unless the Solve dialog's Advection
(or `--solve-settings`) chooses first order ([Solve settings](solve-settings.md), docs/adr/0026);
before #158 the box was written with first order.

A successful explicit creation retains fluidcraft-domain.json beside generated
OpenFOAM dictionaries. Explicit setup refuses overwrite; any case with this snapshot
also refuses historical regeneration, preventing a stale snapshot from describing
changed dictionaries. Opening never applies settings or starts tools.

### Fit's refinement region near the model

When the cell cap makes Fit's cells coarser than half the model's smallest extent, Fit
adds (with **Refine near the model** checked, below) a box refinement region named
`near_model` around the model, in the same command
(Undo removes both, #192). Its cells are half the smallest extent, and the External
volume's cell size is that doubled the fewest times that keeps the box within the cap,
so the region is a whole number of halving steps (its level) below the External
volume's cells, which are never more than twice as coarse as the cap alone allows. The
4 × 80 × 120 mm plate gets 32 mm cells (123,000 in the box) and a level-4 region with
2 mm cells.

The box's cells and the region's estimate together stay within the mesher's limit,
the `maxGlobalCells` of 500,000 the case's `system/snappyHexMeshDict` holds: snappyHexMesh
stops refining once the mesh would pass it, so a larger region would be cut short. When
cells of half the smallest extent would pass it, the region takes the finest level that
fits, and Fit's status, the Mesh settings and Solve's warning say the model can't be
resolved within the limit, naming the thickness, the cell size it needs and the finest
cell reachable near the model (#224). A 2 ×
200 × 300 mm sheet gets 64 mm cells and a level-3 region with 8 mm cells, against the
1 mm it needs.

The region is the model's bounds and one External volume cell on every side. The mesher
refines a cell for a region by its centre (OpenFOAM 14's
`meshRefinement::markInternalRefinement` tests each cell's centre with
`refinementRegions::findHigherLevel`), level by level, and a cell touching the model's
bounds has its centre within half a cell of them: one cell of margin refines every such
cell down to the region's level, and leaves the transition to coarser cells (three
cells per level, `nCellsBetweenLevels 3`) outside the region, away from the model. A
region around the model and half a cell beyond it is what the cell size warning counts
as refining near the model, whichever made it.

The External volume's settings have a check box, **Refine near the model**, checked by
default and in every document saved without it, with the region listed under it
("Refinement region near the model: 68 mm × 144 mm × 184 mm, level 4 (cells of 2 mm), about
225,000 cells") until the Mesh branch lists regions (#132). The estimate is the region's box
at its cells, without the transition around it. Unchecked (**Don't refine near the
model**, a named command, as is checking it again), the region stays in the setup but is
left out of the case (no `region_near_model` in `system/snappyHexMeshDict`), listed dimmed
as not used; Fit neither adds nor changes it and makes the cells as fine as the cap allows,
its status names no region, and the cell size warning is back when the cells near the
model are too coarse. Checked
again, the same region is used, while the External volume's cells are those it was made
with (one cell clear of the model); once they are not (Fit has run since, or the cell size
was changed), the region and the cells are those Fit gives the current box. The document
and the case's `fluidcraft-domain.json` save `"refine_near_model": false` only when it is
off. Each Fit replaces the region named `near_model` and keeps every other. The command
line's `refinement_regions` are unchanged: `--domain` takes the `fluidcraft-domain.json`
the app writes as it is, where `near_model` is a region like any other (without `fit`, #190), kept as given and
meshed as `refine_near_model` says (left out of the case when it is `false`), so the case
gets the same `snappyHexMeshDict`.

`fluidcraft solve` and `fluidcraft parallel` check the External volume before they run
(#191): each side closer to the model than recommended (15 H beyond the face holding the
Pressure, 5 H on every other side, H being the model's height; #17, #169) is named on
stderr in the app's Solve words, with lengths in metres, and the run goes on:

~~~text
External volume: the downstream clearance (x-max) is 0.05 m, less than the 0.15 m recommended (15 H downstream, 5 H elsewhere); the box may affect the flow.
~~~

The box and its faces' conditions come from the case's setup record,
`fluidcraft-domain.json`, and the model's size from its one surface under
`constant/geometry`. A hand edit to `system/blockMeshDict`, `0/U` or `0/p` is not seen.
Nothing is printed for Internal flow, for a case without the record (the generated box,
which the app does not warn of either), or for a case whose record or surface can't be
read: damaged, missing, a link, not a regular file, or more than one surface.

## Refinement regions

A refinement region is a shape in the External volume meshed with smaller cells than the
rest; it never makes cells coarser (#129). The app has no control for them yet (#132), so
for now only the command line sets them, in `--domain` as a `refinement_regions` list, in
metres like the rest of it:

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

## Faces

The study's **External volume** (CONTEXT.md) is a box with six faces: x-min, x-max,
y-min, y-max, z-min and z-max. z is up (gravity is −Z, CONTEXT.md), so the face below a
body is z-min. Each face has a Boundary condition (docs/adr/0010, #182): Velocity, Volume
flow rate, Mass flow rate, Pressure, Slip/Symmetry or a no-slip wall, with the same options
as Internal flow's surfaces (Constant or Fully developed, Reverse, Gage or Absolute, Static
or Total). Any face can be the inlet or the outlet. A new External flow study starts with a
Velocity inlet of 0.1 m/s on x-min, a Pressure outlet of 0 Pa on x-max and Slip/Symmetry
on the other four (docs/adr/0026).

**In the app.** The six faces are listed under Boundary conditions in the Design study
tree ("x-min · Velocity", "z-min · Slip/Symmetry"), open under the branch, whose line
names the faces that let flow in, each with its value, and those that hold the pressure
("x-min 0.1 m/s → x-max"). A tree too long for the window scrolls.
Select a face's row and press Enter, double-click it, or choose Boundary condition… on
the branch (or Edit boundary condition… on the row's right-click menu, Shift+F10) to open
the Boundary condition dialog for that face, then choose its Type and value and Apply. In
the 3D view (#169), a double-click on a face, or Enter with a face selected and the view
focused, opens the same dialog; a single click selects the face.
Each change is one named command, Boundary condition, that Undo and Redo reverse. A
ground plane is a no-slip wall on z-min alone; a tunnel is walls on the four sides.

**On the command line.** `fluidcraft new --domain` takes the same conditions as `faces`,
each face by its name with Internal flow's condition types (`velocity_inlet`,
`volume_flow_rate`, `mass_flow_rate`, `pressure_outlet`, `slip`, `wall`, see
[internal-flow.md](internal-flow.md)); faces left out keep the new study's conditions:

~~~json
"faces": {
  "y-max": {"type": "velocity_inlet", "speed": 2},
  "y-min": {"type": "pressure_outlet", "pressure_pa": 0},
  "z-min": {"type": "wall"},
  "x-min": {"type": "slip"},
  "x-max": {"type": "slip"}
}
~~~

Without `--domain` the case gets the new study's faces. `--outer-faces`, added in #159 and
never released, is gone: its side groups are faces now.

What each condition writes in the face's patch is what Internal flow writes on a surface
with the same condition: a Velocity is fixed along the face's inward normal (x-min blows
towards +x, y-max towards −y); flow rates are `flowRateInletVelocity`; a Static pressure
is a fixed `p` with `pressureInletOutletVelocity`, a Total one `totalPressure`;
Slip/Symmetry is `slip` with zero-gradient `p`; a wall is `noSlip`. External flow is
laminar: its `0/nut` and `0/nuTilda`, read by no laminar solver, are zero gradient except a
fixed 1e-05 `nuTilda` on walls and where flow comes in, as the box's inlet and walls had
before.

Solve is blocked until the faces have flow coming in (a Velocity, Volume flow rate or Mass
flow rate into the fluid) and a pressure condition (docs/adr/0010), and the Boundary
conditions branch and Solve's list say what is missing. Only Solve: the case is created,
its files are written again after each change and it can be meshed with faces that miss
either, so moving the inlet from one face to another, one face at a time, never leaves the
case files behind:

| Faces | Solve says |
|---|---|
| neither | Boundary conditions: the External volume needs flow coming in and a pressure condition. … |
| no inflow | Boundary conditions: no face of the External volume has flow coming in. … |
| no pressure | Boundary conditions: the External volume has flow coming in but no pressure condition. … |

The command line writes such a case too, and says what Solve still needs. It refuses by
name, before any file is written: an unknown face (``Faces: unknown face `front` ``), a
type or key a condition does not take, a face value that can't be written (a speed of
0), a face given twice, x-min or x-max given both in `faces` and by the older key, `faces`
together with #159's `outer_faces`, and `faces` or `outer_faces` with Internal flow, which
has no External volume.

The faces are saved in `fluidcraft-domain.json` (with `--domain`) and in the study's
document (its setup's `domain_setup.faces`, always written, also while Internal flow is
selected, so a switch back finds them). A document saved before #182 opens with its inlet
velocity's x component as a Velocity on x-min, its outlet pressure as a Pressure on x-max,
and #159's side groups where it has them (`lower` on y-min, `upper` on y-max, `sides` on
z-min and z-max), Slip/Symmetry elsewhere; opening alone changes nothing in it. A saved
inlet velocity's y and z components, along the x-min face, are not kept: the face's
Velocity is normal to it. Opened again by an older build, a document keeps `faces` when
that build saves it, and its older keys are what that build reads. Model unit… with
Resize the setup with the model leaves the faces' conditions alone.

The generated box's patches were `inlet`, `outlet`, `lowerWall`, `upperWall` and
`sideWalls` before #182: a case written before it is meshed again once its
`blockMeshDict` is rewritten. The layers of Generate boundary layers are still added on
the four faces along the flow (y-min, y-max, z-min, z-max) and the model, whatever their
conditions, so a Boundary condition never changes the mesh.

## Verification boundaries

Unit tests inspect generated box files, patch fields, snapshot round trip, explicit
snappy seed and invalid values/regions. These are implementation tests, not real
OpenFOAM evidence. Before readiness, run a generated explicit box and imported-solid
case through mesh and serial/two-rank saved-field checks, plus native interactions
and independent review. No arbitrary-geometry or experimental validation is claimed.
