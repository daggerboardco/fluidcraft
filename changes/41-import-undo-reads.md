### Fixed

- A kept preview whose put-back read failed (the model file changed again during it) is no longer kept with the source digest until the next file check (#41).
- Undo and Redo of Import geometry no longer read a model file of another size to compare it with the kept bytes (#41); a file of the same size is still compared on the UI thread, which #41 keeps open.
