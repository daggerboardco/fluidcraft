# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Changes not yet assembled here are fragments in [changes/](changes/README.md), one per
pull request; `scripts/assemble_changelog.py` adds them at a release.

## [Unreleased]

### Repository

- The project moved to a new public repository. Issue and pull request numbers
  written before the move refer to the previous repository; open items were
  recreated with new numbers (docs/previous-numbers.md).
- SECURITY.md points to GitHub's private vulnerability reporting; the example
  download notice no longer says the repository is private.
- The default branch was renamed from `master` to `main` on 2026-12-03. Open pull
  requests now target `main`; CI runs on pushes to `main`, and the PR base check
  requires `main`. Update an existing clone with:

  ```sh
  git branch -m master main
  git fetch origin
  git branch -u origin/main main
  git remote set-head origin -a
  ```

### Removed

- The Box baseline template, its start page walkthrough and File → Box baseline
  example (#121): the External flow template replaces them.
- The Boundary conditions task pane panel and the separate region naming (#150): the
  region table, Geometry → **Name faces…**, the view's "Assign selection to …" toolbar and
  Add region name are gone. Faces are named by the boundary condition they get, in the
  Boundary condition dialog.
- The Geometry task pane panel (#147, docs/adr/0004). Selecting Geometry gives the 3D
  view its room. Everything it held has a home: the unit system and model file are on
  the Geometry row (inline), the dimensions and boundary regions in its description and
  the dimensions at the bottom right of the 3D view; what blocks creating the case is the
  row's needs line; Change length units…, Import geometry…, the model's unit (Model
  unit…), Preview geometry, the face list (Name faces…), the flow box for External flow
  (External volume…), Create independent case and the geometry review (Review geometry
  assignments…, while one is pending) are in the Geometry row's right-click menu; a
  selected piece's Show and Material are in the piece row's menu; Load generated surface
  stays in the Case menu.
- The Stage list, its View → Stage list entry and the Case menu's stage items (#146):
  the Design study tree and the Ribbon replace them.
- The view buttons on the toolbar over the viewport (#131): the four orbit buttons, Zoom
  view in and out, Fit view and the Show surface eye. The toolbar keeps Solve and, on
  Results, Slice. Every action stays reachable: View → Camera and surface (Show surface,
  Fit view, the axis views, orbit, zoom and pan, now acting on the Results field view too)
  and the focused view's keys (arrows orbit, Shift+arrows pan, plus/minus zoom, Home fits).
  The Results field view is now a Tab stop for those keys.
- The built-in Therminol 66 fluid. Its property data traces back to the manufacturer's
  datasheet, which the default library does not use (docs/adr/0009). Documents and
  commands that name it now report an unknown fluid.

### Added

- **Set up solver** (#108, docs/adr/0018). On Ubuntu, Fluidcraft offers it at start when
  no supported OpenFOAM is found, and Preferences → OpenFOAM has it to install or repair
  the solver. It installs openfoam.org's `openfoam14` package at the pinned pack
  20261008 without recommended packages and holds it with `apt-mark hold`, asking for
  the admin password once (one `pkexec` for the whole setup). It adds openfoam.org's
  package source, trusting openfoam.org's key for that source only, unless the system
  already has one. The dialog shows each step and apt's own progress; Cancel stops it
  before the installation and puts back what it changed (the source it added, a hold it
  lifted). A failure names the step that failed and the system's message, with Try
  again. When this Fluidcraft pins a newer pack than the one installed, it asks before
  upgrading; the installed solver keeps working until then. Other systems are pointed
  to openfoam.org. `fluidcraft setup-solver` runs the same setup without the window
  (`--admin sudo` for headless runs) and `--status` reports whether it is needed; it
  exits with status 75 when a download failed, so a script can try again (#111).
- **Set up solver on Arch** (#112, docs/adr/0018). It builds the solver package
  `openfoam14-bin`, which repackages openfoam.org's Ubuntu 26.04 build of pack 20261008
  (pinned SHA-256) with Arch's own libraries and no ParaView, and installs it with
  pacman, asking for the admin password once. makepkg runs as `nobody`, never as root
  or as the user, in a new folder only `nobody` can open, so none of the user's
  processes can change the recipe or the sources while it builds; root installs only
  its own copy of the built package, in a folder only root can change, and only when
  its `.PKGINFO` names `openfoam14-bin` at the pinned version.
  The libraries the solver needs are installed first, so the package's library check
  runs while it is built; if the build fails or is cancelled they are removed again.
  The AUR's source-built `openfoam-org` package is found and used when it is installed.
  The recipe is in `packaging/aur/openfoam14-bin`, ready for the AUR. The install test
  runs on a clean Arch container too: Set up solver as a normal user, then the small
  test case meshed, solved and checked.
- On Ubuntu 26.04 every OpenFOAM environment load and tool gets
  `HWLOC_COMPONENTS=-gl` unless the user's environment sets it: OpenFOAM hangs while it
  starts there otherwise (#108, docs/adr/0018).
- A Linux AppImage of Fluidcraft, with its icon and menu entry, and a binary archive
  of both programs for the AUR package (#106, docs/adr/0019). CI builds them on the
  oldest Ubuntu LTS runner, starts the AppImage there and on the newest Ubuntu LTS,
  and keeps the files and a screenshot as workflow artifacts; nothing is published.
  `bash packaging/linux/build.sh` builds the same files (packaging/linux/README.md).
- One-command install on Ubuntu (#110, docs/adr/0019), shown in the README:
  `wget -qO- …/install.sh | sh`. It installs for the current user with no admin
  rights: the AppImage as `~/Applications/Fluidcraft.AppImage` (the file Download and
  install replaces) and a menu entry and icon under `~/.local/share`. It checks the
  download's size and SHA-256 against the release's `latest.json` before marking it
  executable, and `latest.json`'s ML-DSA-87 signature when the system's OpenSSL is 3.5
  or newer; otherwise it says plainly that the signature wasn't checked, and why, and
  that the download was checked against the SHA-256 in the release's file list, which
  came over HTTPS. A release's script always holds the release key: it isn't written
  without one, and it reads no variables that change where it downloads from or which
  key it trusts (tests write a test script with a throwaway key). It explains how to add FUSE when there is no
  setuid `fusermount3`/`fusermount`. Running it again installs the newest release in
  the same place. The release files now include `install.sh`. A new CI install test
  runs the README's command on the newest Ubuntu LTS against CI's own build, signed
  with a throwaway key, refuses a tampered AppImage and a tampered `latest.json`, and
  starts the installed app on a virtual display (`.github/workflows/install-test.yml`).
  With the installed app's own program it then runs Set up solver, trying a failed
  openfoam.org download again, meshes and solves a small test case on one rank (the pipe
  on a coarse mesh, `tests/fixtures/install-pipe`) and checks that it is steady and
  within loose ranges, such as flow out equal to flow in (#111).
- Help → **Check for updates…** (#107, docs/adr/0021) says whether a newer Fluidcraft
  exists. It reads the latest release's `latest.json` and its ML-DSA-87 signature
  (`latest.json.sig`) with no GitHub API call, and trusts nothing in it until the
  signature checks out against the public key built into the app. The dialog shows
  Checking… (with Cancel), Up to date, Update available (the version, What's new as
  plain text, the download size and a link to all release notes), Can't check (the
  reason, with Try again; it names "the release server"; before the first release
  it says only "No release has been published yet.") or Signature check failed (in plain words,
  with Report an issue and Close; the technical detail goes to the log). Only a signed
  version newer than the running one is offered, never a pre-release or an older
  version.
- **Download and install** in Check for updates (#109, docs/adr/0021) updates an
  AppImage install. The download goes to a new hidden partial file next to the AppImage
  (`.Fluidcraft.AppImage.<process>-<n>.part`, never a file that was already there) with
  a progress bar (megabytes done and total) and
  Cancel, while the app keeps working and a running mesh or solve is left alone. Only
  an https address of the file the signed manifest names is downloaded. Its SHA-256 is
  checked against the signed manifest: a mismatch deletes it and says nothing changed,
  and Cancel or any failure deletes it too. The verified file is marked executable and
  renamed over the running AppImage, keeping its path. **Restart now** closes the app
  the normal way (unsaved documents get the usual prompt, and Cancel there cancels the
  restart) and then starts the new copy; it waits while a run is in progress. **Later**
  keeps the old version until the app is closed. An install under `/usr` gets the
  pacman message with **Copy package name**; any other install the app can't replace
  links to the release page. The app never runs pacman.
- `scripts/update_manifest.py` writes a release's `latest.json` (format number,
  version, date, that version's CHANGELOG section as notes, and each download's name,
  URL, SHA-256 and size) and signs it with ML-DSA-87 through OpenSSL 3.5 or newer.
- The maintainer's signing script and the pre-publish check (#114, docs/adr/0022).
  `scripts/sign_release.py` downloads the draft release and stops at the first
  problem: a file whose SHA-256 differs from `latest.json`, a version that differs from
  the tag or the release commit's `Cargo.toml`, notes that differ from that version's
  CHANGELOG section, or an example pack that, packed again, differs from its catalogue
  pin. Only then does it sign `latest.json`, check the signature against the release
  commit's public key, and upload the packs and `latest.json.sig`. The **Pre-publish
  check** workflow (`scripts/check_release.py`, also runnable locally) reads the draft
  and prints each condition with PASS or FAIL: exactly the expected files, each
  matching the signed `latest.json`, the signature, the packs, a passed install test on
  the release commit, immutable releases on, and no tag yet. Neither one publishes.
- The download check and the nightly install test (#116, docs/adr/0020, docs/adr/0022).
  When a release is published, the **Download check** workflow installs it on the
  newest Ubuntu LTS with the README's command as it is written (no GitHub account, no
  test settings, the real public key), starts the app, sets up the solver and solves the
  install test's small case; it also checks that every example pack downloads
  anonymously at its pinned size (`scripts/check_pack_downloads.py`, #73's check) and
  that `gh release verify` accepts the release attestation. Started by hand with the
  version after the AUR push, it installs `fluidcraft-bin` from the AUR on Arch with the
  README's commands and solves the same case. The **Nightly** workflow runs the install
  test on `main` every night when there are new commits since the last nightly run that
  passed; a failure opens or updates one tracking issue, "The nightly install test fails
  on main".
- The Arch install: the AUR package `fluidcraft-bin` (#113, docs/adr/0019), shown in the
  README (`yay -S fluidcraft-bin`, or `git clone` and `makepkg -si`). It installs the
  release's binary archive under `/usr`, checked against its pinned SHA-256, so pacman
  owns the files and Check for updates… says to update with pacman. The solver is an
  optional dependency: Set up solver installs it. `scripts/aur_package.py` writes the
  `PKGBUILD` and `.SRCINFO` from one template for a set of release files (version,
  download address and the archive's SHA-256, which must match `SHA256SUMS`), for CI
  and for the release. The Arch install test now builds the package from CI's archive
  with makepkg as a normal user, installs it with `pacman -U`, checks that every file is
  under `/usr`, and starts the app on a virtual display with a screenshot before it sets
  up the solver and solves the small test case.
- Two built-in templates, Internal flow and External flow, on the start page and in
  File → New from template…, each with a one-line description (#121, docs/adr/0023).
  Internal flow starts with water, laminar flow, the pipe example's mesh sizes and an
  inlet (Velocity 0.1 m/s) and an outlet (Pressure 0 Pa) that a pipe's open ends take
  on import. External flow starts with air in a flow box fitted around the first model,
  aluminium in the part and the box's inlet and outlet. A template's boundary
  conditions that no face has yet are listed as "Not on any faces yet", offered first
  for the selected faces, and listed by Solve until they are put on faces or removed.
  Switching to Internal flow with a model puts such a condition on the faces of its
  name, as an import does, and it no longer waits. Undo of Import geometry puts back
  what the import did to the template's setup: the conditions its faces took and the
  flow box fitted around it.
- Boundary conditions on faces (#150, docs/adr/0010). On Boundary conditions, click faces
  in the 3D view (Shift or Ctrl+click adds), right-click → **Boundary condition…**: a
  dialog with the condition's name (its OpenFOAM patch name), type, value with its unit,
  options and the faces it applies to. Each condition is a row under the branch
  ("inlet · Velocity", its value and faces in the description) with **Edit boundary
  condition…** and **Remove boundary condition**; faces without one are insulated no-slip
  walls and are not listed. The view draws each condition's faces in its colour with
  stripes and the walls grey, with a legend. Apply and Remove are named commands (one Undo
  puts back the faces and the condition). Solve's readiness list says a blocking rule once,
  as a link to the branch; a closed box only warns, on the branch ("2 conditions · closed
  box") and when Solve starts. External flow's inlet and outlet are edited in the same
  dialog. Keyboard: Shift+F10 on the branch, a condition row or the focused 3D view.
- Boundary condition types and options (#150, docs/adr/0010), in the case writer and the
  Boundary conditions table: **Velocity** (Constant or Fully developed, Reverse), **Volume
  flow rate** (Constant or Fully developed, Reverse), **Mass flow rate** (Reverse; written as
  the volume flow with the fluid's density), **Pressure** (Gage or Absolute; Static or
  Total) and **Slip/Symmetry**, besides the No-slip wall. Values are positive into the
  fluid. Fully developed is the mean over a flat surface with OpenFOAM's laminar or
  turbulent boundary-layer profile (`flowRateInletVelocity`); a Total pressure is
  `totalPressure`, an opening to still surroundings. Flow coming in without a pressure
  condition is refused with "Boundary conditions: the fluid region has flow coming in but
  no pressure condition. Add one where the flow leaves."; a region with no flow condition
  (a closed box) is allowed, with a pressure reference point inside the fluid. Volume flow
  fields keep their unit when the fluid changes (#174). Checked in OpenFOAM 14: a velocity
  in and a Static pressure out carry the set flow; Reverse with a Total pressure opening
  draws it in through the opening. The command line takes the Environment pressure as
  `--environment-pressure-pa` for absolute pressures.
- Case checks before meshing and solving (#118, #119, docs/case-checks.md). Fluidcraft
  checks the case for code OpenFOAM would compile or run (`#codeStream`, `#calc`, code
  blocks, `coded…` types, `systemCall`), for libraries it would load other than the
  installation's own, and for files it would read from outside the case folder
  (`#include`, file names, links). **Check this case before it runs** lists each with its
  file and line: Allow once, Always allow these folders, or Cancel. Preferences → Security
  gains **Run code in cases** (Ask, Allow for cases I created, Always; default Ask; a case
  from elsewhere that is not signed always asks) and **Case files outside this case
  folder** (Ask, Only allowed folders, Allow; default Ask) with its list of allowed
  folders. Fluidcraft's own cases pass without a question.
- Help → User guide (#75): a guide to the whole workflow, built into the app from
  docs/user-guide.md so it works offline, shown one section at a time with Previous
  section and Next section. Opening it is announced in the status area, and each
  section's position ("Section 2 of 12: Starting a study") is read out as it changes.

- Initial conditions (#151, CONTEXT.md **Initial condition**). A fluid starts at rest at
  0 Pa, so a new study solves without opening anything; the Initial conditions branch
  says **Defaults**, or how many values are set ("1 condition"). Right-click a fluid body
  in Geometry or the Initial conditions branch, or the Ribbon's **Initial Conditions**
  (now enabled) → **Initial condition…** opens a dialog with the fluid's starting
  **Velocity** (x, y, z, with a unit selector) and **Gage pressure** (static, relative to
  the Environment pressure, with a unit selector), **Reset to defaults**, **Apply** and
  **Close**. Apply is the named command Edit initial condition (Undo and Redo); units
  chosen in the dialog take effect only with Apply. Until a case can be written per
  body, the dialog sets one initial condition for every fluid body (it says so, and
  its title names them all). The
  values are saved in the document (`initial_conditions`) and written as the
  `internalField` of the case's `0/U` and `0/p` (the pressure divided by the fluid's
  density, like an outlet pressure; `fluidcraft::initial`). The case has one fluid
  region: fluid bodies that start differently (only a document saved before the
  condition was shared) are reported on the branch and stop the case being written. A
  saved entry that cannot be read (unknown fields, a value that is not a number) is
  kept as saved and written back, the open status says so, and while a fluid body's
  entry cannot be read the case is not written; Apply replaces it. The command line takes them as `--initial`
  (`{"velocity":[…],"pressure_pa":…}`). A solid body has no initial condition and says
  so.
- Outlet gage pressure (#171, docs/units.md). Every outlet pressure (the flow box outlet
  of External flow and each Internal flow pressure outlet) is entered as a static gage
  pressure, relative to the Environment pressure, in a value field with its own unit
  selector: **Outlet gage pressure** and **Outlet gage pressure for <region>**, Pa by
  default, psi or in H₂O in the foot and inch systems by the fluid's phase. It is stored
  in Pa (`outlet_pressure_pa`, and `pressure_pa` in a pressure outlet) and written to the
  case's `0/p` divided by the Scenario fluid's density at the Environment
  (`fluidcraft::pressure`), the density of its transport properties. A pressure stays as
  entered when the fluid changes; the case's kinematic value follows the new density.
  With no fluid assigned, a case is not created while an outlet holds a pressure other
  than 0 Pa. Results show the solver's p as static gage pressure, p × ρ from the case's
  `fluidcraft-material.json`, labelled "p (gage)", in a pressure unit with the legend's
  selector; a case without that file shows "p (kinematic)" in m²/s², and so does one
  whose file cannot be read, with a note saying why.
- Edit material keeps the units of entered values (#174, docs/adr/0016). When the new
  fluid's phase changes the default pressure unit (foot and inch systems: psi for
  liquids, in H₂O for gases), a pressure field that holds a value (an outlet pressure
  other than 0 Pa, an Environment pressure other than 101 325 Pa) keeps the unit it is
  shown in, as part of the same Edit material command; Undo puts the fluid and the unit
  back together. A field with no value entered, or added afterwards, follows the new
  default. Volume-flow fields will register the same way.
- Screenshot scenes for the outlet gage pressure (Pa in a metric study, psi for a liquid
  in the foot system, the flow box outlet) and the Results legend of p in Pa.
- A **Source** button beside Edit material's Name (#66): it opens a bubble, "Where the
  values come from", with each property of the chosen material and the publication its
  value comes from, linked where it has a link (a DOI where there is one). Default
  fluids give the literature behind CoolProp's models and the CoolProp release; Default
  solids give the full citation of each value's source. A study's Local copy shows the
  library's citations while its values match the library's, and otherwise its own source
  text, unlinked. Keyboard and screen-reader reachable ("Source of Water"); Tab scrolls a
  long list to the focused link.

- The Material Editor and My Materials (#114, docs/adr/0009). Edit material's **Copy to
  Material Editor…** opens the editor with a copy of the chosen material ("Water copy"):
  **Name**, **Type** (a new material may change it; its values start again), and the
  properties with unit selectors. A fluid has **Phase** (Liquid, Gas) and **Properties**:
  **Constant** (density and dynamic viscosity, held over a **Valid from**–**Valid to**
  temperature range) or **Piecewise linear in temperature** (a table of rows of
  temperature, density and dynamic viscosity, **Add row** and **Remove last row**); a
  solid has density and, when known, thermal conductivity and specific heat (constant;
  variable solid properties come later). Problems are said in the form's words ("Row 2:
  temperatures must increase from row to row") and keep **Save** disabled. Save adds the
  material to **My Materials** and chooses it in Edit material, where Apply assigns it;
  **Edit in Material Editor…** edits a My Materials material in place. My Materials is
  the user's library, `my-materials.json` beside the preferences (`fluidcraft::my_materials`):
  each save takes a lock file beside it (one left by a window that has exited is
  cleared, and so is one over a minute old whose owner cannot be checked), reads the file again and changes only the saved material, so two windows or
  an outside edit never lose each other's materials; it is written whole through a
  temporary file and the folder synced; names unique per type; entries it cannot read
  kept in the file, with their names and references reserved; a file it cannot read left
  untouched (new materials are then kept for the session, and the status says so), and a
  save refused if the file can no longer be read. A table holds up to 1000 rows, so a
  copy of any Default fluid can be saved. A study keeps its Local copy, so editing a My
  Materials material later does not change a study that uses it: Edit material then says
  the library's version differs, with a **Use the library's version** check box (on) that
  makes Apply replace the study's copy, for every body that uses it, in the one Edit
  material command. Saving My Materials is not an undoable setup command, and units
  chosen in the editor stay in the editor; assigning stays the command Edit material.
- A STEP file that states its length unit sets the Unit system of a new study made with
  it (#173, docs/adr/0007): millimetres, centimetres or metres (`SI_UNIT`), inches or feet
  (`CONVERSION_BASED_UNIT`, by its conversion factor, simple or complex, else its name).
  Inches give inch, °F, or inch, °C when that is the Startup length units. Only the unit
  the file's representation contexts assign counts; a file that states none, several or
  one Fluidcraft does not offer (micrometres, mils) starts in the Startup length units, as
  before. The status area says which, after what the preview read ("Unit system: inch,
  °F, from the length unit part.step states (in)."). A study that imports a STEP model
  later keeps its Unit system. The file is streamed: at most its first 64 MiB and, for a
  larger file, its last 16 MiB are read, and the kept unit entities are bounded. Model
  unit… for such a model says the unit its file states and whether the model is read at
  that size (else which unit to choose). A replacement import that changes the model's
  size says so in the status area ("part.step is read at the size it states, in
  millimetres (mm); the previous model was read in inches (in).").
- Materials (#149, #133, docs/adr/0009). Every body starts Unassigned. Right-click a body
  (a geometry piece that takes a material), the Materials branch or its rows → **Edit
  material…**, the Materials panel's button or the Ribbon's Materials tool opens the
  **Edit material** dialog: Material DB Name (Default, My Materials), Type (Fluid or
  Solid), Name, a summary of the chosen material at the Environment, Apply and Close.
  Apply is the named command Edit material. The Default library holds the built-in fluids
  and the 42 Default solids, generated into `data/solids/default-solids.json` from
  docs/materials/default-solids.md by `scripts/generate_solid_table.py` (each value with
  its source, gaps left empty); My Materials is empty until the Material Editor (#114).
  A Scenario has one fluid: a fluid assigned to some bodies also goes to the other fluid
  bodies, and the dialog says so first. Solids are drawn and listed but not part of the
  calculation. In External flow the flow box around the model holds the fluid and is
  listed with the bodies.
- The Materials branch lists each material in use with its bodies under it and an
  Unassigned row; its inline settings say the fluid and the Environment temperature
  ("Water · 20 °C") or how many bodies have no material. The 3D view colours each body by
  its material (grey while Unassigned), with a legend, on every Setup branch except
  Boundary conditions, whose colours stay the regions'.
- **Edit scenario environment…** (Materials branch right-click and the Materials panel;
  by keyboard, Shift+F10 or the Menu key on the Materials branch opens the same menu,
  focus on its first item, and Escape returns focus to the row):
  the Environment's absolute pressure and temperature, each in its own unit (101 325 Pa
  and 20 °C by default), as the named command Edit scenario environment.
- Solve is blocked while a body is Unassigned: the readiness list and the Solve panel
  name each one ("Materials: assign a material to Body.") as a link that opens Edit
  material for it, and say when no body has a fluid.
- Each study keeps a Local copy of every material it uses in its document (`materials`
  in the setup: the Environment, each body's material by its piece key, the Local
  copies), validated and size-limited when read; its material values come only from them,
  so a study opens the same after a library changes.
- Known limit: a study saved by this version, then edited and saved by an older version,
  keeps this version's materials and Environment when it is opened here again. The older
  version's change of fluid or temperature is not taken, because the `materials` entry
  takes precedence over the older `fluid` and `temperature` settings.
- Screenshot scenes for the Edit material dialog (a fluid, a solid), Edit scenario
  environment, bodies under their materials with the coloured model, Solve held back by
  an Unassigned body, and the outside-data warning.

- Geometry branch (#147, #129): right-click Geometry in the Design study tree, or press
  Shift+F10 or the Menu key on its row, for Import geometry…, Model unit…, Preview
  geometry, Name faces…, External volume… (External flow), Create independent case,
  Review geometry assignments… (while a review is pending) and Change length units to
  each system; an action that cannot run now is dimmed with its reason, and by keyboard
  the arrow keys still reach it: it is said to be unavailable with its reason, and Enter
  on it says the reason and runs nothing. External volume… opens on its first control.
  Model unit…, naming faces (Name faces, and Add region name) and Import geometry are
  named commands (docs/adr/0015): Edit → Undo names them ("Undo Import geometry") and
  Undo puts back what they replaced, in order with the other commands. Undo of Import
  geometry puts back the replaced model exactly (file, unit, face names, hidden pieces,
  each body's material and, from its kept preview, its faces with no tool run); a file
  changed or removed since is put back from the bytes last read from it, as one private
  read-only copy however often it is undone, and the status and the Geometry row say
  that the kept copy is used and later changes to the file are not followed. Only the
  four newest Import geometry commands keep those bytes in memory (an older one puts back
  the file as it is now). The Ribbon's
  Setup tab has Import geometry beside Geometry. A STEP model keeps its faces selectable
  in the 3D view. An STL import asks its unit in a short dialog, starting at the study's
  length unit, and shows the size it gives before Import; Cancel leaves the study as it
  was. Each body of a STEP model is a Geometry piece with its show/hide eye (faces that
  touch are one body); hiding one leaves its faces out of the 3D view and of picking, and
  the hidden set is saved. Shift+F10 or the Menu key on a piece row opens its menu (Show
  or Hide, Edit material…) from the keyboard; the arrow keys walk a keyboard-opened menu and
  Escape returns to the row.
- A reopened study shows its model with no tool run (#147, #129): the STEP model's
  face-tagged preview is kept in the document (the asset `preview/faces.stl` and a view
  record of the digests of its source and of itself) and used only while both match; an
  STL is read again. The preview is kept only with the model it was made from: New,
  Close, a new study, a study opened without a document and a scenario of another model
  leave it behind, so it never reaches another document; a damaged, missing or oversized
  stored preview is not used and is dropped at the next save. Documents saved before
  this open as they did and are previewed on request; one that hid a model of several
  bodies hides each body, and the material it gave the model (`body`) becomes each
  body's (`body:N`) unless that body has its own. Either migration happens whole or not
  at all: with no room for every body under the limits, the model's key stays and still
  hides, or gives its material to, every body. The document format is unchanged (no schema bump): the preview
  is an added `View` asset and view key, which earlier versions keep when they save the
  document; if the model is replaced in an earlier version, the record no longer
  matches, and this version ignores the preview and drops it at its next save. An
  earlier version keeps the hidden bodies (`body:N`) of an unchanged hidden set and
  drops them if its hidden set is changed there.
  Changing a STEP model's unit (Model unit…, and Undo or Redo of a resizing Change length
  units) reads the kept preview again instead of running the converter, but only while
  the model file holds the bytes the preview was made from: the reader checks them, off
  the UI thread, and a file overwritten in place since is previewed again ("The model
  file has changed since its preview was kept, so it is previewed again."). A save
  (Save, Save As, the capture before a run and recovery snapshots) keeps the preview and
  its record only when the source it writes is the one the record names.
- The Default fluid library's tables (part of #66, docs/materials/default-fluids.md): 22
  more fluids beside water, dry air and liquid sodium, generated with CoolProp 7.2.0 and
  listed in `data/fluids/library.json`. Gas: nitrogen, oxygen, carbon dioxide, helium,
  hydrogen, argon, methane, superheated steam, propane, ammonia and a typical natural gas.
  Water and solutions: sea water, ethylene glycol–water and propylene glycol–water at 30 %
  and 50 %, glycerol–water 50 %. Molten salt: solar salt. Fuel and solvent: ethanol,
  methanol, n-heptane and n-dodecane (stand-ins for gasoline and for diesel and jet fuel).
  Each table's range was checked at both ends and corrected in the document where the
  fluid changes phase at 1 atm or CoolProp's model ends; the step keeps linear
  interpolation within 0.5 % of CoolProp. All 25 are in the Default library: the Edit
  material dialog's Name list shows the fluids under their groups' names (Gas, Water and
  solutions, Molten salt, Liquid metal, Fuel and solvent), gives each fluid its group as its
  accessible description, still offers Water first, and the open list scrolls to the current
  fluid. `--fluid` accepts every id. Tests check the glycol and glycerol solutions against
  independent reference values at two temperatures each; propylene glycol–water 50 % runs
  about 10–20 % high in viscosity below −10 °C, as the document notes.
  Acetone moved to the missing list: CoolProp's only acetone viscosity is about 20 % off.
  The generic mineral oils are still to come. Screenshot scene: the open Name list.
- Units (#148, docs/adr/0007, docs/adr/0016, docs/units.md). Each study has a **Unit
  system**: mm (the default), cm, metre, foot, inch with °F or inch with °C, saved with
  the study and shown beside Geometry in the Design study tree. Right-click Geometry →
  Change length units to (or, by keyboard, the same item of the row's menu opened with
  Shift+F10) opens a dialog that either keeps the model's size and converts the numbers (1 m
  becomes 1000 mm) or keeps the numbers and resizes the model with every length of the
  study (the setup, the internal-flow settings kept while External flow is selected and
  the slice offsets). It is a named command (Undo Change length units: an edit made after
  it is kept, resized back with the model; a model imported since keeps its size) and is
  locked once any Scenario of the study has results. Each quantity starts in the unit
  docs/units.md gives for the system: velocity in m/s, lengths in the system's unit, Pa
  and L/min in the mm and cm systems, rpm for rotational speed; in the foot and inch
  systems pressure and volume flow follow the fluid (in H₂O and cfm for gases, psi and gpm
  for liquids). The value fields have their own unit selector after them (the units
  docs/units.md lists, including those it also offers, such as kPa, bar, L/s, m³/h and
  rad/s); a choice is the named command Change unit and never changes the stored value.
  One field has no selector yet: the slice offset (in the study's length unit). A result legend
  shows one unit, changed with right-click → Units on the legend or, by keyboard,
  Shift+F10 on the focused view and the Legend unit selector; the slice summaries follow
  it, and the choice is saved with the document view. Preferences has a Units page:
  Startup length units (the Unit system of a new study) and the default unit of each setup
  and result quantity ("Default" follows the study's system). All conversion and
  formatting goes through one units API (`fluidcraft::units`), with exact conversion
  factors, a space before every unit and no automatic switching of units.

- Undo and Redo of setup changes (#145, docs/adr/0015). Every material assignment (the
  fluid region's material from the tree or Materials) and every
  change to the Solve settings is a named command. Edit → Undo
  and Redo (Ctrl+Z; Ctrl+Y or Ctrl+Shift+Z) are named after the command, for example
  "Undo Edit material", and are disabled when there is nothing to undo or redo. Undo
  restores the exact previous setup, including what Save writes. The history survives
  Save; Open, recovery, New, Close and switching scenario from Simulation history clear
  it. A drag or a typed value is one command, recorded when the edit ends or before Save,
  a run, navigation, Undo or Redo acts on it; each arrow-key step is one command.
  Solving, meshing and saving are not commands.

- Design study tree and Ribbon (#146, docs/adr/0004): the tree on the left shows the
  Note, the Design with its Geometry and Geometry pieces, and the Scenario with
  Materials, Boundary conditions, Initial conditions, Mesh, Solve and Results with its
  slices. Each branch shows its main settings inline and a tick or a line saying what it
  needs, and the first unfinished one is marked Next. Selecting a branch opens its
  existing panel in the task pane. The tree is an accessible tree of tree items, walked
  with the arrow keys (Left and Right close and open, Home and End), and Enter opens a
  row. The Ribbon under the menu bar has Setup and Results tabs; each button opens the
  same panel as its tree row, tools not built yet are greyed out, and the tab switches to
  Results once results exist. The Physics panel is now opened from Materials.
- Design study document (#144): File → New's New case dialog asks for an optional
  model (STEP or STL), a name and a location, and creates the Study folder there with
  one Design holding one Scenario and its Case folder `Design 1/Scenario 1/`; a folder
  that already has files is refused with a message, and a chosen model is imported into
  Design 1. The status area shows "Study folder: …" instead of "Case directory: …".
  The document stores the Study folder relative to itself, so a study moved as a whole
  still opens, and Save writes the document without copying the case into it. An
  example or template copy gets its Study folder beside the document on its first Save.
  Documents saved before design studies are refused with a message (no conversion).
  A Study folder carries a `.fluidcraft-study` marker, and a document is only used
  with a marked folder reached without links. Save As of a saved study to another
  file is refused until Save As copies the whole study; Open Recent changes the study
  together with the case and does not open folders that are not a study's Case folder.
  A study has exactly one document, recorded in its Study folder's marker relative to
  the folder: Save of a recovered study or one reached through Open Recent writes that
  document (or `<Study folder>/<study name>.flc`) without asking where, saving to any
  other document is refused, and a copy of the document is not opened.
  Open Recent on a study opens its own document through Open (unsaved changes are asked
  about first), or a fresh document for a study without one, so the previous study's
  document is never saved over another study's. The marker names the document only as
  `<name>.flc` inside the Study folder or `../<name>.flc` beside it; any other form is a
  damaged marker and Save and Open refuse it. A new Study folder records its default
  document from the start, a renamed document keeps opening while the recorded one is
  gone, and a retried first save of an example or template copy saves where it was
  asked. CONIN$, CONOUT$, COM¹–³ and LPT¹–³ are also reserved names.
  In a study the active Scenario's working case is always its Case folder: a run
  records it by reference, Save no longer copies it into the document (each run keeps
  its own retained evidence), and Open works on the Case folder again. An example or
  template copy is not first saved inside another study or over another study's
  document; a link anywhere in a Case folder refuses open, recovery and Open Recent; a
  marker without a document is damaged; `..flc` and text-direction control characters
  in names are refused; Open Recent follows a document beside the Study folder only when
  its record points back; and a refused Save says what to do.
  A new study is refused inside another study's folders (New case and its Start); a
  relative location is judged, and used, from the current folder, and a refused
  Start or first save removes only the folders it created. A Case folder record that
  maps more than one Scenario, another folder than the study's Case folder, or a
  Scenario that still has its stored case, is ignored as damaged and never drops a
  Scenario's stored case. Checking where a neighbouring document points reads its
  study record in place, without copying or writing anything beside it (a document
  that needs a journal or WAL file is refused). Save during a run of a study no longer keeps the
  `case/` copy made when the run started.
- Drag the view compass to orbit the Geometry view (#131); Shift while dragging snaps to
  the nearest axis view. A click on a tip still looks along it and the fit chip still fits;
  a drag on the compass never picks a face or opens a menu.
- The view compass on the Results field view too (#131), top right as on Geometry, with
  the same behaviour: a click on a tip looks along it, the fit chip fits (facing the
  selected slice), a drag orbits (Shift snaps); a press on it never orbits, pans or zooms
  the view otherwise. The colour legend moves to the top left so the two never overlap.

- Geometry tree (#107): the Stage list nests the geometry pieces under Geometry: the
  fluid region (internal flow) with its boundary regions under it, or the solid body
  (external flow), each with a show/hide eye. A hidden piece's faces leave the Geometry stage's 3D
  view (a Geometry-stage view; other stages still draw the model) and its picking (faces behind it are drawn and picked instead) and the selection;
  the hidden set is saved with the document view, and a document from before the tree
  shows everything. Right-click a body → Material: the fluid region takes one of the
  Physics fluids and assigning it sets the Physics fluid; a solid body says its
  materials come with the material library (#114). By keyboard, Tab to a row and Enter
  selects it, and the task pane offers Show and Material; Shift+F10 or the Menu key on
  a row selects it and focuses that control.

- Pick boundary regions by clicking faces in the 3D view (#98). A STEP model's faces are
  drawn in their region's colour (inlet blue, outlet orange, wall grey, other names from
  a palette) with a legend, so the guess is corrected visually. Hover highlights a face,
  click selects, Shift or Ctrl+click adds or removes, empty space clears; a toolbar over
  the viewport and a right-click menu assign the selection to a region or a new name.
  The face list stays as the keyboard route, with short names ("Face 3, planar,
  304 mm²"), details in the description, and a selection shared with the view.

### Changed

- The command-line program's `check`, `mesh`, `solve`, `parallel` and `example build`
  find OpenFOAM as the app does when none is sourced in the shell: the first common
  install location, such as `/opt/openfoam14` from Set up solver, loaded the same way
  (#111). An OpenFOAM already sourced is used as before.
- A pressure condition's velocity is now `pressureInletOutletVelocity` (docs/adr/0010),
  instead of `inletOutlet` with zero inflow: flow may cross a Static pressure surface
  either way. Types read "Velocity" and "Pressure" (were "Velocity inlet" and "Pressure
  outlet"); the velocity field is "Velocity for <region>". Internal flow no longer needs a
  velocity inlet: pressure openings alone, or a closed box, are allowed.
- About Fluidcraft names the OpenFOAM distribution the installation names itself (#75):
  the website in the banner of its `etc/bashrc` (openfoam.org or openfoam.com), read
  from the folder the loaded environment's `WM_PROJECT_DIR` points to, without running
  anything. It no longer guesses the distribution from the version number; when the file
  names neither website, About says the distribution was not detected.

- External flow cases start at rest (#151): `0/U`'s internal field is now (0 0 0), the
  default initial condition, instead of the inlet velocity. Set **Initial condition…**
  on the flow box to start from a moving fluid.
- Outlet pressures are no longer kinematic (m²/s²) in the setup (#171). A document saved
  before, and a case's `fluidcraft-domain.json`, are read in Pa: the older value times the
  density of the fluid it was written for (the Scenario fluid at its Environment; with
  materials but no Scenario fluid, the default transport properties' 1.225 kg/m³, as on
  the command line; before materials, the older `fluid` at its `temperature`, else
  water), so the case's `0/p` is unchanged. An older outlet pressure that is not a
  number, or one given together with `outlet_pressure_pa`, is refused rather than
  dropped. Opening alone does not change the document; it is saved in Pa once anything
  changes.
  The command line's `--domain` takes `outlet_pressure_pa` and `--internal-flow` a
  pressure outlet's `pressure_pa`; the older kinematic `outlet_pressure` and `pressure`
  are still taken and written as given (with the `--fluid` density, or the default
  transport properties' 1.225 kg/m³). Example definitions use `pressure_pa`; an older one
  is read in Pa with its own fluid.
- Known limit: once this version has saved a study in Pa, an earlier version cannot open
  it with Internal flow (it refuses the unknown `pressure_pa`), and with External flow it
  reads the flow box outlet at 0, as it does not know `outlet_pressure_pa`.

- Materials panel: the fluid combo and the operating temperature field are replaced by a
  read-only summary (the materials in use, the Environment, the fluid's properties) and
  the buttons Edit material… and Edit scenario environment…; the flow type stays. The
  geometry piece menu lists one Edit material… item instead of every material (#133), and
  the Geometry task pane's Material combo became an Edit material… button.
- Outside a fluid's data the nearest end of the data is used (docs/adr/0009): Solve and
  case creation are no longer blocked by the temperature ("Choose a fluid and a
  temperature in its valid range" is gone); the Materials and Solve panels warn, naming
  the fluid and its range in the temperature's unit. The case's `fluidcraft-material.json`
  records the Environment temperature and the temperature used. The CLI keeps its strict
  evaluation (`fluidcraft fluid`, `new --fluid --temperature-k`).
- Documents saved before materials open with their fluid on the body that holds it (the
  fluid region, or the flow box in External flow) and their temperature as the
  Environment's, unchanged until edited; documents still write the older `fluid` and
  `temperature` entries for earlier versions.

- Units (#148): Preferences → General → Units (SI or US customary, and one temperature
  unit) is replaced by the Units page; a version 2 preferences file still loads ("si" is
  mm, "us" is inch, °F, and a temperature unit the system would not choose becomes the
  default setup and result temperature unit); the Startup length units are saved under
  their own key, and the old key keeps "si" or "us" so an older Fluidcraft still reads the
  file. When both keys are present the Startup length units key wins, so a change an older
  Fluidcraft makes to the unit system is not picked up. Studies saved before #148 open in
  their model's length unit and are not changed by it; one whose model is in inches opens
  as "inch, °F" (°F, psi and Btu): each field's unit selector shows another unit, and
  Change length units turns the study to "inch, °C" while no Scenario has results.
  Lengths, including face areas and centres in the face list, are shown in the study's
  length unit rather than the file's; the inlet turbulence intensity is shown in % instead
  of as a fraction; the Materials temperature unit is the field's own unit selector rather
  than an app-wide setting.

- Every length the app shows or takes is in the model units chosen on the Geometry
  stage (mm, cm, m or in; mm with no geometry), with no metre duplicate (part of #148):
  the Geometry stage dimensions ("Dimensions: 10.00 × 10.00 × 30.00 mm"), the Flow box
  envelope and retained fluid point, the background and internal-flow cell sizes, the
  inlet mixing length, the slice offset and slice summaries, and the 3D view's
  accessible description. Labels and accessible names carry the unit ("Slice offset
  [mm]"); ranges, steps and precision follow it. Values are still stored in metres
  (docs/adr/0007).

- Shortcuts (owner decision): F8 solves (guarded, as the toolbar's Solve) and F7
  builds the current stage (Geometry: preview or create the case; Mesh: generate the mesh;
  Solve: solve). F5 no longer solves. Neither key fires while a value is being edited.

- Setup stages in study order: Geometry, Physics, Boundary conditions, Mesh, Solve,
  Results (#100). Domain and Materials are retired: flow type, fluid and temperature
  are on Physics, the Flow box on Geometry, cell size and wall layers on Mesh. Boundary
  conditions apply to the regions named on Geometry (no second region table). The
  Stage list shows each stage's state and marks stages to review or rerun; the New
  case dialog asks for the flow type. Older documents open on the matching stage.
- Temperatures default to °C with a quick °C/K/°F selector beside the Physics temperature field; the fluid is shown as readable
  properties with units, its source and licence behind Details (#103).

### Added

- Top toolbar over the viewport, the same on every setup stage (#105): **Solve** (F8)
  checks each stage's readiness first, including a mesh to generate again; Solve → Start simulation uses the same checks. When something is missing it starts nothing and
  lists what is needed, per stage, as a tooltip and as a keyboard list whose items go to
  their stage; when ready it runs the Solve stage's solve, writing the case files first,
  and shows progress with a Cancel while it runs. The view's orbit, zoom and fit tools
  are kit icon buttons on Geometry and Results (Results' text-button row is gone), and
  **Slice** on Results adds a slice.
- Results: any number of slices (#106). Each is named (Slice 1, Slice 2, …), has its
  own normal (X, Y or Z) and offset, and is listed under Results in the Stage list with
  a show/hide eye; selecting one shows its controls in the task pane, where it can also
  be shown, hidden or removed by keyboard. Every visible slice is drawn with the one
  loaded field on one colour bar, its range shared over the visible slices or taken
  from the selected slice. A slice that misses the fluid says "Doesn't cut the fluid at
  this offset" in its row and the task pane instead of over the view. Slices are saved
  with the document; a document from before slices takes the one default slice it used
  to show when its field loads.

- Example packs (#85, #86): `fluidcraft example pack` writes a reproducible tar.gz of a
  built example and its manifest (size, SHA-256); `examples/catalogue.json` pins each
  pack and is compiled into the app; `scripts/release_example_packs.py` checks packs
  against their pins and uploads them to an existing release only with `--publish`.
  The start page's Examples download a pack on request (progress, Cancel, announced
  failures, including a private repository), verify it, unpack it safely, open it at
  Results with the base run's field and section loaded, and remove it
  (docs/examples.md#example-packs).
- Pipe flow example (#84): `examples/pipe` holds the owner's Apache-2.0 pipe model
  (`fluid.step`, `pipe.step`) and `example.json` (face names with fingerprints, the
  laminar base run, transitional and turbulent variants, reference values).
  `fluidcraft example build examples/pipe --out DIR` imports the STEP faces, creates,
  meshes and solves the base run, checks it against the reference values and writes
  `pipe.flc`, which opens at Results with the variants set up in the simulation
  history (docs/examples.md).
- k-omega SST for internal flow: `momentum` in the internal-flow settings and a
  Momentum model choice on the Physics stage (internal flow), with inlet turbulence intensity and
  mixing length; y+-insensitive wall functions (docs/internal-flow.md#turbulence).
- Opt-in straight-pipe verification against laminar Poiseuille flow and the Blasius
  friction factor (`tests/pipe_verification_openfoam.rs`).
- STEP faces as boundary regions for internal flow: the STEP converter's face-tagged
  export keeps each B-rep face; the Geometry stage lists the faces (area, centre,
  planar normal) and names each one (inlet, outlet, wall or a custom name), guessing
  the open-end caps as inlet (the lower) and outlet. Faces with the same name merge
  into one region and feed the same internal-flow path as a named-region STL.
  `fluidcraft geometry faces` writes the face-tagged surface.

### Fixed

- Set up solver works on Ubuntu 26.04 with the amd64v3 architecture variant enabled
  (#108). The package source it adds names this system's architecture, so apt reads
  openfoam.org's amd64 package list; before, apt looked only for an amd64v3 list that
  openfoam.org doesn't publish and couldn't find `openfoam14`. When openfoam.org's
  package source doesn't offer the package, Set up solver now says so, with a link to
  openfoam.org instead of Try again, and `fluidcraft setup-solver` exits with status 1
  rather than 75 (it isn't a download failure, so the install test doesn't retry it).
- A New case can be meshed and solved when its folders have spaces, as every New case's
  `Design 1/Scenario 1` does, and when the study is in a folder such as `My Studies`
  (#122). OpenFOAM refuses a path with a space, tab or quote unless the case allows it;
  Fluidcraft now writes the case's `system/configDict` that does, just before running
  OpenFOAM (docs/adr/0024). Older studies open unchanged and get the file on their next
  mesh or solve.
- A case could stay locked after Generate mesh or Solve finished normally: if any other
  program on the computer exited while Fluidcraft was confirming that the run's
  processes had stopped, it could not confirm it and kept the case lock (#102).
- Starting work on a case could fail with "case is locked or unavailable" when
  Fluidcraft, in this or another window, was clearing a lock left by a crash at the same
  moment. It now tries again once the lock is gone (#102).
- A STEP model that states its length unit, imported first into a study whose Unit
  system is not mm, was scaled as if its numbers were in the study's unit (an mm model in
  an inch study came in 25.4 times too large). Such a model is now imported at the size
  its file states, whatever the study's Unit system (#173), also when the unit is one
  Fluidcraft does not offer (micrometres, kilometres, mils) or the file's contexts state
  several units the STEP converter converts. The scale is that of the numbers the STEP
  converter writes: millimetres where it converts the file's unit (an `SI_UNIT`, or a
  conversion factor it follows), the file's own unit where it does not (a factor written
  as the complex instance `(LENGTH_MEASURE_WITH_UNIT()MEASURE_WITH_UNIT(…))`, or an inch
  or foot known only by its name). A STEP file that states no length unit is imported as
  before. A file larger than 80 MiB in which no unit is found in the parts read is taken
  as millimetres, the converter's output for a file that states one. Studies saved before
  keep their model's scale when reopened; Model unit… says when that is not the size the
  file states. Since that rule follows the converter version it was measured with
  (0.52.0), importing such a file with another version, or one whose version cannot be
  read, says to check the model's dimensions.

- Up and Down step a focused number field (spin button) everywhere (#77): Preferences,
  Ranks, Wall layers, the outlet kinematic pressure, every value field with a unit
  selector, and a solid's Thermal conductivity and Specific heat in the Material Editor.
  A field steps by its step (a whole number by one; a value field by its step
  in its own unit, 0.1 °C or 0.1 °F, 0.01 m/s or 10 mm/s), Page Up and Page Down by ten
  steps, and the screen reader's Increment and Decrement by one step, never past either
  end of its range. Before, Up and Down did nothing on a whole-number field such as Ranks,
  because the step was rounded away, and a step could go past the range for a frame. The
  keys stay on the field: the 3D view does not orbit and the Design study tree does not
  move. Each step on Ranks is the named command Edit solve settings and can be undone; in
  Edit scenario environment, Apply records the steps as one command. A screen reader now
  speaks the new value on Ranks and the other Setup number fields too: each branch's task
  pane has ids of its own, so a field no longer takes over the accessibility object of a
  button or label another branch drew in its place. Help → Keyboard shortcuts lists the keys.

- No focus border when a 3D view is clicked (#131). The Setup view and the Results field
  view drew their white focus border whenever they had keyboard focus, so a click or drag
  showed it. Now a click or a drag with any button focuses the view without the border,
  and the border shows only when focus arrives by keyboard (Tab or Shift+Tab); the
  focused view's keys (arrows, Shift+arrows, plus/minus, Home) work either way. Space,
  Enter or an assistive-technology Click on the focused view keep the border. A drag now
  focuses the view too, as a click did; focus is taken once, on the press, so Tab still
  moves on while a button is held on the view.

- The imported model stays in the 3D view on every Setup branch (#132): Materials,
  Boundary conditions, Initial conditions, Mesh and Solve draw it as Geometry does,
  without moving the camera, instead of the text "Create or open a case, then load its
  generated surface": a STEP model's shaded faces, from the same cached image as on
  Geometry (without picking), so a repaint no longer redraws every triangle. A body or
  boundary region hidden with its eye stays hidden on every branch, and the model keeps
  its size and place. Mesh draws a loaded generated surface for the current model and
  scale (the one loaded while that model and scale were set: a case does not record what
  its surface was generated from); loaded on another branch, the status says "Generated
  surface read (not a volume mesh): select Mesh to see it." Geometry's face toolbar is
  drawn over the view's top left, so the view and the model keep their size there too.
  While the model is read, after a failed preview, without a current preview or
  with its body hidden (on Geometry as well), the view paints why, in the words of its
  description. With no geometry the view shows the flow box when there is one, otherwise "No geometry
  yet. Import geometry from the Ribbon or by right-clicking Geometry."; the view's
  accessible description says the same.
- Setup edits apply to the open case: its files are written again at once, and an
  existing mesh or results are marked to rerun or stale, never deleted (#104).
- Recovery snapshots no longer block the UI (#93): they write in the background without
  disabling controls, reuse unchanged case files and skip identical snapshots, and a
  case lock left by a killed process is recognised by its owner record and cleared.
- "Loading the OpenFOAM environment…" and other short step announcements stay at least
  1.5 s, so a screen reader speaks them; the operation itself never waits. The
  published status changes at most every 0.15 s, so Orca's filter for announcements
  less than 0.1 s apart no longer drops the last status of a burst.

- Results: section-plane view for internal flow at real mesh sizes (#89). A native,
  streaming, read-only reader for reconstructed `constant/polyMesh` and volume
  fields in ASCII or binary, optionally gzip-compressed, bounded by documented
  limits (about five million cells), run off the UI thread with progress and
  cancel. A section plane (default: through the centre, normal to the smallest
  extent; X/Y/Z normal and offset controls) is cut exactly through the cells and
  coloured by |U| or p with a colour bar, units and range; boundary patches are
  drawn for context by kind, or optionally coloured by the field; orbit, zoom, pan and fit; a spoken text summary of min, max
  and area-weighted mean on the plane. Replaces the 100,000-item / 16 MiB exterior
  wireframe viewer.

### Changed

- Adopt Apache-2.0 only for current Fluidcraft code and documentation, replacing
  the previous MIT project license. Align package metadata and contributor guidance;
  preserve third-party licenses and permissions already granted for earlier versions.

### Added

- Project scaffolding (Phase 0).
- CLI subcommands: `check`, `new`, `mesh`, `solve`.
- `geometry convert` subcommand: import a STEP model into a normalized ASCII
  STL via the solidcraft CLI (the solidcore / SMLib Rust-port kernel). Handles
  binary + ASCII STL, solidcraft's 80-byte-header hybrid format, and unit
  scaling (`--scale`, e.g. 0.001 for mm -> m).
- Geometry-import module (`src/geometry.rs`) with STL read/write, bounding-box
  helpers, and solidcraft binary auto-discovery (`--solidcraft` / `$FLUIDCRAFT_SOLIDCRAFT` / PATH).
- OpenFOAM case scaffolding via `fluidcraft new`.
- Project `LICENSE` and dependency-license manifest (`LICENSES/DEPENDENCIES.md`).
- CI workflow (build + clippy on Linux).
- Overwrite guard for `fluidcraft new` (`--overwrite` flag; refuses to clobber
  an existing case).
- Absolute path resolution for OpenFOAM case directories.
- `snappyHexMesh` added to the `fluidcraft mesh` pipeline
  (`blockMesh` → `snappyHexMesh`).
- Admin-bypass merge policy documented in CONTRIBUTING.md.
- Dependency & licensing documentation for the geometry kernel: solidcore
  (Apache-2.0; MIT components) and solidcraft (Apache-2.0) documented in
  `LICENSES/DEPENDENCIES.md` and `licensing.md`, including tangency-labs' explicit
  authorization and the obligation to keep the local forks linked to the
  `tangency-labs` upstream.
- Phase 3 (solver orchestration) completed: transient PIMPLE solver integrated
  with a passing acceptance gate (net mass imbalance ~-1.6e-11 m³/s, max
  Courant 0.0316, 0 NaN, single connected mesh region).
- CUDA toolkit 13.4.3 installed (`nvcc` on PATH) and verified on the development
  workstation's GPU — Phase 4 (GPU backend) toolchain
  ready. OpenFOAM-14 itself has no GPU backend, so GPU work is a parallel
  accelerator path with the CPU solve as baseline.
- Roadmap rewritten (2026-11-07): redefined Phase 4 so completion means the GPU
  backend computes **real fluid scenarios** (usable for complex CFD), not just a
  clean audit-evidence trail. Added a "fully functional" capability definition, a
  canonical-case validation ladder (Poiseuille → Couette → lid-driven cavity →
  Taylor-Green → cylinder → airfoil → turbulent), an explicit GPU route
  (GPU-enabled OpenFOAM primary / wrapped native solver fallback; writing our own
  CUDA Navier-Stokes solver is out of scope), a new Phase 5 validation &
  verification framework, and a multi-month Phase 4 estimate (no GPU backend
  locally in OpenFOAM-14). Architecture spine (Rust shell + OpenFOAM backend +
  GPU accelerator) unchanged.
- Roadmap Phase 4 redrafted (2026-11-08) after locating the real install
  (OpenFOAM-14 at `.../REDACTED/OpenFoam/OpenFOAM-14`, CPU-only) and the cloned
  but differently configured OGL/Ginkgo. Defined staged GPU build gates G0–G3
  (Ginkgo CUDA → OGL against OF14 → cavity case vs CPU baseline → speedup),
  made the accuracy gate a **tolerance band** (GPU runs are non-deterministic),
  and set OGL/CUDA as the primary CUDA path with PETSc fallback.
