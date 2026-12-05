# Cases with spaces in their path run in place

OpenFOAM 14 refuses a file name that holds a space, tab, newline, carriage return, double quote or single quote. Its source says which: `fileName::valid` (src/OpenFOAM/primitives/strings/fileName/fileNameI.H) rejects `Foam::isspace` characters and both quotes, and `Foam::isspace` (src/OpenFOAM/primitives/chars/char/char.H) is only space, `\n`, `\r` and `\t`. Other characters, including non-ASCII spaces, are accepted. The check is the `fileName` debug switch: built in as 0 (no check), but OpenFOAM's own `etc/configDict` sets it to 2, and at 2 the tool stops on the first such name (`fileName::stripInvalid()`). Every **New case** is made in `<Study folder>/Design 1/Scenario 1`, and the user's own folders often have spaces ("My Studies"), so a new user's first case could not be meshed (#122).

A Case folder whose path has one of these characters gets a `system/configDict` that sets the switch back to 0, and the case runs where it is. OpenFOAM reads a case's `system/configDict` from the working folder each tool runs in; Fluidcraft already runs every tool with the Case folder as its working folder, and an MPI launcher's ranks start in the same folder. The file is written just before a tool runs, so it covers every case however it was made (New case, a template, an example, an older study, a moved study). A `system/configDict` already there, Fluidcraft's or the user's own, is never changed; if it does not allow the path, OpenFOAM's refusal is shown with a plain explanation of what to do. Design and Scenario names and their folders keep their spaces.

Checked with OpenFOAM 14 (14-a4a8a1eff092): a case under `My Studies/<name>/Design 1/Scenario 1` meshes (blockMesh and snappyHexMesh) and solves on one rank and on two (decomposePar, the MPI launcher, reconstructPar) with the file, and stops at blockMesh without it (`tests/case_paths_openfoam.rs`). Folder names with a tab, single or double quotes also ran with the file.

## Considered options

- **Folder names without spaces** (`Design_1/Scenario_1`), with New case and Save As refusing a location whose path has a space: rejected. It fixes only the folders Fluidcraft names; a refusal for a location like "My Studies" would hit beginners on their first study (ADR 0014), and older studies would need their folders mapped or renamed.
- **A run folder without spaces** (a copy of the case outside the Study folder, copied back afterwards): rejected. ADR 0018 keeps cases in place unless running in place is more than 10% slower, which it is not; copying meshes and results both ways costs time and disk, and progress, cancel and recovery would have to follow two folders.
- **A link without spaces to the Case folder:** rejected. OpenFOAM gets its working folder from `getcwd`, which returns the real path, so a tool started inside the link still sees the spaces (checked: blockMesh stops). It works only through `-case <link>` from another working folder, which then misses the case's own `system/configDict` and needs a link folder outside the Study folder.
- **The switch in the environment (`FOAM_CONFIGDICT`):** rejected. It replaces OpenFOAM's whole `etc/configDict` rather than adding to it (checked: blockMesh stops because `InfoSwitches` is missing).

## Consequences

- Earlier studies open unchanged: their Case folders are still `Design 1/Scenario 1`, and the file is added on their next mesh or solve. Nothing is renamed.
- With the switch at 0 OpenFOAM no longer refuses such names in that case. The generated dictionaries name files relative to the case, never by its full path (the test checks this), so the spaces never reach OpenFOAM's dictionary reader.
- Running an OpenFOAM tool by hand on such a case works from inside the Case folder; with `-case` from another folder, OpenFOAM does not read the case's file and refuses the path.
- The install test builds its case under a folder with a space (ADR 0020), so a change in how OpenFOAM reads `system/configDict` is caught.
