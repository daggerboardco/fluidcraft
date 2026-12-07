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

Numerical checks that two External flow settings have their physical effect (#161,
docs/adr/0026): verification runs, not validation against experiment. They set no
docs/verification.md threshold; each asserts only the effect named below.

~~~sh
cargo test --release --test external_settings_openfoam -- --ignored --nocapture --test-threads 1
~~~

`tests/external_settings_openfoam.rs` writes, meshes and solves the case through the
app's External flow writer, then measures with OpenFOAM's own function objects.
`FLUIDCRAFT_VERIFY_RANKS` (default 4) sets the rank count.

**Case.** OpenFOAM Foundation 14, `foamRun` (incompressibleFluid, PIMPLE), laminar, the
default fluid (ν = 1.4e-5 m²/s). A square cylinder, side D = 10 mm, spanning z = 5–25 mm,
centred at x = y = 0, in an External volume from (−40, −30, 0) to (120, 30, 30) mm.
Inlet (x minimum) 0.3 m/s, so Re = U D / ν ≈ 214; outlet (x maximum) 0 Pa. Background
cells 4 mm, the writer's surface refinement on the body (2–3 halvings), and a `wake`
refinement region from (−10, −15, 0) to (90, 15, 30) mm with 1 mm cells: 108 594 cells.
Time step as the writer generates it (adaptive, maximum Courant number 1). Run control
is not in the setup yet (#160), so each run edits only the generated `controlDict`:
`endTime` as below, `writeInterval` 0.05 s and `purgeWrite` 0.

### Slip sides carry the flow; walls hold it

Velocity on the three side groups after 0.2 s (0.4 flow-through times of the box),
second-order advection, the same case with every side group Slip/Symmetry (the
default) and then every side group a wall. Face values come from the boundary
conditions (`patchAverage` of `mag(U)`, and of the velocity component along the face
normal for the flow through it), as `slip` writes no face values to the saved field.

| Side group | Slip: mean speed on the faces | Slip: largest | Slip: through the face | Wall: largest speed |
|---|---|---|---|---|
| `lowerWall` (y min) | 0.3124 m/s (104 % of inlet) | 0.3451 m/s | 0 | 0 |
| `upperWall` (y max) | 0.3125 m/s (104 %) | 0.3451 m/s | 0 | 0 |
| `sideWalls` (z ends) | 0.3138 m/s (105 %) | 0.4206 m/s | 0 | 0 |

With Slip the flow moves along the side faces at about the inlet speed (a little above
it, accelerated past the body) and none passes through them; with walls the face
velocity is zero. The test asserts a mean above half the inlet speed and no flow
through the faces for Slip, and exactly zero for walls.

### Second order smears the wake less than first order

The same case with Slip sides, run to 1.5 s (2.8 flow-through times) with first and with
second order. Measure: the largest vorticity magnitude |∇ × U| (OpenFOAM's `vorticity`
function object) on the cross-sections 1, 3 and 5 D behind the body's rear face, the
largest over the 11 saved times from 1.0 to 1.5 s so that one phase of an unsteady wake
does not decide it. The largest cross-stream speed |Uy| there is printed alongside.

| Section (x) | Peak vorticity, first order | Second order | Second / first | Peak \|Uy\|, first order | Second order |
|---|---|---|---|---|---|
| 1 D (15 mm) | 93.5 1/s | 160.2 1/s | 1.71 | 0.016 m/s | 0.053 m/s |
| 3 D (35 mm) | 54.1 1/s | 115.4 1/s | 2.13 | 0.024 m/s | 0.090 m/s |
| 5 D (55 mm) | 37.4 1/s | 91.4 1/s | 2.44 | 0.013 m/s | 0.125 m/s |

With first order the peak vorticity falls by 60 % from 1 D to 5 D; with second order by
43 %, and the wake starts to swing across (|Uy| up to 42 % of the inlet speed at 5 D,
against 8 % with first order). The test asserts a higher peak with second order on
every section.

**Limitations.** One mesh and one run length, so no grid or time-step sensitivity is
claimed; the comparison shows less numerical diffusion, not that either result is
accurate. 1.5 s is too short to call the shedding periodic, so no Strouhal number is
measured. Internal flow was already written with second order before #158 (the same
`Gauss linearUpwind grad(U)`), so the pipe cases V1–V5 in docs/verification.md are
unaffected by the new default.

Measured on 2026-12-06: OpenFOAM 14, 4 ranks; about 1.5 min for the two 0.2 s runs and
6 min for the two 1.5 s runs on a desktop CPU.
