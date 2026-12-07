### Added

- The command line's `fluidcraft solve` and `fluidcraft parallel` warn, before the run and without stopping it, when a side of the External volume is closer to the model than recommended (15 H downstream, 5 H on every other side), in the same words as the app's Solve, with lengths in metres. The External volume and its downstream face come from the setup `fluidcraft new --domain` saves in the case, and the model's size from its surface under `constant/geometry`. Internal flow cases, and cases without that setup or surface, print nothing (#191).
