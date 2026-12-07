### Added

- External flow's External volume is a row under Geometry in the Design study tree and is drawn in the 3D view on every Setup branch: its faces coloured by condition on Boundary conditions, a light outline elsewhere. A click on the box on Geometry, or on its row, selects it and shows its settings beside the view: the clearance from the model on each side (upstream, downstream, the sides, above, below) in the study's length unit, the box's extents, the retained fluid point and Fit to model (#169).
- The selected External volume has a handle on each face: drag one to move that face, snapping to round values in the study's length unit. Its clearances from the model are shown as dimensions while it is selected. Each drag is one Move External volume face command; typed values give the same box (#169).
- On Boundary conditions, a double-click on a face of the External volume in the 3D view, or Enter with a face selected, opens its Boundary condition dialog; a single click still selects (#169).
- External flow's cell size in the Mesh settings is an Edit External volume command that Undo reverses (#169).
- The Ribbon's External volume, and Enter or a double-click on the External volume's row, open its settings without a right-click (#169).
- Solve warns in Messages, without blocking, when a clearance is smaller than 5 H (15 H downstream, H the model's height) and when the cell size is larger than half the model's smallest extent; the Mesh settings and Generate mesh warn of the cell size too (#169).

### Changed

- External flow always has an External volume: the "Set the External volume" check box is gone. A study saved without it opens with the box its case was generated around the model, once the model's size is known, and writes the same case files (#169).
- Fit to model, and a new External flow study's first model, use #17's clearances: 15 H beyond the face holding the Pressure, 5 H on every other side, instead of half the model's largest size; the cell size is no longer set coarser than half the model's smallest extent without a warning (#169).
- The Boundary conditions branch shows each inflow with its value in its field's unit ("x-min 0.1 m/s → x-max"), so a new study's 0.1 m/s is always on screen (#169).
