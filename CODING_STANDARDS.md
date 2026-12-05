# Coding standards

Reviewers check every change against these rules, as well as [CONTRIBUTING.md](CONTRIBUTING.md).
Terms are those of the [domain glossary](CONTEXT.md).

## Files and folders the app writes

- Never follow symbolic links: check with `symlink_metadata` (or open without following)
  before reading, writing, renaming or removing, and refuse a link where a file or folder
  is expected.
- Never write outside the **Study folder**, except the document the user chose and the
  app's own settings. Two documented exceptions replace the app itself, and follow the
  other rules here (no links followed, a new hidden file renamed into place, only what
  they made removed on failure):
  - Help → Check for updates…'s **Download and install** replaces the running AppImage
    and writes its hidden partial file next to it ([ADR 0021](docs/adr/0021-the-update-button-replaces-only-an-appimage-and-trusts-only-the-signed-manifest.md)).
  - The install script writes the AppImage in `~/Applications`, the menu entry and the
    icon under the user's data folder ([ADR 0019](docs/adr/0019-linux-installs-are-a-user-level-appimage-and-updates-are-signed-with-ml-dsa.md)).
- Refuse a folder that is not empty when something new is created in it (a **New case**,
  a **Save As** copy, an unpacked **Share file**).
- Build a new folder in a temporary sibling and rename it into place when complete. On
  failure, remove only what this operation created; never remove what was already there.
- Reading another document (a template, an example, a recent study, a share file) is
  read-only and leaves no files behind: no locks, caches or partial copies.
- Two documents never share a **Study folder** or a **Case folder**.
- Every refusal tells the user, in plain words, what was refused and what to do instead.
- Each rule above has a test of its failure path (a link, a non-empty folder, a failed
  rename, a shared folder), not only of the success path.

## Undo

- Every change you can see in a **Scenario**'s setup is a **Setup command** that Undo
  reverses, including follow-on changes the app makes itself (a fit to the model, a
  value carried over, a table re-sorted). Its test does the change, Undo, and Redo.

## User-visible text

- Use the glossary terms in [CONTEXT.md](CONTEXT.md): the **Design study tree** branch
  names (Geometry, Materials, Boundary conditions, Initial conditions, Mesh, Solve,
  Results) and the dialog and menu names it defines. Never say "stage" and never use a
  term listed under _Avoid_.
- Name the unit the user selected (the study's **Unit system** or the field's own unit),
  not the unit the value is stored in.
- Never name other companies' commercial products, in the app or in its documentation,
  tests, commit messages and pull requests. Describe the behaviour instead. The privacy
  check (`scripts/check_privacy.py`) reports such names as `proprietary-name`.
  Open-source tools the app integrates or depends on (OpenFOAM, its distributions'
  sites, crates, licences) are named as needed.
