# Workspace redesign: status

Tracks the design of the workspace redesign (design study tree, ribbon, scenarios). Terms are defined in [CONTEXT.md](../CONTEXT.md); the larger decisions are recorded in [docs/adr](adr). Nothing here is implemented yet unless stated.

Last updated: 2026-12-09.

## Decided

| Area | Where it is recorded |
|---|---|
| Layout: design study tree, ribbon (Setup and Results tabs), output bar; no stage list or task pane | CONTEXT.md (Design study tree, Ribbon, Output bar); ADR 0004. Implemented (#146): the tree with Next step marks and the Ribbon replace the Stage list; each branch still opens its old panel in the task pane, except Geometry, whose actions are in its right-click menu, the Ribbon and short dialogs (#147), and the output bar is not built yet |
| Study model: design study, designs, scenarios, study folder, one case folder per scenario, clone scenario | CONTEXT.md (Design study, Design, Scenario, Study folder, Case folder); ADR 0006 |
| Geometry: import geometry; geometry tools (void fill, external volume); void fill makes a real solid with the SolidCraft modelling core | CONTEXT.md (Import geometry, Geometry tools, Void fill, External volume); ADR 0005 |
| Materials: material library (Default, My Materials, Local copy), material properties, environment (101 325 Pa, 20 °C) | CONTEXT.md (Material library, Material property, Environment, Body material); ADR 0009. Implemented: Edit material, Local copies and the Environment (#149); the Material Editor and My Materials (#114) |
| Default fluids (36) and solids (42), each value with its source | [materials/default-fluids.md](materials/default-fluids.md), [materials/default-solids.md](materials/default-solids.md) |
| Initial conditions | CONTEXT.md (Initial condition). Implemented (#151): defaults, the Initial condition… dialog (one condition for every fluid body), written as the case's internal fields |
| Boundary conditions: five first-version types, automatic walls, fully developed means the mean, block on inflow without pressure, closed-box and velocity-and-pressure warnings, display | CONTEXT.md (Boundary condition); ADR 0010 |
| Mesh: mesh sizing, Autosize, Mesh Sizes dialog and its defaults, size adjustment, wall layers | CONTEXT.md (Mesh sizing, Autosize, Mesh Sizes dialog, Size adjustment, Wall layers); ADR 0012 |
| Solve: Solve dialog (Physics and Control), steady or transient, k-omega SST, inlet turbulence | CONTEXT.md (Solve dialog, Steady state / Transient, Inlet turbulence); ADR 0011, ADR 0013 |
| Results: planes, global result, summary, results probing, convergence plot | CONTEXT.md (Plane, Global result, Summary, Results probing, Output bar) |
| Output bar: Messages and Convergence plot contents | CONTEXT.md (Output bar) |
| Recovery snapshots: old ones deleted at start after 30 days, set or turned off in Preferences → General | CONTEXT.md (Recovery snapshot); [ADR 0029](adr/0029-old-recovery-snapshots-are-deleted-after-a-number-of-days.md). Implemented (#261) |
| Log: every command and its output, one log per open study, written in the Case folder | CONTEXT.md (Log); [ADR 0028](adr/0028-one-log-per-open-study-written-in-the-case-folder-as-it-grows.md). Implemented (#251) |
| Templates: built-in Internal flow and External flow, as data files in the saved setup form; boundary conditions held by name, on no faces, until put on faces; Box baseline replaced | CONTEXT.md (Template); [ADR 0023](adr/0023-built-in-templates-hold-settings-and-named-conditions-without-faces.md). Implemented (#121) |
| New case: optional model, name and location | CONTEXT.md (New case, Study folder); ADR 0006. Implemented (#144): one Design and Scenario, the Study folder and `Design 1/Scenario 1/` Case folder, paths relative to the document |
| Solve meshes when needed; Solve and Generate mesh autosize when no sizes are set | CONTEXT.md (Solve, Autosize, Mesh Sizes dialog) |
| Tree: inline settings, Geometry under Design, Note | CONTEXT.md (Design study tree); ADR 0004 |
| Setup changes are named, undoable commands; assistant direction | ADR 0015; CONTEXT.md, "Later features" |
| Undo: interaction with saves, recovery and simulation history (#67) | ADR 0015 (Consequences): Save keeps the history; Open, recovery, New, Close and switching scenario from Simulation history clear it. Implemented (#145) |
| Gravity through the pressure, off by default | CONTEXT.md (Gravity, Solve dialog); ADR 0017 |
| Check for updates: signed manifest only, What's new from it, AppImage replaced in place with a restart offer, AUR installs pointed to pacman; the background check only notifies | CONTEXT.md (Check for updates, Update check); ADR 0021 |
| First release: Linux install (user-level AppImage on Ubuntu, AUR on Arch) and ML-DSA-87 update signatures | ADR 0019 |
| Release testing: install from scratch and solve the pipe example on Arch and the newest Ubuntu LTS | ADR 0020 |
| Release steps: CI builds and tests, the owner signs offline and publishes, the download check runs after publishing, and a broken release is fixed forward | ADR 0022 |
| Case folders whose path has a space, tab or quote run in place: the case's `system/configDict` lets OpenFOAM accept the path; folder names keep their spaces | CONTEXT.md (Case folder); [ADR 0024](adr/0024-cases-with-spaces-in-their-path-run-in-place.md). Implemented (#122) |
| Boundary condition rules: direction, Static or Total pressure, per-body checks, external box size and faces | CONTEXT.md (Boundary condition, External volume); ADR 0010 |
| Inlet turbulence: intensity definition, external viscosity ratio; near-wall treatment and y+ warning | CONTEXT.md (Inlet turbulence, Output bar); ADR 0011, ADR 0013 |
| Wall layers: whole-stack layer factor, one gradation (Auto 1.2) | CONTEXT.md (Wall layers); ADR 0012 |
| Materials outside their data range: clamp and warn; several fluid bodies of one fluid | CONTEXT.md (Environment, Body material); ADR 0009 |
| STL unit asked at import, with the resulting size shown | CONTEXT.md (Import geometry) |
| Units: unit systems, default units, SI storage; default unit of every quantity; the study's unit system chosen in Preferences → Units, display only, with resizing in Model unit… | CONTEXT.md (Unit system, Default units); [units.md](units.md); ADR 0007, ADR 0016, [ADR 0027](adr/0027-the-study-unit-system-is-chosen-in-preferences-and-only-changes-the-display.md). Implemented (#172) |
| Ease of use: next step guidance in the tree and Solve, sensible defaults, info buttons with plain-English text, an in-app user glossary, no separate beginner mode (an optional quick start wizard at study creation is a later feature); keyboard and screen readers through standard behaviour | CONTEXT.md (Next step, Quick start, Info button, User glossary); [setup-design-decisions.md](setup-design-decisions.md); ADR 0014 |
| Document requirements updated to the redesign | [setup-design-decisions.md](setup-design-decisions.md) |
| Save As (copies the whole study, original untouched, relative paths) and share files (five contents levels, Support by default); example packs are share files; clone scenario can include mesh and results | CONTEXT.md (Save As, Share file, Scenario, Example pack); ADR 0008 |
| Later features (agreed, not in the first version) | CONTEXT.md, "Later features" |

## Open

| Item | State |
|---|---|
| Storage format of case data and share files (ADR 0008) | To choose by benchmark |
| Quick start (later feature): how it handles a model with no fluid body (offer **Void fill**), and the questions for flow around something | To decide when Quick start is built |
| Writing the user glossary text | To do: one plain-English entry per term and field |

## Superseded

- ADR 0002's named boundary regions: replaced by boundary conditions; its deferred automatic fluid region is now void fill (ADR 0005).
- Case directory: replaced by study folder and case folders.
- Scenario settings dialog: replaced by the Solve dialog.
- Slice: renamed Plane.
