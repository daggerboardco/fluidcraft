# Every setup change is a named, undoable command

Undo is missing (#67), and an in-app assistant is a later feature. Both are much harder to add once dialogs change the setup directly.

Every change a user can make to a study's setup goes through a **named command** that can be undone and redone. The ribbon, the tree, dialogs and later the assistant all use the same commands; the assistant never drives the window. Actions that cannot be undone, such as deleting results, are named commands too, but ask for confirmation. Solving, meshing and saving are actions, not setup changes.

## Considered options

- Add undo later, dialog by dialog: rejected; gaps would remain and each dialog would be reworked.
- Let the assistant control the window: rejected; fragile, and its changes could not be previewed or undone reliably.

## Consequences

- New setup features need a command, with a name and an undo, before their dialog.
- Save is an action, not a command, and keeps the history: Undo after Save restores the previous setup, which the next Save writes.
- Open, recovery, New and Close replace the setup and clear the history, as does switching scenario from Simulation history (activating a scenario or creating a variation); commands recorded against the old setup no longer apply.
- An edit in progress (a value being typed or dragged) is committed as its command before Save, Save As, a run, solve or mesh start, navigation, Undo, Redo, and before a document or scenario is opened, closed or created, so none of them acts on the old value.
