### Added

- Outer faces on the command line: `fluidcraft new --domain` takes `"outer_faces": {"lower": "wall"}`, and `--outer-faces '{"lower":"wall"}'` does the same without `--domain`, to make the External volume's lower (y minimum), upper (y maximum) or side (both z ends) faces a no-slip wall. The choice is saved in the study's document and kept when the case is written again, with or without "Set the External volume"; the inlet and outlet can't be chosen, and an unknown group or value, or any side group with Internal flow, is refused before anything is written (#159).

### Changed

- The External volume's lower, upper and side faces are now Slip/Symmetry by default instead of no-slip walls, for every External flow study, including studies saved before this change and cases written without `--domain`, so a wake is no longer held by walls nobody asked for. Solving an existing External flow study again gives different results (docs/adr/0026, #159).
