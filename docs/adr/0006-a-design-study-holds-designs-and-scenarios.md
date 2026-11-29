# A design study holds designs and scenarios, each scenario with its own case folder

Fluidcraft had one OpenFOAM case directory per document, chosen by the user. Comparing setups, such as the pipe example's three flow rates, meant separate documents or overwritten results, because each setup needs its own mesh and results.

A document is now a **Design study**: the `.flc` file plus a **Study folder** created once, from the study's name in a chosen location; starting a study can also import a model. It holds **Designs** (one geometry each), and each Design holds **Scenarios** (one complete setup each: materials, boundary conditions, initial conditions, mesh sizing and solve settings, with its own mesh and results). Fluidcraft creates a **Case folder** for each Scenario inside the Study folder (for example `Design 1/Scenario 2/`); the user never chooses it. Exactly one Scenario is active, and the ribbon, the Solve dialog and results act on it. Clone scenario… copies a setup, with mesh and results only when asked. This follows the structure of established CFD tools.

## Considered options

- One case directory per document, with variants as separate documents: rejected; no comparison within a study, and duplicated files.
- Variants as settings inside one case folder: rejected; their meshes and results would overwrite each other.
- The user chooses each Scenario's folder: rejected; two Scenarios or documents could share a folder by accident.

## Consequences

- The document format changes. There are no users yet, so no conversion of older documents is needed.
- Side-by-side comparison of Scenarios and cloning a Design are later features.
