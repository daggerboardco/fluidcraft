### Added

- OpenFOAM version manager, first part (#71). Preferences → OpenFOAM's list of found
  installations is now **Installed versions**: each one says whether it is verified with
  Fluidcraft, not yet verified (a newer openfoam.org release) or not supported, and Use
  this makes it the default. Each solve records the OpenFOAM it runs with (version and
  distribution) in the case's `fluidcraft-openfoam.json`, and the Solve branch shows it:
  "Last solve ran with openfoam.org OpenFOAM 14". Not yet: looking online for a newer
  release, installing one from Fluidcraft, and app update checks.