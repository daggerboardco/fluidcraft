# Native simulation workspace

The native Fluidcraft workspace is the primary application frontend. The CLI is
a companion automation, scripting and headless interface to the same shared engine.
This product direction does not imply that the full application design is implemented.

Build and launch with display support enabled:

    cargo run --locked --features gui --bin fluidcraft-gui

Launch from an environment where OpenFOAM Foundation 14 and solidcraft-cli are available.
The Cargo `gui` feature controls display dependencies; it does not make the native
workspace an optional product interface. Existing build defaults are unchanged, and
the companion CLI remains buildable without display support for headless use.

## Initial scope

The workspace uses the actual SolidCraft start page, browser (as the stage list),
compass, icon buttons, theme, icon set and fonts, pinned to revision

eb7932b7ff6b622c20181bdb9e089c1daa2e7373 from the [reviewed fork](https://github.com/PapaEcho13/solidcraft/commit/eb7932b7ff6b622c20181bdb9e089c1daa2e7373).
The focus-scroll repair is submitted as [upstream PR #17505](https://github.com/tangency-labs/solidcraft/pull/17505); a fork pin does not imply upstream merge or distribution permission.

Geometry, material inputs, case creation, meshing and CPU execution use the shared
Fluidcraft library, not a second dictionary generator. Operations run on a worker.
Closing the window during a job requests cancellation and waits for cleanup.
If cleanup cannot be confirmed, the window stays open with recovery instructions
and new operations are blocked. Preserve the case lock and partial files; inspect
remaining processes before recovery. A later explicit window close exits without
claiming recovery succeeded.
Creation refuses existing nonempty cases. Material changes apply to new cases only.
Tool output currently remains in the launching terminal; the GUI shows operation outcomes.

On setup stages the viewport is a bounded surface wireframe preview. On the Results
stage it is the section-plane field view ([saved results](saved-fields.md)).
General domain extraction and boundary assignment are explicitly unsupported in this
initial workspace. Native document save/restore is available; an immutable
simulation-history workflow remains separate.
Results inspect the latest saved report without invoking a solver. Execution success,
residual diagnostics and physical accuracy are distinct. No new physics is qualified.

## Home and guided setup increment

Home uses the pinned upstream start_page component. A case starts from a template
(the first choice on the start page and the New page, and File → New from template…)
or as a new case with the default setup (the Box baseline template's setup is that
default setup too). Either opens the New case dialog, which asks once for the case
directory (typed, or chosen with the native folder chooser): a new path or an existing
empty folder; a folder with files is refused with a message. Start new case replaces
the in-memory setup with the start's setup; existing files remain untouched.
The setup pages show the case directory once, in the status area. There is no start
from STEP. Geometry is imported into a case on the Geometry stage: Import geometry…
takes a STEP model or an STL surface, in millimetres unless another unit is chosen,
and previews it at once (see [internal flow](internal-flow.md#native-app) and
[accessibility](accessibility.md#geometry-import)). A document saved with geometry
keeps it.

A setup page is the stage list on the left, the viewport, the task pane on the right
(the current stage's controls under its heading) and a status area below. Stages are
chosen from the stage list or Case → stage; there are no stage tabs, app bar, tools
ribbon or Previous/Next buttons. The viewport toolbar holds Fit view and Show surface.
Home preserves the active setup and camera; Fit only resets the camera. There is no
route history: Home, the menu bar, the New and Templates pages' Back to Home link and
the stage list each name their destination. Navigation is blocked while a picker,
the New case dialog, a worker, preview reader, closing or cleanup recovery is pending.
Resume current setup returns to the current stage and never replaces the setup.

There are no worked simulation-result assets. The one available template is the existing engine-generated box baseline
(1 m cube, 10 × 10 × 10 base cells); the Examples card explains that baseline rather
than inventing a qualified example. Creating it generates an independent working case
using the shared engine with overwrite disabled. It is not an archive-copy service or
a validated CFD example. Rich worked examples and personal templates remain pending.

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
parsing run off the UI thread. It shows wireframe and dimensions in metres before
case creation. A private read-only source snapshot is retained with its exact bytes
as a collision-free content fingerprint. Preview and Create convert that same snapshot;
Create never reopens the original path. Path, content or scale changes invalidate
approval and require another preview, including changes during conversion. Preview
mesh and dimensions are separate from loaded case surfaces and diagnostic operations.
Coordinates are multiplied by explicit scale; units are not inferred from STEP metadata.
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

## Third-party provenance

SolidCraft components retain their original terms, including LICENSE-BRAND for the
UI kit, look and theme. They are not relicensed as Fluidcraft Apache-2.0 code.
LICENSE-BRAND section 3 requires the SolidCraft maintainers' written permission
for use in another application and distribution outside SolidCraft. Third-party
material retains its own terms, including SIL OFL 1.1 for IBM Plex fonts.

See the pinned [NOTICE](https://github.com/PapaEcho13/solidcraft/blob/eb7932b7ff6b622c20181bdb9e089c1daa2e7373/NOTICE),
[interface license](https://github.com/PapaEcho13/solidcraft/blob/eb7932b7ff6b622c20181bdb9e089c1daa2e7373/LICENSE-BRAND)
and [attribution](https://github.com/PapaEcho13/solidcraft/blob/eb7932b7ff6b622c20181bdb9e089c1daa2e7373/ATTRIBUTION.md).
The dependency also brings its pinned egui 0.37.0 and winit patches and viewport dependencies.
Cargo.lock records the full resolved graph. Distribution requires the complete applicable licenses and notices.
