### Fixed

- A solve restarted after a stop whose processor folders hold disagreeing saved times no longer starts: it fails before any solver begins, saying the folders do not agree and to inspect the case (#213).
- A solve restarted after a stop whose rank count differs from the leftover processor folders says plainly that the run cannot continue from the saved times and that the folders must be removed first, instead of announcing a time the run could never reach (#213).
- The message for a solve that starts at 0 s and leaves saved results behind names the rank count that saved them and the processor folders holding them, instead of "the same ranks" (#213).