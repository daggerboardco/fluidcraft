### Added

- Results > Global: the strip's "Vector quantity" combo lists the case's vector
  quantities alongside the scalar "Result quantity" (#334). Choosing one loads
  its components off-thread and draws arrows over the whole model — the arrow
  length grows with the vector magnitude; choosing a new saved time redraws the
  arrows at that time, and "None" clears them. The scalar quantity choices are
  unchanged (#326, #333). The arrow sampling is reworked by #345.
