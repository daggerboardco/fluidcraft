# README picture fixtures

The model behind the README's logo pictures (`src/bin/gui/readme_scenes.rs`).

| File | What it is |
|---|---|
| `FC-exo2-italic.step` | The letters "FC" set in Exo 2 Italic, extruded 24 mm (13.9 mm tall, millimetres, two bodies): the part of the solved logo flow behind Fluidcraft's logo and the README's animation and logo pictures |

The letters' outlines come from the Exo 2 typeface (SIL Open Font License 1.1,
Copyright 2013 The Exo 2 Project Authors; listed in LICENSES/DEPENDENCIES.md); the
file holds solid geometry made from them, not the font. Its two bodies are imported as
one surface: the scenes convert it to an STL with the STEP converter first, as a model
with more than one body is not split into named faces.
