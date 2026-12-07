### Added

- The Output bar, first part (#32): along the bottom of Setup pages, **Messages** (each
  step in plain words, the summary before solving, warnings linked to the branch that fixes
  them, why the operation ended, "Finished with N warnings"; Copy, Clear, Show details) and
  **Convergence plot** (the initial residual of each solved quantity per iteration, live;
  Quantity, Start and End iteration, Log scale for one quantity, Table, Save (CSV)). A solve
  is called converged only by the case's own criterion (`residualControl` in
  `system/fvSolution`); without one, no verdict is given. A continued solve numbers its
  iterations on from where it starts; Save (CSV) writes through a temporary file.
