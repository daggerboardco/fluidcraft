# STEP length-unit fixtures (#173)

Each file is `examples/pipe/fluid.step` (the pipe example's fluid region, 77.678 ×
10 × 212.678 in its own numbers) with only its length unit stated another way. The
geometry is unchanged, so a file is meant at 77.678 of its unit across.

| File | The unit `#5` the context assigns | Reader | STEP converter writes |
|---|---|---|---|
| `inch-factor.step` | `CONVERSION_BASED_UNIT('INCH',#9001)`, `#9001=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#mm)` | inch | millimetres |
| `inch-complex.step` | as above, `#9001=(LENGTH_MEASURE_WITH_UNIT()MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#mm))` | inch | its own numbers |
| `inch-complex-reversed.step` | as above, `#9001=(MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#mm)LENGTH_MEASURE_WITH_UNIT())` | inch | millimetres |
| `inch-name-only.step` | `CONVERSION_BASED_UNIT('INCH',#9001)`, no `#9001` | inch | its own numbers |
| `foot-factor.step` | `CONVERSION_BASED_UNIT('FOOT',#9001)`, factor 304.8 mm | foot | millimetres |
| `micrometre.step` | `SI_UNIT(.MICRO.,.METRE.)` | not offered | millimetres |
| `two-contexts.step` | millimetres; a second context, which no shape uses, assigns inches | several | millimetres (the shape's context) |
| `no-unit.step` | no context assigns a unit | none | its own numbers |

The converter column was measured with solidcraft-cli 0.52.0. The tests
`step_units::tests::the_fixtures_state_what_their_names_say` and, with the converter on
PATH, `step_units::tests::the_converter_writes_what_the_reader_says` (ignored by default)
check both columns.
