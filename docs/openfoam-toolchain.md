# Supported OpenFOAM tool contract

The tested baseline is OpenFOAM Foundation 14, build 14-a4a8a1eff092, in its
sourced shell environment. Other distributions and releases are not qualified by
these checks. Version discovery reports the product banner, not dictionary format 2.0.
It accepts only successful probes and reads both output streams.

- Mesh validation uses checkMesh -latestTime.
- Generated cases use system/decomposeParDict, numberOfSubdomains and scotch.
- Parallel solves update only the rank entry using foamDictionary, preserving
  custom methods and coefficients. Decomposition uses no unsupported rank flag.
- The default solver is foamRun; the generated controlDict selects incompressibleFluid.
  Explicit solver executables remain supported.
- One rank uses the serial path. Zero ranks fail. Two or more ranks use
  mpirun -np N with the solver's -parallel flag, then reconstructPar -latestTime.
- Reconstruction failure is fatal. Existing processor directories are not forcibly
  deleted; use a fresh case or manage prior decomposition explicitly.
- Standard solver residual lines and legacy diagnostic blocks are parsed. Residual
  parsing is not physical convergence, conservation or experimental validation.

Old generated cases with only decomposeDict must be regenerated or migrated to the
supported dictionary contract before parallel solving. No destructive migration is
performed. Reconstruction guarantees only the latest saved time, not full time history.

## Reproduce tool compatibility checks

After sourcing Foundation 14 and building Fluidcraft, run:

    python3 scripts/test_openfoam14.py <fluidcraft-binary> --scratch <scratch-directory>

The opt-in harness creates fresh cases and retains private raw evidence in the supplied
scratch directory. It shortens the generated run to 0.0002 and writes each 0.0001; it is
not a full-duration or unedited-default numerical acceptance test. It checks serial/two-rank
execution, actual rank counts, finite saved U/p/phi fields, reconstruction and mesh verdicts.
It also checks zero ranks, missing tools/cases/solver and forced mesh-check, decomposition
and reconstruction failures. Unit tests cover banner, dictionary and residual contracts.

Do not upload raw scratch files: logs and generated test wrappers contain local paths.
The Python harness is opt-in and does not run real tools in ordinary hosted CI.
Boundary layers, read-only results, conservation/reference acceptance, arbitrary geometry,
other physics, GPU acceleration and full job cancellation remain separate work.
