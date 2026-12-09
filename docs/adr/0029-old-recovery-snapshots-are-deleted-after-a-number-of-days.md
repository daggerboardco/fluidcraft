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
- When the preferences can't be known (a corrupt or unreadable file, a link to nothing, or a missing file where one may be lost), they may have said to keep everything: deletion is off, at that start and every later one, until the user turns it on. After a corrupt file that is saved at once, and the notice says so. A settings folder that is itself a link counts as one that may be lost while it holds no file, as its drive may not be connected; there is no notice then, only the setting shown off. A link higher up, such as a whole `~/.config` on a drive, is not told from a first start when its mount point is there but empty: many systems have such links in normal use.
- With two windows open, each of the two settings is saved only by the window that changed it, so saving something in one never undoes what the other chose. Opening Preferences shows what the file says then.
- A Fluidcraft from before this setting doesn't know it. One open beside this version can write its own older copy of the file over a choice made here: without the setting, which reads as on, or with the choice it read at its start.
- A hand-edited 0 days turns deletion off.
- Ages follow the computer's clock. A clock set far ahead makes every snapshot of an ended process old, and one written while the clock was far behind looks old once it is right again.
- A process number used again by another program keeps its old snapshot until that program ends too.
- A Fluidcraft running in another container is not seen as running. If its snapshot is old enough to be deleted, it is written again at the next interval.
- The Log says how many were deleted and how much space that freed, and what could not be deleted.
- Part-written files that a killed Fluidcraft leaves in the folder are not cleaned up: they don't have a snapshot's name.
- Tests keep their snapshots in folders of their own (#260), so no test can delete a developer's.
