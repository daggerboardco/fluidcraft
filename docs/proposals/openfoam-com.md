# Supporting openfoam.com beside openfoam.org (proposal for #68)

Status: **proposal for the owner to scope**. ADR 0001 keeps openfoam.org 14 as the only
supported distribution and every distribution-specific step behind `src/of.rs`. This
document says what a second writer needs, where it plugs in, how it would be tested and
what the owner decides first. No openfoam.com installation is on the development
machine, so every openfoam.com detail below comes from that distribution's
documentation and tutorials and is marked **to verify** until a real run confirms it.

## Where the two differ for the cases Fluidcraft writes

| Case part | openfoam.org 14 (written now) | openfoam.com (v2412 era) — to verify |
|---|---|---|
| Solver | `foamRun` with `solver incompressibleFluid;` in controlDict (modular solvers) | an application per algorithm: `simpleFoam` (steady), `pimpleFoam` (transient); `application` in controlDict |
| Viscosity | `constant/physicalProperties` (`viscosityModel constant; nu …`) or the written `transportProperties` | `constant/transportProperties` (`transportModel Newtonian; nu …`) |
| Turbulence | `constant/momentumTransport` (`simulationType RAS; RAS { model kOmegaSST; }`) | `constant/turbulenceProperties` (`simulationType RAS; RAS { RASModel kOmegaSST; turbulence on; }`; newer releases also accept `model`) |
| Wall functions | `nutkWallFunction`, `omegaWallFunction`, `kqRWallFunction` | same names |
| Function objects | `#includeFunc yPlus`, `#includeFunc residuals` | `yPlus` and `solverInfo` function objects declared in `functions { … }` with `type` and `libs` |
| snappyHexMesh | Foundation 14 keywords, including `nSmoothSurfaceNormals` in addLayersControls (#22) | similar keywords; layer and quality controls differ in defaults and some names |
| Release numbers | `14`, `dev` | `v2412` (year, month) |
| Environment | `etc/bashrc`, banner names openfoam.org | `etc/bashrc`, banner names openfoam.com (detected since #75) |

## The seam

```text
of::install::Distribution        (exists: Foundation, DotCom, detected from the installation, #75)
of::writer::CaseWriter           (new trait)
    fn control_dict(&self, run: &RunSettings) -> String
    fn viscosity(&self, fluid: &Snapshot) -> (path, String)
    fn turbulence(&self, model: &Momentum) -> (path, String)
    fn functions(&self, wanted: &[Function]) -> String
    fn solver_command(&self, steady: bool) -> Vec<String>
    fn layer_controls(&self, layers: &WallLayers) -> String
of::writer::Foundation14         (today's writer, moved behind the trait unchanged)
of::writer::DotCom               (new; only after the owner's go-ahead and a test install)
```

The installation chosen in Preferences → OpenFOAM picks the writer; each case records
the distribution and version it ran with (#71, `fluidcraft-openfoam.json`). A case made
for one distribution is never run with the other: Mesh and Solve refuse, saying which.

## Test matrix

| Test | openfoam.org 14 | openfoam.com |
|---|---|---|
| Dictionary unit tests (text of each file) | exist | new, from the distribution's tutorials |
| Box baseline: mesh, serial and 2-rank solve (opt-in) | exist | new |
| Laminar and turbulent pipe against theory (opt-in, `tests/pipe_verification_openfoam.rs`) | exist | the same tests, parameterised by writer |
| Pipe example reference values | exist | the same, within the same tolerances |

CI does not run OpenFOAM; the opt-in tests run where each distribution is installed.

## Effort and order

1. Move today's writer behind `CaseWriter` with no change in output (byte-identical
   dictionaries, checked by the existing tests). Small; safe without a second install.
2. Install openfoam.com on a test machine or CI image (an owner decision: what is
   installed where).
3. Write `DotCom` file by file against its tutorials; run the matrix.
4. Lift the "not supported" message for the verified release only; newer releases stay
   "not yet verified" (#71).

## Decisions for the owner

1. Is openfoam.com needed, and for what first (GPU #17, Windows packaging, a user's
   site standard)? That sets which solver paths matter.
2. Which release to target (one dated release at a time).
3. Where it is installed for testing (a machine, a CI image), and whether CI may build
   or download OpenFOAM.
4. Whether step 1 (the trait, no behaviour change) should go ahead now.
