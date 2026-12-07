# Validation and evidence

## Claim levels

- **Implemented:** behavior exists and software tests pass.
- **Numerically verified:** named cases agree with analytical or trusted numerical
  references under documented discretization and solver assumptions.
- **Experimentally validated:** named regimes agree with independent measurements,
  including uncertainty and model limitations.

None implies the next. Solver success, residual reduction and plots alone are not
engineering acceptance. Bound claims to tested geometry and regimes.

## Before implementation

Agree cases, quantities of interest, reference provenance, uncertainty and acceptance
thresholds on the issue before tuning. Approved verification cases and tolerances are in
[the verification contract](verification.md). Owner approval is required for physics, scope or
threshold changes; never loosen thresholds just to pass. Keep reference generation
independent from implementation where possible.

## Evidence record

Record reproducible sanitized commands, revision, versions, units, geometry scale,
domain/patch mapping, mesh settings, initial/boundary conditions, immutable material/model
snapshots, operating conditions and solver settings. Include expected/observed quantities,
tolerances with rationale, provenance and limitations. Use redistributable fixtures and
follow [privacy](privacy.md) for artifacts.

- Geometry/mesh: closedness, orientation, bounds/volume, domain selection, patches,
  quality and required layer coverage. Negative tests include malformed input, missing
  tools, incompatible versions and failed-tool error propagation.
- Flow: mass conservation, relevant momentum balances, analytical baselines and grid
  sensitivity; serial/parallel agreement where supported. Turbulence needs model and
  wall-treatment evidence. Residuals alone are insufficient.
- Pumps: head/flow, torque, hydraulic efficiency and pressure distributions against
  references. Flooded rotating-reference-frame tests do not qualify transient rotor–stator,
  entrained gas, cavitation or free surfaces.
- Transient/free-surface: time-step/grid sensitivity, phase-volume/mass conservation and
  reference agreement; qualify each physical model separately.
- Thermal/phase change: property validity, energy balance, coupling, phase consistency,
  pressure dependence and independent references for supported regimes.
- Performance: paired whole-case timings and numerical equivalence with sanitized hardware
  classes. Microbenchmarks do not establish accelerated CFD correctness or speedup.

## Acceptance

Provide expected/observed/pass-or-fail results and reproduction steps. State unavailable
real-tool checks explicitly. Reviewers inspect cases and evidence, not only CI status.
Publish validated examples only after accepted reference agreement; retain development
verification fixtures without overstating their status.

## Slip sides and advection

Numerical checks that two External flow settings have their physical effect (#161, #185,
docs/adr/0026): verification runs, not validation against experiment. They set no
docs/verification.md threshold and assert only #161's criteria: speed along a
Slip/Symmetry face, no flow through it, zero velocity on a wall, and a sharper wake with
second order than with first. The Courant number and the speed on the faces below are
measured and recorded here, not asserted.

~~~sh
cargo test --release --test external_settings_openfoam -- --ignored --nocapture --test-threads 1
~~~

`tests/external_settings_openfoam.rs` writes, meshes and solves the case through the
app's External flow writer, then measures with OpenFOAM's own function objects.
`FLUIDCRAFT_VERIFY_RANKS` (default 4) sets the rank count.

**Case.** OpenFOAM Foundation 14, `foamRun` (incompressibleFluid, PIMPLE), laminar, the
default fluid (ν = 1.4e-5 m²/s). A square cylinder, side D = 10 mm, spanning z = 5–25 mm,
centred at x = y = 0, in an External volume from (−40, −30, 0) to (120, 30, 30) mm.
Background cells 4 mm, the writer's surface refinement on the body (2–3 halvings), and a
`wake` refinement region from (−10, −15, 0) to (90, 15, 30) mm with 1 mm cells: 108 594
cells.

**Faces** (#182), set face by face as in the Boundary condition dialog: a Velocity of
0.3 m/s on x-min (Re = U D / ν ≈ 214), a static gage Pressure of 0 Pa on x-max, and on the
four faces along the flow (y-min, y-max, z-min, z-max) Slip/Symmetry or a No-slip wall
as each run below says.

**Solve settings** as the Solve dialog saves them (#183): Control with Fixed time step on,
Time step size 0.0005 s, the Stop time below, Time steps to run empty and Save interval
0.05 s (every saved time kept); Solution control → Advection as each run says. The test
builds them from the document's saved form,
`{"run_control": {"time_step": 0.0005, "stop_time": 0.2, "save_interval": {"seconds": 0.05}}}`
(plus `"advection": "first_order"` for first order).

### Slip faces carry the flow; walls hold it

Velocity on the four faces along the flow after 0.2 s (0.4 flow-through times of the
box), second-order advection, in three runs: Slip/Symmetry on all four (a new study's
faces), a No-slip wall on all four (a tunnel), and a No-slip wall on z-min alone with
Slip/Symmetry on the other three (a ground plane). Face values come from the boundary
conditions (`patchAverage` of `mag(U)`, and of the velocity component along the face
normal for the flow through it), as `slip` writes no face values to the saved field. The
speed ratio is the mean face speed over the inlet speed.

| Run | Face | Condition | Mean speed on the face | Speed ratio | Largest speed | Through the face |
|---|---|---|---|---|---|---|
| Slip on four | `yMin` | Slip/Symmetry | 0.3124 m/s | 104.1 % | 0.3455 m/s | 0 |
| | `yMax` | Slip/Symmetry | 0.3125 m/s | 104.2 % | 0.3455 m/s | 0 |
| | `zMin` | Slip/Symmetry | 0.3140 m/s | 104.7 % | 0.4206 m/s | 0 |
| | `zMax` | Slip/Symmetry | 0.3140 m/s | 104.7 % | 0.4204 m/s | 0 |
| Wall on four | all four | No-slip wall | 0 | 0 % | 0 | 0 |
| Ground plane | `yMin` | Slip/Symmetry | 0.3165 m/s | 105.5 % | 0.3650 m/s | 0 |
| | `yMax` | Slip/Symmetry | 0.3165 m/s | 105.5 % | 0.3650 m/s | 0 |
| | `zMin` | No-slip wall | 0 | 0 % | 0 | 0 |
| | `zMax` | Slip/Symmetry | 0.3282 m/s | 109.4 % | 0.4337 m/s | 0 |

With Slip/Symmetry the flow moves along the faces at about the inlet speed (a little above
it, accelerated past the body; more so with the ground plane, whose wall slows the flow
near z-min and pushes it up and to the sides) and none passes through them; on a wall the
face velocity is zero. The test asserts, for each Slip/Symmetry face, a mean speed above
zero and a largest speed through it below 1e-12 m/s, and, for each wall, a velocity of
exactly zero. The 1e-12 m/s is a round-off allowance, not a physical bound: `slip` removes
the normal component face by face, U − n (n · U), with n computed in double precision, so
what can remain is of the order of machine epsilon (2.2e-16) times the face speed, about
1e-16 m/s here; 1e-12 m/s leaves four orders of margin. Measured: exactly 0 on every face.

### Second order smears the wake less than first order

The same case with Slip/Symmetry on the four faces, run to 1.5 s (2.8 flow-through times)
with first and with second order. Measure: the largest vorticity magnitude |∇ × U|
(OpenFOAM's `vorticity` function object) on the cross-sections 1, 3 and 5 D behind the
body's rear face, the largest over the 11 saved times from 1.0 to 1.5 s so that one phase
of an unsteady wake does not decide it. The largest cross-stream speed |Uy| there is
printed alongside.

| Section (x) | Peak vorticity, first order | Second order | Second / first | Peak \|Uy\|, first order | Second order |
|---|---|---|---|---|---|
| 1 D (15 mm) | 93.2 1/s | 157.5 1/s | 1.69 | 0.016 m/s | 0.057 m/s |
| 3 D (35 mm) | 54.0 1/s | 112.9 1/s | 2.09 | 0.024 m/s | 0.114 m/s |
| 5 D (55 mm) | 37.4 1/s | 108.4 1/s | 2.89 | 0.013 m/s | 0.144 m/s |

With first order the peak vorticity falls by 60 % from 1 D to 5 D; with second order by
31 %, and the wake starts to swing across (|Uy| up to 48 % of the inlet speed at 5 D,
against at most 8 % with first order). The test asserts a higher peak with second order on
every section.

### Courant number

The largest Courant number U Δt / Δx at each run's final time, from OpenFOAM's
`CourantNo` function object (recorded, not asserted; the time step is fixed):

| Run | Largest Courant number |
|---|---|
| Slip on four, 0.2 s | 0.305 |
| Wall on four, 0.2 s | 0.322 |
| Ground plane, 0.2 s | 0.315 |
| First order, 1.5 s | 0.284 |
| Second order, 1.5 s | 0.299 |

**Limitations.** One mesh and one run length, so no grid or time-step sensitivity is
claimed; the comparison shows less numerical diffusion, not that either result is
accurate. 1.5 s is too short to call the shedding periodic, so no Strouhal number is
measured. The Courant number is recorded at the final time only.

### ADR 0026's condition

ADR 0026 says: "Second order is verified on the examples before release: the pipe
example and an external case solve to the same docs/verification.md thresholds as
before (#161), or the default is reconsidered."

- **Pipe:** Internal flow's velocity scheme is the same before and after #158: it was
  `div(phi,U) Gauss linearUpwind grad(U)` in `src/internal_flow.rs` before 73583aa, and
  `SolveSettings::fv_schemes` writes that same entry at the default. The pipe cases
  V1–V5 and the pipe example therefore solve exactly as before; they were not re-run
  for #161.
- **External:** no docs/verification.md threshold applies to an External flow case (V6,
  mass imbalance, is not enforced yet). The runs above solve with second order, and the
  comparison shows it keeps the wake sharper than first order.

Measured on 2026-12-07 with per-face conditions (#185): OpenFOAM 14, 4 ranks; about
22 min for all five runs on a desktop CPU, with another OpenFOAM run sharing it. The
four-face Slip and first- against second-order results are the same to the digits shown
as #161's run on 2026-12-06, when the sides were side groups.
