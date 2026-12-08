### Fixed

- Mesh → Autosize works in External flow instead of always being greyed out: it sizes the External volume's cells from the model, with a refinement region near the model when the cells would otherwise be too coarse, as Fit to model does but without moving the box. Remove all, which only removes Internal flow's surface sizes, is no longer shown in External flow (#220).
