# Verification contract (proposal for #12, evidence for #10)

Status: **proposal for the owner to approve**. docs/validation.md sets the claim levels
and docs/reference-evidence.md the reference inventory and method; this page proposes
the per-quantity cases and tolerances that would make a run "numerically verified", and
records what has been measured. No threshold here is active until the owner approves it
(docs/validation.md: agree thresholds before tuning).

## Proposed cases and tolerances

| # | Case | Quantity | Reference | Proposed tolerance | Status |
|---|---|---|---|---|---|
| V1 | Laminar straight pipe, Re 100 (`tests/pipe_verification_openfoam.rs`) | developed dp/dx | Hagen–Poiseuille, 32 ν U / D² | 3 % | measured, passes (below) |
| V2 | same | centreline speed | 2 U | 3 % | measured, passes |
| V3 | same, three meshes | dp/dx spread and GCI | Celik et al. 2008 procedure | spread ≤ 2 %; GCI fine ≤ 2 % *when monotonic*; otherwise report oscillation | measured (below): spread 0.58 %, not monotonic |
| V4 | Turbulent straight pipe, Re 10 000, k-omega SST | friction factor | Blasius 0.316 Re^-¼ (Haaland alongside) | 10 % | measured in earlier runs (#193, open: −8.1 %) |
| V5 | Turbulent pipe | wall y+ mean / max | the wall treatment's target | 1–10 / < 30 | measured (#193, open) |
| V6 | Any run | mass imbalance (outlet − inlet) / inlet | conservation | 0.1 % | to add to the Summary (#156) |
| V7 | Serial vs parallel (2 and 4 ranks) | dp/dx, outlet flow | the serial run | 0.1 % | covered by the CPU workflow (#29) for the box; to add for the pipe |
| V8 | Plane Couette | velocity profile L∞ | u = V y / h | 1 % | case not built yet |

Tolerances are proposals with these reasons: 3 % on the laminar quantities is the
tolerance the opt-in tests already use (mesh-limited sections, a 64-facet circle); 10 % on
the turbulent friction factor is the usual spread of RANS with wall functions for
developed pipe flow; 0.1 % for conservation and rank-count agreement because both should
hold to solver tolerance.

## Grid sensitivity of the laminar pipe (V3, issue #10)

Run on OpenFOAM 14 (4 ranks), the V1 case on three meshes, cell sizes 1.0, 0.707 and
0.5 mm (3 wall layers), with `laminar_pipe_grid_convergence`:

```sh
FLUIDCRAFT_VERIFY_RANKS=4 cargo test --release --test pipe_verification_openfoam \
  laminar_pipe_grid_convergence -- --ignored --nocapture --test-threads 1
```

| Cell size | Cells | h = (V / N)^⅓ | dp/dx / theory |
|---|---|---|---|
| 0.500 mm | 145 200 | 0.433 mm | 0.99579 (−0.42 %) |
| 0.707 mm | 57 028 | 0.591 mm | 0.98996 (−1.00 %) |
| 1.000 mm | 24 600 | 0.782 mm | 0.99137 (−0.86 %) |

- All three are within 1.0 % of Hagen–Poiseuille; the spread between meshes is 0.58 %.
- The sequence is **not monotonic** (the medium mesh is furthest from theory). The
  Celik procedure then gives an observed order of 4.24, an extrapolated 0.99791 and a
  fine-mesh GCI of 0.27 %, but these assume monotonic convergence and **are not a
  valid uncertainty here**. The likely cause is that snappyHexMesh's wall layers and
  castellation do not refine systematically with the background cell size (the
  effective ratios are 1.37 and 1.32, not √2), so the meshes are not one family.
- So: the laminar pipe's pressure gradient is insensitive to the mesh at the 1 % level
  over a factor 6 in cell count, but a formal discretisation uncertainty needs a
  systematically refined family (refine the surface and layers with the background, or
  a structured pipe mesh for this check).

`src/grid_convergence.rs` implements the procedure and reproduces Celik et al.'s
Table 1 example (p = 1.53, φext = 6.1685, GCI 2.17 %).

## What is left for the owner

1. Approve, change or reject V1–V8 and their tolerances.
2. Decide whether V3 must use a systematically refined family (a structured pipe mesh
   made for the check) or whether the snappyHexMesh family with a spread limit is
   enough for the app's own meshes.
3. Measured pump data (#13) stays separate: no dataset meets the requirements yet
   (docs/reference-evidence.md).
