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
- Delete on its own only a file that is certainly the app's and no longer used: an exact
  name, a regular file, its process ended ([ADR 0029](docs/adr/0029-old-recovery-snapshots-are-deleted-after-a-number-of-days.md)).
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
- A judgement call for reviewers: a new tool on the **View toolbar** follows its
  convention ([docs/gui.md](docs/gui.md#home-and-guided-setup-increment)): main actions
  (Solve, Animate) are labelled buttons with icon and text, secondary tools are icon
  buttons.
- `scripts/check_glossary.py` (CI) reports the _Avoid_ words it can judge on its own;
  a word with a qualifier ("ribbon (for this row)") is the reviewer's to check.
- Name the unit the user selected (the study's **Unit system** or the field's own unit),
  not the unit the value is stored in.
- Never name proprietary engineering software (CFD, CAD and simulation tools) or the
  companies behind it, in the app or in its documentation, tests, commit messages and
  pull requests: describe the behaviour instead. The privacy check
  (`scripts/check_privacy.py`) reports such names as `proprietary-name`. Hardware,
  platforms, services, libraries, standards and the open-source tools the app uses
  (OpenFOAM and its distributions' sites, crates, licences) are named where useful.

## Tests and checks

- A test must be able to fail: with the fix reverted (or the code it covers broken), it
  fails. Reviewers check this for each new test; the weekly mutation test reports code
  changed on `main` that no test notices (see [CONTRIBUTING.md](CONTRIBUTING.md)).
- A test that writes a script and runs it writes it with `test_scripts::write`
  (`src/test_scripts.rs`), never `fs::write`: Linux now and then refuses to run a file this
  process has just written ("Text file busy") while another test starts a process.
- A security check (a refusal of links, paths, folders, inputs or environments) ships
  with committed adversarial cases: crafted inputs that must be refused or asked about.
  Every probe a reviewer builds against it becomes one of those tests.
- Every new product or verification threshold cites the ADR or the owner's approval it
  comes from, beside the number: a solver or verification acceptance bound (a
  convergence residual, an error tolerance against a reference solution) and any limit
  behind a pass/fail verdict the app shows the user. A unit test's floating-point
  comparison tolerance (`(a - b).abs() < 1e-9`) is not such a threshold and needs no
  citation.
- A change to a format the app writes (documents, preferences, My Materials) adds a
  fixture saved in the new format to `tests/fixtures/documents/`, with its test
  ([how](tests/fixtures/documents/README.md)); older fixtures keep opening unchanged.
