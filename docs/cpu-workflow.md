# Fresh CPU geometry-to-results workflow

This is a reproducible operational workflow for the SolidCraft step-conformance
washer, not general geometry support or a numerically validated flow example.
It imports a fresh STEP file, generates an unedited case, meshes it, solves to the
generated end time of 1 second in serial and with two local MPI ranks, and inspects
saved results. No manual dictionary repairs or shortened solve are part of the run.

## Reproduce

Use Foundation OpenFOAM 14, SolidCraft CLI 0.40.1, and a local OpenMPI installation.
Source the OpenFOAM environment. Build this revision with cargo build --release --locked.
Obtain the appropriately licensed tests/step-conformance/washer.step fixture from
SolidCraft; the harness does not redistribute it. It represents a washer with
20 mm outside radius, 5 mm bore radius and 3 mm thickness. Scale 0.001 converts
exported millimetres to solver metres. Do not substitute a renamed arbitrary model.

    python3 scripts/check_cpu_workflow.py <fluidcraft-binary> <washer.step> --solidcraft <solidcraft-cli> --scratch <evidence-directory>

The command requires fresh case directories and retains inputs, logs, meshes,
fields and evidence.json. Each subprocess has a 15-minute limit. On a timeout,
the CLI receives termination so its supported cleanup path can run. Inspect any
failed run before retrying; it is not a passing receipt. Raw tool logs contain local
paths and are private until manually sanitized.

## Checks and evidence

- Runtime product versions and executable/input SHA-256 hashes.
- Scaled bounds; surface closedness, connectedness and consistent orientation.
- One mesh region, checkMesh success, positive volume, nonempty inlet/outlet,
  outer walls and imported washer boundary. These are checks of this named external
  fluid region, not a general solid/fluid classification algorithm.
- Fresh generated dictionaries and material/model inputs hashed before execution.
- Actual rank counts, endTime=1, solver completion, saved finite U/p/phi and completed
  run reports. Generated transient laminar settings remain unchanged.
- Signed boundary volume flux and relative imbalance measured at final time.
  No new accuracy threshold is invented. Conservation measurements alone are not
  independent numerical verification, convergence or grid/time independence.
- Identical serial/parallel meshes; retained final field hashes. Field hashes are
  provenance, not a claim of bitwise serial/parallel numerical equality.
- Results and monitor run with an empty PATH and the existing residual threshold;
  case content hashes and mtimes must stay unchanged. The default residual verdict
  is recorded separately: a failed residual diagnostic is not passing convergence.
  Other inspection failures still stop the workflow.

Run the existing regression suite and real OpenFOAM tool contract harness as well:

    FLUIDCRAFT_TEST_BINARY=<fluidcraft-binary> python3 -m unittest discover -s scripts -p 'test_*.py'
    python3 scripts/test_openfoam14.py <fluidcraft-binary> --scratch <evidence-directory>

These cover cancellation and failure propagation separately; do not interpret a
successful main solve as cancellation evidence. Local same-process-group cancellation
does not qualify detached processes or remote MPI ranks.

## Acceptance boundary

This closes an operational demonstration gap, not all M0 engineering acceptance.
Analytical references, momentum balance, grid/time sensitivity, arbitrary geometry,
layer suitability and validated physics remain separate work. Do not use this
washer run to substantiate pump performance or general CFD accuracy.

## Retained completed demonstration

The reviewed harness completed both fresh cases with Foundation 14, SolidCraft
0.40.1 and Open MPI 5.0.11, using unchanged generated solver settings:

- Serial and actual two-rank execution reached 1 second and saved U, p and phi.
- Both meshes passed checkMesh, retained one fluid region and all six nonempty
  boundaries; mesh hashes match. Fluid volume: 0.000271693 cubic metres.
- Final inlet/outlet volume flux: -0.00034400004 / 0.000344000019 cubic metres
  per second. Relative boundary-flux imbalance: 6.10465e-8 in each run.
- Both results and monitor preserved case hashes/mtimes with empty PATH.
- Both default residual diagnostics FAILED at 1e-5. This is retained as failure,
  not relabeled convergence. No threshold or solver setting was relaxed.
- STEP input SHA-256: 6b3b99ee4a5c82ea8183475e5b734a4a29d41a663b02ebea17d7e257fbe1481d.

The full retained receipt binds binaries, source geometry, generated inputs, meshes
and saved artifacts by hashes. Raw logs stay private. These observations establish
operational completion of this named workflow only; issue #10's broader acceptance
must not be inferred from the script's operational passed status.
