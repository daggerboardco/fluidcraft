# Geometry work uses the SolidCraft modelling core

Fluidcraft already uses SolidCraft (through `solidcraft-cli`) to turn STEP models into triangulated surfaces. **Void fill** and the **External volume** need real solid modelling: capping openings with faces, and building a new solid body from the region the walls and caps enclose. We do that geometry work with SolidCraft's modelling core as well (its patch and boundary-fill operations), so the result is a real body, named "Volume", that can be shown, measured, exported and picked like an imported one. Surface tessellation for meshing also stays with SolidCraft. Keeping all geometry work in one kernel keeps Fluidcraft consistent with SolidCraft and makes closer integration with it straightforward later. The CFD volume mesh is still made by OpenFOAM's mesher.

## Considered options

- Fill the cavity at mesh level only: add flat triangulated caps to the surface and let the mesher fill the region around a point inside it. Rejected: cheaper and built on code we already had, but the "Volume" would not be a real body, and it would put a second, separate geometry path beside SolidCraft.
- Use a different geometry kernel for these operations: rejected for the same reason; two kernels would disagree on tolerances and topology.

## Consequences

- Geometry editing depends on SolidCraft's solid-modelling operations, not only on file conversion. Whether these run through `solidcraft-cli` or SolidCraft's control interface is decided when Void fill is built.
- This replaces the "derive the fluid region automatically" option that ADR 0002 deferred: Void fill is how the fluid region is made from the walls.
