### Added

- Mesh sizes (#29, #28, docs/adr/0012). Right-click Mesh (or Shift+F10; the Ribbon's
  Mesh and Autosize): **Mesh sizes…**, **Autosize**, **Generate mesh** and **Remove all**.
  The **Mesh sizes** dialog lists each surface with its size in the study's length unit:
  Automatic (Autosize, then a **Size adjustment** of the ticked surfaces, 0.2 to 5 on the
  slider, with Apply changes, Cancel and Use uniform) or Manual (a size per surface); the
  approximate cell count; and the **Wall layers** (number, Layer factor, Layer gradation
  Auto or set). External flow sets its background cell size and boundary layers there.
  Autosize, Remove all and Apply are named commands. Generate mesh, and Solve before there
  is a mesh, run Autosize first when no size is set. A boundary condition that renames
  faces carries their sizes. Not yet: Spread changes, Suppress/Resume, the Resolution
  factor and Surface/Gap refinement (#46).

### Removed

- The Mesh task pane panel (#29): the cell size, wall layers and Generate mesh are in
  the Mesh branch's menu and the Mesh sizes dialog.
