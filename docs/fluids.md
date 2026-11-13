# Temperature-aware isothermal fluids

Evaluate: fluidcraft fluid --name water --temperature-k 293.15
Create: fluidcraft new water-case --fluid water --temperature-k 293.15
Then use normal mesh, solve and results commands. Geometry options combine with fluids.

Custom definitions: --fluid-file definition.json on new, or fluid --definition definition.json --temperature-k 300. Follow data/fluids JSON schema.
Overrides: --fluid-overrides overrides.json with optional density_kg_m3/dynamic_viscosity_pa_s and mandatory reason. Overrides cannot bypass temperature limits. Invalid material inputs fail before case creation.

Units: kg/m3, Pa s, K, Pa. Kinematic viscosity is mu/rho in m2/s. Full definition, evaluated values and overrides are saved in fluidcraft-material.json; constant/transportProperties receives them. Solves never reread external tables. Existing cases and commands without fluid options retain historical defaults. Explicit case regeneration opts into a new definition.

## Definitions and limits

All tables assume 101325 Pa reference pressure, not local solver pressure. Linear interpolation; no extrapolation.

- water: H2O, 278.15–368.15 K.
- dry_air: dry-air mixture, 253.15–373.15 K; fixed-reference-density incompressible approximation, not humid/compressible air.
- therminol_66: named synthetic heat-transfer oil, 293.15–473.15 K, not generic oil.
- liquid_sodium: Na, 400–1000 K; no electromagnetic, chemical or oxide-film models.

single_phase_min_k/max_k define conservative supported envelopes, not a phase diagram. Air has a narrow model envelope. Therminol uses fit minimum and manufacturer 345 C bulk operating limit, not asserted freezing/boiling points. Water avoids freezing/boiling; sodium uses cited fusion/boiling observations. Sample ranges further restrict evaluation. Custom authors must establish composition, pressure and single-phase range. No phase-transition calculation is provided.

## Provenance

CoolProp 7.2.0 is a generation-only MIT dependency; notice in LICENSES/CoolProp.txt. No runtime dependency added. Run scripts/generate_fluid_tables.py in an isolated environment with that version. Tables record exact revision/backend; generator reports midpoint interpolation deviation. Data originates from MIT implementation, not redistributed manufacturer PDFs or a NIST database.

Sources: CoolProp v7.2.0 HEOS Water/Air, incompressible T66/LiqNa; Eastman Therminol 66 description (345 C bulk limit); NIST sodium phase observations (370.96 K fusion, 1156 K boiling).

Maximum midpoint relative deviations density/viscosity: water 1.90e-6/1.96e-4; air 3.94e-6/6.22e-7; Therminol 1.02e-7/1.16e-3; sodium 2.97e-8/3.45e-6. These measure interpolation, not physical uncertainty or independent validation.

Constant properties for isothermal Newtonian flow only. No solved temperature, thermal transport, multiphase, cavitation or newly validated CFD regime. Residual diagnostics are not accuracy.

## Regeneration safety

Regenerating a material case requires explicit fluid selection; reverting silently to
historical defaults is rejected. Cases containing physicalProperties or
thermophysicalProperties are rejected before writes because Foundation 14 prioritizes
those dictionaries over transportProperties. Use a fresh case rather than silently
replacing custom property models. For the selected constant-viscosity model OpenFOAM
consumes nu; rho and mu are consistent recorded metadata, not additional independently
consumed momentum properties.

Source-confidence limits: the sodium entry is CoolProp's liquid-sodium fit. Its
original experimental bibliography is not established here; it is not independently
validated reference data. Therminol's freezing point is unknown in this definition;
its envelope minimum is not a freezing point. Out-of-table temperatures are rejected
without claiming that a phase transition necessarily occurred.
