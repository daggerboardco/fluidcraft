# Default units

The unit each quantity starts in, for each **Unit system** (see CONTEXT.md and ADR 0007, 0016). The value fields have their own unit selector, so any of these can be changed per field (not yet the Plane offset, in the study's length unit); Preferences → Units changes the defaults, and under This study the open study's Unit system, which is saved with the study and only changes what is shown and typed (the model keeps its size). Values are always stored in SI. Setup and Results use the same defaults.

In the foot and inch systems, pressure and volume flow follow the fluid: gases start in in H₂O and cfm, liquids in psi and gpm. Changing the fluid can change that default (ADR 0016); a field that holds a value keeps the unit it is shown in, as part of the same Edit material command (Undo puts both back), and a field with no value entered (an outlet still at 0 Pa, a new outlet, the Environment pressure at 101 325 Pa) follows the new default.

| Quantity | mm | cm | metre | foot | inch, °F | inch, °C |
|---|---|---|---|---|---|---|
| Length | mm | cm | m | ft | in | in |
| Velocity | m/s | m/s | m/s | m/s | m/s | m/s |
| Pressure (gage or absolute, stated in the field's label) | Pa | Pa | Pa | in H₂O (gas), psi (liquid) | in H₂O (gas), psi (liquid) | in H₂O (gas), psi (liquid) |
| Volume flow rate | L/min | L/min | m³/s | cfm (gas), gpm (liquid) | cfm (gas), gpm (liquid) | cfm (gas), gpm (liquid) |
| Mass flow rate | g/s | g/s | kg/s | lb/s | lb/s | lb/s |
| Temperature | °C | °C | °C | °F | °F | °C |
| Temperature difference | K | K | K | °F | °F | K |
| Density | kg/m³ | kg/m³ | kg/m³ | lb/ft³ | lb/in³ | lb/in³ |
| Dynamic viscosity | mPa·s | mPa·s | mPa·s | cP | cP | cP |
| Kinematic viscosity | mm²/s | mm²/s | m²/s | ft²/s | in²/s | in²/s |
| Turbulent kinetic energy | m²/s² | m²/s² | m²/s² | m²/s² | m²/s² | m²/s² |
| Specific dissipation rate (ω) | 1/s | 1/s | 1/s | 1/s | 1/s | 1/s |
| Turbulence intensity | % | % | % | % | % | % |
| Turbulence length scale | mm | cm | m | ft | in | in |
| Force | N | N | N | lbf | lbf | lbf |
| Moment | N·m | N·m | N·m | lbf·ft | lbf·in | lbf·in |
| Area | mm² | cm² | m² | ft² | in² | in² |
| Volume | mm³ | cm³ | m³ | ft³ | in³ | in³ |
| Rotational speed | rpm | rpm | rpm | rpm | rpm | rpm |
| Gravity | m/s² | m/s² | m/s² | m/s² | m/s² | m/s² |
| Wall shear stress | as pressure | as pressure | as pressure | as pressure | as pressure | as pressure |
| Heat flux | W/m² | W/m² | W/m² | Btu/(h·ft²) | Btu/(s·in²) | W/in² |
| Total heat | W | W | W | Btu/h | Btu/s | W |
| Film coefficient | W/(m²·K) | W/(m²·K) | W/(m²·K) | Btu/(h·ft²·°F) | Btu/(s·in²·°F) | W/(in²·K) |
| Thermal conductivity | W/(m·K) | W/(m·K) | W/(m·K) | Btu/(h·ft·°F) | Btu/(s·in·°F) | W/(m·K) |
| Specific heat | J/(kg·K) | J/(kg·K) | J/(kg·K) | Btu/(lb·°F) | Btu/(lb·°F) | J/(kg·K) |
| y+, Reynolds number | no unit | no unit | no unit | no unit | no unit | no unit |

Also offered in the unit selectors: rad/s for rotational speed; kPa and bar for pressure; L/s, m³/h and m³/s for volume flow; kg/min, kg/hr, lb/min and lb/hr for mass flow rate; Pa·s for dynamic viscosity; litres for volume.

## A STEP file's length unit

A STEP file that states its length unit sets the **Unit system** of a new study made with it (ADR 0007, #173); otherwise the study starts in the Startup length units (Preferences → Units). The unit is the one the file's representation contexts assign (`GLOBAL_UNIT_ASSIGNED_CONTEXT`), not a unit that appears elsewhere in the file:

| The file states | Unit system |
|---|---|
| `SI_UNIT(.MILLI.,.METRE.)` | mm |
| `SI_UNIT(.CENTI.,.METRE.)` | cm |
| `SI_UNIT($,.METRE.)` | metre |
| `CONVERSION_BASED_UNIT('FOOT', …)` (0.3048 m) | foot |
| `CONVERSION_BASED_UNIT('INCH', …)` (25.4 mm) | inch, °F; inch, °C when that is the Startup length units |
| another unit (micrometre, mil), contexts with different units, or none | the Startup length units |

A converted unit is known by its conversion factor when it leads to a metre (written as a simple `LENGTH_MEASURE_WITH_UNIT` or `MEASURE_WITH_UNIT`, or as the complex `(LENGTH_MEASURE_WITH_UNIT()MEASURE_WITH_UNIT(…))`), else by its name. Inches give inch, °F, as a file in inches usually comes with US customary units (the system the older "us" preference named), unless the user's Startup length units are already inch, °C; this choice awaits the owner's confirmation. The status area says where a new study's system came from ("Unit system: inch, °F, from the length unit part.step states (in).").

Only a study made with its model in the New case dialog counts as new: a study created blank keeps its Unit system when its first model, a STEP file, is imported later (as does any study that imports a STEP model; ADR 0007 sets the system of a new study only). Whether a study with no model yet should count as new awaits the owner's decision.

### The model's size

Whatever the Unit system, a STEP model whose file states its length unit is imported at the size the file states. The app's scale is that of the numbers the STEP converter writes for the file, which depends on how the unit is stated (measured with solidcraft-cli 0.52.0; the ignored test `the_converter_writes_what_the_reader_says` checks it against the fixtures in `tests/fixtures/step-units`):

| The unit is stated as | The converter writes | Scale |
|---|---|---|
| an `SI_UNIT` with any prefix (mm, cm, m, µm, km…) | millimetres at the stated size | mm |
| a conversion factor written as a simple `LENGTH_MEASURE_WITH_UNIT(…)` or `MEASURE_WITH_UNIT(…)`, or a complex instance whose first subtype holds the factor | millimetres at the stated size | mm |
| a conversion factor written as the complex `(LENGTH_MEASURE_WITH_UNIT()MEASURE_WITH_UNIT(…))` | the file's own numbers | the stated unit |
| a unit known only by its name (`'INCH'`, `'FOOT'`, no factor) | the file's own numbers | the stated unit |
| no length unit | the file's own numbers | the study's length unit on a first import; a replacement keeps the model's unit |

A unit Fluidcraft does not offer as a Unit system (micrometre, kilometre, mil) or several units in different contexts leave the study's Unit system as it is, but the model is still imported at its stated size when the scale can be told (the converter converts them all); when it cannot (a unit known only by a name Fluidcraft does not know, or several contexts of which one is written as its own numbers), the rule for a file with no length unit applies. A replacement import that changes the model's size says so ("part.step is read at the size it states, in millimetres (mm); the previous model was read in inches (in)."); Undo puts the previous model and its scale back. Because the scale rests on how the converter writes a stated unit, importing such a file with a converter other than the checked version (`CHECKED_CONVERTER`, 0.52.0), or one whose `--version` cannot be read, says to check the model's dimensions ("Check the model's dimensions: the STEP converter is version 0.53.0, and the size of a model whose file states its unit was checked with version 0.52.0."); when the ignored test passes with a newer converter, that version becomes the checked one. A study saved before #173 reopens with its model's scale as saved, and Model unit… says when that is not the size its file states and which unit gives it.

At most the first 64 MiB of the file and, for a file larger than 80 MiB, its last 16 MiB (where many exporters write the contexts) are read for its unit. A file that large in which no unit is found in the parts read is imported at the millimetre scale, as a file that states its unit almost always does, and the study keeps its Unit system; for a new study the status says why.

## Display

- Gage or absolute belongs in the label ("Gage pressure: 120 Pa"), never in the unit symbol (NIST SP 811 §7.4). The outlet pressures are gage ("Outlet gage pressure for outlet [Pa]"), relative to the Environment pressure; the Environment pressure is absolute ("Pressure (absolute)").
- Outlet pressures are static pressures, stored in Pa. The incompressible solver works in kinematic pressure, p/ρ (m²/s²): the case's `0/p` gets the pressure divided by the Scenario fluid's density at the Environment, the density its transport properties are written with. A pressure stays as entered when the fluid changes; the kinematic value written to the case follows the new density. Results show the solver's p multiplied by that density (from the case's `fluidcraft-material.json`) as static gage pressure, "p (gage)", in a pressure unit with the legend's selector; a case without that file shows "p (kinematic)" in m²/s², and so does one whose file cannot be read, with a note saying why. m²/s² is never a setup unit.
- One unit per result legend or table column, never switched automatically between values (NIST SP 811 §7.9; SI Brochure §5.4.4).
- A space between number and unit, including °C (SI Brochure §5.4).
- A converted value keeps only the digits the original justifies (NIST SP 811 App. B.7.2).

## Sources

- BIPM, *The International System of Units (SI)*, 9th edition, V4.01 (June 2026): §2.3.1, §2.3.4, §5.4, Table 8.
- NIST Special Publication 811 (2008 edition), *Guide for the Use of the International System of Units*: §5.2, §7.4, §7.9, §8.1, Appendix B.
- NIST Special Publication 330 (2019 edition).
- Regulation (EU) No 547/2012 (water pumps), No 1253/2014 (ventilation units) and No 327/2011 (fans), Annex I definitions.
- US Department of Energy, *Improving Fan System Performance* (2003) and *Improving Pumping System Performance* (2006) sourcebooks: cfm, in. wg and gpm.

The defaults for heat quantities, the foot and inch systems' choices and viscosity in mPa·s are product decisions: the sources allow them but do not prescribe them.
