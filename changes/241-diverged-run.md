### Added

- The Solve dialog warns when the typed time step gives a Courant number above 1 at the setup's inflow speed and smallest cell, naming the Courant number and a time step that keeps it at or below the limit (#241).
- A run whose saved results are not plausible — a speed more than ten times the inflow the case was set up with, or a value that is not a number — is reported as failed instead of completed, and inspection refuses to report such results as passing (#241).

### Changed

- The results status line says "linear-solver residual check" instead of "residual diagnostic", so a pass is not read as a verdict on the results (#241).
