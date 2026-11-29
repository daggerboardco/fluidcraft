# Default units suit the size of typical values

ADR 0007 stores every value in SI and lets each study choose a unit system. Each quantity still needs a starting unit, and the coherent SI unit is often a poor one for small models: a 10 mm pipe at 0.1 m/s carries 0.0000079 m³/s.

Defaults follow the SI Brochure and NIST SP 811: SI units or units accepted with the SI, chosen so typical values fall roughly between 0.1 and 1000. Lengths start in mm and velocity in m/s. In the metric systems pressure is in Pa, temperature in °C with differences in K, volume flow in L/min for the mm and cm systems and m³/s for the metre system, and dynamic viscosity in mPa·s. Rotational speed is in rpm, with rad/s selectable. The foot and inch systems use US customary units; their pressure and volume flow follow the fluid (in H₂O and cfm for gases, psi and gpm for liquids). The full table is docs/units.md. Setup and Results use the same defaults, and each legend or table column keeps one unit.

## Considered options

- Coherent units of the length unit (for example g/mm³ and mm³/s in the mm system): rejected; values fall far outside a readable range.
- SI everywhere (m³/s, Pa·s, rad/s): rejected; small flows and common fluids give awkward numbers, and rotating machinery is specified in rpm.
- kPa or bar for pressure: rejected as defaults; NIST discourages introducing bar, and typical pressure drops read well in Pa. Both stay selectable.
- One US pressure and flow unit for every fluid: rejected; air flow is stated in cfm and in H₂O, liquid flow in gpm and psi.

## Consequences

- The default pressure and flow unit in the foot and inch systems depends on the scenario's fluid, so it can change when the fluid changes; values already entered keep their own unit.
- Heat-transfer units are recorded now so results stay consistent when heat transfer is added.
