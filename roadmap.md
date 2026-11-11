# Fluidcraft — Project Roadmap

> A fully functional CFD application: a Linux-native, parallel, GPU-capable
> workflow where **Rust owns the shell** and **OpenFOAM (or a validated native
> GPU solver) does the compute**. End-to-end — geometry → mesh → solve (CPU
> baseline or GPU accelerator) → results — with **verified and validated
> accuracy on real fluid scenarios.**

**Language:** Rust (throughout — shell, geometry, meshing orchestration, solver
calls, GPU backend, UI).
**Solver / meshing engine:** OpenFOAM (invoked as a subprocess library). GPU
compute is a parallel accelerator path over the same meshes and cases.
**Goal:** a Linux-native CFD workflow with validated accuracy, CPU baseline and
GPU accelerator, mesh creation as a core strength.

---

## 0. Architecture — the stable spine

These principles do not change in this rewrite. GPU is added as an explicit,
first-class capability, not a rewrite of the architecture.

1. **Rust owns the shell.** Geometry, meshing orchestration, solver calls, GPU
   backend, and UI all in Rust.
2. **OpenFOAM is the compute backend.** Meshing (`blockMesh`, `snappyHexMesh`)
   and solving (`simpleFoam`, `kSSTFoam`, `pimpleFoam`, …) are invoked as
   subprocesses — no FFI. Fluidcraft generates case files and drives the tools.
3. **GPU is a parallel accelerator path, not a drop-in swap.** The CPU solve is
   the accuracy baseline. A GPU backend must reproduce CPU accuracy and show
   measured speedup; it replaces the compute, not the workflow.
4. **De-risk the hard parts early.** CAD/STEP import and GPU compute were the two
   high risks; both have been partially de-risked (see Phases 1 and 4).
5. **IP is the shell + geometry + orchestration + GPU wiring**, not the meshing
   or solver algorithm. We orchestrate OpenFOAM's standard techniques; we do not
   reimplement a proprietary mesher or solver.

---

## 1. Recommended Rust Crate Stack

| Concern | Crates |
|---|---|
| Async runtime | `tokio` |
| CLI / argument parsing | `clap` |
| Config & case serialization | `serde`, `serde_json` |
| Error handling | `anyhow`, `thiserror` |
| Geometry / CAD | `occt` (OCC bindings) or shell out to FreeCAD/cadquery |
| Mesh / geometry model | `trimesh`, `parry3d`, `nalgebra` / `cgmath` |
| Meshing primitives | `octree`, `voro3d` (voro++ FFI) |
| MPI / parallel | `mpi` |
| GPU / CUDA | `cuda-rs`, `rusta_cuda` (for the orchestration/driver layer) |
| Validation / numerics | `ndarray`, `statrs` |
| UI | `egui` (immediate-mode) or `iced` |
| 3D rendering / viz | `wgpu` (low-level) or `bevy` (full 3D engine) |
| Post-processing | shell out to ParaView (`paraview --batch`) |

---

## 2. Definition of "fully functional CFD software"

The project is **fully functional** when all of the following are true:

- **End-to-end pipeline, driven from Rust:** import geometry (`STEP`) → produce
  a mesh (polyhedral core + prism walls, y+ control, passing `checkMesh`) → run
  an incompressible solve → extract results (residuals, forces, y+, fields).
- **Real fluid scenarios, not toy cases:** the solver produces physically
  correct results on canonical cases with known answers — verified by
  convergence and validated against benchmark data.
- **Two backends, one result:** the CPU baseline and the GPU accelerator agree
  to a stated tolerance on the same case.
- **Verified and validated:** an automated harness runs convergence studies,
  conservation checks, and benchmark comparisons, and fails the build when
  accuracy regresses.
- **Usable:** case scaffolding, mesh/solve/monitor subcommands, and results +
  visualization — a coherent workflow, not a collection of spikes.

"Fully functional" is a **capability bar**, not a feature checklist. It is met
when the pipeline reliably produces *trusted* results on *real* scenarios.

---

## 3. What "real fluid scenarios" means (the validation ladder)

"Real" is defined by a ladder of canonical incompressible-flow cases of
increasing complexity. A scenario counts as "computed" when the result matches
the known answer within a stated tolerance and the solver shows the expected
convergence behavior.

| Level | Scenario | Reference | What it exercises |
|---:|---|---|---|
| 1 | Steady channel flow (Poiseuille) | analytic parabolic profile | diffusion, no-slip walls, pressure drive |
| 2 | Plane Couette flow | analytic linear profile | shear, moving-wall BC |
| 3 | Lid-driven cavity | Ghia et al. (1982) | convection, pressure–velocity coupling, corner structure |
| 4 | Taylor–Green vortex | analytic early-time decay | transient, kinetic-energy decay |
| 5 | Flow past a cylinder | Strouhal / drag correlations | transient shedding (von Kármán), external flow |
| 6 | Airfoil (Cl/Cd) | experimental polar | external aerodynamics, lift/drag extraction |
| 7 | Turbulent channel (k-ω SST) | log-layer / friction data | turbulence modeling, near-wall resolution |

Level 1–3 are the **minimum bar for Phase 4 completion** (see §5). Levels 4–7
are the path toward "complex computational uses."

---

## 4. The GPU question — how we get "real fluid on GPU"

The local OpenFOAM-14 build has **no GPU backend**. So "the GPU solver can
compute real fluid scenarios" requires a GPU solver that reads the same meshes
and cases Fluidcraft already generates. There are three routes:

- **A. GPU-enabled OpenFOAM** (experimental builds / GPU ports of `pimpleFoam`
  and friends). Most aligned with the product — same solver, GPU compute. This
  is the primary path.
- **B. Wrap a validated native GPU CFD solver** that can read an OpenFOAM mesh.
  Less custom code; a different solver ecosystem to validate.
- **C. Write our own GPU Navier–Stokes solver in CUDA.** The `.scratch/gpu-spike`
  Laplace kernel is step 1 (it proves `nvcc` compiles and launches kernels on
  the target GPU). But a full incompressible NS solver is a multi-year
  research + engineering effort — **out of scope** for "fully functional" unless
  it is explicitly chosen as the project's core. Documented here as an explicit
  alternative branch, not the default.

**Decision:** proceed on **A (primary) / B (fallback)** — orchestrate a GPU
solver over OpenFOAM meshes, keeping OpenFOAM as the solver. Locally, **OGL
(Ginkgo Layer) is already cloned** at
`LOCAL_USER/OpenFoam/gpu/OGL` but is currently configured for Intel
Arc (`level_zero:gpu` in `gpu-env.sh`); the Phase 4 work is to rebuild it against
OpenFOAM-14 with the **CUDA executor** for our Blackwell card. Path C is a
deliberate, separately-scoped effort if the team later chooses to own the
solver. See §7 (Risk register) for the scope-creep guard.

---

## 5. Phased Roadmap

### Phase 0 — Toolchain & Spike ✅ COMPLETED
- Install OpenFOAM + ParaView; initialize the Cargo project.
- Spike: `blockMesh` → solver → parse results end-to-end.
- Crate stack: `tokio`, `clap`, `serde`, `anyhow`, `thiserror`.
- **Done:** a Rust binary runs a minimal OpenFOAM case and prints residuals.

### Phase 1 — Geometry Import ✅ COMPLETED
- STEP → normalized ASCII STL via the `solidcraft-cli` (solidcore / SMLib
  Rust-port kernel), run as a subprocess — no FFI. Unit scaling (`--scale`).
- **Done:** import a STEP file and produce a clean, watertight surface in-Rust.

### Phase 2 — Meshing ✅ COMPLETED
- Orchestrate `blockMesh` (hex core) and `snappyHexMesh` (snap → smooth → prism
  layers → y+). Generate `snappyHexMeshDict` from Rust; local sizing +
  refinement boxes; `checkMesh` for quality/skewness/orthogonality.
- **Done:** polyhedral + prism-layer mesh with y+ control, passing `checkMesh`.

### Phase 3 — Solver Orchestration ✅ COMPLETED
- Wrap OpenFOAM solvers (`simpleFoam`, `kSSTFoam`, `pimpleFoam`) as
  subprocesses. Case setup: BCs, materials, turbulence models. Parse `log.*`,
  residuals, y+, forces.
- Transient PIMPLE integrated; acceptance gate passing
  (mass imbalance ~-1.6e-11 m³/s, max Courant 0.0316, 0 NaN, single mesh
  region).
- **Done:** run an OpenFOAM solve and report converged residuals + y+.

### Phase 4 — GPU Backend + Real-Fluid Validation ⚠ IN-PROGRESS
> **Definition of done:** the GPU path computes at least one **real
> incompressible fluid scenario** (validated against a canonical case in §3),
> orchestrated end-to-end from Rust, **matching CPU accuracy within a stated
> tolerance band** (GPU runs are non-deterministic — see caveat below), with
> **measured speedup** vs the CPU baseline.

**Local install (located 2026-11-08):** OpenFOAM-14 at
`LOCAL_USER/OpenFoam/OpenFOAM-14` (git tag `20260724-18-ga4a8a1eff0`,
stock `master` = CPU only), sourced via `.../OpenFoam/activate.sh`. The RTX PRO
5000 72GB Blackwell (sm_120, CUDA 13.4) is confirmed; `nvcc -arch=sm_120`
compiles and runs. `OGL` (Ginkgo Layer) is cloned at
`.../OpenFoam/gpu/OGL` but unbuilt and currently configured for Intel Arc, not
NVIDIA. A working **CPU baseline** already exists at
`.../OpenFoam/projects/validation-cavity-20260911` (lid-driven cavity, RANS
k-ω SST, run to t=9.5).

- **4.1 De-risk the GPU mechanism (in progress).** `nvcc -arch=sm_120` verified
  on the Blackwell card. Toolchain: cmake 4.4.5, ninja 1.13.2, gcc 16.2, 32
  cores / 60 GB RAM / 521 GB free.
- **4.2 Obtain & build a CUDA linear-solver backend for OpenFOAM.** Primary path
  = **OGL (Ginkgo Layer) with the CUDA executor**: it targets exactly the GAMG
  linear solve that dominates incompressible PIMPLE, and our cavity case fits its
  supported feature set (basic cyclic BCs, no AMI, no block coupling). Staged
  gates — **G0** fetch + build Ginkgo for CUDA/sm_120 (feasibility of the whole
  thing); **G1** build OGL against OpenFOAM-14 with the Ginkgo CUDA executor;
  **G2** run the validation-cavity case on OGL and compare to the CPU baseline
  within tolerance; **G3** measure speedup. Fallback if G0/G1 fail: **PETSc
  (`petsc4Foam`) with a CUDA/Kokkos build** (most mature Vec/Mat GPU path). The
  official **std::execution OpenFOAM v2606** dev branch is the longer-term path
  (offloads field algebra too, but preview quality, targets v2612, full
  recompile) — not the Phase 4 primary.
- **4.3 Integrate + match CPU + measure speedup.** Drive the GPU solver from Rust
  like the CPU solver; prove the GPU result matches the CPU baseline within the
  tolerance band on the same case; report wall-time speedup with hardware +
  software versions pinned.
- **Accuracy caveat (changes the definition of done):** official v2606 docs state
  GPU parallelization is **non-deterministic** — operation ordering varies run to
  run, so GPU results differ slightly from CPU (truncation-error level). "Matches
  CPU accuracy" is therefore a **tolerance band** (field values / forces /
  residuals within X of the CPU baseline), not bit-identical. **Do not use serial
  linear solvers** (DIC, GaussSeidel, DILU) on GPU — use **GAMG +
  twoStageGaussSeidel**.
- **Realistic estimate:** **multi-month.** The install exists but has no GPU
  backend, so 4.2 means building/validating a CUDA backend (Ginkgo/OGL or
  PETSc) from source against Blackwell. Sequence G0→G1→G2→G3; extract CPU-side
  value in parallel (Phase 5).

### Phase 5 — Validation & Verification Framework (capability)
> This is what turns "it runs" into "it is trustworthy" — the difference between
> a collection of passing spikes and fully functional software.

- **Benchmark harness:** automate the §3 ladder. Each case ships with its
  reference answer and a tolerance; the harness fails the build on regression.
- **Verification:** mesh- and time-convergence studies at the scheme's
  theoretical order; mass/momentum/energy conservation checks to tight tolerance.
- **Result integrity:** hash case files, solver logs, and outputs; bind results
  to the exact OpenFOAM version and mesh — so any result is reproducible.
- **CPU baseline hardening:** lock the validated CPU pipeline (cases, BCs,
  solver settings) as the reference the GPU must match.
- **Done:** an automated suite that verifies + validates the pipeline on the
  canonical ladder and gates the build on accuracy.

### Phase 6 — UI / 3D Rendering
- UI framework: `egui` or `iced`. 3D visualization: `wgpu` or `bevy`; shell out
  to ParaView for heavy post-processing.
- **Done:** interactive view of the mesh + live solve monitoring + result fields.

### Phase 7 — Polish / Production
- Pre/post-processing UI, mesh-quality visualization, case templates, batch /
  parametric runs, presets, and documentation.
- **Done:** a coherent, documented workflow from geometry to results.

---

## 6. Risk Register

| Risk | Severity | Mitigation |
|---|---|---|
| GPU solver availability (no GPU backend locally) | High | Install located (OpenFOAM-14, CPU-only); OGL cloned but Intel-Arc-configured & unbuilt. Build Ginkgo+OGL CUDA path (G0–G3) or PETSc fallback |
| GPU real-fluid timeline (multi-month) | High | Sequence G0→G1→G2→G3; extract CPU/validation value in parallel (Phase 5) |
| Ginkgo/OGL CUDA build on Blackwell (sm_120) | High | Gate G0 first: if Ginkgo won't build for sm_120, fall back to PETSc; pin CUDA toolkit/Ginkgo/OGL versions |
| OGL feature limits (basic cyclic only, no AMI/block-coupling) | Medium | Start with the simple cavity case that fits OGL's supported set; escalate cases only after G2 passes |
| GPU non-determinism vs CPU | Medium | Accuracy gate = tolerance band vs CPU baseline, not exact match (per v2606 docs); use GAMG+twoStageGaussSeidel, never serial solvers |
| Custom-solver scope creep (Path C) | Medium | Keep OpenFOAM-as-solver unless Path C is explicitly chosen; track as separate effort |
| CAD/STEP import immature in Rust | High | solidcraft CLI now handles it; OCC bindings / cadquery as later paths |
| snappyHexMesh tuning complexity | Medium | Start from validated OF tutorial cases |
| OpenFOAM version fragmentation | Medium | Pin a specific build/distro; hash versions with every result |
| Parallel decomposition quality | Medium | Use metis; validate with `decomposePar` quality metrics |
| solidcore/solidcraft fork drift | Medium | Track `tangency-labs` upstream; don't orphan a fork |
| Accuracy drift / unvalidated results | High | Phase 5 validation harness gates the build |

---

## 7. Success Criteria

- **End-to-end pipeline, from Rust:** `STEP → mesh (polyhedral + prism + y+) →
  solve → results`, on both CPU baseline and GPU accelerator.
- **Real fluid, validated:** at least the Level 1–3 canonical cases (§3) solve to
  their known answers within tolerance, with verified convergence.
- **GPU matches CPU:** the GPU backend reproduces CPU accuracy to a **tolerance
  band** on the same case (GPU runs are non-deterministic), with measured
  speedup.
- **Trusted by construction:** the Phase 5 validation harness verifies and
  validates every build.
- **Mesh output** functionally comparable to the reference commercial workflow.
- **Linux-native**, single-binary-feel app with interactive mesh/solve UI.

---

## 8. Licensing & Copyright Compliance

The full licensing and copyright-compliance rules live in
[licensing.md](licensing.md). This project uses only open-source, public-domain,
or fair-use tools, and treats proprietary CFD products as inspiration only.

---

_Last updated: 2026-11-08._
