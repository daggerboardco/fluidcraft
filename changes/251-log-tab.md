### Added

- **Log** tab in the Output bar (#251): every command Fluidcraft runs, with its arguments,
  folder, ranks, output, exit status and duration, beside the files it writes, setup
  changes and its messages in full, each line with its time and source. It is saved as it
  grows as `fluidcraft.log` in the Case folder, so it is still there after a crash, and the
  session before is kept as `fluidcraft-previous.log`. Follow stays at the newest line, Clear
  empties the view only, and Export… saves the whole Log as a `.log` file.
