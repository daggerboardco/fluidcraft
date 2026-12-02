# User glossary

Plain-English explanations of the terms and fields you meet in Fluidcraft. It is built into
the app (Help → Glossary) and an Info button beside a field shows the first line of its
entry. Each `## ` heading is one entry: its first paragraph is one short sentence (the Info
text), the rest says more. This file is for users; the project's own glossary for
contributors is CONTEXT.md.

## Autosize
Gives every body and surface a mesh size worked out from the shape of the geometry.

It looks at curves, small features and gaps. Nothing is sized until it runs; Solve and Generate mesh run it for you when no sizes are set.

## Back link
A link back to the page you came from, shown only on the New and Templates pages.

There is no global Back button: setup is reached through the Design study tree and the Ribbon, and dialogs close with Cancel or Close.

## Body material
The material a body is made of: a fluid makes it a region the flow fills, a solid makes it a solid part.

Every body starts Unassigned. Right-click it and choose Edit material… to pick one. Solve waits until every body has a material or is left out.

## Boundary condition
What happens at a surface: where the flow comes in, where it leaves, or that it slides along.

Select surfaces in the 3D view, right-click and choose Boundary condition…. Types are Velocity, Volume flow rate, Mass flow rate, Pressure and Slip/Symmetry. A surface with no condition is a wall the fluid sticks to.

## Case folder
The folder where OpenFOAM keeps the files of one Scenario: its setup, mesh and results.

Fluidcraft makes and names it inside the Study folder; you never choose it.

## Case menu
The menu for case-wide commands: checking the OpenFOAM tools, cancelling an operation, Simulation history.

Setup itself is done in the Design study tree and the Ribbon, not this menu.

## Cell
One of the small pieces the mesh divides the fluid into.

The flow is worked out once per cell, so more and smaller cells give more detail but take longer.

## Convergence
The point where the results stop changing from one iteration to the next.

A steady-state solve runs until it converges or reaches its limit. Converged does not by itself mean accurate: check the mesh and the setup too.

## Default units
The units each kind of value starts in, set in Preferences → Units.

Default means the value follows the study's Unit system. Every value field also has its own unit selector.

## Density
How much mass of the material fills a given volume, in kg/m³ for example.

It comes from the material at the Environment's pressure and temperature.

## Design
One geometry within a Design study, with one or more Scenarios that set it up.

## Design study
Your piece of work: the document (a .flc file) together with its Study folder.

It holds one or more Designs. File → Open Recent reopens a recent one.

## Design study tree
The tree on the left that is your study: Geometry, Materials, Boundary conditions, Initial conditions, Mesh, Solve and Results.

Select a branch to work on it, or right-click for its actions. Each branch shows a tick when it is done or says what it still needs; the first unfinished one is marked Next.

## Dynamic viscosity
How strongly a fluid resists flowing, in Pa·s: honey has a high one, air a low one.

Kinematic viscosity is the dynamic viscosity divided by the density.

## Edit menu
The menu with Undo and Redo of setup changes, Cut, Copy and Paste, and Preferences.

## Environment
The pressure and temperature at which material properties are worked out and then held fixed.

Set it with Edit scenario environment… on the Materials branch. It starts at 101 325 Pa and 20 °C. Gage pressures are measured from the Environment pressure.

## Environment pressure
The absolute pressure the fluid's properties are worked out at.

Atmospheric pressure at sea level is 101 325 Pa. Change it for a pressurised system.

## Environment temperature
The temperature the fluid's properties are worked out at.

Outside a material's data, the nearest end of the data is used and Solve warns you.

## Example case
A finished case that comes with Fluidcraft to show the whole workflow, from geometry to results.

Unlike a template, it includes geometry and solved results. It is downloaded only when you ask.

## Example pack
The download that holds one example case, checked against a fingerprint built into Fluidcraft before it is opened.

## External flow
Flow around a part, such as air around a car, inside a box drawn around it.

## External volume
The box around a part for external flow, whose outer faces take the inlet, outlet and side conditions (coming in a later version).

## File menu
The menu for documents: New, Open, Save, Save As, Recover and Close.

## Fluid region
The space the fluid fills and that gets meshed: for a pipe, its inside.

It is either a body of the imported model or made in Fluidcraft.

## Geometry piece
One body of the imported model, listed under Geometry with an eye to show or hide it.

## Geometry tools
The dialog for preparing imported geometry before setup: filling a cavity with fluid and drawing a box around a part (coming in a later version).

## Global result
The result shown as colour on every surface of the model, picked on the Results tab.

## Gravity
The weight of the fluid; it changes the pressure, and the flow only where openings are at different heights.

It is set in the Solve dialog and is off by default.

## Home button
The house button at the top left that returns to the start page.

## Import geometry
Brings a STEP model or an STL surface into the study.

It is shown at once with its size in the study's units. An STL file has no unit, so you are asked for it.

## Info button
The small circled i beside a field: it shows what the field is, and a click opens its glossary entry.

## Initial condition
The values the flow starts from before the solver runs: velocity and pressure.

Most studies keep the default, fluid at rest at 0 Pa. Set it per body with right-click → Initial condition….

## Initial pressure
The gage pressure the fluid starts at before the solver runs.

The default of 0 Pa suits most studies; the solver works out the real pressure.

## Initial velocity
The velocity the fluid starts at before the solver runs.

At rest (0) suits most studies. A starting value close to the answer can help a transient study.

## Inlet turbulence
How much the flow coming in through inlets is already swirling and mixing.

It is set once in the Solve dialog and applied to every inflow; it matters most for short domains, jets and external flow.

## Internal flow
Flow inside something, such as water through a pipe or air through a duct.

## Kinematic viscosity
The dynamic viscosity divided by the density, in m²/s; OpenFOAM uses it for flows of one density.

## Laminar
Smooth flow in layers, as in slow flow through a small pipe.

Below a Reynolds number of about 2000 a pipe flow is laminar.

## Mass flow rate
How much mass passes through a surface each second, in kg/s.

## Material
A fluid or solid with its properties, chosen for a body in Edit material.

## Material DB Name
The library a material comes from: Default (built into Fluidcraft) or My Materials (your own).

## Material Editor
The window where you make your own materials by copying one and changing its values.

## Material library
Where materials come from: Default, built in and read-only, and My Materials, your own.

Each study keeps a copy of every material it uses, so it opens the same even if a library changes.

## Material property
One value of a material, such as its density or viscosity.

It is a constant, or a table of values against temperature.

## Material type
Whether a material is a Fluid (it flows and is solved) or a Solid (it bounds the flow).

## Menu bar
The row of menus at the top of the window: File, Edit, View, Case and Help.

## Mesh
The fluid divided into many small cells, where the flow is worked out.

A finer mesh gives more detail and takes longer. Solve makes the mesh first when there is none.

## Mesh Sizes dialog
The dialog where mesh sizes are set: Autosize, the size adjustment and wall layers.

## Mesh sizing
How big the mesh cells are, worked out automatically from the geometry unless you change it.

## New case
Starts a new study from a template or the default setup, in a Study folder you name.

A model is optional; a folder that already has files is never used.

## Next step
The mark in the Design study tree that shows which branch to do next and what it needs.

## OpenFOAM
The open-source program from openfoam.org that Fluidcraft uses to make the mesh and solve the flow.

Fluidcraft supports OpenFOAM 14; choose the installation in Preferences → OpenFOAM.

## OpenFOAM distribution
One of the two separate lines of OpenFOAM: openfoam.org (numbered releases, such as 14) and openfoam.com (dated releases, such as v2412).

Fluidcraft supports openfoam.org.

## OpenFOAM version manager
The part of Preferences that lists the installed OpenFOAM versions and which one is used.

## Output bar
The panel along the bottom with the solve's messages and convergence plot (coming in a later version).

## Plane
A flat cut through the results, showing a result as colour.

Choose its direction and how far along it sits.

## Preferences
App-wide settings that stay on this computer, opened from the Edit menu.

## Pressure
The force the fluid pushes with on each square metre of surface, in Pa.

Gage pressure is measured from the Environment pressure; absolute pressure from a vacuum.

## Quick start
A short set of questions offered when a new case starts, filling in the setup for you (coming in a later version).

## Residual
How much the solution still changes from one iteration to the next; falling residuals mean the solve is settling.

## Results probing
Showing the value of the current result under the mouse (coming in a later version).

## Reynolds number
A number that says whether a flow is smooth (laminar) or chaotic (turbulent): speed × size ÷ kinematic viscosity.

For a pipe, below about 2000 is laminar and above about 4000 turbulent.

## Ribbon
The tool strip under the menus, with Setup and Results tabs; each button opens the same dialog as the tree.

## Save As
Copies the whole study, its document and its Study folder, to a new name and place.

## Scenario
One complete setup of a Design (materials, conditions, mesh and solve settings) with its own mesh and results.

## Setup command
A named change to the setup that Edit → Undo can take back.

## Share file
One file that holds a study for sending to someone (coming in a later version).

## Size adjustment
A factor on the automatic mesh size of the selected bodies or surfaces: below 1 is finer, above 1 coarser.

## Slip/Symmetry
A surface the fluid slides along without sticking: for a plane of symmetry, or the far sides of a box around a part.

## Solve
Runs the active Scenario: it makes the mesh first when needed, then works out the flow.

Nothing is meshed or solved unless you ask for it.

## Solve dialog
Where the physics (laminar or turbulent, steady or transient, gravity) and run control (iterations, saving) are set.

## Steady state
A solution that does not change with time; the solver iterates until it settles.

## Study folder
The folder that holds all the OpenFOAM work of one Design study, created when the study starts.

## Summary
The table after a solve: the lowest, highest and average of each result, and the flow at each inlet and outlet.

## Template
A ready-made starting setup for a new case, without geometry or results.

## Transient
A solution that changes with time, worked out step by step up to an end time.

## Turbulent
Chaotic, swirling flow, as in fast flow through a pipe; Fluidcraft models it with k-omega SST.

## Unit system
The units a study shows and takes values in, named by its length unit: mm by default.

Fluidcraft stores every value in SI units; the unit system only changes what you see and type.

## User glossary
This glossary: plain-English explanations of every term and field, opened from Help → Glossary.

## Velocity
How fast the fluid moves, and in which direction, in m/s.

## Void fill
Makes a fluid region from the walls around a cavity (coming in a later version).

## Volume flow rate
How much volume passes through a surface each second, in m³/s or litres per minute.

## Wall layers
Thin cells along the walls so the flow right next to them is worked out accurately.

They are on by default: 3 layers.
