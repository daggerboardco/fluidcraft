### Fixed

- The Solve panel's automatic Ranks default follows the case's domain
  size: after a new mesh, the rank count resolves from the mesh's cell
  count with the same rule as the CLI's `--parallel auto` (#290), instead
  of always showing the computer's core count. A rank count the user
  edited stays fixed (#296); the choice is remembered for the session,
  because a saved setup cannot tell an edit from the automatic default
  it stored.
