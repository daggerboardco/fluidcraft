# Setup and document design decisions

Design requirements for future document and simulation-history support. These are not implemented capabilities; see [current workspace behavior](gui.md).

## Product contract

The native Fluidcraft workspace is the primary application frontend, not an optional
interface. The CLI is a companion for automation, scripting and headless use of the
same engine. Cargo `gui` feature gating is a build detail; this positioning does not
change build defaults or turn incomplete design requirements into delivered features.

Accessible first, without a capability-reduced beginner mode. Advanced controls expose the same underlying engineering setup. Use actual pinned SolidCraft home/UI components, adapted to CFD rather than cloning CAD semantics. Home navigation and camera Fit are separate.

Home has predictable New, Open, Import and Templates actions, Recent documents, and a prominent visual Examples gallery. Examples receive more introductory space; templates remain one click away for experienced users. New offers Import geometry or an example/template. Native file/folder pickers replace path-only entry as the primary interaction. Initial workflow must not demand a filesystem directory before an engineering choice.

Guided setup allows backtracking and preserves input. Geometry preview, units and overall dimensions precede acceptance. Import success is not mesh suitability. Sections display Needs input / Ready / Needs review with actionable explanations. Advanced settings remain accessible. No automatic meshing or solving. Required missing/incompatible inputs block the relevant operation; warnings are distinguished from errors.

Scenario setup, Simulation history and Results are distinct. Results always identify the source simulation. Simulation names are descriptive and editable; status/time are separate. Completed means execution finished, not validated accuracy. Create variation appears in a selected simulation's details and context menu, asks for a name, and creates a separate editable configuration in the same document without overwriting existing configurations or evidence. It is not solver restart.

### Native document

Use .flc with a content signature: the extension is also used by an unrelated legacy animation format. Validate contents rather than relying on the extension, and make file associations opt-in.

A completed save is self-contained: setup, source geometry, scenario configuration, mesh, retained simulation outputs, logs, diagnostics, and saved analysis/view settings. Diagnostic executable tools belong to the application, not embedded executable code. Opening never automatically executes code or solvers. External working files during computation are permissible, but must not become missing dependencies of a completed save.

Retain multiple simulations with exact configuration and mesh provenance. Later edits do not relabel old results. Save during computation preserves consistent completed output and explicitly marks incomplete/interrupted state; it does not promise restart capability. Explicit Save/Save As coexists with crash-recovery autosaves and unsaved-change prompts.

Include all retained results by default. Show storage size and require explicit deletion; never silently discard time steps or reduce precision. Prioritize lossless compression, deduplication/shared identical assets, and incremental writes. Storage backend is not selected: benchmark suitable maintained formats/libraries rather than assuming ZIP. A self-contained document can still be large.

Inspection must work without OpenFOAM/converter installation. Tools & Installation provides detected versions, compatibility checks, official installers/package-manager guidance and rechecks. Any installation needs explicit consent; never silently elevate privileges. Exact platform/package commands require verified research.

Examples are worked learning scenarios, possibly including results, with prerequisites and evidence status. Templates contain reusable setup without results, optionally geometry. Both instantiate editable copies, never overwrite bundled originals or an active setup. Users can Save setup as template. Geometry replacement retains reusable settings but invalidates affected domain/boundary/mesh assignments for review; never silently maps unrelated faces.

Start simulation shows the chosen scenario, materials, mesh, solver settings, warnings and storage estimate when supportable. Unknown estimates are labeled unknown. Experts can collapse detail but essential checks remain.

## Implementation boundaries

Document persistence must precede simulation history and variations. Compare maintained storage libraries using representative meshes and transient fields, measuring compressed size, peak memory, incremental writes, read latency and crash recovery.

Tests must cover lossless round trips, relocation without original paths or installed tools, interrupted writes, schema migration, malformed archives, path traversal and resource limits. History tests must establish variation isolation, shared-asset integrity and correct source labels after setup edits.
