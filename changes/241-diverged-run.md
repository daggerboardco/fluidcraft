### Added

- The Solve dialog warns when the typed time step gives a Courant number above 1 at the setup's inflow speed and smallest cell, naming the Courant number and an estimated time step that keeps it at or below the limit, with a documented margin for faster local flows (#241).
- A run whose saved results are not plausible — a speed more than ten times the inflow the case was set up with, or a saved value that is not a number — is reported as failed instead of completed, and inspection refuses to report such results as passing (#241).
- A case whose inflow speed can be neither named nor estimated says so: the Solve dialog and the run summary state plainly that the speed plausibility check was not run and why, so a diverged run is never a silent pass; a flow-rate inlet's speed is estimated from the flow over its inlet area where the area is recorded (#241).

### Changed

- The results status line says "linear-solver residual check" instead of "residual diagnostic", so a pass is not read as a verdict on the results (#241).
- Inspection runs the plausibility check only on a case's saved-report path: selecting an external log no longer fails on saved fields that may belong to an unrelated earlier run (#241).
