### Changed

- The External volume's lower, upper and side faces are now Slip/Symmetry by default instead of no-slip walls, for every External flow study, including studies saved before this change and cases written without `--domain`, so a wake is no longer held by walls nobody asked for. Solving an existing External flow study again gives different results (docs/adr/0026, #159).
