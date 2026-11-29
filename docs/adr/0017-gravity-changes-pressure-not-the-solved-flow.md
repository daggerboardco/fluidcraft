# Gravity is applied through the pressure, not as a force in the solver

Users expect gravity to matter: a draining tank, a siphon, two openings at different heights. With one constant density and no heat transfer, the weight of the fluid only adds a hydrostatic pressure; flow is changed only through the pressures set at openings.

Gravity is a Solve dialog setting, off by default, with a direction (default −Z) and 9.80665 m/s². Fluidcraft solves the flow with the hydrostatic part taken out of the pressure, converts each Pressure condition for its height (p − ρ g·h), and adds ρ g·h back to the pressure shown in results. Each Pressure condition states what is outside it: the same fluid, so the pressure changes with height, or a different one, so it is uniform over the surface. Solve warns when liquid openings into air are at different heights, because the free surface between them is not modelled. This is how established tools treat constant-density flow, and OpenFOAM's own buoyant solvers convert pressure conditions the same way.

## Considered options

- OpenFOAM's `buoyancyForce` as a force in the momentum equation: rejected. In tests a closed box of still water reached 1.9 m/s, and two openings at the same pressure split the flow 70/30 instead of 50/50 without converging.
- A p_rgh solver (isothermalFluid): rejected for now; it works but is a different, larger solver path.
- Switching gravity on for liquids and off for gases: rejected; no established tool does this, and what matters is the fluid outside each opening.

## Consequences

- Results show pressure including height. A "without height" pressure can be added later.
- Buoyancy (warm fluid rising) needs heat transfer and a different solver; it is a later feature.
