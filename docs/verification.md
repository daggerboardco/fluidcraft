# Verification contract

This page holds the **approved** cases and tolerances that make a run "numerically
verified" (docs/validation.md, claim levels), and what has been measured against them.
It is the only place an approved threshold lives: a test that asserts one cites its
number here (`// V1`), and changing a threshold means changing this page with the
owner's approval in the pull request. Thresholds are never loosened to make a run pass
([ADR 0025](adr/0025-verification-thresholds-live-in-one-contract-and-grid-sensitivity-uses-the-apps-meshes.md)).

Approved by the owner on 2026-12-06 (#3).

## Cases and tolerances

| # | Case | Quantity | Reference | Tolerance | Status |
|---|---|---|---|---|---|
| V1 | Laminar straight pipe, Re 100 | developed dp/dx | Hagen–Poiseuille, 32 ν U / D² | 3 % | enforced: `laminar_poiseuille_pipe_matches_theory` |
| V2 | same | centreline speed | 2 U | 3 % | enforced: same test |
| V3 | same, on three of the app's meshes (cell sizes 1.0, 0.707, 0.5 mm) | spread of dp/dx / theory | the three values | ≤ 2 %; a non-monotonic sequence is reported, and no discretisation uncertainty is claimed | enforced: `laminar_pipe_grid_convergence`; measured below |
| V4 | Turbulent straight pipe, Re 10 000, k-omega SST | Darcy friction factor | Blasius, 0.316 Re^-¼ (Haaland printed alongside) | 10 % | enforced: `turbulent_pipe_friction_factor_matches_blasius` |
| V5 | same | wall y+ | the wall treatment's target | mean 1–10, max < 30 | enforced: same test |
| V6 | Any run | mass imbalance, \|outlet − inlet\| / inlet | conservation | 0.1 % | approved; not enforced until one measured run is recorded; to be shown in the Summary (#33) |
| V7 | Serial vs 2 and 4 ranks, laminar pipe | dp/dx, outlet flow | the serial run | 0.1 % | approved; not enforced until one measured run is recorded (#149) |
| V8 | Plane Couette | velocity profile, L∞ | u = V y / h | 1 % | approved; case not built yet (#148) |

All V-tests are opt-in (`#[ignore]`) and need OpenFOAM 14 (`tests/pipe_verification_openfoam.rs`
gives the command). A run that misses V6 or V7 once they are enforced is a solver-settings
fault to fix, not a reason to change the tolerance.

Reasons: 3 % on the laminar quantities allows for the mesh-limited sections and the
64-facet circle; 1 % for Couette because its profile is linear and the mesh represents it
exactly; 10 % on the turbulent friction factor is the usual spread of RANS with wall
functions for developed pipe flow; 0.1 % for conservation and rank-count agreement because
both should hold to solver tolerance on a converged steady run.

## Grid sensitivity of the laminar pipe (V3)

OpenFOAM 14, 4 ranks, the V1 case on three meshes with 3 wall layers:

```sh
FLUIDCRAFT_VERIFY_RANKS=4 cargo test --release --test pipe_verification_openfoam \
  laminar_pipe_grid_convergence -- --ignored --nocapture --test-threads 1
```

| Cell size | Cells | h = (V / N)^⅓ | dp/dx / theory |
|---|---|---|---|
| 0.500 mm | 145 200 | 0.433 mm | 0.99579 (−0.42 %) |
| 0.707 mm | 57 028 | 0.591 mm | 0.98996 (−1.00 %) |
| 1.000 mm | 24 600 | 0.782 mm | 0.99137 (−0.86 %) |

- Spread 0.58 %, within V3's 2 %. All three are within 1.0 % of Hagen–Poiseuille (medium −1.00 %).
- The sequence is **not monotonic** (the medium mesh is furthest from theory), so the
  Celik et al. (2008) observed order, extrapolated value and GCI are not a valid
  uncertainty and are not claimed. The app's mesher does not refine wall layers and
  castellation in proportion to the background cell size (effective ratios 1.37 and
  1.32, not √2), so the three meshes are not one systematically refined family.
- A formal discretisation uncertainty needs a structured pipe mesh family made for the
  check (#147).

`src/grid_convergence.rs` implements the Celik et al. procedure and reproduces their
Table 1 example (p = 1.53, φext = 6.1685, GCI 2.17 %).

## Mesh acceptance: wall layers

Approved by the owner on 2026-12-06 (#1). Each wall patch of a generated mesh, from
`scripts/measure_layers.py`; inlets, outlets and the outer faces of an External volume
take no layers and are not checked. `scripts/layer_criteria.py` applies them.

| # | Quantity | Minimum | Why | Status |
|---|---|---|---|---|
| M1 | Covered area: share of the wall's area with at least one layer | 95 % | gaps leave cells with no wall resolution | enforced: `tests/wall_layers_openfoam.rs` (opt-in) on the example cases; measured below (#152) |
| M2 | Full-layer area: share with every requested layer | 80 % | layers collapse first near concave corners and feature edges | same |
| M3 | Thickness: median over covered faces of the actual / requested stack height | 0.75 | a thinner stack moves the first cell and the y+ the wall treatment sees | same |

A mesh that misses one is not refused: Fluidcraft warns in the Output bar's Messages (#153)
and Solve stays available; the example cases are where M1–M3 are enforced. Why these
measures exist, and earlier measurements, are in docs/boundary-layers.md.

Measured 2026-12-09 with OpenFOAM 14 and ADR 0012's layer defaults (3 layers, Layer
factor 0.45, Layer gradation Auto 1.2), meshed through the app's writer by the opt-in
test above (`--ignored`, one command per case):

| Case | Cells | Wall faces | M1 | M2 | M3 | Result |
|---|---|---|---|---|---|---|
| Circular pipe, 10 × 30 mm, 0.5 mm cells | 29 040 | 3 360 | 100.0 % | 100.0 % | 1.00 | passes every measure |
| Square duct, 20 × 10 × 10 mm, 0.5 mm cells | 24 052 | 3 188 | 95.0 % | 74.0 % | 0.99 | M1 and M2 missed at the corners |
| Imported STEP part (examples/pipe) | 252 507 | 28 839 | 100.0 % | 99.7 % | 1.00 | passes every measure |

The duct's M1 sits just under the aim once rounded to a tenth, and its corners lose
full layers, as docs/boundary-layers.md records for coarse square ducts; M2 flags that,
which is the intent, and the test asserts the flag rather than a pass. The example cases
— the circular pipe and the imported STEP part — pass every measure, so M1–M3 are
enforced there.

## Not covered here

Measured (experimental) validation, including pump data (#4): no dataset meets the
requirements yet (docs/reference-evidence.md).
