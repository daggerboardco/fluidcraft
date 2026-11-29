# Inlet turbulence is set once per scenario, not at each inlet

With k-omega SST, OpenFOAM needs fixed inflow values of k and omega at every inlet, but asking users for turbulence quantities at each inlet confuses beginners, and established CFD tools do not ask.

Boundary conditions have no turbulence fields. **Inlet turbulence** is set once per Scenario in the Solve dialog (Physics, advanced): turbulence intensity, default 5 %, with k = ½ (I·|U|)² as established CFD tools define it. For internal flow, omega comes from a length scale, Automatic (0.07 × the inlet's hydraulic diameter) or a fixed value: omega = √k / (0.09^0.25 · length scale). For external flow, the box face says nothing about the flow, so omega comes from a turbulent-to-laminar viscosity ratio, default 100: omega = k / (ratio · ν). Fluidcraft writes fixed k and omega at velocity and flow-rate inlets, `inletOutlet` with the same inflow values at pressure openings, and a calculated turbulent viscosity. No lower limit is applied to k or omega inside the model.

## Considered options

- Turbulence fields on each inlet: rejected; rarely needed and confusing.
- Leave k and omega free (zero gradient) at inlets: rejected; incoming turbulence would be uncontrolled.
- OpenFOAM's intensity definition (k = 1.5 (I·|U|)², three times higher): rejected, so a 5 % intensity means what users of established CFD tools expect. (Revised 2026-11; it was the choice before.)
- The box face's hydraulic diameter for external flow: rejected; inflow turbulent viscosity grows with the box, thousands of times the laminar value, against published free-stream guidance.
- Body-length ambient values with a lower limit on omega: rejected; in a 3D bluff-body test the limit held omega high in the wake, cut drag by 7 % and stopped convergence. Without the limit, body-length values, a 1 % / ratio 10 setting and the ratio-100 default gave drag within 0.8 % of each other.

## Consequences

- Inlet values matter little for long internal flows and more for short domains, jets and external flow; the setting stays available for those cases.
