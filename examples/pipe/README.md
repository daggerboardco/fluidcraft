# Pipe flow example

Water at 20 °C flows up a bent pipe with a 10 mm bore: it enters the bottom end,
turns through the bends and leaves the top end. This is Fluidcraft's first
**Example case** (CONTEXT.md).

## Files

| File | What it is |
|---|---|
| `fluid.step` | The **Fluid region**: the pipe's bore, capped at both ends (20,580.4 mm³, millimetres, 9 faces) |
| `pipe.step` | The pipe's solid walls, for reference; not meshed |
| `example.json` | The case: face names, base run, variants and reference values ([definition](../../docs/examples.md#definition)) |

Nothing else is stored here. The named-region STL, the mesh and the solved results are
regenerated from these files by Fluidcraft:

~~~sh
fluidcraft example build examples/pipe --out <OUT> --ranks 4
~~~

This needs the OpenFOAM Foundation 14 environment and the STEP converter
(`solidcraft-cli`). `<OUT>/pipe.flc` opens in the app at Results.

## Case

- Faces: the bottom cap (z = 0) is `inlet`, the top cap `outlet`, the other seven
  faces `wall`. Each face is identified by its area and centre.
- **Base run** (solved): laminar, inlet 0.1 m/s along the bore (Re ≈ 1000), outlet at
  0 Pa gage, no-slip walls; 0.5 mm cells with 3 wall layers. It runs
  three flow-through times (V / Q ≈ 2.62 s each).
- **Transitional variant** (set up, not solved): laminar model at 0.25 m/s
  (Re ≈ 2500). This is in the transition range, so the flow after the bends may be
  unsteady.
- **Turbulent variant** (set up, not solved): k-omega SST at 1.0 m/s (Re ≈ 10,000),
  5 % inlet turbulence intensity, 0.7 mm mixing length and 5 wall layers with
  y+-insensitive wall functions ([wall treatment](../../docs/internal-flow.md#wall-treatment)).

The variants are scenarios in the document's simulation history. Select one, then run
Mesh and Solve to compare it with the base run.

## Reference values

These are the base run's values with their tolerances. They are recorded in
`example.json` and checked by every build:

| Quantity | Value | Tolerance |
|---|---|---|
| Pressure drop, inlet mean p minus outlet p | 0.01957 m²/s² (19.53 Pa at 998.2 kg/m³) | 3 % |
| Outlet mean velocity Q / A (mass-conservation sanity check) | 0.1003 m/s | 1 % |
| Largest \|U\| on the midplane section | 0.1850 m/s | 3 % |

Build evidence: OpenFOAM Foundation 14, 250,346 cells, 14 ranks, final write at 7.86 s (three flow-throughs). Measured 0.019582 m²/s², 0.100259 m/s and 0.184954 m/s; over the last half flow-through they changed by at most 0.0004 %. Rebuilt with the study-order stages builder (Results with Plane 1): the same values to five figures. The mesh has more cells than the "about 170,000" first estimated for 0.5 mm cells with 3 layers.

For comparison, a straight pipe of the same bore length (V / A ≈ 262 mm) has a fully
developed Poiseuille drop of 32 ν U L / D² ≈ 0.0084 m²/s². The measured drop is
higher because the flow develops from a flat inlet profile and turns through the bends.
These are numerical reference values for regression, not experimental validation.
The outlet velocity profile is not compared with laminar theory: at Re ≈ 1000 the
entrance length is about 0.05 Re D ≈ 500 mm, longer than the 262 mm bore, and the bends
drive secondary flow, so the profile never becomes parabolic. Theory is checked on
straight pipes instead (below).

## Solver verification

The internal-flow settings are checked on straight 10 mm pipes against theory
([verification](../../docs/internal-flow.md#straight-pipes-against-theory)):

| Case | Quantity | Measured error | Threshold ([contract](../../docs/verification.md)) |
|---|---|---|---|
| Laminar Poiseuille, Re = 100 | dp/dx vs 32 ν U / D² | −0.62 % | V1 |
| Laminar Poiseuille, Re = 100 | centreline speed vs 2 U | −0.68 % | V2 |
| Turbulent, Re = 10,000, k-omega SST, 60 D pipe, 35–50 D, 5 wall layers, Layer factor 1.2 | friction factor vs Blasius | −8.10 % (−5.98 % vs Haaland) | V4 |
| Turbulent: developed profile | max \|U\| change 35 → 50 D | +0.18 % | case precondition |
| Turbulent: wall y+ (yPlus function object) | min / mean / max | 2.32 / 2.41 / 6.19 | V5 |

The laminar errors were −0.42 % and −0.51 % with the earlier layers (last layer half a cell, about 0.63 mm in all); with the stack 0.45 of the cell (0.225 mm) they are −0.62 % and −0.68 % (145,200 cells).
The turbulent check uses the turbulent variant's wall layers (5 layers, Layer factor
1.2, growth 1.2; 715,200 cells). Its first cell centre sits at a measured mean y+ of
2.41, below the y+ 3–12 band, and the friction factor is 8.1 % below Blasius
(f = 0.02906 against 0.03162; Haaland 0.03091), within the unchanged 10 % tolerance.
With the earlier layers the first cell sat at y+ ≈ 3.9, inside that band, and the
friction factor was 8.7 % above Blasius. An earlier 30 D check measured +1.11 % between
18 and 27 D, where the flow was still developing.

## Licence

`fluid.step` and `pipe.step` are the Fluidcraft owner's own work, released under the
Apache License 2.0 with the rest of Fluidcraft ([LICENSE](../../LICENSE),
docs/adr/0003). Built examples carry the same statement in their `NOTICE`.
