# Native document storage evidence

## Scope and reproduction

These checks exercise the production `Document` API, not the earlier SQLite/ZIP
storage sketch. They are software storage evidence, not CFD accuracy validation.
Run from the repository root on Linux with Rust 1.99.1 (release optimization):

~~~sh
mkdir -p target/document-evidence/tmp
export CARGO_BUILD_JOBS=2 CARGO_TARGET_DIR=target/document-evidence
export TMPDIR="$PWD/target/document-evidence/tmp"
cargo test --release --test document_process_kill -- --nocapture
cargo run --release --example document_scale
cargo clippy --release --test document_process_kill --example document_scale -- -D warnings
rustfmt --edition 2021 --check tests/document_process_kill.rs examples/document_scale.rs
~~~

Use a disk-backed TMPDIR to include filesystem publication costs; the recorded disk
runs used ext4 on NVMe, Linux x86-64. Page caches were not dropped. This is a shared
machine, not an isolated performance qualification. No performance acceptance threshold
is implied. No new dependencies or production fault-injection hooks were added.

## Real process termination

`tests/document_process_kill.rs::atomic_save_survives_sigkill` launches the test
executable as a separate writer. Each writer constructs an actual Document containing
64 MiB of deterministic, poorly compressible bytes. The parent kills it using SIGKILL
and checks the actual terminating signal. Three independent writer executions cover:

- Before entering save: original generation survives, byte-for-byte.
- After observing a nonempty same-directory temporary publication file: original
  generation survived in the recorded runs. A complete new generation is also valid
  if the atomic rename wins the scheduling race.
- After save reports publication complete: complete new generation survives.

Every destination is reopened through Document admission, all expected assets are read,
and payload bytes and asset counts are checked. The new payload is checked against the
independent deterministic generator, not merely against its stored checksum. There is
no synthetic transaction rollback substituted for process termination. Temporary staging
is confined to the test-owned directory and removed after children have been reaped.

Observed: 1 parent test passed, 0 failed, 1 helper test marked ignored for ordinary
harness discovery; that helper is explicitly executed three times by the parent.
Both tmpfs (5.47 s) and ext4 (35.65 s) runs passed all three phases. The copy phase
is observation-driven, not a fixed sleep. It does not claim exhaustive interruption
of every instruction or forced power-loss, kernel crash, controller-cache or network
filesystem durability testing. SIGKILL can leave orphan temporary files; this test
asserts destination validity, not automatic orphan cleanup.

## Scale dataset and assertions

`examples/document_scale.rs` streams 1,048,576 structured coordinate triples and
8 transient steps of three-component velocity and scalar pressure as little-endian
f64 arrays. Total original payload: 293,601,280 bytes (280 MiB), 17 assets. Analytic
spatial/transient variation yields nontrivial compression; these are CFD-shaped
synthetic arrays, not a complete OpenFOAM mesh or solved case. Data generation and
import are streaming, avoiding a 280 MiB fixture allocation in the measured process.

The benchmark measures import, initial atomic save, a duplicate 24 MiB velocity
asset, duplicate save, camera-only update plus atomic save, reopen plus full integrity
admission, and an independently hash-verified 24 MiB read. A final pass regenerates
and verifies every original asset (280 MiB). It asserts identical duplicate chunk
references and zero staging database growth before manifest publication; duplicate
manifest metadata subsequently costs one 4096-byte database page.

The first two disk runs observed:

| Operation | Run 1 seconds | Run 2 seconds |
|---|---:|---:|
| Generate and import 280 MiB | 12.495933 | 27.231634 |
| Initial save | 5.013072 | 5.727855 |
| Add duplicate 24 MiB | 0.596439 | 0.592661 |
| Save duplicate manifest | 27.505443 | 17.649512 |
| Camera-only update and save | 13.280932 | 14.942046 |
| Open and validate 304 MiB logical content | 1.105633 | 1.007626 |
| Read and hash 24 MiB | 0.092482 | 0.088900 |
| Regenerate/read/hash all 280 MiB | 1.621910 | 1.564421 |

Initial artifact size: 234,983,424 bytes; after duplicate: 234,987,520 bytes.
Baseline RSS: 3136 / 3080 KiB. Peak resident memory (Linux VmHWM):
22,268 / 22,340 KiB, about 21.8 MiB, versus 280 MiB source content.
RSS does not include kernel filesystem page cache or total disk/staging consumption.
Run 1 overlapped the process-kill disk test; run 2 did not. Shared host activity and
filesystem sync costs produce substantial variance; these are observations, not a
claimed speedup. Camera-only saves still vacuum and copy the entire artifact: the
results specifically do **not** establish incremental or constant-time publication.

The first two runs used frozen executable SHA-256
`4499b143c41ffa5afd53ca3ba480de49987745caa4b36471a6f6a41add9723ba`,
verified unchanged after execution. The final harness only replaces an equivalent
fixed-size slice iterator to satisfy current Clippy; final exact-binary evidence is
recorded below. Production document source was concurrently extended for integration;
no save/read implementation was changed by this evidence task.

Final exact harness run (exit 0; all assertions passed):

~~~text
import logical_bytes=293601280 seconds=21.547882
save bytes=234983424 seconds=10.515590
dedup logical_added=25165824 physical_added=0 seconds=0.589055
dedup_save bytes=234987520 seconds=7.966261
view_update_save bytes=234987520 seconds=9.586117
open_validate seconds=1.002980
read_verified bytes=25165824 seconds=0.089511
all_assets_verified bytes=293601280 seconds=1.547272
baseline_rss_kib=3056 peak_rss_kib=22248 final_rss_kib=15576
~~~

Final executable SHA-256 (unchanged before/after):
`6bc6ac0e1f3be1813b3413330ff399630e7b4f931c7a8257ecc8695f59310237`.
Production `src/document.rs` SHA-256:
`0cfcb6633bbdd9152c376c0d398117b60213a6327d659181502bfd49e1bc3352`.
Final example source SHA-256:
`df2bed9fbee2db68ac8b5f33dadd2200fc16923ca0b71a9a7a6651427f51b98e`.
Targeted release Clippy with warnings denied and formatting checks passed.
No GUI, solver, full-suite or independent-review acceptance is claimed by these checks.
