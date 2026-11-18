# Native keyboard and accessibility coverage

The native build enables the eframe AccessKit bridge. Pinned SolidCraft components remain in place. Workspace commands supplies named standard egui alternatives, not a reduced-capability mode. Tab/Shift+Tab traverses controls; Enter/Space activates buttons. Alt+Left goes Back; Alt+Home returns Home while preserving setup and readiness locks.

## Current action inventory

| Actions | Keyboard and semantic path |
|---|---|
| Home, New, Open document, Import, Templates, example, Resume | Workspace commands named buttons; platform-owned native picker |
| Recent cases | Workspace commands → Open recent, including case path |
| Back | Back button or Alt+Left |
| Ribbon, Browser, bottom workflow stages | Workspace commands → selected named stage; task-pane Previous/Next |
| Destination, advanced geometry path | Label-associated text fields and Browse/Import buttons |
| Scale, material, temperature, ranks, layers | Named numeric fields, combo and checkbox; keyboard-expandable advanced sections |
| Preview, create, mesh, solve, inspect | Named task-pane buttons; existing readiness/worker guards, no shortcut auto-runs a solver |
| Tool check, load surface, help, diagnostics | Workspace commands; Results task pane for read-only inspection |
| Visibility, Fit, six axis snaps | Workspace commands → Camera and surface |
| Orbit, pan, zoom | Named camera buttons; focused Surface camera: arrows orbit, Shift+arrows pan, plus/minus zoom, Home fits |
| Cancel operation | Named button in workspace and commands |
| Replace-setup confirmation | Modal, initial Cancel focus, contained Tab, Escape cancels, focus returns to persistent Workspace commands trigger |
| Status, errors, dimensions, diagnostics | Text nodes, polite live status and camera description; no accuracy inference |
| Close and picker | Platform keyboard controls; existing cleanup lifecycle |

Additional integrated actions require the same native verification gate:

| Actions | Keyboard and semantic path |
|---|---|
| New/Open document, Save, Save As, Recover | Named document-bar buttons; platform-owned file picker |
| Unsaved changes | Save/Discard/Cancel modal; safe initial Cancel, contained traversal and focus restoration |
| Recovery snapshots | Named snapshot and Cancel recovery buttons |
| Domain kind, bounds, velocity, pressure, cell size | Selected domain kind, named numeric controls; Fit to geometry; explicit unsupported-geometry warning |
| Scenario and simulation selection | Named history entries with selected state and source identity |
| Rename, variation, deletion | Named text fields; confirmation/cancellation; mutations disabled during owned operations |
| Geometry review, template export | Named review checkboxes and confirmation; native template destination picker |
| Retained/current result switching | Named result-source actions; unavailable selection never falls back to another source |
| Discover saved times, choose time/field, load | Named buttons, selected Saved time and label-associated Field name; read-only saved data |
| Saved-field rotation | Rotate field left/right/up/down buttons, alternative to dragging |

New actions must extend this inventory and tests. A listed semantic path is not a claim that native screen-reader verification passed.

## Verification

Run `cargo test --locked --features gui-tests --bin fluidcraft-gui` for offscreen keyboard, semantic-tree, modal and existing workspace regressions. This does not test the OS accessibility bus or spoken screen-reader output.

Before readiness, a native tester must traverse every inventory row at 900×600 and 1280×800 using keyboard only, including reverse traversal, disabled controls, editing without camera motion, safe Escape, cancellation and close cleanup. With a supported screen reader enabled, verify names, values, selected/disabled state, modal boundaries and status announcements. Record OS, reader/version and exact executable revision. Keep the PR draft when this gate is unavailable; offscreen tests alone do not verify full native accessibility.

## Native verification record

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
| Choosing a Workspace commands item, or Escape, left focus on nothing | Focus returns to the trigger unless the action focused something else | `workspace_command_choice_and_escape_return_focus_to_trigger` |
| Run-stage dictionary sections took focus below the visible task pane | Newly focused task-pane controls scroll into view without animation | `tab_scrolls_task_pane_controls_into_view` |
| Combo boxes announced the label but not the selection | Selection included in the accessible name | `keyboard_combo_publishes_value_closes_on_choice_and_keeps_focus` |
| Recover… opened a list with no focus; no feedback when empty; Escape did nothing | Starts on Cancel recovery; Escape cancels and returns focus; empty list announced | `recovery_list_starts_on_cancel_and_escape_returns_to_commands` |
| An automatic recovery write disabled the focused control; the next Tab restarted at the top of the window | Focus is held on the disabled control during the lock; Tab continues from it | `background_write_keeps_focus_on_disabled_control_and_tab_moves_on` |
| A recovery write discarded the loaded saved field and its focused rotation button | Document writes keep the in-memory field; case-changing operations still discard it | `document_write_keeps_loaded_field_and_its_rotation_focus` |
| Alt+Home / Alt+Left left focus on nothing | Focus lands on Workspace commands unless a confirmation takes it | `navigation_shortcuts_land_on_workspace_commands` |
| Discover/Load saved field outcomes were silent | Polite status announcement of each outcome | `discover_and_load_announce_outcome_in_status` |

Earlier fixes in this change (offscreen regressions only):

- Previous/Next keep focus on the opposite button at the first and last stage (`stage_buttons_keep_focus_at_first_and_last_stage`).
- Collapsing sections publish their open state (`collapsing_sections_publish_open_state`).
- Keyboard-activated Cancel operation hands focus to Workspace commands when the job ends (`keyboard_cancel_hands_focus_to_commands_when_operation_ends`).
- A cancelled STEP picker returns focus to Import (`cancelled_step_picker_returns_focus_to_import`).
- Save keeps focus after its writer finishes (`keyboard_save_keeps_focus_on_save_after_writer_finishes`).
- Retained/current result switching and generated-surface failures update the live status (`failed_generated_surface_read_replaces_reading_status` and the retained-selection tests).
- Escape or a pointer press during a worker lock ends the focus hold (`escape_or_pointer_press_releases_the_focus_hold`). Opening a document still drops a loaded saved field (`document_write_keeps_loaded_field_and_its_rotation_focus`).

### Known residuals

- Automatic recovery snapshots lock setup and Results controls while they write. With the 15 MB fixture case and a debug build, writes repeated during the scripted runs; the final-executable runs then found Discover saved times and Load saved field disabled, and Next unreachable for a stretch. Linking those gaps to the write lock is inferred from snapshot timestamps; the write duration was not measured. Focus now stays on the locked control, and Tab skips the disabled ones.
- Orca still says "frame" briefly while a menu closes or a page changes, before focus lands on its target.
- Escape outside a dialog clears focus (egui behaviour), so the next Tab starts at the top of the window.
- Focus left the rotation buttons after "Rotate field up" in two native runs on `155dd7d`. The likely cause, a recovery write discarding the loaded field, was fixed in the final executable; that path was not exercised there because of the write locks.
- Not exercised natively: OpenFOAM job cancellation, close cleanup, and document/template file pickers (covered by offscreen regressions and earlier picker runs only). No audible listening or real screen-reader user took part.

