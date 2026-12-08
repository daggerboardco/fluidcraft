### Added

- The 3D mouse applies each device's calibration — per-axis dead zones,
  rest positions and the settle filter — before the view mapping, from
  the SolidCraft space-mouse calibration stack; a calibration is saved
  per device with the preferences, so a recalibrated device keeps its
  profile across restarts. A device without one reads exactly as before
  (#227).
