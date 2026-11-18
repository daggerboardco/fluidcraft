# Fluidcraft

Fluidcraft is a desktop app for setting up, running and inspecting CFD cases.

## Language

**Menu bar**:
The top-of-window row of standard desktop menus (File, Edit, View, Help, …) that holds the app's commands.
_Avoid_: Workspace commands, file window

**File menu**:
The **Menu bar** menu for document lifecycle: New, Open, Open Recent, Save, Save As, Save setup as template…, Recover…, Close, Quit.
_Avoid_: File screen, Backstage

**Edit menu**:
The **Menu bar** menu for Cut, Copy and Paste in text fields, and Preferences. It has no Undo or Redo until case-setup undo exists (#67).

**Case menu**:
The **Menu bar** menu for the current case's workflow: the setup stages (Geometry … Results), Resume current setup, Check OpenFOAM tools, Load generated surface, Cancel operation, Simulation history and Use current case results.
_Avoid_: Workspace commands, Simulation menu

**Preferences**:
App-wide settings that persist across sessions and documents, opened from the **Edit menu**. Sections: Appearance, Accessibility, Graphics, Hardware, Versions, OpenFOAM, Files. Per-case settings (such as material setup) are never Preferences.
_Avoid_: Settings (when meaning per-case setup)

**OpenFOAM version manager**:
The Versions section of **Preferences**. It lists installed OpenFOAM versions, sets the default, links to the OpenFOAM website, checks for a newer release and offers a button to download and install it. It tracks the **openfoam.org** distribution for now; newer releases install as "not yet verified" until the tests pass on them. Each case records the OpenFOAM distribution and version it actually ran with.

**OpenFOAM distribution**:
One of two independently developed lines of OpenFOAM with incompatible case formats: **openfoam.org** (OpenFOAM Foundation, numbered releases such as v14) and **openfoam.com** (dated releases such as v2412). Fluidcraft supports openfoam.org now and plans to add openfoam.com (docs/adr/0001).
_Avoid_: "OpenFOAM version" when the distribution is meant

**Home button**:
A house-icon button, always visible outside the menus, that returns to the start page. It has the accessible name and tooltip "Home".

**Back link**:
A page-local link back to the parent page, shown only on sub-pages (New, Templates). There is no global Back button or browser-style screen history. Setup stages use Previous and Next, and dialogs use Cancel or Close.
_Avoid_: Back button (global)

## Flagged ambiguities

- "File window" was used to mean the **File menu** on a standard **Menu bar**, not a separate screen or dialog. Resolved.
