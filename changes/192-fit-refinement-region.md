### Added

- Fit to model refines near the model when the cell cap makes the External volume's
  cells coarser than half the model's smallest extent: it adds a refinement region
  around the model, one External volume cell clear of it, whose cells are half that
  extent, and makes the External volume's cells that size doubled a whole number of
  times. When those cells would pass the mesher's limit of 500,000 cells, the region
  is as fine as the limit allows, and Fit and the Mesh settings say the model can't be
  resolved. The External volume's settings list the region with its size, level and
  estimated cells, and Remove refinement region takes it away. Undo of Fit removes
  both, and the cell size warning stops once the region refines the model (#192).
