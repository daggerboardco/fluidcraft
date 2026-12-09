# Old recovery snapshots are deleted after a number of days

While a document has unsaved changes, Fluidcraft writes a **Recovery snapshot** of it to a folder of its own, outside the study, and nothing ever deleted one: they stayed after the document was saved, filled the disk, and hid the one that mattered in File → Recover (#261).

At start, snapshots last written more than 30 days ago are deleted, in the background. Preferences → General sets the number of days, or turns deletion off. 30 days is also what two common Linux defaults use for old temporary files: the desktop privacy setting `old-files-age` (gsettings-desktop-schemas) and systemd's `tmp.conf` for `/var/tmp`.

Deleting a user's work by mistake is worse than keeping a file too long, so only a file that is certainly an old snapshot goes: a regular file directly in the folder, with the exact name the app gives a snapshot, whose process has ended. Links, folders, other files, dates in the future and a linked folder are left alone.

## Considered options

- **Delete a snapshot when its document is saved or closed:** left for its own decision. It keeps the folder small, but takes away the second copy at the moment a save may have gone wrong.
- **Keep the newest few, or limit the folder's size:** rejected. Either could delete last night's crash after a busy morning. An age is easy to say and to predict.
- **Move them to the desktop's trash:** rejected. A snapshot can be large, and the trash would then hold the disk space instead.

## Consequences

- The age counts from the last write, not from the crash being noticed: someone who comes back to a crashed study after more than the set number of days finds its snapshot gone at the next start.
- When the preferences can't be read, nothing is deleted at that start: they may have said to keep everything.
- A process number used again by another program keeps its old snapshot until that program ends too.
- A Fluidcraft running in another container is not seen as running. If its snapshot is old enough to be deleted, it is written again at its next change.
- The Log says how many were deleted and how much space that freed, and what could not be deleted.
- Tests keep their snapshots in folders of their own (#260), so no test can delete a developer's.
