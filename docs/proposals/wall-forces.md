# Wall forces and coefficients (plan for #102, a later feature)

Status: **later feature; groundwork only**. CONTEXT.md lists Wall forces among the later
Results tools: forces, pressure and torque on selected walls; drag, lift and side force
with their coefficients, for each named group and in total, with a reference area and
length the user enters, and how the values converge over the run.

## What exists after this pull request

`src/wall_forces.rs` (not called by the app yet):

- `Forces::entry()` writes the controlDict `functions` line through OpenFOAM's own
  configuration, for example
  `#includeFunc forcesIncompressible(name=wallForces, patches=(wall), rhoInf=998.207, CofR=(0 0 0), pitchAxis=(0 1 0))`;
  `coefficients_entry()` the `forceCoeffsIncompressible` line with `magUInf`, `lRef`,
  `Aref`, `liftDir`, `dragDir`. Patch and function names, densities, references and
  directions are checked (directions normalised); a bad value is refused with a reason.
- `read()` reads OpenFOAM 14's `postProcessing/<name>/<time>/forces.dat` rows into
  pressure and viscous forces and moments per time.

Checked on OpenFOAM 14: the exact line above, run with
`foamPostProcess -solver incompressibleFluid -latestTime -func "…"` on a solved
internal-flow pipe case, wrote `postProcessing/wallForces/3/forces.dat`; the test reads
that file's row (pressure force (−4.07e−4, 2.5e−8, 4.96e−4) N, viscous (4.13e−4,
−3.5e−8, 9.17e−4) N at time 3).

## Plan

1. **Per boundary condition first** (no Groups yet): a Results tool *Wall forces*
   listing each wall-type surface set and *All walls*, with Fx, Fy, Fz (pressure,
   viscous, total) and the moment about a point the user enters, in the study's units.
2. **Written into every solve** for the walls the user picked (the line above in
   controlDict), so values exist after a run and grow during it; the Output bar's
   convergence plot (#155) gets a Value type "Force" for them.
3. **Coefficients** when a reference speed, length and area are entered (the External
   volume's inlet speed as the default speed for external flow).
4. **Groups** (CONTEXT.md later feature) then sum over a group's walls.
5. **Verification:** for a laminar straight pipe, the axial wall force must equal the
   pressure drop times the cross-section (a momentum balance; V1's case); for a
   cylinder at low Reynolds number, drag against a published value.

## Decisions for the owner

1. Approve starting this "later" feature, per boundary condition before Groups.
2. Whether forces are written into every solve (small cost) or only when the tool is used.
3. The verification cases and tolerances.
