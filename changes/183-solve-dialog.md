### Added

- The Solve dialog, first part (#183): the Solve row (right-click → Solve…, Enter or a
  double-click) and the Ribbon's Solve open it. Control sets a fixed time step, the stop
  time, the time steps to run and the save interval (in seconds or time steps), and shows
  the save-interval warning and the saved-times and disk estimate as values are typed;
  Solution control → Advection chooses First order or Second order (the default). A
  value a run cannot use is refused there with the reason. Apply is the undoable command
  Edit solve settings; Solve applies and starts the run. The settings are the same as
  `fluidcraft new --solve-settings` writes.
