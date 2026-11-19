# Native document persistence

The native workspace provides Save, Save As, Open and recovery on top of the
shared document engine. Issue #56 defines the persistence contract in
[document design](setup-design-decisions.md), with retained simulation history and
independent named variations.

Domain and boundary controls belong to each saved setup, including the explicit-domain
switch and edited values while disabled. Open and recovery restore the actual editor
controls; older documents without these fields use the historical defaults. Unknown
same-schema metadata remains inert and survives edits to known controls. Malformed
typed domain metadata is rejected before replacing the active document. Physically
invalid drafts remain editable, but existing generation validation still blocks them.
Scenario variations retain independent domain controls; editing a variation never
rewrites an earlier simulation's configuration or retained case files.

## Storage comparison

Run `cargo run --example document_storage_benchmark -- sqlite` and the same
command with `zip`. Synthetic data: 100,000 three-coordinate mesh points plus
11 three-component transient fields, IEEE f64 bytes, 28.8 MB total. No precision
reduction. Development build, one local run; timings are illustrative, not a
performance qualification. Peak resident memory measured with POSIX wait4.

| Backend | Bytes | Initial ms | Metadata update us | Read one field ms | Peak KiB |
|---|---:|---:|---:|---:|---:|
| SQLite + zlib | 11935744 | 2422 | 93 | 52 | 17124 |
| ZIP deflate | 11906150 | 2316 | 247 | 44 | 13792 |

SQLite transaction rollback preserved the previous content; ZIP append needs a
separate copy for equivalent interrupted-write protection. Select SQLite for
transactional incremental staging and content-addressed deduplication. ZIP was
slightly smaller and used less memory in this bounded fixture. Neither format
makes huge simulations small. The production format chunks at 1 MiB, stores
SHA-256 identities and losslessly compresses each chunk. The benchmark compares
libraries, not the full final document implementation. Production-API scale and
real SIGKILL checks are recorded in [storage evidence](document-storage-evidence.md).
Those bounded checks do not qualify arbitrary dataset sizes or power-loss durability.

## Contract and integration

The SQLite header plus application_id 0x464c4344 identifies Fluidcraft, not the
.flc extension. Legacy FLIC and unknown schemas are rejected. Schema 1 is the
initial native schema; no previous released native schema exists to migrate.
Future migrations must operate on a private copy, retain the original, and have
versioned fixtures before accepting another version.

Document stores setup/view metadata and named source geometry, mesh, output,
log, diagnostics, analysis and view assets. Names are inert logical identifiers;
engine admission does not extract files. Native Open then materializes admitted
case files and source geometry into private temporary directories, without
invoking tools or executing dictionary directives.
Source geometry is stored as `source/geometry.step` or `source/geometry.stl`
(per scenario, `scenario-sources/<id>/geometry.<ext>`); the extension is its
kind, so a reopened STL is read as STL and never reaches the STEP converter.
Documents saved before STL import have only `.step`.
Only frozen, completed files should be imported. A running solver must expose a
consistent completed-output snapshot; marking interrupted alone cannot make
live file copying consistent. File associations remain opt-in and unimplemented.

Save/Save As write a same-directory temporary file, sync, rename and sync the
parent. Recovery snapshots do not clear dirty state.

Automatic recovery snapshots (#93) write in the background: the workspace stays
editable and nothing is disabled, while operations and document actions asked for
meanwhile run once the snapshot is written, in the order they were asked for. Save and
Save As are always accepted (a repeat merges into the one waiting); past eight waiting
operations and actions, the status refuses the next one. A case switch waits in the same
queue, without blocking the window, and happens when the snapshot is written, so the
captured case is archived; operations and actions waiting for the case it leaves are
dropped and the status says so, again when the switch happens. Starting a new case from
the New case dialog waits the same way, as one step: its setup, route and status appear
together with the case. Open Recent waits by the path chosen, and requests made after it
are for that case. They capture the case under a capture
lock, which lets read-only inspection (saved fields, Results) go on, and keep the
asset of every case file whose device, inode, size, modification and status-change
times are unchanged since this session last read it, so solved fields are not read,
hashed and compressed again every interval. The stamp is taken before the read, and a file
whose modification or status-change time was within 2 s of that moment is always read
again (a write in the same timestamp tick may leave the stamp unchanged); Save and Save As still read every file.
A chunk already stored is never compressed again, and a snapshot identical to the last
one written to the same unchanged file is not written again. On a 242 MB solved pipe
case a repeated snapshot after a setup edit takes about 0.2 s instead of about 8 s
(`tests/recovery_snapshot_timing.rs`); the first snapshot still reads everything, in
the background. SQLite writes are incremental
inside private staging; publishing a portable artifact currently copies the
whole database. No WAL sidecar is required. Full-file copying is a known cost,
not a claim that explicit saves are incremental.

Native integration provides asynchronous file pickers, Save/Save As, retained and
stored byte counts, periodic recovery snapshots, recovery selection, and
Save/Discard/Cancel prompts before replacing or closing a dirty document. Recovery
opens a new unsaved document; it does not overwrite the original. Captures enumerate
the retained case files rather than selecting only a report or latest timestep.
Assets absent from a later working case remain archived, not silently deleted.

## Bounded native acceptance evidence

A native generated-box journey created, meshed and solved a case, then saved and
reopened the relocated document without the original case path or solver/converter
available. All 103 retained case files were byte-identical on reopening; 109 stored
chunks passed integrity checks. The running save retained the last quiescent
22-asset mesh snapshot with interrupted=true; the terminal save retained 103 assets
with interrupted=false. These observations establish persistence, not CFD accuracy.

Native recovery retained all 104 assets and 110 chunks in a separate fixture while
changing setup metadata and preserving unknown metadata fields. Close Cancel,
Discard and Save were exercised, as were malformed-input rejection and a failed
save that preserved both the dirty active document and the prior artifact.
Bounded parser, storage and GUI regressions cover additional admission and state
transitions; these desktop checks do not establish general accessibility, unlimited
scale or exhaustive crash durability. Later history integration must preserve
simulation identities.

## Retained case and terminal-state semantics

Case captures move previously retained files absent from the working case into
unique attachments/<generation>/case/... descriptor namespaces. The existing
payload chunks remain retained, including removed timesteps; only case/...
assets materialize into the current working case. Archival is not deletion and
does not resurrect obsolete files when reopening.

A running Save publishes the last frozen capture, marked interrupted. A pending
Close cannot authorize exit from that save: cleanup and terminal capture finish
first, then Save/Discard/Cancel applies to the newly dirty terminal state.
Successful terminal capture of a successful operation clears interrupted. Failed
or cancelled operations retain interrupted=true even after their partial files
are captured; capture failure never promotes the previous snapshot to complete.

### Same-schema metadata extensions

Unknown manifest fields and unknown members of setup/view objects are retained as
inert JSON when this editor changes known fields. They remain subject to the same
metadata byte limit and JSON nesting parser limit. Opening does not execute their
contents. Unsupported non-object editor metadata is rejected before replacing the
active document, rather than silently converted and lost. This is preservation,
not a claim that older editors understand newer domain or history semantics.
