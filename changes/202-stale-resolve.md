### Fixed

- Solving again after the mesh or setup changed no longer resumes from the old mesh's saved times and crashes with an OpenFOAM IO error: Solve now asks first — "Delete results? N saved results, latest t = X s, will be deleted." — and confirming deletes the saved times and the run report while keeping the mesh, the initial fields in `0/` and every setup file, so the run starts at 0 (#202, #164). Cancel deletes nothing and starts nothing; solving with current results is unchanged.
