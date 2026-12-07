# Mesh sizing uses Autosize and a size adjustment, not coarse/medium/fine presets

Users previously typed a background cell size in metres, with no idea of a good value. Coarse, medium and fine presets were considered.

Mesh sizing follows established CFD tools: **Autosize** gives every body and surface a size from the geometry; a **Size adjustment** (a slider from 0.2 to 5, default 1; values from 1/64 to 64 can be typed) scales the size of the selected bodies or surfaces, with Apply changes, Spread changes and Use uniform; a global Resolution factor refines curved areas; gap and surface refinement handle thin passages; **Wall layers** are on by default (3 layers; layer factor 0.45, the height of the whole stack as a fraction of the local cell size; one Layer gradation, Auto = 1.2). Manual sizing in the study's units is the alternative. Defaults are listed in CONTEXT.md.

## Considered options

- Coarse, medium and fine presets: rejected; they do not exist in established tools, and one global size fails on models with thin gaps.
- One global size from the narrowest passage: rejected; it produces huge meshes for small features.

## Consequences

- OpenFOAM's mesher refines in halving steps, so a size adjustment is rounded to the nearest step, and cell counts differ from other tools' element counts.
- Refinement regions, sizing history, edge sizing and adaptation are later features.
- In pipe tests, layer growth from 1.05 to 1.3 changed friction by under half a percentage point when the first cell sat at y+ 25 to 60; growth matters only through where the first cell lands, which Size adjustment controls.
