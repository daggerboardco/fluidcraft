### Added

- Advection on the command line: `fluidcraft new --solve-settings '{"advection":"first_order"}'` writes first-order (upwind) convection of velocity, for a run that will not converge. The choice is saved in the study's document and kept when the case is written again; an unknown key or value is refused before anything is written (#158).

### Changed

- Every study now carries velocity with second-order advection (linear upwind) by default, including studies saved before this change; turbulence fields keep their schemes. External flow cases were written with first order before, so solving an existing External flow study again gives different (sharper) results (docs/adr/0026, #158).
