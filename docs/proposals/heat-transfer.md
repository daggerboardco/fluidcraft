# Heat exchangers and phase change: milestones (proposal for #16)

Status: **plan for the owner to approve; no code now**. Fluidcraft is isothermal today
(docs/validation.md; CONTEXT.md: heat transfer comes later and reuses the body material
assignments). This plan separates sensible heat from phase change, names the solvers,
the property sources and the evidence each milestone must show before it is called
verified, and lists the limits that stay out.

## M1 — Sensible heat in the fluid

Temperature as a transported quantity in a single-phase liquid or gas; walls at a fixed
temperature or heat flux; no solids solved.

- **OpenFOAM 14:** the `fluid` solver module (`foamRun -solver fluid`, energy equation,
  `physicalProperties` with a thermophysical model), Boussinesq or variable density.
- **Setup:** temperature on inlets; wall conditions *Fixed temperature*, *Heat flux*,
  *Insulated* (the default, as walls are "insulated" today); temperature initial
  condition (#151 already holds the place); Solve dialog's Heat transfer switch (#153).
- **Properties:** cp and thermal conductivity per material (the Default library's
  tables, #66/#114, already carry them for many fluids; gaps are listed in
  docs/materials).
- **Verification (proposed, owner sets tolerances):** laminar pipe with constant wall
  heat flux, developed Nusselt number 4.36; constant wall temperature, 3.66; the thermal
  entrance (Graetz) profile; an energy balance per run: heat in through walls = ṁ cp ΔT
  out of the outlet, as a printed residual in the Summary.

## M2 — Conjugate heat transfer (solids and fluids together)

Heat through solid bodies into the fluid: heat sinks, exchanger walls, cooled parts.

- **OpenFOAM 14:** multi-region `foamMultiRun` with `fluid` and `solid` modules,
  interfaces coupled with `coupledTemperature` conditions.
- **Setup:** solids are already assigned materials (#149); their conductivity and
  specific heat become used; heat sources in solids (a power in W, a heat flux).
- **Mesh:** one mesh per region from the same geometry (snappyHexMesh per region, or
  `splitMeshRegions`); conformal interfaces.
- **Verification:** a 1-D composite wall (analytic temperature profile); a laminar
  annulus heated through an inner solid tube against the conjugate correlation; energy
  balance across every fluid–solid interface (heat leaving the solid = heat entering the
  fluid, to round-off).

## M3 — Heat exchangers

Two fluids separated by walls: shell-and-tube, plate, counterflow tube-in-tube.

- Builds on M2 with two fluid regions of different materials (CONTEXT.md: bodies of
  different fluids come later; this is where).
- **Verification:** a counterflow double-pipe exchanger against the effectiveness–NTU
  relation (from the computed overall heat transfer coefficient); energy balance between
  the two streams.

## M4 — Phase change (boiling, condensation)

Liquid and its vapour with mass transfer at the interface: evaporators, condensers,
steam.

- **OpenFOAM 14:** `multiphaseEuler` with thermal phase change and wall boiling models,
  or VoF with a phase-change model for resolved interfaces; the choice depends on the
  regime (bubbly flow vs film condensation) and is part of this milestone's decision.
- **Properties:** pressure-dependent saturation (temperature, latent heat, densities on
  both sides) for water and steam from IAPWS-IF97 / IAPWS-95 data; the Default library's
  CoolProp-derived tables (#66) give a redistributable route for those properties.
- **Verification:** Nusselt film condensation on a vertical plate; a 1-D Stefan problem;
  a published boiling channel with measured void fraction, if one with reuse terms is
  found (docs/reference-evidence.md lists none yet).
- **Out until separately approved:** critical heat flux, cavitation, flashing,
  non-condensable gases, supercritical states.

## Decisions for the owner

1. Approve the order M1 → M2 → M3 → M4, or move M2 (conjugate) first.
2. The verification cases above and their tolerances (set before any tuning,
   docs/validation.md).
3. For M4: which regime first (bubbly boiling or film condensation), which sets the solver.
4. Whether M1 may ship as "Heat transfer (sensible, fluid only)" in the Solve dialog
   before solids conduct.
