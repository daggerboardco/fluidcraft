# Native history integration

The history panel keeps editable scenarios separate from immutable simulation records.
Execution completion is not a numerical-accuracy claim. Names are editable while
status, recorded time, captured setup, mesh and fields stay tied to the record.

The field viewer must receive `Workspace::result_case()` for both `View::controls`
and `View::show`, rather than `Workspace::case`. The selected retained simulation
is materialized into a separately owned directory; later scenario edits must not
change that directory. Display `simulations.source` alongside the field controls.

A named variation copies reusable initial conditions, system dictionaries and
constant assets into an independent working directory, not output time directories.
This is configuration reuse, not restart. Template exports contain reusable setup
and optional geometry, without simulation history or result time directories.
No qualified examples are invented: the existing gallery must retain its stated
prerequisites and evidence limitations.

Native desktop checks remain a separate integration gate from offscreen tests.

Retained-descriptor verification (including decompression and hashing) runs only in
joined document workers for Save, rename/delete, dispatch preparation and terminal
history persistence. The UI prepares metadata snapshots without validating payloads;
untrusted/missing descriptors still fail in the worker before publication. Dispatch
waits for verified history, and close waits for worker ownership to return.

Variations materialize the selected simulation's retained source geometry into an
owned source directory, never the current editor's geometry. Scenario sources are
saved separately from case files and restored before Open installs prepared history.
Scenario activation restores its own source and invalidates geometry previews.
