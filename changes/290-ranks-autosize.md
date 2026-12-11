### Changed

- `fluidcraft solve` without `--parallel` now runs on this computer's cores
  instead of serially: every physical core but one, so the computer stays
  responsive (the app's Automatic rule), and at least one. `--parallel auto`
  says the same explicitly, a number fixes the count and `--parallel 1` runs
  serially. The help text and the tool contract explain the rank count and
  its default (#289).
- A document saved without a rank count (before the key was written) starts
  from the app-wide default — the computer's cores — instead of one rank
  (#289).
