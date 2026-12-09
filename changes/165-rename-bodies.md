### Added

- Bodies in the geometry tree can be renamed: right-click → Rename, F2, or a
  second click on the label opens an inline name editor (Enter accepts, Escape
  cancels). The name shows everywhere the body is named — the tree, the
  material assignment list and messages — and is saved with the document. Names
  are unique and non-empty within the design; a blank or duplicate name is
  refused with a message and keeps the old name. Renaming is a named, undoable
  command (#165).

### Changed

- Re-importing or re-previewing a model keeps a body's name while its body
  still matches by its faces' fingerprints, as face names already do. A body
  that no longer matches falls back to "Body N", and Messages says which names
  were dropped (#165).
