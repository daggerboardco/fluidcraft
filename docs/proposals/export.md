# Export: what, which formats, where (proposal for #115)

Status: **proposal for the owner to decide**. Nothing is implemented; the start page's
Export row (#111) stays disabled until this is settled. Licences are those of the
open formats and of crates already in, or candidates for, `LICENSES/DEPENDENCIES.md`;
each new dependency still needs its exact-version check (licensing.md).

## What there is to export

| What | Already on disk | Useful for |
|---|---|---|
| The OpenFOAM case of a Scenario (setup, mesh, results) | the Case folder | running it elsewhere, by hand or on a cluster; archiving |
| Results on planes and surfaces | computed in the app (planes, boundary patches) | reports, other post-processors |
| Whole-volume results (fields per cell) | the Case folder's time folders | other post-processors |
| Tables: the Summary (#156), convergence (#155), forces (#102) | in the app | spreadsheets, reports |
| Pictures of the 3D view and plots | the app's renderer | reports |
| Geometry (STEP, STL) | the Study folder | already the user's own files; little to add |
| The setup as a Template | File → Save setup as template… | done |
| The whole study to send | Share file (#158) | another Fluidcraft user |

## Formats

| Format | Carries | Read by | Licence / effort |
|---|---|---|---|
| Zipped OpenFOAM case | everything a run needs and made | OpenFOAM, its readers (ParaView's OpenFOAM reader, …) | the `zip` crate (MIT, already a dev-dependency); smallest effort, no conversion |
| VTK legacy (`.vtk`) / VTK XML (`.vtu`, `.vtp`) | meshes with cell or point fields; surfaces | ParaView, VisIt, most post-processors | open format (BSD-licensed VTK documents it); writing ASCII or base64 binary is straightforward without a dependency; `foamToVTK` already does whole cases |
| EnSight Gold | meshes, fields, time series | many commercial and open readers | open format description; more work; `foamToEnsight` exists in OpenFOAM |
| CSV | tables (Summary, convergence, forces, a plane's cell values) | everything | trivial; convergence CSV already exists (#155) |
| PNG | pictures | everything | the `image` crate (MIT/Apache-2.0) or the renderer's own readback |
| SVG | plots and legends as vectors | browsers, documents | hand-written text; small |
| STEP / STL | geometry | CAD tools | the user's own files: copy, no conversion |

## Recommendation

1. **First:** *Export case…* (zipped OpenFOAM case of the active Scenario) and *Export
   table (CSV)* for Summary, convergence and forces. Little code, no new dependency,
   covers "run it elsewhere" and "put numbers in a report".
2. **Second:** *Export plane / surfaces (VTK XML)* written by the app (only what is
   shown), and *Export picture (PNG)* of the 3D view.
3. **Later, on demand:** whole-volume VTK through OpenFOAM's own `foamToVTK` (no
   writer of ours), EnSight, SVG plots.

## Where it lives

- The start page's **Export** row and **File → Export…** open one dialog listing what
  can be exported now (greyed rows say why not, for example "no results yet").
- Results' plane rows and the Output bar get *Export…* in their right-click menus,
  opening the same dialog with that item chosen.
- Exported files go where the user chooses (the save chooser starts in the Study
  folder); nothing is written into the Case folder.

## Questions for the owner

1. Which of the "first" items, and is the order right?
2. Is a zipped case (including the mesh, which may be large) the right "run elsewhere"
   package, or only setup + mesh without results?
3. VTK written by the app (only what the app shows) or always through OpenFOAM's
   converters (whole cases, needs OpenFOAM installed)?
4. Should export ever include the Local copies of materials' sources and licences
   (docs/materials) as a text file beside the data?
