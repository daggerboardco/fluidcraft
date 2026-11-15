# Generated box linear-residual diagnostic

Issue #58 repairs a generated-dictionary mismatch, not physical validation.
The saved-output diagnostic still requires every recorded final linear residual
at or below 1e-5. It does not select only the final timestep or final corrector.

Foundation OpenFOAM 14 can stop a linear solve when either its absolute tolerance
or relative reduction criterion is met. Previously p relTol=0.01 and U relTol=0.1
allowed early records above the application's diagnostic threshold. The first
pressure solve in the reproduced box ended at 1.84425e-3. A later pFinal solve
cannot remove that failed record.

New cases disable relative early exit (relTol=0) for p and U. Existing absolute
tolerances remain p=1e-7 and U=1e-5; final-corrector settings, physics, boundary
conditions, time controls and diagnostic threshold are unchanged. This can cost
additional linear iterations. Existing case dictionaries are not migrated.

## Reproduce

Source Foundation 14 and build the tested revision, then run:

    python3 scripts/test_openfoam14.py <fluidcraft-binary> --scratch <evidence-directory>
    python3 scripts/check_box_residuals.py <fluidcraft-binary> --scratch <evidence-directory>

The first harness exercises shortened serial/two-rank tool contracts, actual
rank counts, finite fields, mesh quality, failure propagation, restart protection
and read-only results/monitor at their default threshold. The second creates
fresh unedited boxes, solves the generated full duration to 1 second, validates
saved U/p/phi, checks default results/monitor with empty PATH, and verifies no
inspection changes to file hashes/mtimes. It freezes its executable and retains
input/output hashes. Raw logs and evidence are private until sanitized.

## Observed evidence

Foundation 14, tested source 6e420d97d5f08ed9b472f229e5710a695d51d5e6:

- Before: full-duration box maximum final residual 1.84425e-3, FAIL.
  A binary built from merged master reproduced the same value at endTime=0.0002;
  generated fvSolution files were identical between those baseline runs.
- After: full-duration serial maximum 9.99967e-8; two-rank maximum 9.99918e-8.
  Both pass the unchanged all-recorded 1e-5 diagnostic, retain finite U/p/phi at
  time 1, and preserve hashes/mtimes during saved results/monitor inspection.
- Shortened real-tool suite passed including actual serial/two-rank verification
  and controlled negative paths. 77 Rust tests and 46 binary-enabled Python tests
  passed without skips; release build, strict clippy and formatting passed.
- Frozen tested executable SHA-256:
  92b7078a611cf3076c1ad78128a59c325ec5fec512c968304e30973d9187b903.

Historical failures in earlier reports remain historical failures. No native GUI
journey was repeated here; GUI and CLI share this dictionary generator. No
analytical agreement, experimental validation, conservation threshold, grid/time
independence, arbitrary imported geometry or GPU qualification follows from these
linear-residual results. Issues #12 and #17 remain separate.
