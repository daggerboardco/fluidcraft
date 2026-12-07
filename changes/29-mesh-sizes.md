### Added

- Mesh sizes (#29, #28, docs/adr/0012). Right-click Mesh (or Shift+F10; the Ribbon's
  Mesh): **Mesh sizes…**, **Autosize**, **Generate mesh** and **Remove all**. Autosize
  lives under Mesh (its menu and the dialog), not on the Ribbon.
  The **Mesh sizes** dialog lists each surface with its size in the study's length unit:
  Automatic (Autosize, then a **Size adjustment** of the ticked surfaces, 0.2 to 5 on the
  slider, with Apply changes, Cancel and Use uniform) or Manual (a size per surface); the
  approximate cell count; and the **Wall layers** (number, Layer factor, Layer gradation
  Auto or set). External flow sets its cell size and boundary layers there.
  Autosize, Remove all and Apply are named commands. Generate mesh, and Solve before there
  is a mesh, run Autosize first when no size is set. A boundary condition that renames
  faces carries their sizes. Not yet: Spread changes, Suppress/Resume, the Resolution
  factor and Surface/Gap refinement (#46).
- Mesh sizing in the case writer (#29, docs/adr/0012): **Autosize** gives every surface of
  the Fluid region a size from the geometry (an opening's hydraulic diameter over 20, walls
  the smallest opening size), a Size adjustment scales chosen surfaces, and each size is
  written as the nearest snappyHexMesh refinement level. An approximate cell count comes
  with it. Internal-flow settings keep the sizes (`sizes`), the Layer factor and the Layer
  gradation; settings saved before read as unsized and are written unchanged. Wall layers
  are a stack 0.45 of the local cell high, grown by 1.2 (ADR 0012), instead of a last layer
  half a cell thick: up to 20 layers (was 10), in the app's Wall layers field too. The
  laminar straight-pipe check now measures −0.62 % (dp/dx) and −0.68 % (centreline) against
  Poiseuille (was −0.42 % and −0.51 %). The pipe example's turbulent case sets a Layer
  factor of 1.2, keeping its first cell centre at y+ ≈ 2.5 (at 0.45 it would be y+ ≈ 0.95).
  On the pipe example Autosize meshes 252,507 cells (about 265,000 estimated), checkMesh OK,
  three wall layers on 99.7 % of the wall.

### Removed

- The Mesh branch's settings panel (#29): the cell size, wall layers and Generate mesh are in
  the Mesh branch's menu and the Mesh sizes dialog.
