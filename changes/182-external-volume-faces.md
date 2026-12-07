### Added

- The External volume's six faces (x-min, x-max, y-min, y-max, z-min, z-max) are listed under Boundary conditions, whether or not the External volume's size is set, and each takes a Boundary condition: Velocity, Volume flow rate, Mass flow rate, Pressure, Slip/Symmetry or a no-slip wall, so any face can be the inlet or the outlet, and a wall on z-min alone makes a ground plane. Select a face's row and press Enter, double-click it, or choose Boundary condition… to edit it; each change can be undone. Solve is blocked, saying what is missing, until the faces have flow coming in and a pressure condition (#182).
- On the command line, `fluidcraft new --domain` takes the faces' conditions as `"faces": {"z-min": {"type": "wall"}, ...}`, with Internal flow's condition types; an unknown face, type or key is refused by name before anything is written (#182).

### Changed

- A new External flow study starts with a Velocity inlet on x-min, a Pressure outlet on x-max and Slip/Symmetry on the other four faces. Studies saved before open with their inlet and outlet as saved and Slip/Symmetry on the other faces, or the walls they chose; an inlet velocity's components along the x-min face are no longer kept. A Pressure outlet's velocity is now written as Internal flow's is (`pressureInletOutletVelocity`, which lets flow back in), so solving an existing External flow study again gives different results; and the generated box's patches are named after its faces, so an existing External flow case is meshed again (#182).
- Faces without flow coming in or a pressure condition block only Solve: the case is still created, written after each change and meshed, so the inlet can be moved from one face to another one step at a time (#182).
- Enter or a double-click on a Boundary condition row in the Design study tree opens its Boundary condition dialog, for Internal flow's conditions too; a Design study tree too long for the window scrolls, and the arrow keys reach every row (#182).

### Removed

- The side groups (lower, upper, sides) and `--outer-faces`, which were never released, are replaced by the faces (#182).
