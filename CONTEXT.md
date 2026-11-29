# Fluidcraft

Fluidcraft is a desktop app for setting up, running and inspecting CFD cases.

## Language

**Menu bar**:
The top-of-window row of standard desktop menus (File, Edit, View, Help, …) that holds the app's commands.
_Avoid_: Workspace commands, file window

**File menu**:
The **Menu bar** menu for document lifecycle: New, New from template…, Open, Open Recent, Box baseline example, Save, Save As, Save setup as template…, Recover…, Close, Quit.
_Avoid_: File screen, Backstage

**Edit menu**:
The **Menu bar** menu for Cut, Copy and Paste in text fields, and Preferences. It has no Undo or Redo until case-setup undo exists (#67).

**Case menu**:
The **Menu bar** menu for the current case's workflow: the setup stages (Geometry … Results), Resume current setup, Check OpenFOAM tools, Load generated surface, Cancel operation, Simulation history and Use current case results. Its stage items are the keyboard route to a stage.
_Avoid_: Workspace commands, Simulation menu

**Stage list**:
The list of setup stages (Geometry, Domain, Mesh, Materials, Boundaries, Solve, Results) on the left of a setup page, and the one on-screen way to change stage; **Case menu** → stage is the menu route. Rows show the stage name only, with no icon. View → Stage list hides or shows it. A stage's own items are nested under its row with a show/hide eye: the **Slices** under Results and the **Geometry pieces** under Geometry.
_Avoid_: Browser, stage tabs, ribbon, Previous/Next

**Task pane**:
The right-hand panel of a setup page. It shows the current stage's controls under the stage's name as its heading. View → Task pane hides or shows it.
_Avoid_: Editor, inspector

**Template**:
A reusable starting setup for a **New case**, without geometry or results. Box baseline is the only one; File → New from template… and the start page offer it first. Save setup as template… writes the current setup as a template file.
_Avoid_: Example case (see below)

**New case**:
A case started from a **Template** or from the default setup ("New case"). Starting one asks for its **Case directory** once, in the New case dialog (a new path or an empty folder; a folder with files is refused), and replaces the in-memory setup with the start's setup (Box baseline's setup is the default setup). There is no STEP start: geometry is brought in afterwards with **Import geometry**, or comes with a saved document that already has it.
_Avoid_: start from STEP

**Import geometry**:
The Geometry stage action that brings a STEP model or an STL surface into the current case (Import geometry…). It previews the geometry at once with its dimensions and model units (millimetres by default). An STL with one named solid per **Boundary region** keeps those regions; a STEP model or an unnamed STL is one surface. It never starts a case.
_Avoid_: STEP start, Open geometry

**Case directory**:
The OpenFOAM case folder a setup creates, meshes and runs in. It belongs to the case, not a stage: chosen once when a **New case** starts, then shown in the status area below every setup page ("Case directory: …"). File → New starts another case to use another directory; File → Save As saves the setup and case into a new document and keeps the directory. Open Recent reopens a recent one.
_Avoid_: Destination, case path field

**Preferences**:
App-wide settings that persist across sessions and documents, opened from the **Edit menu**. Sections: Appearance, Accessibility, Graphics, Hardware, Versions, OpenFOAM, Files. Per-case settings (such as material setup) are never Preferences.
_Avoid_: Settings (when meaning per-case setup)

**OpenFOAM version manager**:
The Versions section of **Preferences**. It lists installed OpenFOAM versions, sets the default, links to the OpenFOAM website, checks for a newer release and offers a button to download and install it. It tracks the **openfoam.org** distribution for now; newer releases install as "not yet verified" until the tests pass on them. Each case records the OpenFOAM distribution and version it actually ran with.

**OpenFOAM distribution**:
One of two independently developed lines of OpenFOAM with incompatible case formats: **openfoam.org** (OpenFOAM Foundation, numbered releases such as v14) and **openfoam.com** (dated releases such as v2412). Fluidcraft supports openfoam.org now and plans to add openfoam.com (docs/adr/0001).
_Avoid_: "OpenFOAM version" when the distribution is meant

**Slice**:
A named plane through the saved results (Slice 1, Slice 2, …): a normal (X, Y or Z) and an offset, shown or hidden. Results can have any number; all visible slices are drawn with the loaded field. They are saved with the document.
_Avoid_: Section (one plane), cut plane

**Home button**:
A house-icon button, always visible outside the menus, that returns to the start page. It has the accessible name and tooltip "Home".

**Back link**:
A page-local link back to the parent page, shown only on sub-pages (New, Templates). There is no global Back button or browser-style screen history. Setup pages change stage from the **Stage list** or the **Case menu**, and dialogs use Cancel or Close.
_Avoid_: Back button (global)

**Example case**:
A complete, finished case that ships with Fluidcraft to show the whole workflow: geometry, **Fluid region**, mesh, boundary conditions, solve and results. Unlike a **Template**, it includes geometry and results. The first is pipe flow: fluid enters one end of a bent pipe and leaves the other. Its base run is laminar water at 20 °C entering the bottom end at 0.1 m/s (Re ≈ 1000). Flow-rate variants (transitional about 0.25 m/s, turbulent 1.0 m/s with k-omega SST) raise the inlet velocity to show the change from laminar to turbulent flow. They are variations of the same case. The base mesh uses cells about 0.5 mm across with 3 wall layers (roughly 170,000 cells). Only the base run's solved results are included in the **Example pack**, so it opens straight to Results once downloaded. The variants ship set up but unsolved, and the user solves them and compares.

**Fluid region**:
The solid body that the fluid occupies and that gets meshed; for a pipe, its inner bore capped at each open end. It is modelled separately from the solid walls around it. Generating it automatically from the walls is a later feature.
_Avoid_: Fluid geometry (when the wall is meant)

**Internal flow**:
Flow inside a **Fluid region**, such as a pipe bore, meshed from the region itself. Its inlet, outlet and walls are **Boundary regions** of the geometry (docs/adr/0002).
_Avoid_: Box mode (that is external flow)

**External flow**:
Flow around a part, inside a generated box whose faces are the inlet, outlet and walls. This is the original Box baseline mode.

**Boundary region**:
A named group of faces on the **Fluid region** (for example `inlet`, `outlet`, `wall`). It becomes one mesh patch, and the user assigns its boundary type.

**Geometry piece**:
One row of the geometry tree nested under Geometry in the **Stage list**: the **Fluid region** with its **Boundary regions** under it (internal flow), or the solid body the flow goes around (external flow); later the flow box (#101). Each has a show/hide eye; a hidden piece's faces are left out of the Geometry stage's 3D view and its picking (hiding is a Geometry-stage view: other stages still draw the model), and the hidden set is saved with the document. The fluid region's material is the Physics fluid; a solid body's comes with the material library (#114).
_Avoid_: Part list, browser node

**Example pack**:
The downloadable archive for one **Example case**: its geometry (STEP and the named-region STL), meshes and the base run's solved results. It is attached to a GitHub Release and downloaded and checksum-verified only when the user asks (docs/adr/0003). Example packs are offered on the start page, never in the Help menu.

## Flagged ambiguities

- "File window" was used to mean the **File menu** on a standard **Menu bar**, not a separate screen or dialog. Resolved.
- "Browser" (the pinned SolidCraft panel name) meant the **Stage list**; its header now reads "Stages". Resolved.
- "Change the **Case directory** with Save As": Save As writes a document; it does not move or copy the OpenFOAM case directory. Another directory means a **New case** (File → New). Resolved.
