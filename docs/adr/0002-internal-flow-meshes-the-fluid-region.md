# Internal flow meshes the fluid region with named boundary regions

**Status:** accepted; partly superseded. Boundary *regions* named in the STL were replaced by **Boundary conditions** applied to selected surfaces, whose names become the patch names (see CONTEXT.md, and ADR 0010). Deriving the fluid region from the walls is no longer deferred: it is **Void fill** (ADR 0005). Meshing the inside of the fluid region from a point inside it still stands.

Fluidcraft's meshing currently supports only external flow: a generated box surrounds the part, its faces are the fixed inlet, outlet and walls, and every imported surface is a wall. Internal flow, such as the pipe example case, cannot be expressed that way, because the inlet and outlet are faces of the geometry itself.

We add an internal-flow mode. The fluid region is exported as an STL with named surface regions (for a pipe: `inlet`, `outlet`, `wall`). snappyHexMesh meshes inside it from a point inside the region, and each boundary patch takes its name, and so its boundary type, from those regions. The existing box mode stays as the external-flow mode.

## Considered options

- Fit internal flow into the box mode by aligning box faces with the pipe ends: rejected. It fails for any geometry whose openings don't line up with the box faces, including the first example.
- Derive the fluid region automatically from the solid walls: deferred. That is the later auto-fill feature, which will produce the same named-region input this mode consumes.
