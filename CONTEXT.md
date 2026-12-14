# Fluidcraft

Fluidcraft is a desktop app for setting up, running and inspecting CFD cases.

## Language

**Quick start**:
A later feature, not in the first version: an optional short wizard offered when a **New case** starts, beside the plain New case. It asks a few plain questions (the fluid; flow through something or around something; import the model; click the inlets and outlets; how fast the flow goes in) and then builds the normal **Design study tree** with everything filled in, after which **Next step** guidance takes over. It is one-way: it never reopens for an existing study, and everything it sets is edited in the normal tree afterwards. There is no separate beginner mode.
_Avoid_: setup wizard (as an ongoing mode), beginner mode, simple mode

**Info button**:
A small circled "i" next to a field, setting or tree item. Pointing at it or clicking it shows a one-line plain-English explanation (for example, "Wall layers: thin cells along walls so the flow near them is accurate") and a link to the matching **User glossary** entry. The same text is the control's accessible description, so screen readers read it without an extra Tab stop.
_Avoid_: tooltip (for this), help icon, question mark

**User glossary**:
The in-app, plain-English explanation of every term and field a user meets (what it is, what it does, when to change it), opened from Help → Glossary and from any **Info button**. It is written for beginners and non-engineers and is searchable. It is separate from this file, which is the project's domain glossary for contributors.
_Avoid_: dictionary, manual (for this)

**Next step**:
The guidance that replaces the old stage order: each branch of the **Design study tree** shows a tick when done, or a short plain-language line saying what it needs ("Materials: choose a material for Body 2"), and the first unfinished branch is marked Next. When Solve is not ready, it lists the missing steps as links that open the right dialog, instead of being greyed out. A missing mesh is not a missing step: Solve makes it (see **Solve**).
_Avoid_: guided mode, beginner mode

**Menu bar**:
The top-of-window row of standard desktop menus (File, Edit, View, Help, …) that holds the app's commands.
_Avoid_: Workspace commands, file window

**File menu**:
The **Menu bar** menu for document lifecycle: New, New from template…, Open, Open Recent, Save, Save As, Save setup as template…, Recover…, Close, Quit.
_Avoid_: File screen, Backstage

**Edit menu**:
The **Menu bar** menu for Undo and Redo of setup changes, Cut, Copy and Paste in text fields, and Preferences. Undo and Redo are named after the **Setup command** they act on ("Undo Edit material") and are disabled when there is nothing to undo or redo.

**Setup command**:
A named, undoable change to a **Scenario**'s setup (docs/adr/0015), such as Edit material or Edit solve settings; the **Ribbon**, the **Design study tree** and dialogs all make changes through them. The history survives Save and is cleared by Open, recovery, New, Close and switching **Scenario** from Simulation history (**Case menu**). Solving, meshing and saving are actions, not commands; deleting results, when it exists, is a named command that asks for confirmation and cannot be undone.
_Avoid_: action (for an undoable change)

**Case menu**:
The **Menu bar** menu for case-wide commands: Resume current setup, Check OpenFOAM tools, Load generated surface, Cancel operation, Simulation history and Use current case results. It holds no setup steps: the keyboard route into setup is the **Design study tree** (it takes focus and is walked with the arrow keys) and the **Ribbon**'s key shortcuts.
_Avoid_: Workspace commands, Simulation menu

**Design study tree**:
The tree on the left that is the model of the study (docs/adr/0004): a Note for the whole study, then Design → Geometry (shared by all the Design's Scenarios; its **Geometry pieces** are listed under it) and Scenario → Materials (each material lists the parts assigned to it), Boundary conditions (each condition lists its surfaces), Initial conditions, Mesh, Solve, Results (planes and other result items). Work happens by selecting in the 3D view or the tree, right-clicking and choosing an action that opens a short edit dialog. Branches show their main settings inline (for example the unit system beside Geometry, "Mesh (automatic)", "Turbulence: turbulent") and their completion or what they need. There is no permanent task pane. Study-wide physics and run control live in the Solve dialog.
_Avoid_: Stage list, task pane, stages (as screens)

**Body material**:
Every imported body gets a material (right-click → Edit material…, from the **Material library**). The material decides what the body is: a **fluid** material makes it a fluid region (meshed and solved), a **solid** material makes it a solid. Solids are drawn and listed under Materials but are not yet part of the calculation; their surfaces bound the fluid. Heat conduction in solids comes later and reuses the same assignments. Every body starts Unassigned, and Solve is blocked until each body has a material or is suppressed ("Materials: assign a material to Body 2"). A suppressed body is left out of the mesh and the simulation. A Scenario may have several separate fluid bodies, solved together; in the first version they all use the same fluid (bodies of different fluids come later), and fluid bodies may not touch. Each fluid body is checked on its own before Solve (see **Boundary condition**). Whole assemblies are imported, not just the fluid. An empty cavity is filled with fluid using **Void fill**.
_Avoid_: Fluid region as the only body; importing only the fluid

**Material library**:
Where materials come from. **Default** is built into Fluidcraft and read-only: a broad set of commonly studied fluids (listed, with the ones still missing a source, in docs/materials/default-fluids.md) and common engineering solids (listed, with the ones still missing a source, in docs/materials/default-solids.md). **My Materials** is the user's own library. Each **Design study** also keeps a **Local** copy of every material it uses, so a study opens the same even if a library changes. Assigning a material uses a dialog with Material DB Name, Type (Fluid or Solid) and Name, and Apply, opened from right-click → Edit material… on the selected bodies. New materials are made in the Material Editor by copying one and editing it. Every Default material records the publication behind each of its values; Edit material's **Source** button shows them.
_Avoid_: fluid list, fluid picker

**Material property**:
One value of a material (density, viscosity, and later conductivity and specific heat), given as Constant or Piecewise linear in temperature.
_Avoid_: fluid data

**Environment**:
The reference pressure and temperature of a **Scenario** at which material properties are worked out and then held fixed. It is set from the Materials branch (Edit scenario environment…), not the **Solve dialog**. Defaults: 101 325 Pa and 20 °C. When the Environment is outside the range a material's data covers, the nearest end of the data is used and Solve shows a warning naming the material and its range; Solve is not blocked. Gage pressures are relative to the Environment pressure.
_Avoid_: operating conditions

**Initial condition**:
The starting value of a quantity (velocity, pressure, later temperature) on a body or surface, before the solver runs. Defaults to fluid at rest and 0 Pa, so most studies never change it; set per body or surface from right-click → Initial condition…. Continuing a run from earlier results is not an initial condition: it is Continue from, in the Solve dialog.

**Mesh sizing**:
How the mesh size is defined, set on the Mesh branch of the **Design study tree** and in the **Mesh Sizes dialog**. Its type is **Automatic** (the default) or **Manual**. Sizes are in the model's units. An approximate cell count is shown as sizes change.
_Avoid_: mesh presets, Low/Medium/High, coarse/medium/fine, background cell size

**Autosize**:
The action that assigns a mesh size to every body and surface from the geometry (curvature, size variation, nearness of other geometry). Started from the **Ribbon** (Setup › Mesh › Autosize), from right-click on Mesh in the **Design study tree** → Edit… → Automatic size, or from the **Mesh Sizes dialog**. It is a button, not a state: nothing is sized until it is run. **Solve** and Generate mesh run it when no sizes are set. In **External flow** it sizes the External volume's cells from the model, with a refinement region near the model when they would be too coarse, as Fit to model does but without moving the box (#220).

**Mesh Sizes dialog**:
The short edit dialog for **Mesh sizing**, opened from the Mesh branch (right-click → Edit…) or the **Ribbon**. It holds: Automatic or Manual; Autosize; a **Size adjustment** slider from Fine to Coarse for the selected bodies or surfaces (0.2 to 5, default 1; values outside the range can be typed), with Apply changes, Cancel, Spread changes and Use uniform; Suppress, Resume and Resume all for leaving bodies out of the mesh; the global Resolution factor (0.1 to 3, default 1; finer only where the geometry curves); Automatic refinement (Surface refinement and Gap refinement, both off by default, and Refine); and **Wall layers**. Defaults: minimum and maximum mesh size automatic (from the geometry), Resolution factor 1.0, Surface growth rate 1.2, Fluid gap elements 1.0, Thin solid elements 0.2, surface proximity on. Right-click on the Mesh branch also offers Remove all (removes every mesh size; Internal flow only) and Generate mesh (which runs **Autosize** first when no sizes are set). In Manual sizing, each body or surface is given a size directly; where sizes meet, the smallest wins.

**Size adjustment**:
A factor on the automatic size of the selected bodies or surfaces: below 1 is finer, above 1 is coarser. Apply changes records it; Cancel returns the slider to 1; **Spread changes** blends the adjusted sizes into their neighbours and resets the slider to 1 (it also runs on its own before a solve or save); **Use uniform** makes the selection one size, its smallest. Because the mesh is refined in halving steps, a factor is rounded to the nearest step.

**Wall layers**:
Thin cell layers added along every surface where fluid meets a wall or a solid. On by default. Settings: Number of layers (default 3, from 1 to 20), Layer factor (the height of the whole stack of layers as a fraction of the local cell size; default 0.45, from 0.01 to 1.2), Layer gradation (the growth rate from one layer to the next, from 1.0 to 2.0; Auto by default, which uses 1.2; this is the only layer growth setting), and Enable wall layer blending (off by default; a gradual change from the layers to the cells beyond).
_Avoid_: boundary layers checkbox, prism layers, inflation layers, mesh enhancement

**Refinement region**:
A shape in the fluid of **External flow** (a box, later also a cylinder or a sphere) meshed with smaller cells than the rest, so the mesh is finer only where it is needed, such as around a part and its wake. It only refines, never coarsens: its size is below the surrounding size and is rounded to the nearest halving step of it. Where regions overlap, the finer one wins. Placed and sized in the study's units, stored in SI (#129). The app's Mesh branch gets them later (#132); until then boxes are given on the command line (`fluidcraft new --domain`), and Fit to model adds one near the model when the cell cap makes the cells coarser than half the model's smallest extent, listed in the **External volume**'s settings (#192).
_Avoid_: refinement zone, refinement box, body of influence

**Solve**:
The action that runs the active **Scenario**. It generates the mesh first when there is none or it is out of date, and runs **Autosize** before that when no mesh sizes are set. Pressing Solve is the user's request for all of it; nothing is meshed or solved without being asked.

**Solve dialog**:
The dialog that opens from Solve… on the **Ribbon** or right-click → Solve… in the **Design study tree**, from the **View toolbar**'s Solve and from F8: every request for a solve opens it, and only its own Solve starts the run. It holds the study-wide physics and run control in two tabs. **Physics**: flow on, laminar or turbulent (k-omega SST), steady or transient, gravity (off by default; on or off, with a direction, default −Z, and 9.80665 m/s²; see **Gravity**); heat transfer and compressibility are shown greyed out as coming later. Choosing laminar or turbulent shows the estimated Reynolds number as a hint. **Control**: steady or transient settings (iterations, or end time and time step), save interval, Continue from (an earlier saved result of this study), and a Loose ↔ Tight convergence slider. Internal or external flow is not a setting here: the geometry decides it. Automatic mesh refinement over several runs (Adaptation) comes later.
_Avoid_: Scenario settings, Physics stage, run settings

**Gravity**:
The weight of the fluid, switched on in the **Solve dialog** (off by default) with a direction. With one density it changes pressure, not flow, except where openings are at different heights: Fluidcraft solves the flow with the height effect taken out of the pressure, converts each opening's pressure for its height, and adds the height effect back to the pressure shown in results. Each Pressure condition says what is outside the opening: the same fluid (the pressure changes with height, as for a window or a pipe that continues) or a different one (one pressure over the surface, as for water leaving into air). Solve warns when liquid openings into air are at different heights, because the free surface between them is not modelled.
_Avoid_: buoyancy (that needs heat transfer)

**Inlet turbulence**:
The turbulence carried into the model through inflow boundaries, set once per **Scenario** in the **Solve dialog** (Physics, advanced) and applied to every inflow automatically: turbulence intensity (default 5 %, defined as k = ½ (I·|U|)²) and, for **Internal flow**, a length scale (Automatic: 0.07 × the inlet's hydraulic diameter, 4·area/perimeter; or a fixed value), giving ω = √k / (0.09^0.25 · length scale). For **External flow** the box's size says nothing about the flow, so ω comes instead from a turbulent-to-laminar viscosity ratio (default 100): ω = k / (ratio · ν). There is no lower limit on k or ω inside the model. Boundary conditions have no turbulence fields. It matters for short domains, jets and external flow; it barely affects long pipe or duct flows.
_Avoid_: turbulent inlet, inlet k/omega (as user settings)

**Advection**:
How the solver carries the flow from cell to cell. **Second order** keeps vortices and shear layers sharp and is the default for every study; **First order** smears them but rarely diverges, so it is the fallback for a run that will not converge (docs/adr/0026). Set on the **Solve dialog**'s Control tab, under Solution control (#183), or with `fluidcraft new --solve-settings`.
_Avoid_: convection scheme, discretisation (in the app), accuracy (for this)

**Steady state** / **Transient**:
The two solution modes chosen in the **Solve dialog**. A steady-state study iterates until the flow stops changing (converges); a transient study advances through time with an end time and time step, for flow that changes over time.
_Avoid_: "transient that stops when settled" (as a way to get a steady answer)

**Boundary condition**:
A condition applied directly to selected surfaces: select faces in 3D, right-click → Boundary condition…, then set Type, Units, Time, the type's options and the value, and click Apply; it can be named. Types: **Velocity** (normal to the surface; Constant or Fully developed), **Volume flow rate** (Constant or Fully developed), **Mass flow rate**, **Pressure** (Gage or Absolute; Static or Total; starts at 0 Gage, Static) and **Slip/Symmetry** (no value). Fully developed is offered only on flat surfaces. Time is Steady State until transient conditions exist. Each condition is listed in the **Design study tree** with its surfaces under it, and drawn in 3D as a coloured stripe per condition type, with a legend. Velocity and flow-rate values are positive into the fluid, with a Reverse option to make flow leave. A Fully developed value is the mean over the surface. A Static pressure is the pressure on the surface whichever way the flow crosses it; a Total pressure is the pressure of still fluid outside the surface, for openings to still surroundings. A surface with no flow condition is a no-slip wall (insulated), except the outer faces of an **External volume**, which start as Slip/Symmetry and are listed; walls are not listed in the tree. Turbulence is not set per inlet: inlet turbulence is written automatically from the **Inlet turbulence** setting in the **Solve dialog**. The condition's name is the OpenFOAM region (patch) name, so separate region naming is gone. The first offer suggests a velocity inlet on one open cap and pressure 0 on the other. Solve is blocked when a fluid body has an inflow but no Pressure condition ("Boundary conditions: Body 1 has flow coming in but no pressure condition. Add one where the flow leaves."). With an **External volume**, Solve is blocked until its outer faces have an inlet and a pressure outlet. Solve is also blocked when one surface has both a velocity or flow-rate condition and a pressure condition. Otherwise it warns, without blocking, when a fluid body has no flow conditions at all (a closed box), and, after solving, when much of the flow re-enters through a pressure surface (move that surface further from the model).
_Avoid_: Region naming as a separate step, Boundary region (as a user task)

**Ribbon**:
The tool strip under the **Menu bar**, with two tabs. **Setup** has Geometry (with Import geometry and External volume beside it), Materials, Boundary Conditions, Initial Conditions, Mesh and Solve. **Results** has Global, Planes, Iso Surfaces, Traces, Parts and Summary; tools not built yet are shown greyed out. Each button opens the same dialog as the matching right-click in the **Design study tree**. The tab switches to Results on its own once results exist. A tab for comparing Scenarios side by side comes later.
_Avoid_: Stage tabs (navigation), toolbar

**View toolbar**:
The row of tools directly above the 3D view: **Solve** on the left (and on Results the Plane tool), and on Results the Animation controls at the right end, led by Animate (a labelled button like Solve). It is not the **Ribbon**, which is the tab strip under the **Menu bar**.
_Avoid_: ribbon (for this row)

**3D mouse**:
A six-axis input device (a 3Dconnexion SpaceMouse and other spacenavd-compatible devices) that drives the 3D view as a third input path beside the pointer and the keyboard: the model follows its cap — push/pull moves it away or closer, sliding, lifting and pressing pan, a twist turns it, tilting tips or rolls it (#210, #258). Fluidcraft reads it through spacenavd's socket — the daemon owns the device and applies its own configuration — while spacenavd is running; no library is loaded or bundled (#226). A calibrated device's samples pass its per-axis dead zones, rest positions and settle filter before the mapping, and its calibration is saved per device and survives restarts (#227). Preferences → 3D mouse turns it off and sets its sensitivity. It moves the view only while Fluidcraft's window is active (#259). One of its buttons can act as a modifier (#229): while held, pan and orbit swap, or the view fits on press, as the preferences say. Linux only; Windows and macOS get their own support later.
_Avoid_: gamepad, joystick (for this)

**Output bar**:
The panel along the bottom with a **Messages** tab, a **Log** tab and a **Convergence plot** tab. **Messages** shows plain-English progress in order ("Making the surface mesh…", "Mesh ready: 64,176 nodes, 280,328 cells"), a summary before solving (fluid and solid cells, inlets and outlets, models in use), and why the solve stopped (converged, reached the limit, stopped by the user, or failed), counting any warnings ("Finished with 1 warning"). Warnings and errors have an icon and link to the tree item that fixes them. Show details shows the end of the tools' output; the **Log** has all of it. It has Copy and Clear. **Convergence plot** updates live during a solve and has Plot and Table tabs, a quantity list (All by default; only quantities being solved, in plain words), a value type (average by default, minimum, maximum, residual), Start and End iteration, Log scale (for a single quantity only) and Save (CSV). A run is called converged only when the residuals and flows agree as well as the plotted values; when nothing is moving, Fluidcraft warns instead. After a turbulent solve, Messages warns when the first cell off a wall falls between y+ 3 and 12, where wall treatment is least accurate, and suggests a finer or coarser wall mesh. After a mesh, Messages warns for each wall patch whose wall layers miss the coverage or thickness aims of the mesh acceptance measures (docs/verification.md), naming the measure and the value against its aim; the warning links to Wall layers in the Mesh dialog, and Solve stays available.
_Avoid_: Status line (for logs)

**Log**:
The **Output bar** tab that holds everything Fluidcraft does while a **Design study** is open, in full, each line with its time and its source (the app, or the tool's name): every command it runs with its arguments, folder, ranks, output, exit status and duration, the files it writes and deletes, the case lock, setup changes, and the messages, statuses and errors. **Messages** stays short and plain; the Log is for finding out what went wrong, or for a bug report. It is also written to `fluidcraft.log` in the **Case folder** as it grows, from the first time the case is worked on; the session before is kept as `fluidcraft-previous.log`. It has Copy, Clear (the view only), Follow (stay at the newest line) and Export… (the whole Log as a `.log` file). See docs/adr/0028.
_Avoid_: Console (that answers typed commands), Show details (for the whole output)

**Template**:
A reusable starting setup for a **New case** (it fills the first **Scenario**), without geometry or results. Two are built in, **Internal flow** (water in the model's body, laminar, the pipe example's mesh sizes, and an `inlet` Velocity 0.1 m/s and an `outlet` Pressure 0) and **External flow** (air in the flow box, a Default solid in the part, laminar, the flow box fitted around the first model, with its inlet and outlet); File → New from template… and the start page offer them first, each with a one-line description (docs/adr/0023). A template holds what does not need the model: the flow type, materials by body, the Environment, the momentum model, mesh sizes and boundary-condition values. Its boundary conditions are named and on no faces: a face or region of the same name takes one when the model is imported (a pipe's open ends are guessed as `inlet` and `outlet`); otherwise it waits, listed under Boundary conditions as "Not on any faces yet", offered first by the Boundary condition dialog for the selected faces, and Solve lists it until it is put on faces or removed. Once faces take it, by the import or the dialog, it is a placed condition and never waits again unless that command is undone. Save setup as template… writes the current setup as a template file, which opens as an unsaved copy. Box baseline, the engine's default setup with External flow, was the only template before; the External flow template replaced it.
_Avoid_: Example case (see below)

**New case**:
A new **Design study** started from a **Template** or from the default setup ("New case"), with one **Design** holding one **Scenario**. The New case dialog asks for a model (optional, STEP or STL), a name and a location, and creates the **Study folder** from the name in that location (an existing folder with files is refused). It replaces the in-memory setup with the start's setup: the template's, or the default setup with the flow type chosen in the dialog. A model chosen here is imported as **Import geometry** does; without one, geometry is imported afterwards or comes with a saved document.
_Avoid_: STEP start (as a separate kind of start)

**Import geometry**:
The action that brings a STEP model or an STL surface into the current case: right-click Geometry in the **Design study tree** → Import geometry…, or Import geometry on the **Ribbon**'s Setup tab. It previews the geometry at once with its dimensions in the **Design study**'s **Unit system**; a STEP file that states its length unit sets the unit system of a new study, otherwise the Startup length units from **Default units** are used (mm unless changed). An STL has no unit: import asks for it, starting at the study's length unit, and shows the model's resulting size before it is accepted; a wrong unit is fixed later with Model unit… on Geometry, which can resize the setup's lengths with the model. An STL's named solids are kept as surface groups, offered as ready-made selections when a **Boundary condition** is assigned; a STEP model keeps its faces, so each can be selected; an unnamed STL is one surface. The **New case** dialog's optional model uses the same import.
_Avoid_: Open geometry

**Design study**:
The document (a `.flc` file) together with its **Study folder**: everything for one piece of work, holding one or more **Designs**. Open Recent reopens a recent one.
_Avoid_: case (for the whole document), project

**Save As**:
File → Save As copies the whole **Design study** (the document and its **Study folder**, with every **Case folder**, mesh and result) to a new name and location, then opens the copy; the original is left untouched. It is refused while a solve is running or queued. Paths inside a study are stored relative to the document, so a study can be moved or renamed as a whole.
_Avoid_: export, duplicate study

**Share file**:
One archive file holding a **Design study** for sending to someone, written by File → Save As → Save share file…. The **Designs** and **Scenarios** to include are ticked, and one contents level is chosen: Support (setup only; the default), Archive (setup, mesh and the last results), All results sets (setup and every saved result, no mesh), Last results set (setup and the last result, no mesh) or Everything (the whole study, including intermediate results). It is saved in the **Study folder** by default. Opening a share file unpacks it into a new folder, named after the file, next to it (adding a number if that name is taken), and opens the study inside.
_Avoid_: archive (alone), export, pack (except **Example pack**)

**Design**:
One geometry within a **Design study**, with any number of **Scenarios**. Cloning a Design is a later feature.
_Avoid_: model (for a Design), variant

**Scenario**:
One complete setup of a **Design** (materials, boundary conditions, initial conditions, mesh sizing, Solve dialog settings) together with its own mesh and results. Exactly one Scenario is active; the **Ribbon**, the **Solve dialog** and Results always act on it. Right-click → Clone scenario… makes a new one, with checkboxes for what to copy (materials, boundary conditions, initial conditions, mesh sizing, solve settings) and an "Include mesh and results" checkbox, off by default. Comparing Scenarios side by side is a later feature.
_Avoid_: variant, case, run

**Recovery snapshot**:
A copy of the open document with its unsaved changes, written every so often while there are any (Preferences → General, Recovery snapshot interval) to a folder of Fluidcraft's own, never to the study. File → Recover… opens one as a new unsaved document after a crash. A session keeps one per document. Snapshots last written more than 30 days ago are deleted when Fluidcraft starts; Preferences → General sets the days or turns that off (docs/adr/0029).
_Avoid_: Autosave (the document itself is never saved on its own), backup

**Study folder**:
The folder created once, from the study's name in the chosen location, when a **New case** starts; it holds the OpenFOAM work of the whole **Design study**, and is shown in the status bar at the bottom of the window ("Study folder: …"). It records the study's one document (inside it or beside it); Open Recent opens the study through that document, or as a fresh document when it has none yet.
_Avoid_: Case directory, destination, case path field

**Case folder**:
The OpenFOAM case folder of one **Scenario**, created and named automatically inside the **Study folder** (for example `Design 1/Scenario 2/`). The user never chooses it; renaming a Design or Scenario does not move it. Its path may have spaces: Fluidcraft lets OpenFOAM accept them (docs/adr/0024).
_Avoid_: Case directory

**Unit system**:
The set of units a **Design study** shows and accepts values in, named by its length unit: mm (the default), cm, metre, foot or inch. It is length only (#315): the temperature is a choice of its own, under **Default units** and This study. It is saved with the study and set in Preferences → Units, under This study (Change length units, a named command), and is the same for every **Design** in the study. Changing it keeps the model's size and converts the numbers shown and typed (1 m becomes 1000 mm); no physical value, case file or result changes (only the saved choice of system), so it can be changed after a **Scenario** has results, which stay valid. A model read at the wrong size is fixed with Model unit… on Geometry, which can also resize the setup's lengths with the model by the same factor. Each quantity starts in the unit listed for the system in docs/units.md (docs/adr/0016): velocity in m/s everywhere, lengths in the system's unit, Pa in the metric systems, rpm for rotational speed; the temperature rows follow the study's temperature unit. Fluidcraft stores and computes every value in SI; units only change what is shown and typed.
_Avoid_: model units, display units (for the study-wide choice)

**Default units**:
Per-user choices in Preferences → Units, under New studies and defaults: Startup length units (the **Unit system** of a new study, mm at first), Startup temperature units (the temperature a new study's values start in: °C, K or °F; with no choice it follows the length — foot and inch take °F, the metric systems °C, #315), Default Setup Units (the unit each input quantity starts in: velocity, pressure, temperature, mass and volume flow rate, rotational velocity, heat flux, total heat flux, film coefficient, voltage, current) and Scalar Results Default Units (the unit each result is shown in). Every quantity starts at "Default", meaning it follows the study's **Unit system**. Every value field also has its own unit selector, and a result's unit can be changed from its legend (right-click → Units), which also changes related quantities such as all velocity components.
_Avoid_: unit preferences

**Preferences**:
App-wide settings that persist across sessions and documents, opened from the **Edit menu**. Sections: Appearance, Accessibility, Graphics, Hardware, Versions, OpenFOAM, Files, Units. Per-case settings (such as material setup) are never Preferences. One exception is shown there, labelled as saved with the study: Units → This study holds the open study's **Unit system** (#172) and temperature (#315), study settings changed by named commands, not preferences.
_Avoid_: Settings (when meaning per-case setup)

**OpenFOAM version manager**:
The Versions section of **Preferences**. It lists installed OpenFOAM versions, sets the default, links to the OpenFOAM website, checks for a newer release and offers a button to download and install it. It tracks the **openfoam.org** distribution for now; newer releases install as "not yet verified" until the tests pass on them. Each case records the OpenFOAM distribution and version it actually ran with.

**OpenFOAM distribution**:
One of two independently developed lines of OpenFOAM with incompatible case formats: **openfoam.org** (OpenFOAM Foundation, numbered releases such as v14) and **openfoam.com** (dated releases such as v2412). Fluidcraft supports openfoam.org now and plans to add openfoam.com (docs/adr/0001).
_Avoid_: "OpenFOAM version" when the distribution is meant

**Plane**:
A named plane through the saved results (Plane 1, Plane 2, …): a normal (X, Y or Z) and an offset, or aligned to a picked surface; shown or hidden. It shows a result as colour and optionally as vectors, with an optional outline. Results can have any number; all visible planes are drawn. They are saved with the document.
_Avoid_: Slice, section, cut plane

**Animation**:
Playing the active **Scenario**'s saved times in time order on the visible **Planes**, with the chosen result and one colour range for every frame. Started with Animate, a labelled button like Solve that leads the Animation controls at the right end of the **View toolbar**, which opens a short dialog: a Resolution slider (High, Medium, Low) and an Advanced checkbox that shows the exact start time, end time and time step. High uses every saved time, Medium (the default) every 2nd and Low every 4th; a time step between saved times uses the nearest ones and says which. These presets only choose how many saved times are shown, so they are not the mesh presets docs/adr/0012 rejects. The dialog shows the number of frames and the memory they need; when that is more than a third of the computer's available memory it warns, with Cancel and Continue. Fluidcraft then reads the chosen saved times, and Export video…, Loop, Step back, Play (Pause while playing), Step forward and the frames-per-second slider (1 to 60, default 12, its value at its right) appear after Animate in the **View toolbar**, in that order; the slider is shown only while an Animation is Ready or playing. Loop cycles on each press: Loop (after the last frame, back to the first), Bounce (forward to the last frame, then backward to the first, and again), and off (stop on the last frame; Play starts again from the first). Pause holds the current frame; Step back and Step forward (buttons beside Play and Pause, or comma and period with the view focused; Space plays and pauses) move one saved time, pausing first if it is playing; while paused, **Planes** and the view still respond. Animate shows as pressed while Animation is active; pressing it again ends Animation, frees the frames and goes back to the time and result loaded before. Choosing another result or saved time also ends it, with a short note saying why. It stays live while it plays: showing, hiding or moving a **Plane**, or turning the view, takes effect at once and playback carries on, and every frame shows exactly the saved time it is labelled with; the view shows that time (for example t = 2.735 s).
_Avoid_: movie, playback, time stepping

**Global result**:
The result chosen to colour every surface of the model, picked on the Results tab of the **Ribbon**: the Global tool opens a tool strip docked directly under the Ribbon, with the whole-model result quantity and the saved time (a "Last" entry picks the latest, #326, #327). While the Global tool is open the saved results cannot be modified, and the status says so.
_Avoid_: surface colour, field selector

**Summary**:
The table produced after a solve: the minimum, maximum and average of each result; flow rate, bulk pressure and Reynolds number at each inlet and outlet; and the mass balance between them.
_Avoid_: report, statistics

**Results probing**:
Showing the value of the current result under the mouse, on a surface or a **Plane**.
_Avoid_: probe tool, point probe (a fixed probe point is a later feature)

**Home button**:
A house-icon button, always visible outside the menus, that returns to the start page. It has the accessible name and tooltip "Home".

**Back link**:
A page-local link back to the parent page, shown only on sub-pages (New, Templates). There is no global Back button or browser-style screen history. Setup is reached through the **Design study tree** and the **Ribbon**, and dialogs use Cancel or Close.
_Avoid_: Back button (global)

**Example case**:
A complete, finished case that ships with Fluidcraft to show the whole workflow: geometry, **Fluid region**, mesh, boundary conditions, solve and results. Unlike a **Template**, it includes geometry and results. The first is pipe flow: fluid enters one end of a bent pipe and leaves the other. Its base run is laminar water at 20 °C entering the bottom end at 0.1 m/s (Re ≈ 1000). It has one **Design** with three **Scenarios**: the base run, then transitional (about 0.25 m/s) and turbulent (1.0 m/s with k-omega SST) flow rates that raise the inlet velocity to show the change from laminar to turbulent flow. The base mesh uses cells about 0.5 mm across with 3 wall layers (roughly 170,000 cells). Only the base Scenario's solved results are included in the **Example pack**, so it opens straight to Results once downloaded. The other two Scenarios ship set up but unsolved, and the user solves them and compares.

**Geometry tools**:
The dialog for preparing imported geometry before any setup, opened from right-click Geometry → Geometry tools…. Its tabs, in the order they are used: Edge merge, Small object, **Void fill**, **External volume**. Each tab can undo its last two steps. The first version has Void fill and External volume; Edge merge and Small object come later.
_Avoid_: geometry cleanup, repair

**Void fill**:
The **Geometry tools** step that makes a **Fluid region** from the walls around a cavity: select the edges around each opening and Build surface to cap it with a flat face, then Fill void. The result is a new solid body named "Volume", real geometry like an imported body: it is shown, measured and exported, its faces can be picked, and it takes a material and boundary conditions. The walls are not changed. A fill must not overlap another body, and is not possible after an **External volume** exists.
_Avoid_: auto fluid region, cavity extraction

**External volume**:
The box made around the model by **Geometry tools** for **External flow**: at least 5 % larger than the model in every direction and not touching it, sized with grab handles or by typing the upstream, downstream and side clearances or the exact dimensions. It starts 5 H upstream, above and to each side and 15 H downstream, where H is the part's height, and Solve warns when it is smaller. Its outer faces start as Slip/Symmetry, never as walls. One per **Design**. It becomes a part named "Volume" that takes a material and boundary conditions. Its six faces (x-min, x-max, y-min, y-max, z-min, z-max) are listed under Boundary conditions and each takes a **Boundary condition**, a no-slip wall too, so any face can be the inlet or the outlet; a new study starts with a Velocity inlet on x-min and a Pressure outlet on x-max. Until **Geometry tools** makes it (#17), the External volume is a row under Geometry in the **Design study tree** and is always there (#169): drawn in the 3D view on every Setup branch, selected by a click or its row, sized by its face handles, its typed clearances or extents, or Fit to model (the 5 H and 15 H above, and a **Refinement region** near the model when the cells are coarsened, #192); the **Ribbon**'s External volume opens its settings. It is not yet a part. The command line takes the same conditions in `fluidcraft new --domain`'s `faces`, and Fit to model as its `fit` (#190).
_Avoid_: flow box, domain box, baseline box

**Fluid region**:
The body that the fluid occupies and that gets meshed; for a pipe, its inner bore capped at each open end. It is either modelled in CAD and imported, or made in Fluidcraft with **Void fill** (a part named "Volume").
_Avoid_: Fluid geometry (when the wall is meant)

**Internal flow**:
Flow inside a **Fluid region**, such as a pipe bore, meshed from the region itself. Its inlet, outlet and walls are **Boundary conditions** on the Fluid region's surfaces (docs/adr/0002).
_Avoid_: Box mode (that is external flow)

**External flow**:
Flow around a part, inside an **External volume** whose faces take the inlet, outlet and other conditions. This was the original Box baseline mode; the External flow **Template** starts it.

**Geometry piece**:
One body of the imported model, listed under Geometry in the **Design study tree** with a show/hide eye (for example the fluid region and the solid it flows through or around, and the **External volume** once it exists). A hidden body or boundary region of the imported model is left out of the 3D view on every Setup branch and of face picking, and the hidden set is saved with the document. Its material is set with right-click → Edit material… (see **Body material**).
_Avoid_: Part list, browser node

**Example pack**:
The downloadable **Share file** for one **Example case**: its geometry (STEP, and the fluid region as STL), with the base Scenario at the Archive level (setup, mesh and solved results) and the other Scenarios at the Support level (setup only). It is attached to a GitHub Release and downloaded and checksum-verified only when the user asks (docs/adr/0003). Example packs are offered on the start page, never in the Help menu.

**Check for updates**:
The Help menu command that looks for a newer release of Fluidcraft and shows its notes (What's new). On an AppImage install it downloads, verifies and installs the update, then offers a restart. On a package-manager install it says how to update instead. It updates the app only, never the solver (docs/adr/0021).
_Avoid_: auto-update, upgrade

**Update check**:
The optional background check, off by default, that looks for a newer release at start and once a day and only tells the user about it. It never downloads anything. Turned on and off in Preferences → Security.
_Avoid_: auto-update

**Set up solver**:
Installs the solver this Fluidcraft is tested with (openfoam.org's OpenFOAM 14, a pinned pack) with one admin password prompt, and shows its progress (docs/adr/0018). Offered at start when no supported OpenFOAM is found, and in Preferences → OpenFOAM, where running it again repairs the installation. When an app release pins a newer pack, it asks before upgrading the solver; the installed one keeps working until the user agrees. On Ubuntu (apt, from openfoam.org's package source) and Arch Linux (the `openfoam14-bin` package, built on the user's machine from openfoam.org's package); elsewhere Preferences links to openfoam.org.
_Avoid_: install OpenFOAM wizard, solver update

## Later features

Agreed in design but not in the first version; add them in this order of need:

- Mesh: refinement regions (box, cylinder, sphere; they can only make the mesh finer).
- Mesh: the mesh sizing history shown as steps under Mesh in the **Design study tree**, each one able to be rolled back.
- Mesh: advanced sizing settings (edge growth rate, minimum points on an edge, points on the longest edge, surface aspect ratio limit, volume growth rate, gap refinement length), with a Reset button that restores Fluidcraft's defaults.
- Mesh: replaying recorded size adjustments, extrusion of uniform parts, and diagnostics for small features.
- Tree: Groups and Motion.
- External flow: Flow direction (main axis, angle of attack and sideslip), which fills in the **External volume**'s inlet, outlet and side conditions; reusing one mesh for an angle sweep where tests show it works.
- Output bar: the convergence of single monitor points, besides the whole model.
- Mesh: Manual sizing on edges (number of cells and a bias factor).
- Solve: Adaptation, automatic mesh refinement over several runs (default 3 cycles) with a mesh-independence report for pressure and velocity.
- Solve: heat transfer and compressibility.
- Study: Clone design; side-by-side comparison of Scenarios.
- Geometry tools: Edge merge (merge short edges below an angle, default 5°, at most 15°) and Small object (remove slivers below a tolerance).
- Assistant: an in-app assistant, opened from a floating button, that helps the user set up and understand a study. Direction: it reads the open study instead of asking for what it can look up, says what is missing, highlights the surface or tree item it means, and shows each change before the user applies it, using the same named, undoable commands as the **Ribbon** (docs/adr/0015). It never solves or deletes without being asked, offers only what it can do, and does not guess results. It is optional, and nothing about the study leaves the computer without permission. Details not designed yet.
- Quick start: the optional wizard at study creation (its questions will change as the software is fleshed out).
- Boundary conditions: total pressure, linear variation and component velocity, Unknown (natural outlet), Rotational velocity, External fan, Periodic, Scalar, Humidity and Quality, transient time curves, and all heat-transfer conditions.
- Materials: liquids that need more than 1 atm (refrigerant liquids, liquid ammonia, propane and CO2, compressed natural gas), tabulated at a stated working pressure (docs/materials/default-fluids.md).
- Materials: fluids still missing a redistributable source (docs/materials/default-fluids.md).
- Materials: solids still missing a redistributable source; emissivity per surface finish; direction-dependent conductivity; an effective-PCB calculator (docs/materials/default-solids.md).
- Materials: Variable environment (properties that change with the local temperature and pressure), other property variation methods, extra libraries beyond My Materials, and devices (fans, resistances, heat sinks and others).
- Results: Traces, Iso Surfaces and Iso Volumes, Wall forces (forces, pressure and torque on selected walls; drag, lift and side force with their coefficients, for each named group and in total, using a reference area and length the user enters), Parts, Points (fixed probe points with a history plot), Bulk results and XY plots on a **Plane**.


## Flagged ambiguities

- "Wizard" was used both for a guided start and for a reduced beginner interface. Resolved: **Quick start** is an optional one-way wizard at creation only; a capability-reduced beginner mode is ruled out.
- "Accessible" was read as assistive-technology support only. Resolved: it means first of all easy to use for beginners and non-engineers; keyboard and screen-reader support is required too, through standard behaviour, without complicating the everyday interface.

- "File window" was used to mean the **File menu** on a standard **Menu bar**, not a separate screen or dialog. Resolved.
- "Browser", "Stage list" and "Task pane" belonged to the old stage layout, which the **Design study tree** replaced (docs/adr/0004). Resolved.
- "Boundary region" (a named face group with a boundary type) is replaced by **Boundary condition**: the condition's name is the patch name, and named STL solids are only ready-made selections. Resolved.
- "Case directory" (one OpenFOAM folder per document) is replaced by the **Study folder** with one automatic **Case folder** per **Scenario**; "variants" of a case are **Scenarios**. Resolved.
- "A completed save is self-contained" (docs/setup-design-decisions.md) meant one file holding everything. Resolved: the everyday save is the document plus its **Study folder**; the single self-contained file is the **Share file**.
