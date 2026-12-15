### Added

- Results > Global: the strip's "Vector quantity" combo lists the case's vector
  quantities alongside the scalar "Result quantity" (#334). Choosing one loads
  its components off-thread and draws an arrow per non-zero cell over the whole
  model — the shaft runs from the cell centre along the vector, its length
  grows with the magnitude; choosing a new saved time redraws the arrows at
  that time, and "None" clears them. The scalar quantity choices are unchanged
  (#326, #333).