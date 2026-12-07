### Added

- Fit to model refines near the model when the cell cap makes the External volume's
  cells coarser than half the model's smallest extent: it adds a refinement region
  around the model, one External volume cell clear of it, whose cells are half that
  extent, and makes the External volume's cells that size doubled a whole number of
  times. When those cells would pass the mesher's limit of 500,000 cells, the region
  is as fine as the limit allows, and Fit and the Mesh settings say the model can't be
  resolved. The External volume's settings have a check box, Refine near the model
  (checked by default), with the region listed under it with its size, level and
  estimated cells. Unchecked, the region is kept but left out of the case, Fit doesn't
  add or change it, and the cell size warning is back; checked again, the region is
  used again, updated to the box when Fit has run since. Each toggle can be undone, and
  the document saves the check box only when it is off. Undo of Fit removes the region
  with the cells, and the cell size warning stops once the region refines the model
  (#192).
