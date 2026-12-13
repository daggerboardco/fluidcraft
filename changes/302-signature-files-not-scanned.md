### Fixed

- A signed case is no longer refused when the bytes of its own signature files happen
  to look like a reference leaving the case: the scan skips the signature's own files
  (`fluidcraft-signature.manifest`, `.sig` and `.key`), which OpenFOAM never reads
  (#302).
