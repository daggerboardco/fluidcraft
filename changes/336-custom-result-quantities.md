### Added

- Results: custom result quantities (#336). "Custom quantity…" in the Global
  tool's strip (and the synced task-pane controls) opens a dialog that defines
  a quantity by name from an expression over the quantities saved at the
  current time — numbers, `+`, `-`, `*`, `/`, whole-number `^` and parentheses.
  A quantity an expression reads is the one the view shows it as (a vector as
  its magnitude, the solver's kinematic pressure as static gage pressure), and
  added or subtracted quantities must have the same dimensions. A defined
  quantity joins the quantity choices, loads off-thread like a built-in one and
  displays under the same legend and the same semantics (#326); the definitions
  are saved with the document. A rejected definition says what is wrong and
  keeps the dialog open.