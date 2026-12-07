### Changed

- The External volume settings no longer show the "Retained exterior fluid point" field: the app keeps the mesher's seed point inside the box and outside the model's bounds itself. A point that still fits is kept, so a valid study's case files don't change; one that no longer fits (after a clearance, an extent, a face handle, Fit to model, an import, Undo or Redo, or opening an older or edited document) is placed again, midway across the widest gap between the model and the box. Documents still save and read the point (#198).

### Fixed

- Reducing a clearance after Fit to model to less than half its fitted value no longer leaves the External volume invalid with "Fluid point must be strictly inside the envelope" (#198).
- A seed point that can't be used (given by hand on the command line or in an edited document) is now named with its axis, its value and the face or model bounds it is past, and what to do, in the study's length unit in the app; this replaces "Fluid point must be strictly inside the envelope" and "External fluid point must be outside the solid bounding box" (#198).
