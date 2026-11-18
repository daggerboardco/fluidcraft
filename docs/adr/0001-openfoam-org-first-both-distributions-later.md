# Target openfoam.org now; plan to support both OpenFOAM distributions

OpenFOAM exists as two independently developed distributions with incompatible case formats: openfoam.org (OpenFOAM Foundation, numbered releases such as v14) and openfoam.com (dated releases such as v2412). Fluidcraft already writes OpenFOAM-14 (openfoam.org) cases, so we target the current openfoam.org release now. We plan to support openfoam.com later, because it may be needed for GPU acceleration, Windows packaging and release stability.

To keep that possible, all distribution-specific case writing and tool detection stays behind one boundary (today `src/of.rs`). Each case records the distribution and version it ran with. The OpenFOAM version manager installs newer releases but marks them "not yet verified" until the test suite passes on them.

## Considered options

- openfoam.org only, permanently: rejected, because it would rule out openfoam.com's GPU and Windows options.
- Switch to openfoam.com now: rejected, because it means rewriting and re-testing the case writer before there's a proven need.
- Support both from the start: deferred, because it doubles case-writing and test work before the GUI rework.
