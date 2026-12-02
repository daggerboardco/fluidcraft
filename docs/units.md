# Default units

The unit each quantity starts in, for each **Unit system** (see CONTEXT.md and ADR 0007, 0016). The value fields have their own unit selector, so any of these can be changed per field (not yet the slice offset, in the study's length unit); Preferences → Units changes the defaults. Values are always stored in SI. Setup and Results use the same defaults.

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

Also offered in the unit selectors: rad/s for rotational speed; kPa and bar for pressure; L/s, m³/h and m³/s for volume flow; Pa·s for dynamic viscosity; litres for volume.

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
