# A design study tree replaces the stage list and the task pane

The setup was a Stage list on the left (Geometry, Physics, Boundary conditions, Mesh, Solve, Results) plus a permanent task pane on the right with each stage's form. In use, the owner found this cluttered and unlike the CFD tools users already know.

Fluidcraft adopts the layout used by established CFD tools. A **Design study tree** on the left is the model of the study:
- A Note, and Design → Geometry (bodies, and the External volume for external flow; shared by the Design's Scenarios) and Scenario, with Materials (each material lists the parts it is assigned to), Boundary conditions (each condition lists its surfaces), Initial conditions, Mesh, Solve and Results (planes, and later traces and iso-surfaces).
- The user works by selecting in the 3D view or the tree, right-clicking and choosing an action (Edit material…, Boundary condition…, Mesh → Edit… for the Mesh Sizes dialog). Each action opens a short edit dialog.
- The permanent task pane is removed. Each branch keeps its completion or "needs …" state, so the readiness checks and study order survive.

Across the top, under the menu bar, a **Ribbon** with Setup and Results tabs groups the same actions as tools. Along the bottom, an **Output bar** shows the solver messages and a live convergence plot.

## Considered options

- Keep the Stage list with a task pane: rejected because of clutter, forms that duplicate the 3D view, and mismatch with user expectations.
- A ribbon of stage tabs for navigation: rejected earlier, because it doesn't show what is assigned to what. The ribbon kept here holds tools, not navigation.
