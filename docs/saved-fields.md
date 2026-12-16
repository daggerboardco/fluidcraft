# Saved results: section-plane view

The Results stage shows the flow inside the **Fluid region** (or the box of an
external-flow case) natively: a section plane through the saved mesh, coloured by a
chosen volume field, with the boundary patches drawn for context. Fluidcraft reads the
OpenFOAM files itself; no OpenFOAM, converter or external viewer is used or offered.

The source label is captured with the loaded data (canonical case, exact time and
field), not inferred from later setup edits. Case, time and field changes clear the
previous view. The current case is explicitly labelled as unsnapshotted. Selecting a
retained simulation binds inspection to its materialized immutable output and
simulation identity, independently of the editable scenario. Reopened self-contained
documents supply retained output without the original case or solver tools. Failed
retained selection leaves inspection unavailable until a successful selection or an
explicit Use current case results action; it never falls back silently to the mutable
case. Document/case changes and case-changing operations discard the loaded mesh and
field and cancel a running load; a document write alone keeps them.

## Workflow

1. **Discover saved times** lists the numeric time directories and, for the selected
   time, the volume fields saved there (only each file's header is read).
2. Choose **Saved time** and **Field**; the results load for the choice at once. The
   mesh and field load on a worker thread with a named progress bar and
   **Cancel loading**; the UI stays responsive. Loading another field or time at
   the same case reuses the mesh.
3. **Planes.** The first load of a document's results adds **Plane 1** on the default
   plane: through the centre of the mesh bounding box, normal to its smallest extent
   (the first axis on a tie). For a pipe bent in the x–z plane this is the y-normal
   midplane, which shows both bends. A centre within a billionth of the extent of 0
   (rounding residue of a symmetric region) is exactly 0. The toolbar's **Plane** adds
   another (Plane 2, Plane 3, …; names are not reused) on the first axis no plane uses
   yet, through the centre, selects it and focuses its controls.
4. Planes are listed under **Results** in the Stage list, each with a show/hide eye; a
   click (or Tab and Enter) selects one, and the task pane shows the selected plane's
   controls: **Selected plane**, **Show Plane N**, **Plane normal** (X, Y or Z), **Plane
   offset [m]** (a slider over the mesh extent and 5 % past each side, so a plane can
   be moved off the fluid; its value box shows four significant figures and, unedited,
   keeps the exact offset), **Default plane** and **Remove
   Plane N**. Every plane is cut; meshes with 200,000 faces or more are cut on worker
   threads, and a newer cut cancels an older one. A plane that misses
   the fluid says "Doesn't cut the fluid at this offset" in its row (a warning mark and
   tooltip, and its accessible description) and in the task pane; nothing is written
   over the view.
   In the view (#195), a click on a drawn plane selects it, in step with its row and
   **Selected plane** (the nearest plane drawn under the pointer; a click on no plane
   keeps the selection). The selected plane, when shown, is outlined in the selection
   colour (the rectangle on it around its cut, so crossing planes show which is
   selected) and has one handle at its centre (the centre of the mesh extent on the
   plane; where that falls under the view compass's corner or too near the view's edge
   to grab, the nearest point of the plane in the mesh extent that is clear of them)
   with an arrow along its normal; dragging
   the handle moves the plane along its normal, snapping its offset to round values in
   the study's length unit (a power of ten about a fiftieth of the mesh's diagonal, as
   the External volume's handles snap, #169) and keeping it within the mesh extent, and
   shows the offset as a dimension beside it ("Plane 1: Y = 620 mm"). The plane is cut
   again as it moves, as with the slider, and its summary is said when the drag ends. A
   drag gives the same offset, and the same saved document, as the slider set to that
   value; like the slider's, it is not an undoable command: planes are saved with the
   document's view, not its setup ([ADR 0015](adr/0015-every-setup-change-is-a-named-undoable-command.md)
   covers setup changes). A plane whose normal points at the view can't be dragged
   along it, and the view says so. The slider and its arrow keys stay the keyboard route.
   The handle and the outline are controls, like the compass: Export video… draws
   neither. The hint line over the view says "Click a plane to select it · drag its
   handle to move it · drag to orbit" whatever is selected, on one line at 900×600, so
   the view keeps its height when a plane is hidden.
5. Every visible plane is drawn with the loaded field. Planes share that field and
   its one colour bar: Fluidcraft holds one loaded field at a time, so a per-plane
   field would mean a load per plane. **Colour range** is **All visible planes** (one
   scale over every visible plane; the default) or **Selected plane** (its own minimum
   and maximum, named under the bar).
6. **Show boundary surfaces** draws the patches: inlets blue, outlets orange (both
   semi-transparent), walls and other patches translucent grey. Patches are inlets or
   outlets by name (`inlet`/`outlet` in the name) and walls by type or `wall` group.
   Boundaries above 400,000 triangles are thinned evenly, and the view says so.
   **Colour boundary by field** (off by default) colours each boundary face, still
   translucent, by its owner cell's value instead: cell-centred like the planes, not
   the patch value, on one scale shared with them ("planes and boundary range" under
   the colour bar). The patch-kind colours remain the default context.
7. The view orbits (drag away from the selected plane's handle, or the toolbar's Orbit view left/right/up/down icons), zooms
   (wheel, or Zoom view in/out), pans (middle drag) and fits (Fit view, at the one
   orientation every 3D view shares — the Geometry view's — whatever plane is
   selected, #240). Look at plane (View → Camera and surface) faces the selected
   plane and fits it. Changing a plane — its normal, offset or selection — does not
   move the view (#306): the camera stays where it was, and **Look at plane** is the
   action that faces and fits the selected plane.

## Custom result quantities

The quantity choices (the Global tool's strip and the synced task-pane controls)
hold any **custom result quantity** the study defines (#336). **Custom
quantity…** opens a dialog taking a name and an expression over the quantities
saved at the current time: numbers, `+`, `-`, `*`, `/`, whole-number `^` and
parentheses, with unary minus. A quantity an expression reads is the one the
view shows it as — a vector reads as its magnitude, the solver's kinematic
pressure as static gage pressure — and added or subtracted quantities must
have the same dimensions, so the result carries its own SI dimensions like a
built-in field. The name is free of the built-in and the study's other custom
quantities, and every quantity in the expression is one saved at the current
time; a rejected definition says what is wrong and keeps the dialog open.

A defined quantity joins the quantity choices after the built-in ones and
displays like one: choosing it reads its operands off-thread, evaluates the
expression per cell, and colours the model with the result under the same
legend and the same semantics as a built-in quantity (#326). The definitions
are saved with the document and come back when it is reopened; a document
saved before the feature defines none. A custom quantity that is removed
falls back to a discovered quantity when it was the one displayed.

## Animation

**Animate**, a labelled button like Solve that leads the Animation controls at the right end of
the **View toolbar** on Results (#139), animates the
Scenario's saved times. It is greyed out, saying why, with fewer than two saved times,
before a field is loaded and while an operation holds the case. It opens a short dialog:
a **Resolution** slider (Low, Medium, High: every 4th, every 2nd or every saved time;
Medium by default) and **Advanced**, which shows the **Start time [s]**, **End time
[s]** and **Time step [s]** the preset gives (its first and last saved times and their
mean step). A time step picks, for each multiple of the step from the start, the nearest
saved time between the start and end (a tie goes to the earlier), each saved time once,
and the dialog says which steps that gives ("Gives time steps of 0.5 s to 1 s: the
nearest saved times."). A preset always gives two frames from two saved times or more.
The dialog shows the number of frames and the memory they need: frames × cells × 8 bytes
(one value per cell per frame), plus the mesh, which is read once and shared. When that
is more than a third of the memory the system reports as available when OK is pressed
(`MemAvailable`), it warns with the memory needed and the limit: Cancel goes back to the
settings, Continue reads anyway.

OK reads the chosen saved times of the shown result on a worker thread, with a progress
bar and **Cancel reading frames** on the View toolbar; the app stays responsive and the
result shown before stays until the frames are read (Cancel leaves it). Each frame keeps
the result for every cell (a vector as its magnitude) and the loaded mesh is shared, so
planes are cut from a frame's own values. The view then shows the first frame, with its
time and frame number over the view ("t = 2.735 s, frame 3 of 9") and in the view's
description, and Animate is shown pressed. It waits there, paused, until Play is
pressed.

**Play** runs the frames in time order at the chosen frames per second and **Pause**
holds the frame shown: one button between Step back and Step forward on the View
toolbar, named for what it does next (#141), or Space with the view focused. The
**frames-per-second slider** sits right of Step forward on the View toolbar (1 to 60, 12
by default): dragging it re-times playback from the next frame on and sets the rate
Export video writes at; it stays for the next Animation of this run. Frames go on by the
clock, one at a time, never skipped: a frame that falls due while a moved plane is still
being cut waits for that cut, so the next frame is first shown on the planes' current
planes, and every drawn value is the labelled frame's. Playing frames are not announced
one by one; Play and Pause say where they are ("Paused at t = 1.5 s, frame 4 of 9.").
With looping off, the Animation stops on the last frame, saying so, and Play then starts
again from the first.

**Loop**, left of Step back on the View toolbar (#142), chooses what the Animation does after
the last frame; each press goes to the next mode and says it: **Loop** (the first frame
again, and on), **Bounce** (forward to the last frame, then backward to the first, and
again; each end frame is shown once per turn), then off (the Loop icon unpressed). The
button is named and drawn for its mode and shown pressed while Loop or Bounce is on; a
new mode takes effect at once, playing or paused. It starts off for each Animation.

**Step back** and **Step forward**, either side of Play on the View toolbar (#140), or comma and
period with the view focused, show the frame before or after in time order (in every Loop
mode, and whichever way Bounce is going), pausing first if it is
playing, and say its number and time ("Frame 4 of 9, t = 3.1 s."). They stop at the
first and last frame, saying so, and never wrap; the arrow keys still orbit. The Animation stays live,
playing or paused: moving, showing, hiding, adding or removing a plane, and turning,
panning or zooming the view, act on the frame shown and the Animation plays on. A moved plane is cut again from the mesh as when no
Animation runs (on worker threads for a large mesh, a newer cut cancelling an older
one); until its cut arrives the plane shows its previous position, and every drawn value
is always the shown frame's, never a mix of two saved times. The colour range is one
for every frame: the visible planes' (or the selected plane's, as the colour range
choice says) minimum and maximum over all frames, with the boundary's when it is
coloured by the field, and the colour bar says "over all frames". It is computed once
the frames are read and again only when the planes drawn or the choice change, not on
each step.

**Export video…**, right after Animate (left of Loop) on the View toolbar while an Animation is shown (#143),
saves it as a file. Its dialog offers the **Format**: **MP4 (AV1 video)**, the default, or
**GIF** for short loops, each saying what it gives under the choice. MP4 holds AV1 video
(sharp, small files, exact timing); it plays in current browsers and video players, but some
older phones and computers cannot play AV1 video, and GIF (256 colours, larger files) plays
almost anywhere ([licensing](../licensing.md#video-export)). Then the **Size**: the view's
own size in pixels (the default), 720p (1280 × 720), 1080p (1920 × 1080) or Square
(1080 × 1080); MP4 pictures have even sides, so an odd view size is written one pixel
smaller, as its choice says. It says how many pictures the file holds, in which
order and how long it plays. **Export…** asks where to save it, then the frames already
read are drawn offscreen one by one, exactly as the view draws them (the planes on their
current planes, the boundary, the colour bar over all frames and the time label, not the
compass), at the chosen size, and written on a worker thread: one picture per frame, none
dropped, each shown for 1 ÷ frames per second. MP4 keeps that exactly (its clock counts
90,000 ticks a second, so every rate from 1 to 60 frames per second that divides 90,000 is
exact and the others are within one tick); GIF counts in hundredths of a second, so its
delays are rounded to keep the total, and above 50 frames per second players slow GIF
down, which the dialog says. With looping off the frames are written first to last and the
file plays once; with Loop, first to last, and with Bounce forward to the last frame and
back to the second, each once, so it loops cleanly: a GIF repeats on its own, an MP4 when
the player is set to loop. Moving a plane
or turning the view meanwhile does not change the file: it is drawn as the view was when
Export… was chosen. A progress bar and **Cancel export** sit on the View toolbar while it
runs. The progress counts the pictures handed over to the encoder ("Exporting video… 3
of 8"); once all are, it says "Finishing the file…" while the encoder completes the
last few (MP4's holds about a dozen back), the bar full only when the file is complete,
and Cancel still works. The pictures go to a new hidden file beside the chosen one, renamed onto it when
complete; Cancel or a failure removes only that hidden file, so a file already at that
name is left as it was. A link (or a folder) where the file goes, or a linked folder, is
refused, saying so. The dialog closes if the Animation ends; a running export carries on
with its own frames, and stops when the study closes or the results are dropped.

Pressing Animate again ends the Animation, frees the frames and shows the result loaded
before. Discover saved times, and another Saved time or Field (which reload the
results for the choice at once) also
end it, saying why ("Animation ended: another saved time was chosen."); so do leaving
Results (the result loaded before is shown on return), closing the study and an
operation that may change the case, which free the frames too.

Planes are saved with the document (the view's `slices` entry: each plane's name,
normal, offset and visibility, the selection and the colour range). A document saved
before planes has no entry: it opens with no plane defined and its first field load
adds Plane 1 on the default plane, which is what it used to show; opening it alone
changes nothing. A saved list that is empty stays empty. A saved offset outside the
loaded mesh is kept, and its plane says it misses the fluid. A list holds at most 64 planes (a saved list
is cut there, and Plane refuses more); names are cut to 64 characters, duplicate names
get " (2)" added, and default numbers stop at 1,000,000, so a hostile document cannot
overflow the counter. At most four planes are cut on worker threads at once; the
others wait their turn. When no drawn plane has values (all hidden or missing), the
colour bar uses the whole field's range and says "field range".

The selected plane's text summary, also announced politely once when it settles (not
on every slider step, and not again when a document write briefly locks the controls),
names the plane, its axis and offset, field, time, minimum, maximum and area-weighted mean with
units, and the number of cells cut, for example
`Plane 1: Y = 0 m, |U| at time 7.862826: min 2.531e-4 m/s, max 0.1849 m/s,
area-weighted mean 0.1078 m/s, over 15714 cells`. The same outcome again (for
example Default plane pressed twice) is announced again. Showing, hiding,
selecting and removing a plane are announced ("Plane 2 hidden", "Removed Plane 2.
Plane 1 selected"). The view's description is every visible plane's summary.

## What the colours mean

Each section polygon is the exact intersection of the plane with one cell and is
filled with that cell's value: cell-centred, flat, not interpolated. Vectors are shown
as magnitude (|U|). The colour scale is viridis over the visible planes' minimum and
maximum (or the selected plane's), with the field, units and range on the colour bar. Units come from the
field's dimension exponents: `m/s`, `m²/s²` for kinematic pressure (never relabelled
as Pa), `Pa` for `[1 -1 -2 0 0 0 0]`.

## Supported files

- Static, single-region, reconstructed `constant/polyMesh`: `points` (vectorField),
  `faces` (faceList, or faceCompactList as OpenFOAM writes binary faces), `owner`,
  `neighbour` (labelList) and `boundary` (polyBoundaryMesh).
- `volScalarField` and `volVectorField` `internalField`: `uniform`, or `nonuniform
  List<scalar>`/`List<vector>`, including the `N{value}` uniform-list form.
- ASCII and binary (`arch "LSB;label=32|64;scalar=32|64"`), each optionally
  gzip-compressed (`name.gz`, used when `name` is absent).

Reading is streaming and read-only. `#` directives and `$` substitutions are refused
wherever they are met, so no dictionary is ever executed. A field file is read only up
to the end of its `internalField`: boundary entries (which may hold directives) are
never read or interpreted. Paths must resolve within the case; the final file is opened
without following symlinks and must be a regular file (a FIFO is refused). Time
directories with their own `polyMesh` (moving meshes) and `processor` patches
(decomposed meshes) are refused. A case with `.fluidcraft-run.lock` is refused, before
and after reading, unless the lock is a document capture's, which only reads the case. External tools must not rewrite a case while it is read: the reader
is not a transactional filesystem snapshot.

## Limits

| Limit | Default |
|---|---|
| Bytes read from one file (after decompression) | 4 GiB |
| Points | 6,000,000 |
| Faces | 16,000,000 |
| Point labels over all faces | 64,000,000 |
| Cells | 5,000,000 |
| Patches | 10,000 |
| Points per face | 3 to 1024 |
| Entries in a case or time directory | 4096 |
| Numeric values | finite, magnitude at most 1e100 |

Counts are checked against the limits before reading the list; a count past a limit
fails. Up-front reservations are capped at 64 Ki items and lists grow as items are
read, so a count within the limits that the data does not back costs little; memory is
bounded by the limits.
Binary lists are decoded in 64 Ki-item chunks, so the raw bytes are never held next to
the decoded list. The defaults admit meshes of about five million cells. At the limits
the mesh and one field hold about 650 MB: points 24 B each, faces 4 B per point label
plus 4 B per offset, owner and neighbour 4 B per face, field values 8 B per cell. A
two-million-cell hex mesh (about 6.1 M faces, 24.4 M face labels, 2.1 M points) needs
about 250 MB. The limits are `fluidcraft::fields::Limits`.

Measured on the solved laminar pipe case (250,346 cells, 762,886 faces, 264,328
points, ASCII; release build): mesh 0.28 s, U 0.064 s, midplane cut 7.6 ms, mesh
arrays 27.6 MB, test-process peak RSS 42 MB. The y = 0 midplane is 15,730 polygons in
15,714 cells with an area of 2.6195e-3 m².

## Section geometry

For each face the plane crosses, the crossing points are found on its edges and paired
in order along the cut line (so non-convex faces pair correctly); each pair is a
segment of the owner's and the neighbour's section. A point's identity is its mesh
edge, so a cell's segments chain into closed loops without floating-point matching.
A point lying exactly on the plane counts as on its positive side, so a plane through
a layer of mesh nodes is reported once, by one layer of cells. A concave cell can give
two loops. A cell whose segments do not close (a damaged or open cell) is counted and
skipped. A cell that only touches the plane, at a vertex or along an edge, gives a
degenerate loop (area at most 1e-9 of its squared perimeter); it is not cut and is
left out of the polygons, the cell count and the statistics. Polygon areas come from the Newell sum projected on the plane normal; the
mean in the summary is weighted by them.

## Reuse preflight

The maintained VTK `vtkOpenFOAMReader` provides much broader format, region and
decomposed-case coverage, but requires a C++ VTK integration absent from this
Rust/egui application. A crates.io search for OpenFOAM readers found primitive-function
libraries, not a bounded standalone mesh/field reader. No new dependency is added: the
reader uses std, anyhow and the existing flate2 (gzip). The viridis colour stops are
nine samples of the CC0 matplotlib colormap by Nathaniel J. Smith, Stéfan van der Walt
and Eric Firing (credit requested, no restrictions).

- https://github.com/Kitware/VTK/blob/master/IO/Geometry/vtkOpenFOAMReader.h
- https://crates.io/search?q=openfoam
- https://github.com/BIDS/colormap

## Verification

`cargo test --locked --lib fields:: section::` covers: ASCII, ASCII faceCompactList,
binary (32- and 64-bit labels) and gzip reading the same generated mesh and fields;
uniform fields and uniform lists; units; volume-field discovery; read-only reading;
reading stopping before boundary entries; malformed fields and meshes (counts, NaN,
overflow, directives, substitutions, classes, truncated binary, out-of-range labels,
repeated vertices, hostile faceCompactList offsets, addressing, patch ranges,
processor patches); unknown header entries skipped; every limit (ASCII and binary) and
forged counts; cancellation before and during a read; progress; path traversal, symlink
escape, FIFOs, locks and moving meshes. Section tests check analytic shapes: a unit
square, the regular hexagon (area 3√3/4) of a cube cut through its centre normal to
(1,1,1), a tetrahedron's triangle, an L-shaped cell giving two loops from every starting vertex of its caps, cells that
only touch the plane left out, grid totals for
axis and oblique planes, a plane through mesh nodes counted once, area-weighted
statistics, the default plane and cancellation.

`cargo test --locked --lib slices::` covers plane naming, axes, removal and selection,
hiding, the saved form and the migration of documents from before planes.
`cargo test --locked --features gui-tests --bin fluidcraft-gui fields::` covers the
default plane and summary on load, re-cutting and a plane that misses (said in its
row and the task pane, never over the view), planes nested under Results with their
eyes, keyboard showing, hiding and removal with focus returned, every visible plane
drawn and described with the shared or selected range, a stale cut
dropped, scene colours, boundary patches by kind and by field, the off-thread load with progress and announcements, Cancel
loading, accessible names and values of every Results control, the polite summary,
and keyboard reach of the view buttons at 900×600 and 1280×800.

`tests/saved_field_case.rs` holds opt-in checks against a real case
(`FLUIDCRAFT_SAVED_FIELD_CASE`, `FLUIDCRAFT_SECTION_CASE`); the pipe check expects the
inlet- and outlet-adjacent mean |U| near 0.1 m/s, a midplane peak |U| of 0.15–0.2 m/s
and a cell-adjacent Δp near 0.0195 m²/s². On the solved laminar pipe it measured
0.0993 and 0.1004 m/s, 0.1849 m/s and 0.01955 m²/s². These are implementation and
sanity checks, not numerical or experimental validation.
