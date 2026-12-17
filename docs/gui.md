# Native simulation workspace

The native Fluidcraft workspace is the primary application frontend. The CLI is
a companion automation, scripting and headless interface to the same shared engine.
This product direction does not imply that the full application design is implemented.

Build and launch with display support enabled:

    cargo run --locked --features gui --bin fluidcraft-gui

On x86_64 the build needs NASM (`nasm`): the AV1 encoder behind Export video's MP4
files assembles its x86_64 code with it.

Launch from an environment where OpenFOAM Foundation 14 and solidcraft-cli are available.
The Cargo `gui` feature controls display dependencies; it does not make the native
workspace an optional product interface. Existing build defaults are unchanged, and
the companion CLI remains buildable without display support for headless use.

## Initial scope

The workspace uses the actual SolidCraft start page, browser (as the Design study tree),
compass, icon buttons, theme, icon set and fonts, pinned to revision

eb7932b7ff6b622c20181bdb9e089c1daa2e7373 on [upstream SolidCraft](https://github.com/tangency-labs/solidcraft/commit/eb7932b7ff6b622c20181bdb9e089c1daa2e7373).
The focus-scroll repair is included: it merged upstream in [PR #17505](https://github.com/tangency-labs/solidcraft/pull/17505). A pin does not imply distribution permission.

Geometry, material inputs, case creation, meshing and CPU execution use the shared
Fluidcraft library, not a second dictionary generator. Operations run on a worker.
Closing the window during a job requests cancellation and waits for cleanup.
If cleanup cannot be confirmed, the window stays open with recovery instructions
and new operations are blocked. Preserve the case lock and partial files; inspect
remaining processes before recovery. A later explicit window close exits without
claiming recovery succeeded.
Creation refuses existing nonempty cases. Setup changes apply to the open case
([stages](#stages-in-study-order)).
The Output bar's **Log** tab shows every command an operation runs and all it prints, also
saved as `fluidcraft.log` in the Case folder
([ADR 0028](adr/0028-one-log-per-open-study-written-in-the-case-folder-as-it-grows.md)).

On every Setup branch the viewport draws the imported model (#132) as Geometry does, at
the same camera: a STEP model's faces shaded from one cached image (in their bodies'
material colours, and on Boundary conditions in their conditions' colours with stripes,
walls grey, picked there only, #150), an STL model as a bounded wireframe. Mesh draws a
generated surface instead once one is loaded for the current model and scale (loaded
while they were set; the case does not record what it was generated from). The model
has the same size and place on every branch; with External flow it is framed with its
External volume on every branch, above a band left for the legend and the hint (#184), and
draws the box: its faces on Boundary conditions, a light outline elsewhere (#169). While
the model is read, after a failed preview, without a current preview or with its body
hidden, the view paints the sentence that its description starts with. With no
geometry it draws the External volume (a one-metre cube until it is set), otherwise a
hint to import geometry. On the Results
branch it is the section-plane field view ([saved results](saved-fields.md)): a click on a
drawn Plane selects it, and the selected Plane is outlined and has a handle at its centre (clear of the compass) that drags it
along its normal, snapping to round values in the study's length unit, with its offset
shown as a dimension while it moves (#195; the External volume's handles, #169, share
the handle, snapping and label placement code).
General domain extraction and boundary assignment are explicitly unsupported in this
initial workspace. Native document save/restore is available; an immutable
simulation-history workflow remains separate.
Results inspect the latest saved report without invoking a solver. Execution success,
residual diagnostics and physical accuracy are distinct. No new physics is qualified.

## Stages in study order

The setup panels are Geometry, Materials, Boundary conditions, Mesh, Solve and Results
(#100), each opened from its branch of the Design study tree or from the Ribbon (#146).
Materials (the Physics stage before #146) holds the flow type (Internal or External flow, first chosen in the
New case dialog, which defaults to the last one used; a template sets its own), a read-only summary of the materials in use, the Environment and the
fluid's properties with buttons for Edit material… and Edit scenario environment… (#149),
and the momentum model (laminar; turbulence models are not available yet). Geometry imports the model, names
its boundary regions and, for External flow, holds the External volume, a row under it
(#169): a click on the box in the view, or on its row, selects it and shows its settings
(the clearances from the model, the box's extents and Fit to
model; the mesher's seed point follows the box, #198, [domain setup](domain-setup.md)) in the panel beside the 3D view, and a handle on
each face to
drag; the Ribbon's External volume and Enter on its row open the same settings as a
dialog. Boundary conditions
sets the condition on each region named on Geometry; for External flow the 3D view draws
the External volume's six faces over the model, coloured by condition type with a legend
(Internal flow's conditions are coloured by their names, from the same colours), and a
click on a face selects it and its row (#184); its branch line shows each inflow with its
value ("x-min 0.1 m/s → x-max", #169). On the other Setup branches the External volume
is a light outline, so the model and the room around it can be seen. Mesh has no task
pane: its menu holds Mesh sizes…, Autosize, Generate mesh and Remove all (the Ribbon's Mesh
opens Mesh sizes…)
(#29); in External flow, Autosize sizes the External volume's cells from the model and
Remove all is not shown (#220). The dialog warns when a cell size is larger than half the
model's smallest extent (#169). The old Domain and Materials panels are retired.

The Design study tree shows each branch's state: a tick when done, or a line saying
what it needs, including Review (a flow-type change affects Geometry and Boundary
conditions; cleared once the panel has been visited), Rerun (Mesh or Solve is out of
date) and Stale (Results come from an earlier setup). The first unfinished branch is
marked Next. A later panel names what an earlier one is missing.

Every setting edit applies to the open case (#104). Before the case exists, the
settings are used when it is created. Once it exists, the case files are written
again shortly after the edit (0.4 s after the last change, on a worker thread, under
the case lock), and only files whose contents change are rewritten. Mesh and Solve
write pending edits before they start. A change to a mesh input (mesh dictionaries,
or the fluid region after renamed regions) marks an existing mesh for rerun; any
change marks existing results stale. An edit never deletes the mesh or results;
the status says which files changed and what is stale. Solving over stale results
is the one deletion: Solve asks first ("Delete results?"), naming how many saved
times and the latest time will be deleted, and confirming removes them plus the
run report under the case lock while keeping the mesh, `0/` and every setup file,
so the run starts at 0 (#202). A successful mesh or solve clears
its mark. Changing the flow type of an existing case works where its files allow it
(External to Internal needs named regions; Internal to External needs a new case),
and an update that fails says why on the stage.

Every body starts Unassigned (#149). Right-click a body → Edit material… (or the
Materials branch, the Materials panel or the Ribbon's Materials tool) opens the Edit
material dialog: Material DB Name (Default, My Materials; My Materials is empty until
the Material Editor exists), Type (Fluid or Solid), Name, a summary of the chosen
material at the Environment, Apply and Close. Apply is the named command Edit material.
A Scenario has one fluid: a fluid assigned to some bodies goes to the other fluid bodies
too, and the dialog says so before Apply. In External flow the External volume around the model
holds the fluid and is listed with the bodies until it is a geometry piece. Solve is
blocked while a body is Unassigned, with a link per body that opens the dialog for it,
and while no body has a fluid. Solids are drawn and listed but not part of the
calculation. The Materials branch lists each material with its bodies and an Unassigned
row, and the 3D view colours each body by its material (grey while Unassigned) on every
Setup branch except Boundary conditions, whose colours are the regions.

Edit scenario environment… sets the Environment: the absolute pressure and the
temperature (101 325 Pa and 20 °C by default), each in its own unit (the temperature in
°C by default, with °C/K/°F in its selector). Material properties are worked out at the
Environment and held fixed. Outside a fluid's data the nearest end of the data is used:
Solve is not blocked, and the Materials and Solve panels say so ("Water: the Environment
(100 °C) is outside its data (5 °C to 95 °C); properties at 95 °C are used."). The case's
`fluidcraft-material.json` records the Environment temperature and the temperature used.

The study keeps a Local copy of each material it uses, in the document's setup
(`materials`: the Environment, the material of each body by its piece key, and the Local
copies); a study's material values come only from them, so it opens the same after a
library changes. A document saved before materials were assigned opens with its fluid
on the body that holds it (the fluid region, or the External volume in External flow) and its
temperature as the Environment's; documents still save the older `fluid` and
`temperature` entries for earlier versions.

The Edit material dialog's Name list gives the Default fluids
(docs/materials/default-fluids.md) under their group names: Gas, Water and solutions,
Molten salt, Liquid metal, Fuel and solvent (#66). Each fluid has its group as its
accessible description, since the arrow keys pass over the names. It offers Water first
and opens scrolled to the current fluid.

Documents saved before this order open on the stage that took over their settings
(Domain and Materials open Physics, Boundaries opens Boundary conditions); their setup
data is unchanged. Documents now save `study_stage` with the stage marks, and still
save the nearest older `stage` index for earlier versions.

## Home and guided setup increment

Home uses the pinned upstream start_page component. A case starts from a template
(the first choice on the start page and the New page, and File → New from template…)
(Internal flow or External flow, docs/adr/0023) or as a new case with the default setup. Either opens the New case dialog, which asks once for an optional
model (a STEP or STL file), a name and a location (typed, or chosen with the native
choosers). Start new case creates the **Study folder** from the name in the location,
with the first Scenario's **Case folder** `Design 1/Scenario 1/` inside it; a Study
folder that already has files is refused with a message. It replaces the in-memory
setup with the start's setup, and a chosen model is imported into Design 1; without
one the study opens empty. The setup pages show "Study folder: …" once, in the status
area. Save writes the `.flc` document for its Study folder (the save chooser starts in the
Study folder, named after the study) and keeps the case in its Case folder; see
[native documents](native-documents.md#design-study-and-study-folder). There is no
separate start from STEP: the dialog's model uses Import geometry. Geometry is imported
with right-click Geometry → Import geometry… (or the Ribbon's Import geometry), which takes
a STEP model or an STL surface (#147). A STEP file that states its length unit sets the
Unit system of a new study made with it, and the status says so once its preview is read
(#173, ADR 0007); a study that imports one later keeps its Unit system. Such a model is
imported at the size its file states, at the scale of the numbers the STEP converter
writes (see [units](units.md#a-step-files-length-unit)); a replacement that changes the
model's size says so. A STEP file that states no unit starts, on a first import, at the
study's length unit, and a replacement keeps the model's unit. Either is previewed
at once (Model unit… changes it later). An STL has no unit: the Import geometry dialog asks it first, starting
at the study's length unit, and shows the size it gives before Import. Every length the app shows or takes (dimensions, External volume
envelope, cell sizes, inlet mixing length, plane offsets and
summaries) is in those model units, labelled with the unit ("Cell size [mm]"), never with a metre duplicate; with no geometry lengths are in millimetres.
Values are stored in metres (docs/adr/0007) (see [internal flow](internal-flow.md#native-app) and
[accessibility](accessibility.md#geometry-import)). A document saved with geometry
keeps it.

The start page's Examples (rail entry and cards) offer the Example packs: download on
request with progress and Cancel, checked against the pinned SHA-256, then open at
Results with the base run's field loaded on Plane 1 and every branch of the Design study tree ticked ([examples](examples.md#in-the-app)).

A setup page is the Ribbon under the menu bar, the Design study tree on the left, the
viewport, the task pane on the right (the selected branch's panel under its heading;
Geometry has none, #147: right-click it for Import geometry…, Model unit… and its other
actions; nor has Boundary conditions, #150: its conditions are rows under it, and faces
picked in the view get one with right-click → Boundary condition…) and a status area below (#146, docs/adr/0004). The tree holds a Note, Design 1 with its
Geometry (and Geometry pieces) and Scenario 1 with Materials, Boundary conditions,
Initial conditions, Mesh, Solve and Results (and its planes); each branch shows its main
settings inline (the unit and model beside Geometry, the fluid and Environment
temperature beside Materials, or how many bodies have no material, …) and a tick or what it needs, and the first unfinished branch is marked
Next. Selecting a branch opens its panel; the Note, Design and Scenario have no panel
yet and say what they hold, and Initial conditions lists what is set with an
**Initial condition…** button (#151). The tree takes focus and is walked
with the arrow keys; Enter opens a row. The Ribbon has a Setup tab (Geometry, Import
geometry, External volume, Materials, Boundary Conditions, Initial Conditions, Mesh, Solve) and a Results tab (Global, Planes,
Iso Surfaces, Traces, Parts, Summary); each button opens the same panel as its tree row,
except Global, which opens a tool strip docked directly under the Ribbon — the
whole-model result quantity and saved time, with "Last" for the latest time (#326,
#327), the quantity choices holding any custom result quantity the study defines
via **Custom quantity…** (#336) — and, once a saved field is loaded, the Planes tool shows its plane controls in
the same strip; while the Global tool is open the saved results cannot be modified;
tools not built yet are greyed out, and the tab switches to Results once results exist.
There is no Stage list, Case → stage, stage tab row, app bar or Previous/Next button.
The toolbar over the viewport (the View toolbar) holds Solve (it opens the Solve dialog,
as F8 and the Solve row's Solve… do; the dialog's own Solve starts the run, #221) and, on
Results, Plane and, at its right end, the Animation controls: Animate (a labelled button like Solve: the film strip and "Animate") first, then Export video…, Loop, Step back, Play (Pause while playing), Step forward and the frames-per-second slider (its value at its right) while an Animation is shown ([saved results](saved-fields.md#animation)); Export video… saves an MP4 file with AV1 video (the default) or a GIF. The View toolbar has no view buttons (#131). The view is navigated on the view itself:
drag the compass (top right of the Geometry and Results views) to orbit, Shift while dragging snaps to
the nearest axis view, click an axis tip to look along it or its fit chip to fit; right-drag
orbits, middle-drag pans and the wheel zooms; with the view focused, arrows orbit,
Shift+arrows pan, plus/minus zoom and Home fits (the Results field view too; its colour
legend sits top left, clear of the compass; there, Space plays and pauses an Animation
and comma and period step it one frame, pausing first). A **3D mouse** drives
the same views through spacenavd (#210), and the model follows its cap (#258):
pushing moves the model away and pulling brings it closer, sliding, lifting and
pressing pan, a twist turns the model about the screen's vertical (the model's own
in a level view), tilting the cap towards or away tips it and tilting it to a side
rolls it. Home, Fit and the axis views are level again; a study keeps its Setup
view's roll. Preferences → 3D mouse turns it off and sets its sensitivity.
It moves the view only while the window is active (#259): spacenavd sends every
event to every program, so what arrives while another is in use is dropped.
View →
Camera and surface names every camera action (Show surface, Fit view, on Results
Look at plane, the six axis views, orbit, zoom, pan) and acts on the view shown.
Home preserves the active setup and camera; Fit only resets the camera. There is no
route history: Home, the menu bar, the New and Templates pages' Back to Home link,
the Design study tree and the Ribbon each name their destination. Navigation is blocked while a picker,
the New case dialog, a worker, preview reader, closing or cleanup recovery is pending.
Resume current setup returns to the current stage and never replaces the setup.

The View toolbar's main actions, Solve and Animate, are labelled buttons, an icon with
its text (`kit::icon_label_action`); its secondary tools (the Animation controls after
Animate, and the Plane tool) are icon buttons with a tooltip (`kit::icon_button_at`). A new tool
follows this: a labelled button only for an action that starts a main step of the work,
otherwise an icon button.

The built-in templates are the Internal flow and External flow setups in `templates/`
(docs/adr/0023); a template's boundary conditions that no face has yet wait under
Boundary conditions until they are put on faces or removed. Starting from one creates
an independent working case using the shared engine with overwrite disabled. Neither is
a validated CFD example; the examples are the Example packs.

Home Open and Open document select a native document, validate it and restore
setup, view and retained assets without invoking tools. Save and Save As publish a
portable artifact; Recover selects a periodic snapshot into a new unsaved document.
Dirty replacement and close actions offer Save/Discard/Cancel. See
[native documents](native-documents.md) for snapshot semantics, failure preservation
and bounded desktop acceptance evidence.

The separate case-directory workflow remains available without running tools.
Recent case directories are session-only, with missing-directory checks. Successful
new-case creation also registers a recent entry; failed or cancelled creation does
not. Picker cancellation is neutral. Completed-case end-time reruns are rejected
before replacing the saved report; continuation requires explicit controlDict
changes. Simulation history and variations remain separate work.

An imported STL is read directly from its snapshot (named regions kept, coordinates
multiplied by the model units' scale) without the converter. For a STEP model, geometry preview dispatches the existing shared Geometry Convert command through the
cancellable Job host into fresh private temporary storage. Conversion and bounded STL
parsing run off the UI thread. It shows wireframe and dimensions in the model units before
case creation. A private read-only source snapshot is retained with its exact bytes
as a collision-free content fingerprint. Preview and Create convert that same snapshot;
Create never reopens the original path. Path, content or scale changes invalidate
approval and require another preview, including changes during conversion. Preview
mesh and dimensions are separate from loaded case surfaces and diagnostic operations.
Coordinates are multiplied by explicit scale. The STEP converter converts most stated
length units itself (its output is then millimetres) and writes the file's own numbers
for the rest; the app reads the file's unit (`fluidcraft::step_units`) to choose a new
study's Unit system and the scale that gives the model the size its file states.
The display reader accepts at most 32 MiB / 100000 triangles for an STL. A STEP model's
face file is read up to the import's own limits (500000 triangles, 1500000 vertices), so
every model the import accepts lists its faces; past 100000 triangles the viewport leaves
the drawing out and the Geometry stage says so ("3D preview left out: …"). This is not a whole-
pipeline memory bound: the shared converter parses STL earlier, and source snapshot
initial copying reads source bytes into memory. Per-frame readiness is cached;
an owned background worker compares exact contents at most twice per second,
including same-size/same-mtime replacement. External-change invalidation may lag
by that interval plus read time. Creation performs one exact-content barrier and
still consumes the immutable displayed snapshot. Initial staging and that one
creation check remain synchronous; no general filesystem-latency guarantee is
claimed. Both display paths parse a bounded 32 MiB private copy in an owned
background reader, rejecting conflicting picker/preview operations. Large
assemblies remain unsupported.
Successful staging is retained until replacement or window teardown; failed/cancelled
conversion or display parsing retains staging for diagnosis. Close waits for both the
conversion worker and owned display-reader thread, including completion-frame closes.
Imported geometry is treated as a solid obstacle inside a padded external-fluid
envelope, not as an internal fluid volume. The retained fluid seed lies in the
padding outside the geometry bounds. Background cell size follows the largest
geometry extent rather than a fixed metre value. The existing outlet fixed-value
pressure provides the pressure datum; adding a reference cell cannot repair a
wrongly retained solid interior. Closedness, orientation, intersections and
general fluid-domain suitability remain unchecked.

Setup supports backtracking, an expandable boundary-layer option, valid material
gating, and prerequisite-file checks for mesh/solve; each stage states what blocks it
in one line. These checks are not scientific readiness certification. The Solve stage
shows the CPU solver, ranks and the case's dictionaries as written. Full domain,
BC editing, comprehensive compatibility checks and stored provenance need later work.

See [document design](setup-design-decisions.md) for persistence and future history
requirements. Native document dialog journeys have bounded desktop evidence;
general keyboard/focus restoration and screen-reader accessibility still require
independent interaction testing. Offscreen frames are not substitutes.

## Verification

    cargo test --locked --lib
    cargo test --locked --features gui-tests --bin fluidcraft-gui
    cargo clippy --locked --features gui --all-targets -- -D warnings

The optional FLUIDCRAFT_GUI_SCREENSHOT environment variable writes an offscreen render
of the actual UI during frame tests. This is not evidence of desktop/GPU interaction.

Screenshot scenes for reviews render named scenes at 1280×800 from a fresh workspace
each (start page, New case dialog, Geometry with a model and the Design study tree,
Materials, Mesh, Solve, Results with a plane, Edit menu and View menu open, Edit material
with a fluid and with a solid, Edit scenario environment, bodies under their materials
with the coloured model, Solve held back by an Unassigned body, and the outside-data
warning on Materials and Solve, Solve's lightning bolt ready and held back at 1280×800
and 900×600, the Geometry and Results views
focused by a click and by Tab, and a Plane's handle selected, dragged with its
dimension and moved, `plane-handle-*` at 1280×800 and 900×600, #195) as PNG
files into the folder named by FLUIDCRAFT_SHOTS_DIR; the test is ignored otherwise:

    FLUIDCRAFT_SHOTS_DIR=<folder> cargo test --features gui-tests --bin fluidcraft-gui screenshot_scenes -- --ignored

Each scene is named in the source by a slug (lower-case words joined by `-`, used once);
the files are numbered only as they are written, in the order the scenes run
(`07-results-slice.png`), so adding a scene never renumbers the others in the source or
collides with another pull request's number.

The scenes make their studies and cases in a fixed folder of their own,
`/tmp/fluidcraft-shots/<scene>` (the system's temporary folder outside Linux), whatever
`TMPDIR` says, because the Study folder line and the Results source line show these
paths: a screenshot never shows a folder in the user's home. The folder is emptied when
a scene starts and removed when it ends; run one set of scenes at a time.

The Results status line changes at most every 0.3 s of real time, so a scene captured
right after a click can still show the previous message: a scene that clicks waits about
350 ms before and after the click (as the Animation scenes do) before it captures.

## Third-party provenance

SolidCraft components retain their original terms, including LICENSE-BRAND for the
UI kit, look and theme. They are not relicensed as Fluidcraft Apache-2.0 code.
LICENSE-BRAND section 3 requires the SolidCraft maintainers' written permission
for use in another application and distribution outside SolidCraft. Third-party
material retains its own terms, including SIL OFL 1.1 for IBM Plex fonts.

A few icons are Fluidcraft's own, added over the look's icon set
(`src/bin/gui/icons.rs`; the masters are in `src/bin/gui/icons/`): Solve's lightning
bolt, Animate's film strip (and its one-colour silhouette with the holes cut out, for the labelled button), Step back and Step forward, Pause, Loop and Bounce (Play is the kit's own
`play`, used only for an Animation). They are Apache-2.0 ([licensing](../licensing.md#fluidcraft-icons)). A master
uses only what the kit's renderer reads: `<path>` with absolute `M`, `L`, `C`, `Q`,
`A` and `Z`, `<circle>`, `<g>`, `<mask>` and `<clipPath>`, in the look's palette
colours. It has no `<rect>` or other shape, no `H`, `V`, relative or smooth path
commands (the reader refuses them), and no `transform`, `style` or `class` (the
reader ignores them, so the icon is drawn wrong); a test in `icons.rs` names the icon
and the feature when a master uses one.

See the pinned [NOTICE](https://github.com/tangency-labs/solidcraft/blob/eb7932b7ff6b622c20181bdb9e089c1daa2e7373/NOTICE),
[interface license](https://github.com/tangency-labs/solidcraft/blob/eb7932b7ff6b622c20181bdb9e089c1daa2e7373/LICENSE-BRAND)
and [attribution](https://github.com/tangency-labs/solidcraft/blob/eb7932b7ff6b622c20181bdb9e089c1daa2e7373/ATTRIBUTION.md).
The dependency also brings its pinned egui 0.37.0 and winit patches and viewport dependencies.
Cargo.lock records the full resolved graph. Distribution requires the complete applicable licenses and notices.

Export video's encoders are compiled in: `gif` for GIF, and for MP4 `rav1e` (AV1,
BSD-2-Clause and the AOMedia Patent License 1.0) with `muxide` (the MP4 file). The
patent licence text and rav1e's notices ship in `LICENSES/`
([licensing](../licensing.md#video-export)).
