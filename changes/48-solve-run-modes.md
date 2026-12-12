### Added

- The Solve dialog's Control tab has a run mode (#48): **Steady State** runs the
  solver to **Iterations** (1000 by default) with a **Convergence** slider from
  Loose to Tight, or **Transient** keeps the Fixed time step run control. The
  choice is written to the case: a steady run uses SIMPLE with the residual
  controls, a transient run uses PIMPLE.
- Solve meshes first when the mesh is the only thing it needs (#48): the mesh
  is generated, the status says "Meshing first, then solving.", and the run
  starts by itself once the mesh finishes well. A failed or cancelled mesh
  starts nothing.