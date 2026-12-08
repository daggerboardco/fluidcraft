### Fixed

- In the setup dialogs, a text or number field reached by Tab (or focused when the dialog
  opens) has its whole value selected, so typing replaces it: Tab to a field showing 20 and
  type 25 now gives 25, not 2025. Up and Down still step a number field (#47, #234).
