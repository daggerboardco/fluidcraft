# Qualifying GPU acceleration (proposal for #17)

Status: **plan and a harness; no accelerator is chosen or installed**. Fluidcraft solves
on the CPU with `foamRun`; #17 asks whether an accelerator speeds up real cases without
changing accepted results, measured on whole cases, independently of the CPU release.

## What would be measured

- **Identical cases:** one prepared case (mesh, fields, dictionaries) copied for every
  run; only the linear-solver settings and the launch command differ between baseline
  and candidate.
- **Whole-case wall time:** from launch to exit, including start-up, host–device
  transfers and teardown; never a kernel or solver-only time.
- **Numerical equivalence:** the candidate's result (the last time's p and U, the
  Summary's quantities) within a stated tolerance of the baseline's, and the case still
  passing its verification checks (docs/verification.md). A faster run with different
  answers is not a speed-up.
- **Repetition and order:** at least five pairs, alternating which runs first (ABBA), on
  an otherwise idle machine; report the median and range of the speed-up.

`scripts/paired_timing.py` does exactly this for any two commands and writes a JSON
record; `scripts/test_paired_timing.py` checks it with stand-in commands (equivalent
runs give a speed-up, different results or a failed run claim none, the order
alternates, the prepared case is never written to). On a shared machine, run the whole
harness under one machine-wide lock (for example `flock`) that every OpenFOAM run on the
machine takes, so no other solve overlaps the timings.

## Candidate accelerators (owner chooses; licences and installation are owner decisions)

| Route | What it accelerates | Licence / install notes |
|---|---|---|
| A GPU linear-algebra library behind OpenFOAM's linear solvers (for example through PETSc's GPU back ends) | the pressure solve, usually most of the time | PETSc is BSD-2-Clause; the OpenFOAM coupling module and the GPU toolkit have their own terms and must be pinned to exact versions |
| A GPU vendor's algebraic-multigrid solver library with an OpenFOAM coupling | the pressure solve | library and coupling under their own licences; one vendor's hardware only |
| openfoam.com builds with GPU-enabled solvers | depends on the release | needs #68 first |

## Cases to time

1. The laminar pipe V1 (145 200 cells; small, shows overhead).
2. The pipe example's turbulent scenario (≈ 170 000 cells).
3. A mesh of several million cells (where a GPU usually starts to pay), made from the
   pipe at finer sizes.

## Decisions for the owner

1. Which accelerator route to try first, and approval to install it (and its licences).
2. The equivalence tolerance per quantity (proposed: 1e-6 relative on fields with
   identical linear-solver tolerances; otherwise the verification tolerances).
3. Which hardware the timings are recorded on, and how it is described publicly
   (a class, not a machine name).
