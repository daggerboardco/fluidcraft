### Added

- `fluidcraft new --geometry <model> --domain '{"fit":true}'` fits the External volume
  around the model with the app's Fit to model: #17's clearances, its cell size and its
  refinement region near the model, the same mesh dictionaries as the app writes. It
  says what Fit did, and prints the app's cell size warning when the mesher's limit
  keeps the cells near the model coarse. `fit` with the box's extents, its fluid point
  or its cell size, with a region named `near_model`, without a model,
  or with Internal flow is refused by name before
  anything is written (#190).
