### Added

- Results > Global: a Grid spacing control (Fine↔Coarse slider plus a numeric entry in the study's length unit and a Reset button) sets the spacing of the vector arrows drawn over the whole model; out-of-range entries are refused with a message naming the allowed range, and the arrows are resampled at once. The vector quantity combo now draws one arrow per lattice point at the chosen spacing (points whose cell has no flow draw nothing); the spacing is limited relative to the model's size, and a fresh view opens at a readable default without touching the control (#345).

### Changed

- The vector arrows over the whole model are sampled on a lattice over the model's bounding box instead of one arrow per non-zero cell, so the arrow count follows the spacing the user chooses; the largest arrow's length is now based on the lattice spacing (#345).
