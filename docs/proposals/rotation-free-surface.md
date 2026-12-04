# Transient rotation and free surface: proposed child issues (for #15)

Status: **draft child issues for the owner to approve before they are filed**. #15 says
it must be split into bounded child issues before any implementation; filing issues is an
outward step the owner approves. Each draft below is written to be copied as an issue.
OpenFOAM 14 names are the Foundation's; check each against the installed release when
the work starts.

---

### Draft 1 — Steady rotating reference frame (MRF) for flooded pumps

**Outcome:** a rotating zone around an impeller, solved steadily in its rotating frame,
for head, torque and efficiency at one operating point.

- OpenFOAM 14: `incompressibleFluid` with an MRF source on a cell zone (`MRFProperties`
  or the fvModels equivalent in the release), zone made by snappyHexMesh from a closed
  rotating-region surface.
- Setup: Rotating region (a body or a cylinder the user sizes), axis, speed in rpm
  (CONTEXT.md: rotational speed in rpm).
- Verification: a Taylor–Couette annulus (inner cylinder in the rotating zone) against
  the analytic laminar velocity and torque; zero-flux consistency across the zone
  boundary; torque balance.
- Excludes: transient rotor–stator interaction, cavitation, free surfaces.
- Depends on: #10/#12 (workflow, contract), #13 (the pump study that uses it).

### Draft 2 — Transient rotor–stator with a sliding interface

**Outcome:** the impeller mesh actually turns, so blade-passing pressure pulsations and
time-averaged performance are resolved.

- OpenFOAM 14: a moving-mesh solver run with a rotating mesh zone and non-conformal
  coupling between the rotating and stationary regions (the Foundation's
  non-conformal coupled patches; AMI in older releases).
- Setup: the same rotating region as Draft 1; time step from a chosen fraction of a
  blade passage; averaging window after start-up.
- Verification: a rotating cylinder in a stationary annulus (transient matches Draft 1's
  steady answer once settled); flux conservation across the sliding interface each step;
  time-step and averaging-window sensitivity (docs/reference-evidence.md method item 4).
- Excludes: cavitation, free surface, fluid–structure interaction.
- Depends on: Draft 1.

### Draft 3 — Free surface (volume of fluid) for tanks and reservoirs

**Outcome:** liquid and air separated by a moving interface: filling, draining, sloshing,
a reservoir's level.

- OpenFOAM 14: the incompressible VoF solver module (two immiscible phases, interface
  capturing), gravity on (#154 already handles gravity through the pressure for single
  phase).
- Setup: two fluid materials, an initial level (initial conditions per region, #151), an
  open top (total pressure, inflow of air only), contact angle on walls (later).
- Verification: hydrostatic tank at rest (pressure = ρ g h, interface stays flat, no
  spurious velocity above a stated limit); the classic dam break against Martin & Moyce
  (1952) front position (check the dataset's reuse terms); volume conservation of the
  liquid to solver tolerance.
- Excludes: entrained gas, bubbles below mesh resolution, phase change (#16 M4).

### Draft 4 — Free surface with rotation (stirred tanks, pump inlets with a free level)

**Outcome:** Drafts 2 and 3 together; vortex formation at intakes.

- Depends on: Drafts 2 and 3, and a reference with measured surface shape or vortex
  depth whose reuse terms allow comparison.
- Verification: a rotating tank's paraboloid surface (solid-body rotation:
  z = ω² r² / 2g) as the first check.

### Draft 5 — Documented limits: entrained gas and operating regimes

**Outcome:** the app says, before Solve, when a setup is outside what Drafts 1–4 verify
(gas fraction in a single-phase pump, cavitation risk from a pressure below vapour
pressure, Froude/Weber ranges for VoF), instead of solving silently.

- Messages in the Output bar (#155) with links to the branch to change.

---

## Decisions for the owner

1. File these as child issues of #15 (as written, edited, or fewer).
2. Order: Draft 1 is shared with #13 and comes first either way.
3. Which free-surface use case matters first (reservoir level, filling, sloshing), which
   picks Draft 3's first verification case.
