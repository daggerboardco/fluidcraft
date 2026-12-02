### Added

- Signed cases (#120, docs/case-checks.md#signed-cases-120). Preferences → Security →
  Signing: Sign cases when saving, the Signing key (from GnuPG's secret keys) and Trusted
  keys (full fingerprints), all off by default. On Save, GnuPG signs a manifest of every
  file, folder and link in the case folder, with the case's identity and the time; the
  signature and the signer's public key are kept in the case folder. Code is signed only
  after it was allowed in the case question, and a case with `dynamicCode` is not signed.
  A key revoked in the user's keyring is refused. Fluidcraft never touches secret keys.
  Before a run with code, the signature is checked in a throwaway keyring and counts only
  for a trusted fingerprint: with Run code in cases set to Always, code in a case signed
  by a trusted key runs without asking, and the question says what the signature showed.