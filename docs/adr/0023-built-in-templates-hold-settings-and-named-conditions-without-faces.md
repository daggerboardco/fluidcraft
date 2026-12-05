# Built-in templates hold settings and named conditions without faces

New users need a sensible start for the two kinds of flow, and the only template was Box baseline: the engine's default setup with External flow, no materials and a fixed box. A template has no geometry, so anything tied to faces or to the model's size cannot be stored as it is in a case.

Fluidcraft ships two built-in **Templates**, **Internal flow** and **External flow**, offered by File → New from template… and on the start page. Each is a text file in `templates/`, built into the app, whose setup has the same form as the setup Save setup as template… writes into a document. The one difference is that a built-in file names each assigned material, and the study's Local copy is filled from the Default library when the template is used, so the shipped files hold no copied property tables. Starting a New case from a template loads its setup as opening a saved template does.

A template holds what does not need the model: the flow type, the fluid and the other materials by body, the Environment, the momentum model, the mesh sizes and the boundary conditions' values. Boundary conditions need faces, so a template holds them as named conditions that are on no faces yet. When a model is imported, a face or region with the same name takes the condition (a pipe's open ends are guessed as `inlet` and `outlet`, so they take the template's values); otherwise the condition waits. A waiting condition is listed under Boundary conditions as "Not on any faces yet", the Boundary condition dialog offers it first, with its values, for the selected faces, and Solve lists "Put inlet and outlet on faces…" as a missing step until each is placed or removed. Removing a condition also removes the template's one of that name.

One rule decides what waits: a condition stops waiting when faces take it, by the command that put it there. Placing it with the Boundary condition dialog is that command; so is Import geometry when a face or region of the model has the condition's name. Undo of that command puts the condition back to wait. Once on faces, a template's condition is a placed condition like any other: replacing the model never brings it back to wait, whether it was edited or not, and a condition whose faces the new model does not have goes as any placed condition's does. A study's document and Save setup as template… hold as waiting only the conditions that still wait. Established CFD tools work the same way: a template is saved settings without geometry, applied to a design, whose conditions the user then puts on the model.

The settings, from the project's own verified cases and, where they do not settle it, from established tools' defaults:

| | Internal flow | External flow |
|---|---|---|
| Fluid | Water, in the model's body (the fluid region) | Dry air, in the flow box |
| Solid | none | Aluminium 6061-T6 (the first Default solid) in the part; solids only bound the fluid for now |
| Environment | 101 325 Pa, 20 °C (the default) | the same |
| Momentum | Laminar | Laminar (the only model for External flow so far) |
| Mesh | 0.5 mm cells, 3 wall layers (the pipe example's base run) | the flow box fitted around the first model: half its largest size clear on every side, a tenth of it per cell |
| Boundary conditions | `inlet` Velocity 0.1 m/s and `outlet` Pressure 0 Pa (gage, static), waiting for faces | the flow box's inlet (x-min) Velocity 0.1 m/s and outlet (x-max) Pressure 0 Pa |
| Run control | the solver's own (Solve dialog settings come with #30) | the same |
| Cores | this computer's default | the same |

Laminar flow is the start because Fluidcraft's verified solves are laminar (ADR 0013): k-omega SST is not yet verified here, although established tools start turbulent. 0.1 m/s is where the Velocity condition starts, and the pipe example's base run (water at 20 °C, Re ≈ 1000). Pressure starts at 0 Pa, gage and static, as in established tools.

Box baseline is replaced by the External flow template, not kept beside it: it set no materials and kept a fixed one-metre box, so a case from it could not be solved without more setup, and two External flow starts would only confuse. Its start page walkthrough and its File menu item go with it.

## Considered options

- Templates without boundary conditions, only the other settings: rejected; the values would be lost, and Solve could not say what is missing.
- Conditions tied to guessed faces in the template: rejected; a template has no faces.
- Built-in templates in code: rejected; data files in the saved form are what users' own templates are, and can be read and reviewed as text.
- Built-in templates as document files (the format Save setup as template… writes): rejected; a document is a binary database, so its setup could not be reviewed in a change, and it would hold full copies of the material tables.
- A turbulent start: rejected until SST is verified (ADR 0013).
- The External volume's 5 H upstream and 15 H downstream (CONTEXT.md): not yet; that box would need far more cells than the flow box's current limit, and typed clearances come with #17.

## Consequences

- The Internal flow template's cell size is a length: a model much larger than the pipe example needs a larger cell size (Mesh) until Autosize (#28, #29) sizes the mesh from the model.
- A model of several bodies gets a template's `body` material on every body, as an older document's does; the user changes the solids.
- Fitting the External flow template's flow box is part of the Import geometry that brings the model (ADR 0015): Undo of that import puts back the box and the wish to fit it, so the next model imported is fitted.
- Solve dialog settings (#30) and the External volume (#17) join the templates when they exist, through the same setup.
- A template saved from a case keeps its face names, as before, so it fits the model it came from; its conditions do not wait for faces.
