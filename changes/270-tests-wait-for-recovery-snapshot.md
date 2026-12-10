### Repository

- Two GUI tests no longer fail now and then on a slow machine: what they ask for while
  a recovery snapshot is being written (Close, a case operation, Ctrl+S) waits for it,
  and now so do they (#270).
