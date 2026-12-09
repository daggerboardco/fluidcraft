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

## Design study and Study folder

A document is a **Design study** (docs/adr/0006): the `.flc` file plus its **Study
folder**. File → New's New case dialog creates the Study folder from the study's name
in the chosen location, refusing a folder that already has files or a location inside
another study's folders (its Study folder, a Design or Case folder, or any folder below
a `.fluidcraft-study` marker), and creates the
first Scenario's **Case folder** `Design 1/Scenario 1/` inside it, plus a small marker
file `.fluidcraft-study` (its format version, the study's name, its one document and
whether that document has been saved). The document records
the study's name, its one Design and one Scenario, and the Study folder relative to the
document's folder (`.` when the document is saved inside it; docs/adr/0008).

Moving and renaming: a study's document is saved inside its Study folder (where Save
puts it by default) or directly beside it; Save refuses any other place.

- Moving or renaming the whole Study folder with the document inside keeps it opening.
- A document saved beside its Study folder keeps opening if both move together and the
  folder keeps its name.
- Renaming the document inside its Study folder (or beside it) keeps it opening: while
  the recorded document is gone, a document of the same study is accepted, and its next
  Save records the new name. A copy is still refused while the recorded document exists.
- Moving the document anywhere else, or moving only the Study folder, makes Open say the
  Study folder was not found, and nothing changes. When the Study folder is there but
  its Case folder is not, Open says the Case folder is missing, naming it.

Each stored path component must be a plain folder name (not empty, not dots only, no
NUL or path separator; `:` is refused on Windows only), and Design and Scenario folders
are single components. `..` is allowed in the Study folder path, so a received document
can name a folder outside its own; it is therefore used only if that folder has the
`.fluidcraft-study` marker as a regular file and neither the folder, any folder on the
way to it, nor its Design and Scenario folders is a link, and nothing inside its Case
folder is a link either (the whole Case folder is checked, up to 100,000 files, by the
same rule used when a case is copied). Otherwise Open, recovery and Open Recent refuse
with a message naming the folder or the first link. A document is never written with a record
that could not be reopened. Study, Design and Scenario names that are reserved on
Windows (CON, PRN, AUX, NUL, CONIN$, CONOUT$, COM1–9, COM¹–³, LPT1–9, LPT¹–³, with or
without an extension) are refused on every platform, so studies can move between
systems. Design and Scenario folders are checked exactly as stored: a leading or
trailing space is refused, not trimmed. Characters that change the text direction
(U+202A–U+202E, U+2066–U+2069) are refused in study, Design and Scenario names, and a
document name before `.flc` cannot be only dots (`..flc`).

Save writes the document only: the case stays in its Case folder and is not copied
into the document, and copies held from earlier captures (`case/...`) are dropped
from the saved document. This holds during a run too: the copy of the case made when
the run started is dropped from a study's saved document, and the run's evidence is
captured by its history record when the run ends. Opening resolves the Study folder relative to the document
and works on the Case folder in place; if it is missing, Open says so and nothing
changes. Open Recent on a study's `Design 1/Scenario 1` folder opens that study as Open
does: unsaved changes are asked about first, and when its Study folder records a saved
document that exists, that document is opened (with the same checks as Open). A study
with no saved document, or whose recorded document is gone, opens as a fresh document
for its Study folder, carrying no setup, model or history from the document open
before; its first Save writes `<Study folder>/<study name>.flc`. The open document is
never saved over another study's document. A Recent folder that is not a study's Case
folder is not opened, and the open study stays. A document recorded beside the Study
folder (`../<name>.flc`) is opened only if its own study record points back to this
Study folder; otherwise the study opens as a fresh document, and Save writes
`<Study folder>/<study name>.flc`, never the other document.

Simulation history: in a study, the active Scenario's working case is always its Case
folder. A run records its Scenario by reference ("the Case folder `Design 1/Scenario
1`", in `analysis/case-folders.json`), not by a copy; Save never copies that case into
the document, drops copies of it left by earlier saves, and Open works on the Case
folder again. Each run keeps its own evidence as before: its captured settings, logs
and results are retained in the document as history (docs/simulation-history.md).
History variations, whose cases are not a Case folder of the study, still live in the
document (`scenarios/<id>/...`), and older documents whose history refers to such
copies open as before. A study has one Case folder, worked on by one Scenario: a
`case-folders.json` record that maps more than one Scenario, or any Scenario to a
folder other than the study's Case folder, is damaged and ignored as a whole (each
Scenario then uses its stored copy, as without a record), and no Scenario's stored case
is ever dropped because of it. Recovery snapshots of a study store the
Study folder relative to the snapshot and copy no case files (they are already on
disk in the Case folder); recovering one works on the Case folder again. When the
Study folder is gone, recovery says so in the status, naming the folder, and works on
the snapshot's own copy, if any. If the Study folder cannot be recorded relative to the
snapshot, the snapshot copies the case instead.

Self-contained documents, which carry their case inside, are still written and opened
as described below: example packs and exported templates, opened as unsaved copies,
and recovery snapshots of them. Their first Save creates a Study folder beside the
document, named after the file, copies the case into `Design 1/Scenario 1/` and works
there from then on; a folder of that name with files is refused. The new Study folder is
built in a hidden folder beside it and renamed into place, so a failed first save (for
example a case holding a link) leaves nothing behind and can be retried. The first
save is refused, with a plain message, when the chosen folder is inside another study
(any folder on the way up holds a `.fluidcraft-study` marker), or when the chosen file
is a document another study's marker records. Any other document
without a study record was saved before design studies and is refused with a message
(no conversion: there are no users yet, docs/adr/0006). Two documents never share a
Study folder: until Save As copies the whole study (docs/adr/0008), Save As of a saved
study is refused with "Save As for a study comes later: it will copy the whole study.
Use Save." Saving to the same document, the first save of a new study, and the first
save of an example or template copy still work.

**One document per study.** The `.fluidcraft-study` marker records the study's one
document relative to the Study folder, in one of two forms only: `Study 1.flc` inside
it or `../Study 1.flc` beside it (one file name ending in `.flc`, no other `..`, no
separator, no absolute path), so moving the whole Study folder keeps it. A marker that
names its document any other way is damaged: Save and Open refuse with a plain message.
A new Study folder records its default document `<study name>.flc` (not yet saved) when
it is created, and an example or template copy's first Save records the file chosen, so
no other document can claim a study before its first save, and a retry after a failed
write saves to the same place. Each Save records the document as saved. Save of a study
without a known document path (a recovered snapshot, or a fresh study from Open Recent)
writes the recorded document, or `<Study folder>/<study name>.flc` when the recorded
one was saved and is gone; the save dialog is never used to pick another place for a
study. Saving a study to another document while the recorded one exists is refused with
the Save As message above followed by "This study's document is …, not …. A study has
one document." and what to do: close this study and open that document. A Save refused
for another reason (a place outside the Study folder) says to use Save, which writes the
study's own document, or to close the study and open it. A recorded document beside the
Study folder counts as the study's document only if its own record points back to the
folder. That check reads only the other document's study record, in place and
read-only, with the usual limits: it never copies the document. A marker without a document is damaged, as is one naming it in another form. Opening a document whose Study folder records a different document that
exists (or one never saved) is refused with a message naming both, and nothing changes.
Recovery restores to the recorded document: the next Save writes it.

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

A snapshot last written more than 30 days ago is deleted at the next start, in the
background, unless its process still runs; Preferences → General sets the days or turns
this off, and it stays off while the preferences can't be read ([ADR 0029](adr/0029-old-recovery-snapshots-are-deleted-after-a-number-of-days.md)).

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

A running Save publishes the last frozen capture, marked interrupted (for a study,
without the `case/...` copy: its case stays in its Case folder). A pending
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
