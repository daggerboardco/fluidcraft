# Every setup change is a named, undoable command

Undo is missing (#67), and an in-app assistant is a later feature. Both are much harder to add once dialogs change the setup directly.

Every change a user can make to a study's setup goes through a **named command** that can be undone and redone. The ribbon, the tree, dialogs and later the assistant all use the same commands; the assistant never drives the window. Actions that cannot be undone, such as deleting results, are named commands too, but ask for confirmation. Solving, meshing and saving are actions, not setup changes.

## Considered options

- Add undo later, dialog by dialog: rejected; gaps would remain and each dialog would be reworked.
- Let the assistant control the window: rejected; fragile, and its changes could not be previewed or undone reliably.

## Consequences

- New setup features need a command, with a name and an undo, before their dialog.
- How undo interacts with saves, recovery and simulation history is still open (#67).
