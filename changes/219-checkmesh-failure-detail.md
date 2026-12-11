### Fixed

- A mesh that fails `checkMesh` now says which checks failed and what to do about it, instead of a generic "mesh reported invalid by checkMesh": each failed check is named with its measured value and the number of cells or faces involved (zero or negative cell volume, non-orthogonality, skewness, open cells, wrongly-oriented faces, high aspect ratio), with a plain-language next step such as a finer cell size, fewer coarsening steps, or checking the geometry for gaps. The full `checkMesh` output stays in the Log (#219).
