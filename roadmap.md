# Fluidcraft — Project Roadmap

> A fully functional CFD application: a Linux-native, parallel, GPU-capable
> workflow where **Rust owns the shell** and **OpenFOAM (or a validated native
> GPU solver) does the compute**. End-to-end — geometry → mesh → solve (CPU
> baseline or GPU accelerator) → results — with **verified and validated
> accuracy on real fluid scenarios.**

**Language:** Rust (**owns the application and orchestration layer** — CLI,
geometry import, meshing/solver orchestration, GPU-backend selection, UI). The
CFD **compute** itself runs in OpenFOAM (or a validated native GPU solver) as a
subprocess — Rust drives, OpenFOAM/OGL compute.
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

## 1. Recommended Rust Crate Stack — CANDIDATES, UNQUALIFIED

> This table is an **aspirational candidate stack**, not a validated lock. The only
> crates currently compiled into the binary are the six **direct runtime dependencies**
> declared in [`Cargo.toml`](Cargo.toml) with version *ranges* and locked to their
> **exact resolved versions** in [`Cargo.lock`](Cargo.lock) (the reproducible pin):
> `tokio`, `clap`, `serde`, `serde_json`, `anyhow`, `thiserror`. `Cargo.lock` also
> fixes the versions of their **transitive** (indirect) dependencies — the pin covers
> the whole resolved tree, not just these six. Everything else below
> (GPU/CAD/MPI/UI/viz) is a **future addition** for later phases and is **not** linked
> today. The canonical runtime set is separately enumerated in
> `LICENSES/DEPENDENCIES.md` (Runtime Dependencies).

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
- **Two backends, one result:** the CPU baseline and the GPU accelerator agree to
  a stated tolerance on the same case. This is an **independent CPU↔GPU
  equivalence** check (OGL GKOCG vs stock GAMG on identical equations/mesh),
  distinct from **analytic/code verification** (manufactured-solution order of
  accuracy) and from **external benchmark acceptance** (canonical data such as
  Ghia 1982). The three are reported as separate verdicts and never merged into a
  single unqualified "PASS" — a same-case GPU-vs-stock match proves equivalence,
  not agreement with an external benchmark (audit ISSUE-3; validator now labels a
  `case==baseline` run as `SELF-TEST`, never `PASS`). **Current verdict: the
  CPU↔GPU equivalence verdict (G2) is established; analytic/code verification and
  external-benchmark acceptance (Ghia 1982) are both still PENDING**, not yet
  demonstrated on the ladder.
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

Level 1–3 are the **minimum bar for Phase 4 completion** — completing one of them
end-to-end on the GPU is Phase 4 done (see the Phase 4 Definition of Done below). Levels 4–7
are the path toward "complex computational uses."

---

## 4. The GPU question — how we get "real fluid on GPU"

> **Status change (2026-11-11, audit ISSUE-7).** The sections below described the
> local OpenFOAM-14 build as having *no GPU backend*, with OGL *cloned but unbuilt
> and configured for Intel Arc*. That snapshot is now stale. OGL (Ginkgo Layer) has
> been rebuilt against OpenFOAM-14 with the CUDA executor, and the pressure-linear
> solve has been validated to reproduce the stock GAMG CPU baseline on the
> lid-cavity case — a **CPU↔GPU equivalence** result (OGL GKOCG vs stock GAMG on
> identical equations/mesh, field error 0.002%–0.536% on the 20×20 case; see
> `validation-cavity-gpu-20261108`). The 40×40 run is a self-test, not folded
> into this claim. This section is updated to reflect that, while
> keeping the remaining gates (paired speedup, harder cases, fallback) explicit.

The local OpenFOAM-14 build is CPU-only at the engine level, so computing on the
GPU still requires a GPU solver (or accelerator add-on) that reads the same meshes
and cases Fluidcraft already generates — OGL (Ginkgo Layer, built for CUDA/sm_120)
is the primary such add-on (see the routes below). There are three routes:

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

**Decision:** proceed on **route A (GPU-enabled OpenFOAM)**, with OGL as the
primary linear-solver backend. The fallbacks are **not** route B — that distinction
matters (see below):

- **Primary — OGL (Ginkgo Layer), route A.** Built for OpenFOAM-14 with the CUDA
  executor at `LOCAL_USER/OpenFoam/gpu/OGL/build_cuda_of14/`
  (`libOGL.so`). It targets exactly the GAMG linear solve that dominates
  incompressible PIMPLE, and the cavity case fits its supported feature set
  (basic cyclic BCs, no AMI, no block coupling). See §5 for the gate status.
- **Route-A linear-solver fallback — PETSc (`petsc4Foam`), CUDA/Kokkos.** The most
  mature Vec/Mat GPU path. This is **still route A** — a different GPU linear-solver
  backend for OpenFOAM's GAMG solve, *not* a different solver ecosystem. It is the
  fallback **only if OGL fails** (G0/G1). See the dedicated PETSc fallback plan below.
- **Route B fallback — wrap a validated native GPU CFD solver.** A different solver
  ecosystem to validate; used only if keeping OpenFOAM as the solver becomes
  infeasible. Documented here as the last-resort branch, not the working fallback.
- **Route C — write our own GPU Navier–Stokes solver in CUDA.** Longer-term, out of
  scope unless explicitly chosen as the project's core.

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
> incompressible fluid scenario** — i.e. at least one **Level 1–3 canonical case
> (§3)** — validated against that case's known answer within tolerance,
> orchestrated end-to-end from Rust, **matching CPU accuracy within a stated
> tolerance band** (GPU runs are non-deterministic — see caveat below), with
> **measured speedup** vs the CPU baseline.
>
> **One gate, not two.** "At least one real scenario" and "the Level 1–3 minimum
> bar" are the same requirement read two ways: complete **one** Level 1–3 case
> end-to-end on the GPU to its known answer, matching CPU within tolerance, with
> measured speedup. That single completed case is Phase 4 completion; Levels 4–7
> are the path beyond it (§3). Do not read the DoD as requiring all of Levels 1–3,
> nor as satisfiable by a scenario outside Level 1–3.

**Local install (located 2026-11-08):** OpenFOAM-14 at
`LOCAL_USER/OpenFoam/OpenFOAM-14` (git tag `20260724-18-ga4a8a1eff0`,
stock `master` = CPU only), sourced via `.../OpenFoam/activate.sh`. The RTX PRO
5000 72GB Blackwell (sm_120, CUDA 13.4) is confirmed; `nvcc -arch=sm_120`
compiles and runs. **OGL (Ginkgo Layer) is now built for OpenFOAM-14 with the
CUDA executor** at `.../OpenFoam/gpu/OGL/build_cuda_of14/` (`libOGL.so`). A
working **CPU baseline** exists at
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
  thing) **✅ DONE**; **G1** build OGL against OpenFOAM-14 with the Ginkgo CUDA
  executor **✅ DONE**; **G2** run the validation-cavity case on OGL and compare to
  the CPU baseline within tolerance **✅ DONE** — this is a **CPU↔GPU equivalence
  gate**, *not* external-benchmark acceptance: OGL GKOCG vs stock GAMG on identical
  equations/mesh, field error 0.002%–0.536% on the 20×20 lid-cavity
  (`validation-cavity-gpu-20261108` vs its stock baseline
  `validation-cavity-mpi-20260911`). The fine40 run
  (`validation-cavity-gpu-20261108-fine40`, 40×40) is a **self-test**
  `case==baseline`, labelled `SELF-TEST` by the validator, never `PASS`); it is
  *not* an independent equivalence claim and is not folded into the G2 equivalence
  result. The 80×80 run has no separate stock baseline and is likewise not an
  acceptance result. **External-benchmark acceptance (Ghia 1982) remains explicitly
  UNRESOLVED** — see §2 and the acceptance-matrix suggestion (C1).
  **G3** measure speedup **⬜ PENDING**. If G0/G1 ever fail, the route-A
  linear-solver fallback is **PETSc (`petsc4Foam`), CUDA/Kokkos** — see the
  dedicated PETSc fallback plan below. The official **std::execution OpenFOAM
  v2606** dev branch is the longer-term path (offloads field algebra too, but
  preview quality, targets v2612, full recompile) — not the Phase 4 primary.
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
- **Realistic estimate:** **multi-month to complete, but the hard part is done.**
  The CUDA backend (Ginkgo/OGL) now builds and is **CPU↔GPU equivalence-validated**
  against the CPU baseline within a tolerance band (G0–G2 ✅). "Accuracy-validated"
  here means *equivalence to the CPU baseline*, not agreement with an external
  benchmark — **external-benchmark acceptance (Ghia) is still pending** and is a
  separate, unresolved verdict (do not read G0–G2 as closing accuracy work).
  What remains is **G3** — paired wall-time speedup vs the
  CPU baseline under equal end-to-end scope — plus driving the GPU solver from Rust
  (§4.3) and hardening to harder cases. Sequence already executed G0→G1→G2; G3 is
  the remaining gate. Extract CPU/validation value in parallel (Phase 5).

- **PETSc fallback plan (route-A linear-solver swap, if OGL G0/G1 fail).** This is a
  bounded, self-contained contingency — not a re-estimate of the primary path.
  - **Pinned OF adapter:** `petsc4Foam` at repository
    `https://github.com/OpenFOAM/petsc4Foam`, pinned to revision **`v5.0`** (no
    floating alternative; substituting another revision requires an explicit
    roadmap pin update first), built against the **pinned** OpenFOAM-14
    (`git tag 20260724-18-ga4a8a1eff0`, CPU `master`) + **PETSc 3.21** + CUDA 13.4 /
    Kokkos 3.7, on the RTX PRO 5000 (sm_120). Pin the same toolchain locked for OGL.
  - **Bounded build test:** a single 20×20 lid-cavity case, identical equations +
    mesh to the OGL G2 case. **Build + solve budget: 30 min wall-clock** (compile +
    first converging run); hard cap. If it does not finish in budget, the fallback is
    abandoned, not endlessly tuned.
  - **Correctness threshold:** GKOCG/petsc4Foam vs stock GAMG **max field error
    `max|U − U_stock| / lid_velocity ≤ 0.6%` at 20×20** (same L-infinity metric and
    cell count as the G2 gate; G2's worst observed value was 0.536%). An equivalence
    gate, identical in shape to G2, never external-benchmark acceptance.
  - **Perf threshold:** reported as information only at this stage; a hard speedup
    gate is G3's job and applies regardless of which linear backend is used.
  - **Actionable trigger:** activate **only** if OGL G0 or G1 fails to build/run on
    sm_120. A go/no-go decision on a fixed date, not a parallel multi-month effort.
  - **Owner:** *pending author assignment.* **Deadline:** *pending author assignment.*
    (These two fields require a named owner + date from the owner; see the
    remaining-work inventory below.)

- **Remaining-work inventory (before assigning a schedule).** Per ISSUE-8, the
  schedule must follow this inventory, not precede it. Items marked *owner/date
  pending* need the owner's input; the rest can be scheduled once owners are set.

  | Task | Acceptance evidence | GPU / build / cache need | Break-even / perf | Owner | Deadline |
  |------|--------------------|--------------------------|-------------------|-------|----------|
  | G3 — paired wall-time speedup (OGL) vs CPU baseline | timed run, equal end-to-end scope, versions pinned | sm_120, same mesh/case as G2 | speedup > overhead (incl. transfers) | *pending* | *pending* |
  | Rust GPU integration (§4.3) — Rust drives GPU solver end-to-end | automated gate, field error ≤ 0.6% (L-inf vs stock) | build cache for OGL lib | n/a (correctness gate) | *pending* | *pending* |
  | External-benchmark acceptance (Ghia) — OGL/stock vs Ghia 1982 | validator PASS vs reference table | coarse-grid run | n/a (acceptance verdict) | *pending* | *pending* |
  | Harder-case hardening — OGL on cases beyond simple cavity | equivalence gate on next ladder level | larger mesh, more RAM | n/a | *pending* | *pending* |
  | PETSc go/no-go (contingency) — bounded build + G2-shape equivalence gate | build finishes ≤ 30 min; max field error ≤ 0.6% | pinned petsc4Foam v5.0 / PETSc 3.21 / Kokkos | info only | *pending* | *pending* |

  **GPU availability:** RTX PRO 5000 72GB (sm_120, CUDA 13.4) confirmed; 32 cores /
  60 GB RAM / 521 GB free at location date. **Build/cache:** pin OGL/Ginkgo/CUDA/
  Kokkos versions now to lock the working build; record platform+version in every
  manifest so the cache is reusable. **Performance break-even:** defined per task above
  (G3 must clear its overhead threshold; everything else is a correctness/acceptance
  gate, not a perf gate).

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
| GPU solver availability (OGL add-on built; full integration pending) | Medium | Install located (OpenFOAM-14, CPU-only engine); **OGL now built for CUDA/sm_120** (`build_cuda_of14/libOGL.so`). Remaining: paired speedup (G3), Rust-driven GPU execution, and external-benchmark (Ghia) acceptance. PETSc fallback still available |
| GPU real-fluid timeline (multi-month) | Medium | **G0–G2 (build + equivalence match) already done**; only G3 (paired speedup), Rust-driven GPU execution, and external-benchmark (Ghia) acceptance remain before the GPU path is fully credible. Re-estimate on that basis |
| Ginkgo/OGL CUDA build on Blackwell (sm_120) | Low | **G0+G1 DONE**: Ginkgo builds for sm_120 and OGL builds against OpenFOAM-14 with the CUDA executor. Pin CUDA toolkit/Ginkgo/OGL versions to lock the working build |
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
  band** on the same case (GPU runs are non-deterministic). This **CPU↔GPU
  equivalence** is demonstrated for the pressure-linear solve (OGL GKOCG vs stock
  GAMG on identical equations/mesh — equivalence-PASS, 0.002%–0.536% field error;
  G2 ✅). **Measured paired speedup vs the
  CPU baseline (G3) is still pending** and is a separate criterion, not implied by
  the accuracy match.
- **Trusted by construction:** the Phase 5 validation harness verifies and
  validates every build.
- **Mesh output** functionally comparable to the reference commercial workflow.
- **Linux-native**, single-binary-feel app with interactive mesh/solve UI.

---

## 8. Licensing & Copyright Compliance

The full licensing and copyright-compliance rules live in
[licensing.md](licensing.md). This project uses only open-source, public-domain,
or fair-use **tools/excerpts**; fair use never extends to a compiled runtime
dependency (see the runtime-dependency rule in [licensing.md](licensing.md)).
Proprietary CFD products are treated as inspiration only — never as a source of
code, binaries, assets, or geometry.

---

_Last updated: 2026-11-11._
