# User guide

This guide is built into Fluidcraft: Help → User guide shows it one section at a time.
Each section starting with `## ` is one page of the in-app guide; keep each one short
enough to read without scrolling (about ten lines).

## Getting started

Fluidcraft sets up, runs and shows computational fluid dynamics (CFD) studies. It uses OpenFOAM, from openfoam.org, to make the mesh and solve the flow, so OpenFOAM 14 must be installed (see the OpenFOAM section).

A piece of work is a Design study: a document (a .flc file) and its Study folder, which holds the OpenFOAM work. A study has a Design (the geometry) and a Scenario (one complete setup of it, with its mesh and results).

The usual order is: start a New case, import the geometry, assign materials, set the boundary conditions, then Solve and look at the Results.

## Starting a study

On the start page, choose a template (Box baseline) or New case. The New case dialog asks for a model (optional: a STEP or STL file), a name and a location. Start new case creates the Study folder, named after the study, in that location. A folder that already has files in it is refused.

File → Open opens a saved study, and File → Open Recent lists the recent ones. The Home button (Alt+Home) returns to the start page at any time.

## The Design study tree and the Ribbon

The tree on the left is the study: Geometry, then the Scenario's Materials, Boundary conditions, Initial conditions, Mesh, Solve and Results. Select a branch, or its button on the Ribbon's Setup tab, to work on it.

Each branch shows a tick when it is done, or a short line saying what it still needs. The first unfinished branch is marked Next, so following the Next marks takes you through the setup.

Every setup change is a named step that Edit → Undo (Ctrl+Z) and Edit → Redo (Ctrl+Y) take back and repeat.

## Geometry

Import geometry… brings in a STEP model or an STL surface and shows it at once, with its size in the study's Unit system. An STL file has no unit, so the import asks for one and shows the resulting size before you accept it.

Drag the compass in the top right corner of the 3D view to turn the model; right-drag turns it too, middle-drag moves it and the mouse wheel zooms. With the view focused, the arrow keys turn it, Shift+arrows move it, plus and minus zoom and Home fits the model.

## Materials

Every body starts Unassigned. Right-click a body, or the Materials branch, and choose Edit material… to give it a material from the Default library or My Materials. A fluid material makes the body a fluid region, which is meshed and solved; a solid material makes it a solid.

Edit scenario environment… sets the pressure and temperature at which material properties are worked out (101 325 Pa and 20 °C at first).

## Boundary conditions

Boundary conditions say where the flow comes in and where it leaves: for example a velocity on the inlet and a pressure of 0 on the outlet. A surface with no condition is a wall.

Solve is blocked while the flow can come in but has nowhere to leave, and the tree says what to add.

## Mesh and Solve

The mesh divides the fluid into small cells. Its sizes come from the geometry; wall layers add thin cells along the walls so the flow next to them is accurate.

Solve (F8) runs the Scenario: it makes the mesh first when there is none or it is out of date. While it runs, the progress is shown and Cancel operation stops it. Nothing is meshed or solved unless you ask for it.

## Results

Results shows the saved results of the last solve: a result coloured on a plane through the model, which you move with its offset, and a summary of the run. Results are read from the Case folder; looking at them never starts a solver.

Case → Simulation history lists earlier runs of the study.

## Saving

File → Save (Ctrl+S) writes the document; the mesh and results stay in the Study folder beside it. File → Save As copies the study to a new name and place. If Fluidcraft stops unexpectedly, File → Recover… lists the recovery snapshots of the setup and restores the one you choose.

## OpenFOAM

Fluidcraft supports OpenFOAM 14 from openfoam.org. Preferences → OpenFOAM (Edit → Preferences…) lists the installations Fluidcraft found and lets you choose one or browse to its folder.

Help → About Fluidcraft shows the OpenFOAM version in use and its distribution, read from the installation's own files. openfoam.com is a separate distribution with a different case format and is not supported yet.

Case → Check OpenFOAM tools checks that the OpenFOAM tools can be run.

## Keyboard and screen readers

Every command is in the menu bar: press Tab to reach File, Edit, View, Case or Help and Enter to open it. Help → Keyboard shortcuts (F1) lists the keys.

Tab and Shift+Tab move between controls, Enter or Space activates them and Escape closes a dialog. In the Design study tree, the arrow keys move between branches and Enter opens one. Number fields step with Up and Down. Results of every action are announced in the status area.

## Getting help

Help → Status and workflow help shows the last operation's status and details. Help → Report an issue opens the issue form in your web browser. Before sending a report, check it for anything private, such as folder names or model names.
