### Added

- Outer faces on the command line: `fluidcraft new --domain` takes `"outer_faces": {"lower": "wall"}` to make the External volume's lower, upper or side faces a no-slip wall, for example a ground plane under a body. The choice is saved in the study's document and kept when the case is written again; the inlet and outlet can't be chosen, and an unknown group or value, or outer faces with Internal flow, is refused before anything is written (#159).

### Changed

- The External volume's lower, upper and side faces are now Slip/Symmetry by default instead of no-slip walls, for every External flow study, including studies saved before this change and cases written without `--domain`, so a wake is no longer held by walls nobody asked for. Solving an existing External flow study again gives different results (docs/adr/0026, #159).
