# Boundary conditions are applied to surfaces, and walls are automatic

Naming surface regions in the STL and then assigning a type to each (ADR 0002) was a separate step that beginners did not understand, and established CFD tools do not ask for it.

A **Boundary condition** is applied directly to selected surfaces, through one dialog: Type, Units, Time, options, value, Apply. The first version has Velocity (normal; constant or fully developed), Volume flow rate (constant or fully developed), Mass flow rate, Pressure (gage or absolute, static) and Slip/Symmetry. The condition's name becomes the OpenFOAM patch name. Every surface without a flow condition is a no-slip, insulated wall automatically and is not listed in the tree. The outer faces of an External volume are the exception: they start as Slip/Symmetry, are listed, and Solve is blocked until they include an inlet and a pressure outlet. Otherwise a forgotten side would silently become a wind-tunnel wall. A fully developed value is the mean over the surface. Velocity and flow-rate values are positive into the fluid. Pressure is Gage or Absolute and Static or Total; Static maps to `pressureInletOutletVelocity` with a fixed pressure, Total to `totalPressure`. Solve is blocked when one surface has both a velocity or flow-rate condition and a pressure condition, and when a fluid body has an inflow but no pressure condition, and only warns when a fluid body has no flow conditions at all (a closed box), after solving when much flow re-enters through a pressure surface, or when one surface has both a velocity and a pressure condition. Conditions are drawn as coloured stripes with a legend. Turbulence is not set per inlet (ADR 0011).

## Considered options

- Keep named regions in the geometry: rejected; an extra step with no benefit to the user.
- List walls as a tree branch: rejected, to match established tools and keep the tree short.
- Block every study without a pressure condition: rejected; a closed box can be solved with a reference pressure.
- Only warn when an inflow has no pressure condition: rejected; incompressible flow would have nowhere to go, and a beginner would see a failed or meaningless run.
- Let a velocity and a pressure share a surface with a warning: rejected; OpenFOAM silently overrides the requested flow (1.145 times it in a test).
- Check pressure for the whole model instead of each fluid body: rejected; in a test, one body without a pressure condition made a healthy body's pressure 313 times too large without stopping.
- Require an outlet: rejected; a pressure condition anywhere is what the solve needs.

## Consequences

- More condition types (total pressure, component velocity, fans, periodic, heat transfer and others) are later features.
