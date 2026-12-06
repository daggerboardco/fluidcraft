# Simulation history integration

Engine and native workspace integration for #62, dependent on #56, are implemented
in `src/history.rs` and `src/bin/gui/simulations.rs`. Implementation and software
regressions do not establish native desktop acceptance.

## Retained records and editable scenarios

Capture a Scenario before starting execution. Record the terminal status with that
captured configuration and the exact frozen asset descriptors, never current setup.
History holds private simulation records; edits affect only editable scenarios.
Simulation names can change without changing identity, execution time or status.
Completed means execution ended, not accuracy validation. Results select the
simulation ID and use `result_source` plus `read_retained_asset`, not current asset
names. The workspace materializes selected retained results in a separately owned
directory; later scenario edits do not change that selection.

Create variation requires a nonempty name and copies configuration into a new scenario
ID in the same document. The native workflow copies retained source geometry and
reusable `constant`, `system` and `0` case assets into independent directories, not
output time directories. It neither launches a solver nor represents restart. The
native geometry path/scale editor marks the selected scenario for review and clears
its preview. Mesh, Solve and Parallel dispatch are blocked until the user separately
acknowledges domain, boundary and mesh review, then confirms. The flag survives
save/reopen and scenario switching; retained simulations and their assets are unchanged.
This is an explicit manual review gate, not automatic geometry reassignment: users
must create a fresh case and inspect/edit dictionaries outside the GUI. No arbitrary
patch-assignment editor or automatic face mapping is claimed.

Persist with `save_to` before document Save. `load_from` validates metadata and retained
descriptor membership; document payload validation and retained reads enforce chunk
integrity. Payload capture and verification run in joined document workers, blocking
conflicting document/setup mutation. Dispatch waits for validation; cancellation or
validation failure must not launch execution.

## Native controls

The history panel separates Scenario setup from retained simulations and provides
status/time fields, name editing, retained-results selection, Create variation from
details or a context menu with a name dialog, and explicit deletion confirmation.
Results show source labels. Template export copies reusable setup without history or
result time directories. New exports carry an inert version-1 template marker in
view metadata. Open uses the existing unsaved-change guard and instantiates these
files in private staging as dirty editable copies with no Save destination; the
marker is consumed so a saved copy subsequently opens as an ordinary document.
The original is not changed. Home Templates still lists only the built-in box;
use Open for exported templates. Older unmarked exports cannot be distinguished
from ordinary documents and require explicit Save As to avoid overwriting them.
These controls change GUI sources; they are not engine-only integration.
See [native history integration](native-history-integration.md) for
field-viewer integration and source ownership requirements.

## Regression coverage and remaining acceptance

Engine regressions cover captured-configuration and variation isolation, stable source
labels, shared retained assets, native-document round trips, malformed identities and
limits, unsupported setup shapes, and preservation of unknown metadata extensions.
Workspace regressions cover worker exclusion, failed activation/variation preservation,
dispatch cancellation/failure, cleared geometry versus older retained sources, template
exclusions, and scenario deletion/recovery. Feature-gated offscreen tests check that
history dialogs remain visible and inert during worker activity and are not interrupted
by automatic recovery.

Native desktop interaction and GUI-driven execution acceptance remain outstanding,
separate from source review, headless tests and offscreen rendering. Verify the complete
Scenario → execution → history → retained Results workflow on the integrated frontend,
including source labels after edits, named variations, deletion confirmation and
save/reopen. Qualified example copies and native acceptance of the manual
geometry-assignment review gate are not established by these software tests.
Exact-head CI and an independent review
verdict must be checked separately; default CI does not exercise GUI-feature tests.
