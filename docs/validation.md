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
