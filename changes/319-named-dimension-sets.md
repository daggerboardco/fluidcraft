### Fixed

- Saved results whose `dimensions` entry names a dimension set instead of
  listing seven exponents — as OpenFOAM 14's tutorials and templates ship
  them, e.g. `dimensions [turbulentViscosity];` for `nut` and `nuTilda` —
  are read: loading such a field, and animating it, no longer fails with
  "invalid number" (#307). The names resolve through OpenFOAM's own table
  of named dimension sets; `dimensions [];` reads as dimensionless.
