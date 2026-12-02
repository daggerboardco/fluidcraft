# Flooded centrifugal pump: study definition and what blocks validation (for #13)

Status: **plan for the owner; validation stays blocked**. docs/reference-evidence.md
found no measured pump dataset with complete geometry, uncertainty and clear reuse terms
(its candidates [4] and [5] each lack something). This page fixes the definitions a pump
study must use, so that a numerical case study now and a validation later compare the
same quantities, and lists exactly what the owner must obtain.

## Definitions (to fix before any run)

| Quantity | Definition | From the solver |
|---|---|---|
| Flow rate Q | volume flow through the outlet station | outlet patch flux |
| Total pressure rise | mass-flow-weighted p_t at the outlet station − at the inlet station, p_t = p + ½ ρ \|U\|² | `surfaceFieldValue` on the station faces (total pressure field) |
| Head H | rise / (ρ g) | — |
| Shaft torque T | moment of pressure and viscous forces on the impeller walls about its axis | `forces` function object, both parts summed |
| Hydraulic efficiency η | ρ g Q H / (T ω) | — (`scripts/pump_performance.py`) |
| Stations | inlet: 2 pipe diameters upstream of the eye; outlet: 2 diameters downstream of the volute throat (or where the reference measured) | must match the reference's tap positions |

`scripts/pump_performance.py` does the arithmetic from those numbers, states its units
and refuses impossible inputs (tested).

## Numerical case study (agent work once Draft 1 of #15 exists)

A steady MRF run on an open pump geometry is a **numerical case study, not validation**:
it shows the workflow and mesh sensitivity, not agreement with a real pump.

1. Geometry: an openly licensed pump model whose rights allow use (none chosen yet;
   [4]'s geometry is incomplete). Fluidcraft must not invent CAD (reference-evidence).
2. One operating point (best-efficiency flow), water at 20 °C, k-omega SST.
3. Three meshes (the V3 procedure in docs/verification.md); report H, T, η per mesh and
   whether they converge monotonically.
4. Conservation: mass through the stations; torque from the impeller equals the change of
   angular momentum flux through the rotating zone's boundary within a stated limit.

## What the owner must decide or obtain

1. A pump with **complete geometry** (impeller, volute or diffuser, clearances, inlet
   and outlet, tap locations), its **operating speed and flow points**, and **measured
   head, torque or shaft power, and efficiency with uncertainty**, under reuse terms
   that allow committing a fixture (or a decision to keep it private).
2. Whether to ask [4]'s authors for the missing geometry and uncertainty, or [5]'s for
   the licence conflict and the electrical-versus-hydraulic efficiency.
3. Acceptance tolerances per quantity (head, torque, efficiency) before any comparison.
4. Whether a numerical case study on an open geometry is wanted before a dataset exists.
