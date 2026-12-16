# Old-document fixtures

Small files saved by earlier releases in every format the app has written, so a
change that stops an older file opening, or loses one of its settings, fails a test.
The tests are in `src/bin/gui/document_fixtures_tests.rs` (`cargo test --features
gui-tests`): each study opens without error with every setting it was saved with,
saves unchanged (the setup is kept as saved, so the release that wrote it reads it
as before), and saves changed (solve ranks, the body's fluid and the Environment
temperature, each by its command) with the keys every earlier reader reads holding the
new values (`scale`, and `fluid` and `temperature` from before #149). Preferences read without a notice and keep
version 2's `unit_system`; My Materials reads, saves and reads again.

| Folder | Saved by | Format |
|---|---|---|
| `before-148-units` | a500bed^ (`0a60f04`) | no Unit system or field units; kinematic pressures; `fluid` and `temperature`; preferences version 2 |
| `before-149-materials` | 0070ac2^ (`75ab006`) | Unit system and field units; still no materials; preferences version 3 |
| `before-181-pressure-pa` | d450315^ (`438e72f`) | materials (assignments, Local copies, Environment); pressures still kinematic |
| `before-182-initial-conditions` | cfd6427^ (`d450315`) | pressures in Pa, the outlet pressure's unit |
| `before-189-material-sources` | 6365cfb^ (`cfd6427`) | initial conditions; Local copies without value sources |
| `before-150-boundary-conditions` | 63612f8^ (`b463bb3`) | the three boundary types (velocity inlet, pressure outlet, wall) |
| `before-123-templates` | `63612f8` | flow rates, Total pressure, Slip; preferences version 3 before the solver setup answers (#108), which `current` has |
| `before-58-step-bodies` | `b9c3a75` | conditions waiting for a face (`unplaced_conditions`) and the flow box fit (`flow_box_fits_model`); My Materials version 1; preferences version 3 with the solver setup answers (`solver_setup_declined`, `solver_upgrade_declined`, #108) |
| `before-158-advection` | #58 (`5fb48b8`) | as `before-58-step-bodies`, and the view says how its hidden bodies are numbered: `"bodies": "file"` with `body:2` hidden (`view_geometry` in `patch.json`); no Solve settings |
| `before-160-run-control` | #159 (merge of #157's `730cb88` into #159, `28def72`) | as `before-158-advection`, and the Scenario's Solve settings (`solve_settings`) with first-order advection; the External volume's outer faces (`domain_setup.outer_faces`) with a wall below; no run control |
| `before-182-external-volume-faces` | #160 (merge of #157's `2418009` into #160, `de00cff`) | as `before-160-run-control`, and run control in the Solve settings (`solve_settings.run_control`) |
| `before-169-generated-box` | `82e5122` (main before #169) | the `current` format, but External flow without the External volume's size: `domain_enabled` false |
| `before-192-refine-near-model` | #182 (`feat/external-faces-182`, from #157's `fecc90b`) | as `before-182-external-volume-faces`, with the External volume's faces in `domain_setup.faces` instead of `inlet_velocity`, `outlet_pressure_pa` and `outer_faces` |
| `before-258-view-roll` | #192 (`feat/fit-refinement-192`, `3dad134`) | as `before-192-refine-near-model`, with Refine near the model off (`domain_setup.refine_near_model` false, written only when off), and the Internal flow mesh sizes #194's build writes (`manual_sizes`, `sizes`) |
| `before-261-recovery-snapshots` | #258 (`fix/3d-mouse-axes-roll-258`) | as `before-258-view-roll`, with the view rolled by 0.5 rad (`roll` in the view), and the key renamed bodies are matched by (`body_fingerprints`, #165) |
| `before-349-vector-settings` | #261 (`feat/delete-old-recovery-261`) | as `before-261-recovery-snapshots` (the same study and My Materials), and preferences with the 3D mouse's settings (#210) and old recovery snapshots kept (`recovery_delete_old` false, `recovery_keep_days` 90) |
| `current` | #349 (`gui/vector-settings-persistence-349`) | as `before-349-vector-settings` (the same study, My Materials and preferences), and the view's vector display settings (#349): `vector_display` with a spacing of 0.02 m, a scale factor of 1.5, arrowheads off at size 2.0, and a magnitude filter of 0.5 to 1.5 |

The numbers in the folder names before `before-123-templates` are pull requests and
issues of the previous repository ([previous numbers](../../../docs/previous-numbers.md));
`before-123-templates`, `before-58-step-bodies`, `before-158-advection`, `before-160-run-control`, `before-169-generated-box`, `before-182-external-volume-faces`, `before-192-refine-near-model`, `before-258-view-roll`, `before-261-recovery-snapshots` and `before-349-vector-settings` are this repository's #123, #58, #158, #160, #169, #182, #192, #258, #261 and #349 (not the previous repository's #182 of `before-182-initial-conditions`).

Every study is the same: internal flow with inlet, outlet and wall regions, 3 ranks, a
model in mm (`scale` 0.001), wall layers on, water at 300 K on the body, a 0.004 m cell
size, a 0.25 m/s inlet velocity; from #148 the Unit system cm and the inlet velocity in
mm/s; from #182 the outlet pressure in kPa; from #151 an initial condition on the body; from
`before-58-step-bodies`, a pressure outlet waiting for a face named `vent` (20 Pa) and the flow
box fit on; from `before-158-advection`, body 2 hidden with bodies numbered by the file; from
`before-160-run-control`, first-order advection (`"solve_settings": {"advection": "first_order"}`) and a
wall on the External volume's lower face (`"outer_faces": {"lower": "wall"}` in `domain_setup`,
kept for External flow like the External volume's corners; Internal flow refuses it when a case is written);
from `before-182-external-volume-faces`, run control too: 0.5 ms time steps to 2.5 s, at most 4000, saved every 5 ms
(`"run_control": {"time_step": 0.0005, "stop_time": 2.5, "time_steps": 4000, "save_interval": {"seconds": 0.005}}`);
from `before-192-refine-near-model`, the External volume's six faces in `domain_setup.faces` (#182): the inlet and outlet as before
(a Velocity of 0.25 m/s on x-min, a Pressure of 120 Pa on x-max), a wall on y-min and on z-max alone, Slip/Symmetry
on y-max and z-min, and none of the older keys; from `before-258-view-roll`, Refine near the model off (#192); from `before-261-recovery-snapshots`, the view rolled (#258); from `before-349-vector-settings`, the vector display settings in the view (#349).
`before-169-generated-box` is the exception to "every study is the same": External flow (`internal` null),
3 ranks, a model in mm, wall layers on, `domain_enabled` and `flow_box_fits_model` false and an envelope
(0 to 2 m, 0.05 m cells) that its case never used, with a Velocity of 0.25 m/s on x-min, a Pressure of 0 Pa
on x-max and a wall on y-min. Its test gives it a 20 mm cube as its model and checks that the case is
written with the same mesh dictionaries and fields before and after the box is made explicit (#169).
A file is the study's document (`study.flc`) and its Study folder's marker
(`study/.fluidcraft-study`); the tests copy both to a temporary folder before opening.
Each folder's `patch.json` holds what regenerates it: `setup`, the study's whole saved
setup, `preferences`, the saved preferences (where the folder has them), and from #58
`view_geometry`, the view's hidden pieces and body numbering (`FIXTURE_VIEW_GEOMETRY`),
from #258 `view_roll`, the view's roll in radians (`FIXTURE_VIEW_ROLL`), and from #349
`view_vector_display`, the view's vector display settings (`FIXTURE_VECTOR_DISPLAY`).
`every_fixture_has_the_patch_that_regenerates_it` keeps them equal to the files.

## Regenerating a fixture

To write an era's files again (a damaged file, or a check of what that build writes),
follow steps 1 to 4 below at the commit in the table, with the folder's `patch.json` as
the patches. Over the build's defaults the whole saved setup gives back that setup:

```sh
FIXTURE_DIR=<out> FIXTURE_NAME=study.flc \
  FIXTURE_SETUP="$(python3 -c 'import json,sys; print(json.dumps(json.load(open(sys.argv[1]))["setup"]))' <era>/patch.json)" \
  FIXTURE_PREFS="$(python3 -c 'import json,sys; print(json.dumps(json.load(open(sys.argv[1])).get("preferences", {})))' <era>/patch.json)" \
  FIXTURE_PREFS_NAME=preferences.json \
  FIXTURE_VIEW_GEOMETRY="$(python3 -c 'import json,sys; print(json.dumps(json.load(open(sys.argv[1])).get("view_geometry", {})))' <era>/patch.json)" \
  FIXTURE_VIEW_ROLL="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1])).get("view_roll", 0))' <era>/patch.json)" \
  FIXTURE_VECTOR_DISPLAY="$(python3 -c 'import json,sys; print(json.dumps(json.load(open(sys.argv[1])).get("view_vector_display", {})))' <era>/patch.json)" \
  cargo test --features gui-tests --bin fluidcraft-gui fixture_ -- --ignored
```

The new `study.flc` need not match the committed one byte for byte; its setup must:
compare `<out>/saved_setup.json` with the patch's `setup`.

## Adding a fixture

A change to a format the app writes (the document's setup or view, the preferences,
My Materials) adds a folder here, saved by the build *before* the change if no
fixture covers that format yet, and by the change itself as the new `current`
(rename the old `current` to `before-<PR>-<slug>`):

1. Make a temporary worktree at the commit that writes the format:
   `git worktree add --detach <tmp> <commit>`.
2. Paste `generator.rs.txt` into that worktree's `src/bin/gui/documents.rs`, right after
   `mod tests {` and `use super::*;`. Nothing of it is committed there.
3. Run it, with the study's settings as a JSON patch over that build's defaults and,
   for preferences, a patch over its default preferences:

   ```sh
   FIXTURE_DIR=<out> FIXTURE_NAME=study.flc \
   FIXTURE_SETUP='{"ranks": 3, ...}' \
   FIXTURE_PREFS='{"recent_limit": 7, ...}' FIXTURE_PREFS_NAME=preferences.json \
   cargo test --features gui-tests --bin fluidcraft-gui fixture_ -- --ignored
   ```

   The study is read by that build's own reader and written, every value, by its own
   writer. `fixture_my_materials` (with `FIXTURE_MYMAT_NAME`) writes My Materials, for a
   build that has it.
4. Copy `study.flc`, `study/.fluidcraft-study` and any `preferences.json` or
   `my-materials.json` into the new folder here, and write its `patch.json`: the saved
   setup (`<out>/saved_setup.json`) as `setup` and the preferences as `preferences`. Check they hold no private paths or
   names (`python3 scripts/check_privacy.py`).
5. Add its test to `document_fixtures_tests.rs` (`every_fixture_folder_is_tested` fails
   until you do) with the values it was saved with, and update the table above.
