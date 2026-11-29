# Setup and document design decisions

Design requirements for future document and simulation-history support. These are not implemented capabilities; see [current workspace behavior](gui.md). Updated 2026-11-25 for the workspace redesign (design study tree, scenarios, study folder); terms are defined in [CONTEXT.md](../CONTEXT.md) and progress is tracked in [design-status.md](design-status.md).

## Product contract

The native Fluidcraft workspace is the primary application frontend, not an optional
interface. The CLI is a companion for automation, scripting and headless use of the
same engine. Cargo `gui` feature gating is a build detail; this positioning does not
change build defaults or turn incomplete design requirements into delivered features.

Accessible first, without a capability-reduced beginner mode. "Accessible" means first of all easy to use for beginners and non-engineers, who are most users: plain words, sensible defaults, few steps and clear next actions. Keyboard and screen-reader users must also be able to do everything, through standard platform behaviour, but this must never make the everyday interface more complicated. Advanced controls expose the same underlying engineering setup. Use actual pinned SolidCraft home/UI components, adapted to CFD rather than cloning CAD semantics. Home navigation and camera Fit are separate.

Home has predictable New from template, New case and Open actions, Recent documents, and a prominent visual Examples gallery. Templates are the primary start. New case asks for an optional model, a name and a location. Native file/folder pickers sit beside path entry. The **Study folder** is created once from that name and location, after the engineering choice (template or new case), and never asked for per step; each Scenario's **Case folder** inside it is created automatically.

Setup happens in the **Design study tree** and the **Ribbon** (ADR 0004), in any order, and preserves input. Where a document carries geometry, its preview and overall dimensions precede acceptance; conversion success is not mesh suitability. Each tree branch states in one line what blocks it, or that it is ready, with an actionable explanation. Advanced settings remain accessible. Nothing is meshed or solved without being asked; pressing Solve also autosizes and meshes when needed, and Generate mesh also autosizes when no sizes are set. Every setup change is a named, undoable command (ADR 0015). Required missing/incompatible inputs block the relevant operation; warnings are distinguished from errors.

Scenario setup, Simulation history and Results are distinct. Results always identify the source simulation. Simulation names are descriptive and editable; status/time are separate. Completed means execution finished, not validated accuracy. Variations are **Scenarios**: Clone scenario… asks for a name and what to copy, and creates a separate editable Scenario in the same **Design study** without overwriting existing Scenarios or results. It is not a solver restart; continuing a run is Continue from, in the **Solve dialog**.

### Native document

Use .flc with a content signature: the extension is also used by an unrelated legacy animation format. Validate contents rather than relying on the extension, and make file associations opt-in.

A completed save is the `.flc` document plus its **Study folder**, which together hold setup, source geometry, Scenarios, meshes, retained simulation outputs, logs, diagnostics, and saved analysis/view settings. Paths inside the study are relative to the document, so the study can be moved or renamed as a whole. The single self-contained file, for sending to someone, is the **Share file**; **Save As** copies the whole study. Diagnostic executable tools belong to the application, not embedded executable code. Opening never automatically executes code or solvers. External working files during computation are permissible, but must not become missing dependencies of a completed save.

Retain multiple simulations with exact configuration and mesh provenance. Later edits do not relabel old results. Save during computation preserves consistent completed output and explicitly marks incomplete/interrupted state; it does not promise restart capability. Explicit Save/Save As coexists with crash-recovery autosaves and unsaved-change prompts.

Include all retained results by default. Show storage size and require explicit deletion; never silently discard time steps or reduce precision. Prioritize lossless compression, deduplication/shared identical assets, and incremental writes. The storage format of case data and of the **Share file** is not selected: benchmark suitable maintained formats/libraries rather than assuming ZIP. A study and a share file at the Everything level can still be large.

Inspection must work without OpenFOAM/converter installation. Tools & Installation provides detected versions, compatibility checks, official installers/package-manager guidance and rechecks. Any installation needs explicit consent; never silently elevate privileges. Exact platform/package commands require verified research.

Examples are worked learning scenarios, possibly including results, with prerequisites and evidence status. Templates contain reusable setup without geometry or results. Both instantiate editable copies, never overwrite bundled originals or an active setup. An **Example pack** is a **Share file**. Users can Save setup as template. Geometry replacement retains reusable settings but invalidates affected domain/boundary/mesh assignments for review; never silently maps unrelated faces.

The **Solve dialog** shows the active Scenario, materials, mesh, solver settings, warnings and storage estimate when supportable. Unknown estimates are labeled unknown. Experts can collapse detail but essential checks remain.

## Implementation boundaries

Document persistence must precede simulation history and variations. Compare maintained storage libraries using representative meshes and transient fields, measuring compressed size, peak memory, incremental writes, read latency and crash recovery.

Tests must cover lossless round trips, relocation without original paths or installed tools, Save As leaving the original study untouched, share-file round trips at each contents level, interrupted writes, schema migration, malformed archives, path traversal and resource limits. History tests must establish variation isolation, shared-asset integrity and correct source labels after setup edits.
