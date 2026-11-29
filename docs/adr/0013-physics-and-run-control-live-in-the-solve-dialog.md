# Physics and run control live in the Solve dialog, with k-omega SST

Study-wide settings (laminar or turbulent, steady or transient, gravity, run length) had no home after the stage layout was replaced (ADR 0004). A separate scenario settings dialog was considered.

The **Solve dialog** holds them in two tabs, as established CFD tools do. **Physics**: flow, laminar or turbulent, steady or transient, gravity (ADR 0017), inlet turbulence (ADR 0011); heat transfer and compressibility shown greyed out as later. **Control**: steady or transient settings, save interval, Continue from (continuing an earlier run, which is not an initial condition), and a loose-to-tight convergence slider. F8 solves again with the last settings. The turbulence model is k-omega SST, with the estimated Reynolds number shown as a hint for choosing laminar or turbulent. Material reference conditions are set with materials (the Environment), not here.

## Considered options

- A scenario settings dialog on the top tree node: rejected; not how established tools work.
- k-epsilon as the turbulence model, as some tools default to: rejected; SST handles near-wall flow better. Fluidcraft's current solves are laminar, so SST still needs verification and validation here.

## Near-wall treatment

With k-omega SST, walls use OpenFOAM's `kqRWallFunction`, `nutkWallFunction` and `omegaWallFunction` with `blended true`, so one setting works from fine to coarse wall meshes. y+ is reported from the wall shear stress, because OpenFOAM's yPlus output uses k and is wrong for the finest cells. Messages warns for y+ between 3 and 12. Tests against pipe friction and a backward-facing step with published data found errors of 12 to 28 % only in that band, within about 5 % elsewhere, with the blended treatment converging where the switching one oscillated. Established tools also blend for omega-based models by default.

## Consequences

- Steady cases use OpenFOAM's steady solver settings instead of a transient run stopped when settled.
