# Native workspace verification

## Regression coverage

| Workflow | Before | Corrected behavior |
|---|---|---|
| Completed-case rerun | An empty time loop replaced a successful report with failure. | Preflight under the case lock rejects non-advancing execution and preserves reports and saved fields. Covers endTime, alternate stopAt, fixed half-step and adaptive saved-deltaT restarts; explicit continuation works. |
| Imported solid in external fluid | The cylinder retained 8 interior cells without inlet/outlet; solve failed. | Seed lies in the padded envelope and cell size scales with geometry. The same cylinder retains 13279 exterior cells, flow patches and finite saved fields. |
| Foundation 14 mesh statistics | Cell count displayed zero; quality keys were not parsed. | Counts, non-orthogonality and skewness are parsed; absent metrics stay unknown. Mesh verdict checks are unchanged. |
| Native picker cancellation | STEP cancel displayed an unrelated folder error. | STEP and folder cancel preserve route/setup without an error banner. Backend errors use chooser-specific wording. |
| Session recents | Newly created cases were absent. | Successful creations add bounded, deduplicated entries; failures and cancellation do not. |

Additional regressions cover same-metadata source replacement, cached readiness,
action-time source verification, oversized surface rejection and reader teardown.
The overlapping-write test uses solver-ready/release barriers so competing writes
are checked after atomic report publication, without fixed-sleep synchronization.

## Automated checks

Recorded implementation verification (not a rerun for subsequent documentation edits):

- Library: 76 passed. GUI: 29 passed, one opt-in converter test ignored in ordinary
  discovery; that converter test was separately executed and passed.
- Binary-enabled Python suite: 46 passed, zero skipped, including after the
  overlap-test synchronization repair. Mock-tool tests are not real OpenFOAM checks.
- Locked CLI release and GUI development builds, formatting, and strict default
  and GUI all-target clippy passed.
- Real Foundation 14 serial/two-rank checks passed: actual ranks, finite typed
  fields, reconstruction, read-only inspection, rejected-rerun snapshot preservation,
  explicit continuation and controlled tool failures.

```sh
cargo test --locked --lib
cargo test --locked --features gui-tests --bin fluidcraft-gui
cargo build --locked --release --bin fluidcraft
FLUIDCRAFT_TEST_BINARY=target/release/fluidcraft python3 -m unittest discover -s scripts -p 'test_*.py'
cargo fmt -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --features gui --all-targets -- -D warnings
```

Real-tool checks use `scripts/test_openfoam14.py` and `scripts/test_gui_domain14.py`.
The latter requires a specific cylindrical STEP input (hash enforced by the script);
that fixture is not bundled, so the cylinder result is not independently reproducible
from this repository alone. Tests used Foundation 14 and SolidCraft CLI 0.40.1.

## Desktop and geometry evidence

Native X11 interaction on the initial repaired build covered box creation, meshing,
solving, saved-results inspection, rejected rerun, picker cancellation and recents.
The later build additionally covered asynchronous cylinder surface loading in a
native window and the real-converter GUI-host preview/create test. The full native
mesh/solve journey was not repeated on that later build. Offscreen frame tests are
separate from desktop interaction; no accelerated-rendering claim is made.

The cylinder produced exterior volume 2.46111e-8 m³ in a 2.5e-8 m³ envelope,
13279 cells, 260 inlet and outlet faces each, maximum non-orthogonality 27.4938
and maximum skewness 0.401841. `checkMesh` reported Mesh OK; a full default serial
solve reached time 1 with finite typed p/U/phi. These establish the bounded domain
and execution regression, not grid convergence or physical accuracy.

The box produced 8000 cells and saved time-1 p/U. Reopen/results inspection and
rejected rerun preserved the completed report and fields. Its existing residual
diagnostic remained FAIL at 1e-5; execution completion is not scientific acceptance.

## Limits

No analytical/conservation qualification, grid/time sensitivity, experimental
validation or GPU qualification is established. Full keyboard/accessibility coverage,
native resize, broad malformed-input and filesystem/backend matrices, large
assemblies and arbitrary domain/boundary editing remain unqualified. Source-change
invalidation is asynchronous (500 ms plus read latency); initial staging and the
creation-time exact check remain synchronous. Display limits do not bound the
entire conversion pipeline. Native documents and immutable simulation history are
not implemented. See [workspace behavior](gui.md).
