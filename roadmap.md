# Fluidcraft roadmap

## Destination

Credible, reproducible CFD from geometry preparation and fluid-domain definition through
meshing, physics, solving and results. Engineers come first; guided workflows also help
newcomers understand assumptions. A completed solver run is not an engineering acceptance.
OpenFOAM supplies the initial CPU solver and volume mesher; SolidCraft/Solidcore supplies
geometry. Rust owns orchestration. The native Fluidcraft workspace is the primary
application frontend; the companion CLI provides automation, scripting and headless
access to the same shared engine.

## Current evidence

The software is an early application prototype, not production-qualified. Its native
workspace is a partial implementation of the primary frontend, not an optional add-on.
Rust checks pass but
real-tool integration remains incomplete. Historical phase-completion labels are not
acceptance certificates. A bounded SolidCraft v0.40.1 comparison found four STEP fixtures
closed with matching bounds/volumes and a basic washer mesh passing direct OpenFOAM checks.
This does not qualify arbitrary geometry, boundary layers, or CFD accuracy.
Implemented, numerically verified and experimentally validated are separate states.
See [validation](docs/validation.md). GitHub Issues owns task status; links below are an
index, not a second status checklist. Historical research remains preserved in project
history/private evidence, and must be requalified before promotion.

## Milestones

| Milestone | Outcome and acceptance | Work |
|---|---|---|
| M0 — CPU foundation | Pinned runtime, correct domains/patches, geometry → mesh → serial/parallel solve → saved results; real-tool negative tests, conservation, analytical verification | tool contracts, [layers](https://github.com/daggerboardco/fluidcraft/issues/1), read-only results, [CPU workflow](https://github.com/daggerboardco/fluidcraft/issues/2) |
| M1 — Fluids and flooded pumps | Sourced temperature-aware Newtonian fluids; incompressible single-phase rotating-reference-frame pump; accepted head/flow, torque, hydraulic efficiency and pressure distribution against reference data | materials, [validation](https://github.com/daggerboardco/fluidcraft/issues/3), [pumps](https://github.com/daggerboardco/fluidcraft/issues/4) |
| M2 — Usable application and moving interfaces | GUI/CLI equivalence on proven engine; separately qualified transient rotor–stator and liquid–gas free-surface cases; temporal/grid sensitivity and conservation | [GUI](https://github.com/daggerboardco/fluidcraft/issues/5), [rotation/free surfaces](https://github.com/daggerboardco/fluidcraft/issues/6) |
| M3 — Thermal systems | Heat exchangers, multiple fluids, temperature-dependent transport and required conjugate coupling; energy balance and independent reference agreement | [thermal planning](https://github.com/daggerboardco/fluidcraft/issues/7) |
| M4 — Phase-change energy | Steam/water and other supported transitions; phase/property consistency, pressure dependence, mass/energy balance and reference validation | [phase-change planning](https://github.com/daggerboardco/fluidcraft/issues/7) |

Milestones are incomplete; M0 has prototypes and bounded checks, not end-to-end acceptance.
Internal/external laminar verification precedes validated turbulent regimes. M1 starts
with a fully flooded pump. Free surfaces, entrained gas, cavitation and boiling are
separate physical models; a multiphase label does not imply all are supported. Initial
free-surface scope is reservoir/partially filled liquid–gas flow, not cavitation.

## Platforms

The first release is Linux only: an AppImage for the newest Ubuntu LTS and an AUR package
for Arch ([ADR 0018](docs/adr/0018-first-release-is-linux-only-with-openfoam-org-packages.md),
[ADR 0019](docs/adr/0019-linux-installs-are-a-user-level-appimage-and-updates-are-signed-with-ml-dsa.md)).
More platforms are planned: Flatpak and Debian packages, Windows, and eventually macOS.

## Material contract

Start with water, air, named oils and specific liquid metals/alloys. Each definition
records identity/composition, sources and redistribution terms, units, pressure assumptions,
valid temperature range and interpolation policy. Store density and dynamic viscosity;
kinematic conversion uses the corresponding density. Initial cases evaluate them at a
specified uniform operating temperature and record values: this is isothermal, not solved
heat transfer. Temperature fields and thermal properties arrive with thermal physics.
Surface tension and wetting need suitable models; wall roughness is a boundary property,
not a universal fluid friction scalar.

Allow custom tables and constant overrides with provenance. Never silently extrapolate
or cross phase boundaries; require an explicit recorded override or suitable model.
An override cannot make an incompatible physical model valid. Save immutable per-case
property/model snapshots; library updates are opt-in. Air entries do not imply compressible
flow. Newtonian behavior comes first; non-Newtonian rheology, electromagnetic effects,
chemistry and oxide-film behavior require separately approved scope.

## GUI, examples and performance

The native workspace is the application front, with trustworthy workflows delivered
in stages; it does not wait for every future model. Keep the CLI as a companion
automation interface. Cargo feature gating is a build detail, not product optionality.
Preserve inspectable cases, scripting, cancellation and saved
results. Distinguish validated, experimental and unsupported regimes. Publish user examples
after demonstrated reference agreement; development verification fixtures are required now.

[GPU qualification](https://github.com/daggerboardco/fluidcraft/issues/8) is a separate
performance track, not a first-release prerequisite. Require CPU equivalence and paired
whole-case speedup; a GPU microbenchmark or solver-name switch is not accelerated CFD proof.

## Governance

Follow [CONTRIBUTING.md](CONTRIBUTING.md). Owner approval is required for scope, supported
physics, numerical thresholds and public releases. What the `main` ruleset enforces and
what stays policy is in [CONTRIBUTING.md](CONTRIBUTING.md#independent-review-and-merge).
Publication needs explicit authorization and sanitized artifacts. Exact dependency
licensing/packaging must be reviewed; another project's CAD-specific restrictions do not
transfer to this OpenFOAM application.
