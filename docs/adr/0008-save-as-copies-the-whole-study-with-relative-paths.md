# Save As copies the whole study; paths inside a study are relative

A Design study is a document plus a Study folder of case folders, meshes and results (ADR 0006). Two documents must never share case folders, or solving one would overwrite the other's results.

**Save As** copies the document and the whole Study folder to a new name and location and opens the copy; the original is left untouched, and Save As is refused while a solve is running or queued. Paths inside a study are stored **relative to the document**, so a study can be moved, renamed or copied as a whole. The single self-contained file for sending a study to someone is the **Share file**: the chosen Designs and Scenarios at one of five contents levels (Support, Archive, All results sets, Last results set, Everything; Support by default, as established tools do). Opening a share file unpacks it into a new folder named after it. Example packs are share files (ADR 0003).

## Considered options

- Absolute paths, as some established tools store them: rejected; moving or renaming a study folder would break it. This is a deliberate difference from those tools.
- Save As writes only a new document pointing at the same Study folder: rejected; two documents would share case folders.
- A self-contained document holding everything: replaced by the Share file; the everyday save stays a document plus its Study folder, which avoids rewriting large results on every save.

## Consequences

- Save As can take time and disk space for studies with large results.
- The storage format of case data and share files is still to be chosen by benchmark (docs/setup-design-decisions.md).
