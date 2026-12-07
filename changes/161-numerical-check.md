### Repository

- A numerical check of the External volume's Slip/Symmetry sides and of second-order advection, opt-in with OpenFOAM 14 (`tests/external_settings_openfoam.rs`): Slip sides carry the flow along them while walls on the same faces hold it at zero, and second order keeps a higher peak vorticity in a bluff body's wake than first order. Case, mesh, run length and the measured numbers are in docs/validation.md (#161).
