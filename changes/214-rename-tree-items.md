### Added

- The Design, Geometry and Scenario rows in the Design study tree can be
  renamed: right-click or Shift+F10 → Rename, F2, or a second click on the
  label opens an inline name editor (Enter accepts, Escape cancels). The
  name shows on the row and is saved with the document. Names are unique
  and non-empty within the study; a blank, illegal or duplicate name is
  refused with a message and keeps the old name. Each rename is a named,
  undoable command, and it never moves or renames a folder on disk (#214).
- The External volume under Geometry can be renamed like a body (#165):
  its menu's Rename, F2 or a second click on the label open the inline name
  editor, and the rename is recorded as its own command (#214).
