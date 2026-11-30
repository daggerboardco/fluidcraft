# Native keyboard and accessibility coverage

The native build enables the eframe AccessKit bridge. Pinned SolidCraft components remain in place. A standard menu bar (File, Edit, View, Case, Help) supplies named egui alternatives, not a reduced-capability mode. Tab/Shift+Tab traverses controls; Enter/Space activates buttons. The house-icon Home button (accessible name and tooltip "Home") and Alt+Home return Home while preserving setup and readiness locks. There is no global Back button, route history or Alt+Left; the New and Templates pages have a page-local "Back to Home" link. Setup pages change stage from the stage list or Case → stage only (see [Stage layout](#stage-layout)).

## Menu bar

| Menu | Items (shortcut) | Backend |
|---|---|---|
| File | New (Ctrl+N), New from template…, Open… (Ctrl+O), Open Recent, Box baseline example, Save (Ctrl+S), Save As… (Ctrl+Shift+S), Save setup as template…, Recover…, Close (Ctrl+W), Quit (Ctrl+Q) | Existing document actions; New opens the New page (template first); New from template… opens Templates; both lead to the New case dialog, which asks for an optional model, a name and a location. Close resets to an empty document on the start page through the unsaved-changes prompt; Quit sends the window close request, so the unsaved-changes and cleanup checks run as for the title-bar close. Open Recent lists recent case folders, kept across sessions in the Preferences file (length set in Preferences → Files). Save setup as template… opens the native template destination picker; it is disabled while the case is locked or a picker is already open |
| Edit | Undo (Ctrl+Z), Redo (Ctrl+Y or Ctrl+Shift+Z); Cut, Copy, Paste; Preferences… | Undo and Redo walk the setup command history (docs/adr/0015) and are named after the command, for example "Undo Edit material"; with nothing to undo or redo they read "Undo" or "Redo" and are disabled, and they are disabled while an operation or lock holds the case. The name is the node's label and the shortcut is published separately. The keys are ignored while a text field or value is being edited, so a text field keeps its own undo of the typing. The outcome is announced in the polite status region ("Undo Edit material. The Physics fluid is Water."). Clipboard commands act on the last focused text field and return focus to it. Preferences opens the [Preferences](#preferences) dialog |
| View | Stage list, Task pane (checkboxes), Zoom in/out (Ctrl+Plus/Minus), Reset zoom (Ctrl+0), Full screen (F11), Dark theme (checkbox), Camera and surface | egui zoom, window full-screen command, SolidCraft theme switch; Dark theme also sets Preferences → Theme to Light or Dark and saves it |
| Case | Stages 0–6 (selected state), Resume current setup, Check OpenFOAM tools, Load generated surface, Cancel operation, Simulation history (checkbox), Use current case results | Former Workspace commands items. Simulation history shows or hides the history window. Use current case results switches Results back from retained results; it is disabled while the case is locked |
| Help | Keyboard shortcuts (F1), Status and workflow help, openfoam.org website, Report an issue, About Fluidcraft | Shortcut, workflow-help and About dialogs (Dialog role, initial focus on Close, Escape closes, focus returns to Help); links open through the desktop opener and announce the outcome in the status region; About shows the Fluidcraft version and the OpenFOAM version detected on demand, with the distribution inferred from the version number |

Omitted because no backend exists yet: a user guide entry in Help. Shortcuts are ignored while a dialog, confirmation or recovery list is open. New, Open and Close refused during an operation or lock announce "… unavailable while an operation runs" in the polite status region. Only the menu-bar house icon is named "Home"; the start-page rail entry is named "Start page".

## Current action inventory

| Actions | Keyboard and semantic path |
|---|---|
| Home | House-icon Home button or Alt+Home |
| Solve, build the stage | Toolbar Solve button or F8; F7 builds the current stage (Geometry: preview the geometry, then Create independent case; Mesh: Generate mesh; Solve: the guarded solve; other stages announce "Nothing to build on this stage"). F7 has no button: it runs the current stage's own button path (Preview geometry and dimensions, Create independent case, Generate mesh, Solve). If the last preview of the chosen geometry failed, F7 does not preview it again; it says so with the creation blocker. While another operation holds the case it says "Unavailable: wait for the current operation to finish." A key press that repeats the same status announces it again. Setup pages only; listed in Help → Keyboard shortcuts; neither fires while a text field or value is being edited |
| New, New from template, Open document, example, Resume | File and Case menu items; start-page tiles; platform-owned native picker |
| Recent cases | File → Open Recent, including case path |
| Back to Home (New and Templates pages only) | Page-local link; focus lands on Home |
| Stage list | Named rows (Tab to a row, then Enter); Case → selected named stage |
| New case dialog: model, name, location | Dialog role, initial focus on Cancel, Tab cycles Model (optional) → Choose model… → Name → Location → Browse… → Cancel → Start new case (after the flow type radio buttons on a new case); named text fields; Choose model… and Browse… hold focus while their chooser runs |
| Material, temperature, ranks, layers | Named numeric fields, combo and checkbox; keyboard-expandable advanced sections |
| Preview, create, mesh, solve, inspect | Named task-pane buttons; existing readiness/worker guards. The toolbar's Solve, F8, and F7 on the Solve stage, run the same guarded solve only when every stage is ready (see Solve below); nothing starts a solver on its own |
| Tool check, load surface, help, diagnostics | Case and Help menus; Results task pane for read-only inspection |
| Visibility, Fit, six axis snaps | View → Camera and surface: Show surface checkbox, Fit view and View ±X/±Y/±Z buttons, on the view shown (the field view on Results); the focused view's Home key fits. The toolbar has no view buttons (#131) |
| Orbit, pan, zoom | View → Camera and surface: Orbit left/right/up/down, Zoom in/out, Pan left/right/up/down, on the view shown; focused Surface camera or Field section view: arrows orbit, Shift+arrows pan, plus/minus zoom, Home fits (each view's description says so). Pointer: drag the compass (top right on Geometry and Results) to orbit (Shift snaps to the nearest axis view; a click on a tip still looks along it, its chip still fits), right-drag orbits, middle-drag pans, the wheel zooms |
| Cancel operation | Named button in workspace and commands |
| New case dialog (replaces the setup) | Modal, initial Cancel focus, contained Tab, Escape cancels, focus returns to the persistent File menu trigger |
| Preferences | Edit → Preferences…; modal dialog, initial focus on Theme, contained Tab and Shift+Tab, named controls with published values, OK/Apply/Cancel, Escape cancels, focus returns to Edit |
| Menus | Each trigger is a named button; choosing an item or Escape returns focus to that menu's trigger; items publish their shortcut separately from their name |
| Status, Study folder, errors, dimensions, diagnostics | Text nodes ("Study folder: …" once, in the status area), polite live status and camera description; no accuracy inference |
| Close and picker | Platform keyboard controls; existing cleanup lifecycle |

Additional integrated actions require the same native verification gate:

| Actions | Keyboard and semantic path |
|---|---|
| New/Open document, Save, Save As, Recover | File menu items; platform-owned file picker. The document status row above the page only reports progress, saved state and errors |
| Unsaved changes | Save/Discard/Cancel modal; safe initial Cancel, contained traversal and focus restoration |
| Recovery snapshots | Named snapshot and Cancel recovery buttons. Automatic snapshots write in the background: no control is disabled and focus stays; an operation, Save, Save As, Open Recent or document action asked for meanwhile says "Waiting a moment for the recovery snapshot…" and runs when it is written |
| Flow type, fluid, operating temperature and unit (Physics) | "Flow type" (Internal flow / External flow, with its example as the line below), "Fluid" and "Temperature unit" combos publishing their values; "Operating temperature [°C]" (the unit in the name) publishing its value in that unit; the fluid as text lines; the source and licence behind the "Details" disclosure, which publishes its expanded state |
| Flow box (Geometry, External flow), velocity, pressure, cell size | "Set the flow box" checkbox, named numeric controls; Fit to geometry; explicit unsupported-geometry warning. Lengths (envelope, retained fluid point, background cell size) are named and typed in the model units ("Envelope minimum [mm] x: ", "Background cell size [mm]"; mm with no geometry) |
| Geometry tree (#107) | Stage list: each geometry piece is a row under Geometry named by its label ("Fluid region", then its boundary regions "inlet", "outlet", "wall" one level in; "Body" for external flow), with an eye that is pointer-only (the kit draws it as part of the row). Its description says Shown or Hidden, its kind, its material (fluid region and bodies) and "Shift+F10 for Show and Material". Tab to a row and Enter selects it ("wall selected. Shown. Boundary region…"). Keyboard route: the Geometry task pane shows the selected piece with a **Show <piece>** checkbox (the keyboard eye) and a **Material of <piece>** combo (value in the name; a solid body says "Solid materials come with the material library (#114)."); Shift+F10 or the Menu key on a row selects it and focuses Material (Show for a boundary region). Right-click a row: Hide/Show, then Material and the fluids (the current one labelled "Water (current)"). Hiding is a Geometry-stage view: a hidden piece leaves the Geometry stage's 3D view (faces or wireframe) and its picking; other stages still draw the model. Showing, hiding and assigning are announced in the status area ("wall hidden", "Fluid region material: Dry air. The Physics fluid is Dry air."); the Physics row's state updates with the fluid |
| Face selection and region assignment (Geometry, STEP model) | Face list check boxes named by short face name (details in the description), "Region for face N" combos and "Assign N faces selected to" combo; viewport toolbar buttons "Assign selection to <region>", Custom region name field, Assign custom; right-click menu on the view, also opened by Shift+F10 or the Menu key from Surface camera, with focus return to Surface camera; outcomes announced in the status area |
| Internal-flow cell size and wall layers (Mesh), region boundary types (Boundary conditions) | Named numeric fields (the cell size and the Physics inlet mixing length in the model units, "Internal-flow cell size [mm]"); per region named on the Geometry stage a "Boundary type for <region>" combo publishing its value and a named speed or pressure field. There is no second region table: regions are named on the Geometry stage only. Visible labels match the names |
| Scenario and simulation selection | Named history entries with selected state and source identity |
| Rename, variation, deletion | Named text fields; confirmation/cancellation; mutations disabled during owned operations |
| Geometry review, template export | Named review checkboxes and confirmation; File → Save setup as template… opens the native template destination picker |
| Retained/current result switching | Case → Simulation history → View retained results; Case → Use current case results. The Results task pane states "Results source: …" as polite status text, so a change of source is announced; an unavailable selection never falls back to another source |
| Discover saved times, choose time/field, load | Named buttons; Saved time and Field combos (value in the name); read-only saved data. Loading runs off the UI thread: named "Loading progress" bar (percentage value) and Cancel loading button; outcomes ("Loading …", then the selected slice's summary as the single result, "Loading cancelled", "Saved field unavailable — see error") in the polite status, which keeps its identity across document writes so it is not re-announced, and shows a new outcome only after the previous one has stood 0.3 s (Orca drops a second event from an app within 0.1 s), so a fast load's summary is still heard. The region is always present (empty when there is nothing to say); a repeated outcome, such as Default slice plane pressed twice, empties it for one step and is announced again; Load saved field gets keyboard focus back when loading ends |
| Slices | Stage list: each slice is a row under Results named by its name ("Slice 1"), with an eye that is pointer-only (the kit draws it as part of the row, not as its own Tab stop; the keyboard route to show or hide a slice is the Show Slice N checkbox in the task pane); its accessible description says Shown or Hidden and its summary, or "Doesn't cut the fluid at this offset" (also a warning mark and tooltip). Tab to a slice row and Enter selects it. Task pane: Selected slice combo (value in the name), Show Slice N checkbox (the keyboard show/hide), Slice normal combo (X/Y/Z), label-associated Slice offset slider named with the model unit ("Slice offset [mm]"; arrow keys step it), Default slice plane button, the miss notice as text, Remove Slice N button; the toolbar Slice says "64 slices at most; remove one first." when the list is full; then the shared Colour range combo (All visible slices, Selected slice), Show boundary surfaces checkbox and Colour boundary by field checkbox (off by default; enabled while boundaries are shown). Showing, hiding, selecting and removing are announced in the polite status; after Remove, focus goes to Selected slice, or to Colour range when no slice is left |
| Slice summary | Text in the task pane naming the selected slice, plane, field, time, min, max and area-weighted mean with units and the cells cut; announced in the polite status when the selected slice settles (after load, axis change, Default slice plane, slider release or key step), not on every drag step |
| Top toolbar (every setup stage) | One row over the viewport, the same on every stage: Solve (play icon and the label Solve; accessible name "Solve case", so the Stage list's Solve row stays the only stop named Solve), then on Results Slice ("section" icon). No view buttons (#131): orbit, zoom, pan, fit and Show surface are in View → Camera and surface and on the focused view's keys. Tab goes Solve case → (Slice on Results) → the next region. It wraps at narrow widths |
| Solve (toolbar, F8) | Button named "Solve case" with keyboard shortcut F8 (published on the node). Its description says what it does when ready, otherwise the readiness list. Readiness: each stage's own check, Geometry to Mesh, including a Mesh to generate again after a mesh-setting or geometry change; pressing Solve first writes pending setting edits to the case. Not ready: hovering shows the list as a tooltip; pressing it (or F8) starts nothing, announces "Solve needs: Physics: … Mesh: …" in the polite status, and opens the list "What Solve needs" with keyboard focus on its first item. Each item is a button named by its stage and need that goes to that stage; Escape closes the list and returns focus to Solve case. Ready: the same start as Solve → Start simulation, including the pre-solve write of the case files; Solve → Start simulation is enabled under the same needs, which it lists. While another operation holds the case, pressing Solve only announces "Solve is unavailable: wait for the current operation to finish." The open list keeps the needs it opened with until it closes. F7 and F8 are ignored while a text field or value is being edited. During an operation it shows a spinner, "Solving…" (with the solver time) and a named Cancel solve button (Cancel meshing, Cancel case creation) |
| Results view | The field view is a Tab stop: with focus, arrows orbit, Shift+arrows pan, plus/minus zoom and Home fits facing the section plane; View → Camera and surface acts on it too (alternatives to drag, wheel and middle-drag); the old text-button row and the toolbar's view icons are gone. The compass sits top right as on Geometry, with its fit chip named "Fit view (compass)": a click on a tip looks along it, the chip fits facing the section plane, a drag orbits (Shift snaps); the colour legend is top left, clear of it. Slice adds a slice (the default plane first, then an unused axis), selects it, focuses its Slice normal control (showing the task pane if it is hidden) and announces its summary; with no field loaded it says "Load a saved field first, then slice it." The section canvas is an image named "Field section view" whose description is every visible slice's summary, then its keys |

New actions must extend this inventory and tests. A listed semantic path is not a claim that native screen-reader verification passed.

## Toolbar rows folded into the menus

The document row and the history row that sat under the menu bar duplicated it; their commands are menu items now and the rows are gone (`document_and_history_toolbar_rows_are_gone`, `folded_commands_are_named_menu_items`, `folded_commands_dispatch_and_keep_their_enabled_rules`, `simulation_history_from_case_menu_returns_focus_to_case`).

| Former row control | Now |
|---|---|
| New document, Open document…, Save, Save As…, Recover… | File → New, Open…, Save, Save As…, Recover… (already there) |
| Save setup as template… | File → Save setup as template…, after Save As… |
| Simulation history | Case → Simulation history (checkbox) |
| Use current case results | Case → Use current case results, same enabled rule. On the Results page the pane's source status announces the change; elsewhere the status region says "Viewing current case results" |
| "Results source: current unsnapshotted case" | Polite status text at the top of the Results task pane ("Results source: …"), next to the controls it describes; the saved-field view keeps its source label |

Progress ("Processing document…" with its Cancel buttons), the Saved/Unsaved line and document or history errors stay in a status row. It is shown whenever a document is open (the Saved/Unsaved line), and otherwise only during document progress or after an error. The pinned SolidCraft app bar and Simulation tools ribbon that repeated menu commands are gone too; see [Stage layout](#stage-layout).

### Native record (folded rows)

Executable: debug `fluidcraft-gui` built from commit `f2758a9` (SHA256 `5292fed5f5cd27a4cdbb34c34fa9fef91d0ae71218bda641a14be1d07d730e0b`). Same environment and method as the menu bar record, with the home and config directories pointed at fresh temporary folders; runs were sequential. Scripted keyboard and reader-output evidence only.

| Row | 900×600 | 1280×800 |
|---|---|---|
| None of the removed row names (New document, Save As…, Recover…, Save setup as template…, Simulation history, Use current case results, the results-source text) is in the accessibility tree on the start page or a setup page with the menus closed | Pass | Pass |
| File → Save setup as template… is a named button in the menu; Escape returns to File | Pass | Pass |
| Case → Simulation history (check box): "checked" spoken, the history window appears, focus returns to Case; again: "not checked", window gone, focus on Case | Pass | Pass |
| Case → Use current case results: "Viewing current case results" spoken, focus returns to Case | Pass | Pass |
| Case → Results: "Results source: current unsnapshotted case" spoken; status node in the task pane | Pass | Pass |
| Menu journey (all five menus, Escape focus return, Back to Home, Alt+Home, About, F1, View toggles, Ctrl+Q) | Pass | Pass |
| Start-page traversal forward and reverse | Pass: 17 named stops each way (the 8 row buttons are gone), none silent or off-screen; one stop named Home | Pass: same |
| Setup stages 0–6 forward and reverse | Pass: every stop named and on-screen | Pass: same |

Only offscreen tests cover the folded File and Case items while the case is locked (`locked_case_disables_folded_menu_items`); the native runs did not lock the case. The setup journey's case-path step did not take the typed path in this environment, so its saved-field steps found no saved times and the rotation buttons were not reached. The previous executable (`f7fd81b`) fails the same step in the same harness, so this is not caused by this change; the saved-field rows were not re-verified natively here.

## Stage layout

A setup page is the stage list (left), the viewport (centre), the task pane (right) and the status area (below). The stage list and Case → stage are the only stage navigation; the task pane shows the current stage's controls under its heading.

The stages are in study order: Geometry, Physics, Boundary conditions, Mesh, Solve, Results. Each Stage list row keeps the stage's name as its accessible name and shows its state after it (Complete, Incomplete, Review, Rerun or Stale); the focused row publishes the state and its reason as its description ("Review: The flow type changed: check each boundary condition."). The task pane says the current stage's own Review, Rerun or Stale reason as polite status text, and names what earlier stages miss ("Geometry is incomplete: …"). An edit that cannot reach the case files is an alert. The New case dialog asks for the flow type first (two radio buttons, "Internal flow — through a part (pipe, duct, manifold)" and "External flow — around a part (car, wing, building)", the last one used selected; the Box baseline template says "Flow type: External flow (set by the template)." instead), then the model, the name and the location; Tab cycles in that order.

| Removed | Was | Now |
|---|---|---|
| Stage tabs (Geometry … Results) in the SolidCraft ribbon tab row | Duplicate stage navigation | Stage list; Case → stage |
| Previous / Next in the task pane | Duplicate stage navigation | Stage list; Case → stage |
| Workflow stage strip at the bottom | Duplicate stage navigation | Stage list |
| App bar: Start page, Case (jumped to Geometry, a second "Case"), Check OpenFOAM tools, Load generated surface, Workflow help, Diagnostics, Material setup | Repeated menu items | Home button; Case menu; Help → Status and workflow help; Case → Results / Materials |
| Simulation tools ribbon: Setup, Surface, Mesh, Run, Results, Fit view | Repeated stages and menu items | Stage list; Case → Load generated surface; View → Camera and surface → Fit view |
| Folder icons on stage-list rows | — | Rows show the stage name only |
| Import STEP… (start page tile and rail, New page tile, File → Import geometry…, Geometry stage), STEP geometry path, Advanced geometry path, Scale to metres, converter text | Start from STEP | A case starts from a template or as a new case |
| "OpenFOAM case directory (not a .flc document)" field and Browse… on every stage | Per-stage case directory | New case dialog asks once for the Study folder's name and location; status area shows the Study folder |

The kit's ribbon tab row has no option to hide its tabs, so the app no longer draws the tab row or the tools ribbon. The app bar is dropped for a separate reason: the kit's app bar requires Home, File, Help, Settings and Report buttons, and every one of them duplicates the Home button or a menu item. The pinned components are unchanged. The toolbar above the viewport holds no view buttons (#131): Fit view, Show surface and the orbit and zoom buttons were removed, and their actions are in View → Camera and surface and on the focused view's keys. The compass keeps its own fit chip, which the kit draws with its house icon; it is named "Fit view (compass)" so that only the menu-bar house is named Home and only the menu item is named Fit view. The compass is on every 3D view, the Results field view too, at the same place. Dragging the compass orbits the view; a drag on it never picks a face or opens a menu.

A case starts from a template (the first choice on the start page, the New page and File → New from template…) or as a new case (default setup). Both open the New case dialog (Dialog role, named "New case from template" or "New case"): Model (optional) (text field; a STEP or STL file), Choose model… (native file chooser), Name (text field, "Study 1" to start with), Location (text field), Browse… (native folder chooser), Cancel — keep current setup (initial focus) and Start new case (disabled until a location is given). Start creates the **Study folder** `<location>/<name>` and the first Scenario's **Case folder** `Design 1/Scenario 1/` inside it. A name that cannot be a folder name, a model that is missing or not a STEP or STL file, a Study folder that already has files ("A folder with this name already has files. Choose another name or location.") or a file of that name is said as polite status text and keeps Start disabled, so an existing case is never adopted. Nothing changes until Start; a dirty document then gets the Save/Discard/Cancel prompt first. Start loads the chosen start's setup: the Box baseline template's setup is the default setup, as is a new case's, so material, temperature, ranks, layers and domain edits are reset; a chosen model is then imported into Design 1 as Import geometry does, and without one the study opens empty. The choosers only fill the dialog: a result that arrives after the dialog closed is ignored by the folder chooser. Folder notices (chooser unavailable, a path that is not UTF-8, Open Recent on a missing folder) go to the polite status area once; the start page banner does not repeat them. The status area shows "Study folder: …" once on every setup page. A document saved with geometry keeps it, with its preview on the Geometry stage; the STEP converter stays in the library and CLI.

Regression tests: `stage_tabs_previous_next_and_app_bar_buttons_are_gone` (both sizes, every stage), `stage_list_rows_have_no_icons`, `stage_list_navigates_by_keyboard_and_pointer`, `case_menu_goes_to_stage_and_returns_focus_to_case`, `the_toolbar_has_no_view_buttons_and_tab_goes_from_solve_to_the_next_region`, `every_removed_view_action_is_in_the_view_menu_by_name`, `every_removed_view_action_has_a_key_on_the_focused_view`, `results_view_is_navigated_by_its_keys_and_the_view_menu_not_buttons`, `dragging_the_compass_orbits_without_picking_faces_or_opening_menus`, `a_click_on_the_compass_still_snaps_and_home_still_fits`, `dragging_elsewhere_in_the_view_is_unchanged`, `step_entry_points_are_gone`, `templates_are_the_primary_start`, `new_from_template_asks_for_the_study_once`, `new_case_asks_for_the_study_once`, `new_case_dialog_keyboard_route_creates_the_study_at_both_sizes` (900×600 and 1280×800, with and without a model), `new_case_model_must_be_a_step_or_stl_file`, `chosen_model_fills_the_dialog_until_start`, `picked_folder_fills_the_dialog_and_focus_returns_to_browse`, `cancelled_case_picker_returns_focus_to_browse`, `leftover_setup_text_is_gone`, `folder_chosen_after_the_dialog_is_cancelled_is_ignored`, `template_start_loads_the_template_setup`, `non_empty_folder_is_refused_with_an_announced_message`, `folder_notices_are_announced_once_in_the_status_area`, `invalid_document_scale_names_the_document`. `stage_buttons_keep_focus_at_first_and_last_stage` and `cancelled_step_picker_returns_focus_to_import` were removed with their controls, `results_has_the_named_compass_top_right_clear_of_the_legend`, `results_compass_tip_snaps_and_home_fits_the_field_view`, `results_compass_drag_orbits_and_a_drag_elsewhere_is_unchanged`.

STEP import never showed geometry in the viewport before this change; that was not investigated, since the entry point is gone. The Geometry stage now imports geometry into a case that already exists and shows it (see [Geometry import](#geometry-import)); the start pages still have no STEP or Import entry.

## Geometry import

The Geometry stage's task pane has, in Tab order: **Import geometry…** (button; opens the native file chooser for `.step`, `.stp` or `.stl`), the file name ("Geometry: fluid.stl"), **Model units** (combo; Millimetres (mm), the default for a first import, Centimetres (cm), Metres (m), Inches (in); value in the name as other combos), the dimensions in the model units only ("Dimensions: 10.00 × 10.00 × 30.00 mm"), the boundary regions ("Boundary regions: inlet, outlet, wall. …", or for an unnamed STL a sentence saying it has none) and **Preview geometry and dimensions**. For a STEP model the faces follow, one row each: a colour swatch, a **check box** named by the face's short name ("Face 9, planar, 78.0 mm²"; ticked means selected; its description and tooltip give the details "Face 9: planar, area 78.03 mm², centre (0.00, 0.00, 0.00) mm, normal (0.00, 0.00, -1.00)") and its **Region for face N** combo (value in the name, "Region for face 9: inlet", same description); then **Assign N faces selected to** (combo; choosing a name assigns every ticked face, focus stays on the combo; disabled with nothing selected); then **New region name** (label-associated field; Enter adds) and **Add region name**, after which focus returns to the field. Hovering or focusing a row highlights its face in the 3D view, and the ticks are the view's selection. Renaming, ticking and assigning announce the outcome in the status area ("Face 4 is now bend; boundary regions: …", "Face 2 selected; 2 faces selected", "3 faces assigned to inlet; boundary regions: …", or the reason a name is refused). The 3D view's accessible description gives the surface dimensions in the model units as well ("dimensions in mm: 10.000 × 10.000 × 30.000"), never in metres unless the model is in metres.

The 3D view draws a STEP model's faces shaded in their region's colour (inlet blue, outlet orange, wall grey, other names from a palette in the order they were added, which is saved with the setup, so an added name keeps its colour whether or not a face uses it), with a legend at the bottom left ("inlet · 1 face"); the guessed names show as these colours. The faces are drawn through a CPU depth buffer that keeps the nearest face per physical pixel (at most about 4 million pixels and the platform's texture side; a larger view is drawn at a lower resolution and scaled up), and the pointer picks the face stored under it, so the face drawn on top is the face picked. Hover highlights it, a click selects it, Shift or Ctrl+click adds or removes it, and a click on empty space clears the selection ("Face 1 selected (outlet)", "Face selection cleared"); clicks on the view compass never pick. A toolbar row over the viewport shows the count ("2 selected") and has a button per region name ("Assign selection to inlet", …; disabled with nothing selected), a **Custom region name** field (Enter assigns) and **Assign custom** (shown as "Assign"); it fits one row at 900×600 with the three standard names. Right-click on a face (selecting it first if it is not selected; not on the compass), or **Shift+F10** or the **Menu** key while Surface camera has focus, opens a menu with the same names, a custom name and **Clear selection**; a keyboard opening focuses its first item; after a choice, or Escape, focus returns to the Surface camera. The hint line at the bottom of the view wraps to its width. The toolbar buttons are Tab stops; the face list is the screen-reader route, since the drawn faces have no accessible nodes. The Surface camera's description starts with the legend and names the keyboard routes ("Faces coloured by boundary region: outlet (1 face), wall (7 faces), inlet (1 face). … By keyboard, tick faces in the face list on the task pane and assign them there, or with Shift+F10 here.").

With Internal flow (Physics → Flow type), the Boundary conditions stage lists the regions named on the Geometry stage, with types guessed from the names (inlet → Velocity inlet, outlet → Pressure outlet, others → No-slip wall). It says so above the rows ("Regions named on the Geometry stage: inlet, outlet, wall. Types are guessed from the names; check each one."); each type and value stays editable, and an edited row keeps its type when the same geometry is imported again. Without named regions it says to name them on the Geometry stage.

While an operation runs, each new tool it starts is announced in the status area ("Running blockMesh…", "Running foamRun on 4 ranks…"). Each announcement stays at least 1.5 s, so a reader speaks a short step such as "Loading the OpenFOAM environment…" before the next replaces it; steps that start meanwhile are announced together after it ("Running snappyHexMesh… then Running checkMesh…"), and steps still waiting when the operation ends are named in its outcome ("Operation completed — … (last step: blockMesh)"). The operation never waits for an announcement. Below that, the published status changes at most once every 0.15 s: Orca ignores an announcement less than 0.1 s after the previous one from the same application and keeps ignoring a burst, so the last status of a burst (such as "Geometry imported with 9 faces named …" right after "Capturing document…" and "Operation completed") went unspoken; a status replaced within the gap is skipped and the newest is published when it ends; a plain line below it gives the solver time and latest initial residuals, and the diagnostics area shows the last lines of tool output. After a solve the status says "Solve completed — choose Results in the stage list to inspect it". The Solve stage names the OpenFOAM it will use ("OpenFOAM: Using … (from Preferences)").

Regression tests (`gui-tests`): `geometry_stage_controls_are_named_and_keyboard_reachable_at_both_sizes` (names at 1280×800 and 900×600, Tab to Import geometry… and Model units, a keyboard choice of units previews again), `internal_flow_boundaries_say_where_the_regions_came_from`, `clicking_faces_selects_shift_or_ctrl_adds_and_empty_space_clears`, `the_toolbar_and_the_context_menu_assign_the_selection`, `the_face_list_and_the_view_share_one_selection` (both sizes for the first two), `the_menu_clears_the_selection_and_focus_returns_to_the_view`, `right_click_on_the_compass_opens_no_menu_and_keeps_the_selection`, `shift_f10_or_the_menu_key_opens_the_menu_from_the_focused_view`, `custom_regions_keep_the_colour_of_the_order_they_were_added`, `the_hint_fits_the_view_and_the_toolbar_is_one_row_at_900x600`, `a_face_list_highlight_ends_when_the_list_is_not_shown`, `the_drawing_is_cached_and_hover_picks_only_when_the_pointer_moves`, `faces_are_picked_at_two_pixels_per_point_and_a_dpi_change_redraws`, `a_large_viewport_is_drawn_capped_and_still_picks`, `hovering_the_compass_highlights_no_face`, `an_older_setup_seeds_the_added_names_so_colours_stay`, `solve_stage_names_the_openfoam_it_will_use`, `operations_use_the_preferred_openfoam_and_announce_each_step`, `dialog_starts_on_theme_contains_tab_and_escape_returns_to_edit` (OpenFOAM field in the Preferences Tab order), `step_entry_points_are_gone` (no STEP or Import name on the start pages; Import geometry… only on the Geometry stage).

### Native record (face picking)

Executable: release `fluidcraft-gui` built from commit `a885ef1` (SHA256 `1b22bf8f81338e8f5ab42bc9c1d69ce8b9f1ecb161fe7c82006514b90da5b05e`). Same environment and method as the stage layout record (isolated Xvfb with Openbox, private D-Bus session, AT-SPI2 2.62.1, Orca 51.1, fresh home and config folders), except that the pointer steps send synthetic XTest clicks through AT-SPI at coordinates found in a screenshot of the viewport (a pixel of the inlet's blue, a wall's grey), and Shift is held with a synthetic key press. Model: a 9-face bent pipe STEP model (not in the repository). Scripted evidence only, not acceptance by a screen-reader user.

| Row | 900×600 | 1280×800 |
|---|---|---|
| Import: "Geometry imported with 9 faces named outlet, wall, inlet"; 9 face rows with short names ("Face 1, planar, 78.0 mm²"), no centre or normal prose in any name; the details in the row's description; toolbar buttons and Custom region name in the tree | Pass | Pass |
| Guess in colour: orange outlet and grey wall seen from above, the blue inlet after orbiting below with the camera keys; legend swatches blue, orange, grey | Pass | Pass |
| Keyboard: Tab to a wall face's row, Space: "checked", "Face 2 selected; 1 face selected"; Assign 1 face selected to → outlet: "1 face assigned to outlet; boundary regions: …", focus back on the combo, Region for face 2: outlet | Pass | Pass |
| Pointer: click the inlet cap: "Face 9 selected (inlet)", its row ticked; Shift+click a wall: "2 faces selected", two rows ticked; right-click → wall: "2 faces assigned to wall; boundary regions: outlet, wall" spoken, focus on Surface camera, no blue left; click on empty space: "Face selection cleared", no row ticked | Pass | Pass |

That record predates the review changes; the rerun is below.

Rerun after review: release `fluidcraft-gui` built from the code of commit `f8d74f9` (SHA256 `f0200a77d4b22022d8ace0b6bceba68f120ac0052e907433df361fcb65560905`), same environment and method; 26 scripted checks per size, grouped below; all pass at 900×600 and 1280×800.

| Group (checks) | 900×600 | 1280×800 |
|---|---|---|
| Import (1); face list names, no prose, description, toolbar names (4); guess in colour from above and below, legend swatches (3) | Pass | Pass |
| Keyboard list route: row ticked, selection announced, assignment announced, focus on the combo, face combo follows (5) | Pass | Pass |
| Pointer: click selects the inlet, its row ticked, Shift+click adds, menu offers the regions, menu assigns both, focus on the view, both now wall, no blue left, empty space clears (9) | Pass | Pass |
| Shift+F10 on the focused view: focus on the menu's first region, menu shown; Escape: focus on the view, menu gone (4) | Pass | Pass |

The toolbar fits one row and the hint wraps onto two lines at 900×600.

### Native record (stage layout)

Executable: debug `fluidcraft-gui` built from commit `cc97aed` (SHA256 `cdfd2e496fbf1c631ff2c2ecc741be4b0831c88012de8786b1854cc72ffc94da`). Same environment and method as the menu bar record (isolated Xvfb X11 display with Openbox, private D-Bus session, AT-SPI2 2.62.1, Orca 51.1 with fresh default settings, keys synthesized through AT-SPI, speech read from Orca's debug output, no pointer input), with the home and config directories pointed at fresh temporary folders; runs were sequential. Scripted keyboard and reader-output evidence only, not audible listening or acceptance by a screen-reader user.

| Row | 900×600 | 1280×800 |
|---|---|---|
| Start page forward and reverse traversal; no STEP or Import name in the tree; "New from template" is reached before "New case" | Pass: 15 named stops each way, none silent or off-screen | Pass: same |
| Setup stages 0–6, each reached by Tab to its stage-list row and Enter (Results speaks its source status); forward and reverse traversal | Pass: 16–26 named stops per stage, none silent or off-screen | Pass: same |
| On every stage: none of the removed names (Previous, Next, Start page, Check OpenFOAM tools, Workflow help, Diagnostics, Material setup, Simulation tools, Setup, Surface, Run, Browse…, the case directory field, Import STEP…, Import geometry…, Advanced geometry path, Scale to metres) in the tree; exactly one node named Case; one "Case directory: …" text | Pass | Pass |
| Viewport toolbar: "Fit view" button, "Show surface" toggle button spoken "pressed"; compass chip "Fit view (compass)" | Pass | Pass |
| Case → Boundaries: the Boundaries pane shows, focus returns to Case | Pass | Pass |
| New from template → Box baseline: dialog "New case from template", focus on Cancel, Start new case disabled; Tab cycles Case directory → Browse… → Cancel, Shift+Tab reverses; typed directory → Start new case → status area shows "Case directory: <typed path>"; Create independent case creates the case in that directory ("Operation completed") | Pass | Pass |
| Ctrl+N → Discard → New case: dialog "New case", focus on Cancel; Escape → focus on File | Pass | Pass |

Review follow-up rerun of the new-case journey on debug `0660e41` (SHA256 `a80cda6bacacbba3fccfd48f9a2b00245ecbc4a3f50d2d5d1f93c8c938878a90`), same environment, at both sizes: Pass. Typing a folder that has files shows and speaks "This folder is not empty. Choose an empty or new folder." with Start new case disabled; the rest of the journey passed as above.

The harness cannot read an egui text field's contents through AT-SPI, so the typed directory was confirmed from the status-area text and the created case directory, not from the field. After Start new case focus lands on File, as after the former confirmation. The native runs did not exercise Browse… (the native folder chooser) or the dialog during a lock; offscreen tests cover both.

These native runs predate the Design study document (#144), when the dialog asked for a case directory and the status area showed "Case directory: …". The dialog now asks for Model (optional), Name and Location, and the status area shows "Study folder: …"; that route is covered by offscreen tests at 900×600 and 1280×800 (`new_case_dialog_keyboard_route_creates_the_study_at_both_sizes`, `confirmation_starts_on_safe_action_and_tab_stays_in_dialog`). The native AT-SPI journey has not been rerun on it.

## Examples

The start page's rail has **Examples**, and each example is a card there and on the start page (title, then "description — size — Downloaded / Not downloaded / Downloading N %"). Enter on a card opens its dialog (role dialog, named "Example: <title>"), which owns Tab and Escape: in Tab order **Download (size)** or **Open example** (focused when the dialog opens), **Remove download** (when downloaded) and **Close**. While a download runs, the progress bar is named "Download progress" (value "4.9 MB of 16.3 MB") and **Cancel download** takes focus. The dialog's polite status announces the start, each further 10 % ("Downloading Pipe flow: 30 % of 16.3 MB"), completion ("Downloaded Pipe flow (16.3 MB); checksum verified. Open is ready"; focus moves to Open example), cancellation, removal and every failure (including the private-repository message and a checksum mismatch); focus returns to Download after a failure, cancellation or removal. With the dialog closed, outcomes are announced in the page status. Close or Escape returns focus to the card. Open example goes to Results: the geometry preview is announced ("Geometry imported with …"), then the summary of Slice 1 as after Load saved field. Every stage in the Stage list reads Complete. On the Mesh stage the existing mesh ("Existing mesh: 250346 cells, …") and on the Solve stage the solved state ("Solved: saved results at time …") are polite status text.

Regression tests (`gui-tests`, `src/bin/gui/examples_tests.rs`): cards at 1280×800 and 900×600, the keyboard journey (download, completion, Escape focus return, Open with the field and section loaded and the summary announced, Remove), a private-repository 404, a checksum mismatch, and progress named and spoken with Cancel.

## Preferences

Edit → Preferences… opens a modal dialog (Dialog role, named "Preferences"). App-wide settings only; nothing is written into a case document. They are stored in `fluidcraft/preferences.json` under `$XDG_CONFIG_HOME` (else `~/.config`), written atomically.

| Section | Control (accessible name) | Effect |
|---|---|---|
| Appearance | Theme: System, Light or Dark (combo; value in the name, as other combos) | Immediate. System follows the desktop when the platform reports a theme, otherwise keeps the current one |
| Appearance | UI scale (0.75–2.00) | Immediate egui zoom factor; View → Zoom changes it for the session only |
| Accessibility | Reduce motion (no animations or smooth scrolling) | Immediate: animation time and scroll animation set to zero |
| Graphics | Vertical sync (applies on restart); Anti-aliasing (applies on restart): Off or 4× multisampling | Read when the window opens (wgpu present mode, MSAA samples) |
| Hardware | Default solver ranks for new cases (1–256) | Rank count a new case starts with; each case keeps its own value. Solving runs under MPI; meshing is serial |
| OpenFOAM | OpenFOAM environment file (etc/bashrc) (text field), then a line naming the OpenFOAM that will be used | Meshing, solving and Check OpenFOAM tools source this file first ([OpenFOAM environment](openfoam-toolchain.md#openfoam-environment)). Empty uses an already-loaded OpenFOAM or a common install location. A missing file is named in the line and fails the operation with "(Preferences → OpenFOAM)" |
| Files | Default case folder | Where the case and document pickers start when no case is set; both start at the current case otherwise |
| Files | Recovery snapshot interval (10–3600 s, default 30) | Automatic recovery snapshot timer |
| Files | Number of recent files (1–50, default 12) | Length of the persisted Open Recent list |

Focus starts on Theme; Tab and Shift+Tab wrap inside the dialog; a combo popup's Escape closes only the popup. OK applies, saves and closes; Apply applies and saves and keeps the dialog open; Cancel or Escape discards unapplied changes. Closing returns focus to Edit. Saving announces "Preferences saved" (with "graphics changes apply on restart" when relevant) in the status region; a failed save is announced too. A missing file gives the defaults. A corrupt file (invalid JSON or invalid UTF-8) gives the defaults, is announced at start-up and is renamed to `preferences.json.corrupt.<n>`, using the first unused number so earlier ones are kept. A file that exists but cannot be read (permissions, I/O error) gives the defaults, is announced, and nothing is saved for the rest of the session, so it is never overwritten unseen. Without a config folder (no absolute `XDG_CONFIG_HOME` or `HOME`) preferences are kept for the session and saving says so. Out-of-range values are clamped and duplicate recent entries dropped. Two Fluidcraft windows share the file; the last one to save wins. Open Recent lists a folder that no longer exists as disabled, with "(missing)" in its name. Global shortcuts are ignored while the dialog is open.

Left out because nothing would take effect yet: font size separate from UI scale, renderer choice (only wgpu is compiled in), frame cap and viewport/field-display quality, GPU selection, mesher threads (meshing runs serially), memory limit, and the Versions section (#71). The top bar had no Accessibility menu to move; View → Dark theme stays because it is the existing quick toggle.

## Verification

CI does not run the GUI tests; run `cargo test --locked --features gui-tests --bin fluidcraft-gui` locally for offscreen keyboard, semantic-tree, modal and existing workspace regressions. This does not test the OS accessibility bus or spoken screen-reader output.

Before readiness, a native tester must traverse every inventory row at 900×600 and 1280×800 using keyboard only, including reverse traversal, disabled controls, editing without camera motion, safe Escape, cancellation and close cleanup. With a supported screen reader enabled, verify names, values, selected/disabled state, modal boundaries and status announcements. Record OS, reader/version and exact executable revision. Keep the PR draft when this gate is unavailable; offscreen tests alone do not verify full native accessibility.

## Native verification record

The record below was made on the earlier layout (Workspace commands, global Back). The menu-bar layout's native run is recorded in [Menu bar native record](#menu-bar-native-record).

Executable: debug `fluidcraft-gui` built from commit `c79b154` (SHA256 `a9205b691208ca709b82b2180cb77920e52deb844e62ef5652069d36d2a88d70`). Environment: Arch Linux (kernel 7.3), isolated Xvfb X11 display at 900×600 and 1280×800 with Openbox, private D-Bus session, AT-SPI2 2.62.1 registry and Orca 51.1 with fresh default settings. Keys were synthesized through AT-SPI (XTest); the focused accessible, its states and extents, and Orca's speech output were recorded after each key. Pointer input was not used. A real saved OpenFOAM case (21 saved times, static ASCII mesh) was copied into each run's working directory; no solver or mesher ran.

This is scripted keyboard and reader-output evidence, not audible listening or acceptance by a screen-reader user. Speech was read from Orca's debug output.

| Inventory row | 900×600 | 1280×800 | Evidence |
|---|---|---|---|
| Launch → Home commands, document bar, start cards (forward and reverse Tab) | Pass: 20 stops each way, all named, none off-screen | Pass: same | Final executable |
| Workspace commands menu: open, choose stage or Load generated surface, Escape | Pass: focus returns to the trigger | Pass | Final executable |
| Setup stages 0–6, forward and reverse traversal (Previous/Next, case field, Browse/Import, scale, advanced sections, materials, domain, ranks, dictionary sections, Start simulation) | Pass: 58–64 stops per stage, none silent, none off-screen | Pass: same | Final executable |
| Case path typing and numeric fields (arrows step the focused spin button; camera keys not taken) | Pass | Pass | Final executable; camera motion itself is not observable through the reader (offscreen regression covers it) |
| Surface camera: focus, arrows, Shift+arrows, plus/minus, Home | Keys delivered to the focused camera; description spoken on focus | Same | Final executable; motion not verified natively |
| New document → edit → automatic recovery snapshot → hard kill → relaunch → Recover… → restore | Pass: list starts on Cancel recovery; restore announced "Opened inert native document; no tools executed"; restored case is the document's materialized copy | Pass | Final executable |
| Recover… → Escape | Pass: list closes, focus on Workspace commands | Pass | Final executable |
| Results: Discover saved times, Saved time combo, Load saved field, rotation | Pass on the earlier fixed build (`155dd7d`): outcomes and selection spoken ("Found 21 saved times; selected 0.34", "Saved time: 0.34", "Loaded p at time 0.34") | Pass on `155dd7d` | Final-executable runs were blocked by recovery write locks (see residuals) |
| Unavailable sources: missing field, missing case discovery, surface for a missing case | Pass: "Saved field unavailable — see error", "Saved times unavailable — see error" spoken; missing-case surface read announced "Reading generated surface…" but no failure announcement was captured before the run ended | Same | Final executable |
| Alt+Home | Pass: focus lands on Workspace commands | Pass | Final executable |
| Escape outside dialogs | egui clears focus; the next Tab starts at the top of the window | Same | Expected egui behaviour, recorded as residual |

### Defects found in the native run and fixed

This table lists only defects observed in the native run. Earlier fixes, each covered by an offscreen regression, are listed after it.

| Defect (native observation) | Fix | Regression test |
|---|---|---|
| Eight silent Tab stops per stage: SolidCraft browser rows and the ribbon group label published no name | Host names the focused unnamed node from the row or group it drew | `every_stage_tab_stop_publishes_a_name` |
| Choosing a Workspace commands item, or Escape, left focus on nothing | Focus returns to the trigger unless the action focused something else | `menu_choice_and_escape_return_focus_to_its_trigger` (now per menu-bar menu) |
| Run-stage dictionary sections took focus below the visible task pane | Newly focused task-pane controls scroll into view without animation | `tab_scrolls_task_pane_controls_into_view` |
| Combo boxes announced the label but not the selection | Selection included in the accessible name | `keyboard_combo_publishes_value_closes_on_choice_and_keeps_focus` |
| Recover… opened a list with no focus; no feedback when empty; Escape did nothing | Starts on Cancel recovery; Escape cancels and returns focus; empty list announced | `recovery_list_starts_on_cancel_and_escape_returns_to_commands` |
| An automatic recovery write disabled the focused control; the next Tab restarted at the top of the window | Focus is held on the disabled control during the lock; Tab continues from it | `background_write_keeps_focus_on_disabled_control_and_tab_moves_on` |
| A recovery write discarded the loaded saved field and its focused rotation button | Document writes keep the in-memory field; case-changing operations still discard it | `document_write_keeps_loaded_field_and_its_rotation_focus` |
| Alt+Home / Alt+Left left focus on nothing | Focus lands on Workspace commands unless a confirmation takes it | `home_shortcut_lands_on_file_menu` (Alt+Left removed) |
| Discover/Load saved field outcomes were silent | Polite status announcement of each outcome | `discover_and_load_announce_outcome_in_status` |

Earlier fixes in this change (offscreen regressions only):

- Previous/Next kept focus on the opposite button at the first and last stage (`stage_buttons_keep_focus_at_first_and_last_stage`; removed with Previous/Next in the stage layout change — stages now change from the stage list, see `stage_list_navigates_by_keyboard_and_pointer`).
- Collapsing sections publish their open state (`collapsing_sections_publish_open_state`).
- Keyboard-activated Cancel operation hands focus to Workspace commands when the job ends (`keyboard_cancel_hands_focus_to_commands_when_operation_ends`).
- A cancelled STEP picker returned focus to Import (`cancelled_step_picker_returns_focus_to_import`; removed with the STEP start — replaced by `cancelled_case_picker_returns_focus_to_browse`).
- File → Save from the keyboard returns focus to File after its writer finishes (`keyboard_file_save_returns_focus_to_file_after_writer_finishes`).
- Retained/current result switching and generated-surface failures update the live status (`failed_generated_surface_read_replaces_reading_status` and the retained-selection tests).
- Escape or a pointer press during a worker lock ends the focus hold (`escape_or_pointer_press_releases_the_focus_hold`). Opening a document still drops a loaded saved field (`document_write_keeps_loaded_field_and_its_rotation_focus`).

### Known residuals

- Automatic recovery snapshots lock setup and Results controls while they write. (Fixed in #93: they now write in the background and disable nothing; this record predates that.) With the 15 MB fixture case and a debug build, writes repeated during the scripted runs; the final-executable runs then found Discover saved times and Load saved field disabled, and Next unreachable for a stretch. Linking those gaps to the write lock is inferred from snapshot timestamps; the write duration was not measured. Focus now stays on the locked control, and Tab skips the disabled ones.
- Orca still says "frame" briefly while a menu closes or a page changes, before focus lands on its target.
- Escape outside a dialog clears focus (egui behaviour), so the next Tab starts at the top of the window.
- Focus left the rotation buttons after "Rotate field up" in two native runs on `155dd7d`. The likely cause, a recovery write discarding the loaded field, was fixed in the final executable; that path was not exercised there because of the write locks.
- Not exercised natively: OpenFOAM job cancellation, close cleanup, and document/template file pickers (covered by offscreen regressions and earlier picker runs only). No audible listening or real screen-reader user took part.

## Menu bar native record

Executable: debug `fluidcraft-gui` built from commit `45e7d14` (SHA256 `085a7494ea9b885f5ac8861353e5b669e3ebdceef323648c153c5335316e0bab`). Same environment and method as above: isolated Xvfb X11 display at 900×600 and 1280×800 with Openbox, private D-Bus session, AT-SPI2 2.62.1, Orca 51.1 with fresh default settings, keys synthesized through AT-SPI, speech read from Orca's debug output, no pointer input. Runs were sequential. Scripted keyboard and reader-output evidence only, not audible listening or acceptance by a screen-reader user.

| Row | 900×600 | 1280×800 |
|---|---|---|
| Launch: first stops Home, File, Edit, View, Case, Help, then the document bar; full forward and reverse Tab traversal of the start page | Pass: 25 named stops each way, none silent or off-screen | Pass: same |
| Each menu (File, Edit, View, Case, Help): Enter opens, items named (checkbox items speak checked state, stage items speak toggle state), Escape returns focus to that menu's trigger | Pass for all five | Pass for all five |
| File → New, then the New page's Back to Home link (role link) → focus on Home; Ctrl+N; File → Templates shows Back to Home; Home page and setup pages have none | Pass | Pass |
| Alt+Home → focus on File; Alt+Left does nothing | Pass | Pass |
| Case → Materials stage (now Physics) → focus returns to Case; app-bar gear named "Material setup", no control named "settings" | Pass | Pass |
| Home icon from a setup page → Home page, focus stays on Home | Pass | Pass |
| Help → About Fluidcraft: dialog role, focus on Close, version text and OpenFOAM result ("not detected" on this host) read; Escape → focus on Help | Pass | Pass |
| F1 → Keyboard shortcuts: dialog, focus on Close, Tab stays on Close, Enter closes → focus on Help | Pass | Pass |
| View → Task pane and Stage list off/on: checkbox state spoken, focus returns to View | Pass | Pass |
| Ctrl+Q with an unchanged document closes the app | Pass | Pass |
| Setup stages 0–6 forward and reverse (setup journey via the Case menu) | Pass: every stop named and on-screen; laps that met a recovery-write lock ran a second lap (up to 150 stops) | Pass: same |
| Case → Load generated surface, Case → stage, Results discover/load/rotate, unavailable sources, Alt+Home | Pass: outcomes spoken; focus returns to Case or lands on File | Pass |
| New document → recovery snapshot → hard kill → relaunch → File/Recover… → restore; Recover… → Escape | Pass: same as 1280×800 | Pass: list starts on Cancel recovery; restore announced "Opened inert native document; no tools executed"; Escape returns to File |

Review follow-up rerun on debug `b2d5d06` (SHA256 `db6b2f8ce9c96e3ba0581a13c0e7ed0a3da26ee7424b113adeef95abfde011c1`), same environment: the menu journey and start-page traversal passed again at both sizes (25 named stops each way, none silent or off-screen; the only stop named "Home" is the menu-bar icon, and the rail entry reads "Start page"). The setup and recovery journeys were not rerun for this change.

### Defects found in this run and fixed

| Defect (native observation) | Fix | Regression test |
|---|---|---|
| Menu triggers were read as plain buttons | Triggers and submenus publish has-popup=menu and expanded state | `file_menu_opens_by_tab_and_enter_without_pointer` |
| In the Keyboard shortcuts dialog, Tab wrapped to the menu bar, so Enter then left focus on Home | The dialog owns Tab; closing returns focus to Help | `dialog_keeps_tab_inside_and_close_returns_focus_to_help` |

### Known residuals (menu bar)

- Orca says nothing when a menu opens; the first item is spoken on the next Tab. AT-SPI does not report the trigger's expanded state, although the node publishes it.
- Tab past the last item of an open menu moves on to the controls after the menu bar while the menu stays open; Escape still returns to the trigger. egui menus have no arrow-key navigation.
- Disabled menu items cannot be focused, so the Edit menu offers only Preferences… until a text field has had focus or a setup command can be undone or redone. Menu items are disabled during worker and recovery-write locks; in one 900×600 run, Tab from an open Case menu therefore reached the same-named app-bar button, which a recovery write does not disable.
- Links open through `xdg-open`; system clipboard and browser integration through eframe's `clipboard` and `links` features are not enabled (they add dependencies that need a licence review).

## Preferences native record

Executable: debug `fluidcraft-gui` built from commit `f7fd81b` (SHA256 `ca915234b246eb8ec6ee03f5195bc587b88cb1e1116c74828f9e3bb4973956a0`). Same environment and method as the menu bar record (isolated Xvfb X11 display with Openbox, private D-Bus session, AT-SPI2 2.62.1, Orca 51.1 with fresh default settings, keys synthesized through AT-SPI, speech read from Orca's debug output, no pointer input, sequential runs), with the home and config directories pointed at fresh temporary folders. Scripted keyboard and reader-output evidence only, not audible listening or acceptance by a screen-reader user.

| Row | 900×600 | 1280×800 |
|---|---|---|
| Edit → Preferences… by Tab and Enter: Dialog node named "Preferences", focus on "Theme: System" (combo box) | Pass | Pass |
| Tab through the dialog: 12 named stops (combo boxes with their value, spin buttons with numeric values, check boxes with checked state, entry, OK, Apply, Cancel), all on-screen; Tab from Cancel wraps to Theme; Shift+Tab from Theme wraps to Cancel; focus never leaves the dialog | Pass | Pass |
| Escape closes the dialog; focus on Edit | Pass | Pass |
| Theme combo: Enter opens, Escape closes only the popup, focus stays on Theme; Down and Enter choose "Light" and the name becomes "Theme: Light" | Pass | Pass |
| Change Reduce motion, then Cancel: focus on Edit, no preferences file written | Pass | Pass |
| Change Theme and Reduce motion, then OK: focus on Edit, "Preferences saved" spoken, file holds the new values | Pass | Pass |
| Quit and relaunch: Preferences reopen with "Theme: Light" and Reduce motion checked | Pass | Pass |
| Menu journey (all five menus, Escape focus return, Back to Home, Alt+Home, About, F1, View toggles, Ctrl+Q); Preferences… is now a focusable Edit item | Pass | Pass |
| Start-page traversal forward and reverse | Pass: 25 named stops each way, none silent or off-screen; one stop named Home | Pass: same |

### Known residuals (Preferences)

- Up and Down did not change a focused spin button natively (the value stayed at 12); values can be typed after Enter. The offscreen tests set values directly.
- On opening, Orca reads the dialog's static text along with the dialog name before the focused Theme combo box.
- System theme follows the desktop only where the platform reports a theme; on the X11 test display it reports none, so the current theme is kept.

