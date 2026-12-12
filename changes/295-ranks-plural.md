### Fixed

- The Solve panel says "1 rank", not "1 ranks", when a case solves on a
  single rank (#295). The same singular case is fixed in the message a
  stopped run's leftover processor folders produce ("asks for 1 rank"), in
  the saved-ranks continuation message, and in the CLI's `parallel`
  residual-check verdict ("1 rank", not "1 ranks").
