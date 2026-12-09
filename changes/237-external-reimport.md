### Fixed

- Reopening a saved External-flow design re-imports its body from the stored
  source model instead of silently meshing a plain box; when the source is
  missing or cannot be converted, the case files are not updated and the
  error says to import the geometry again in Geometry (#237).