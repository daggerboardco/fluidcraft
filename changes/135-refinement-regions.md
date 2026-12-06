### Added

- Refinement regions on the command line: `fluidcraft new --domain` takes a `refinement_regions` list of boxes, each with its own smaller cell size, so the mesh is finer only where it is needed. The regions are written into the case's mesher settings and saved with the case (#135).
