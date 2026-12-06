# The study's unit system is chosen in Preferences and only changes the display

ADR 0007 gives each **Design study** a **Unit system** and stores every value in SI. It was changed from the Geometry row's right-click menu: six "Change length units to …" items under the geometry actions, which opened a dialog that either kept the model's size and converted the numbers, or kept the numbers and resized the model with every length of the setup. A setting of the whole study sat in a geometry menu, took half of it, and once a Scenario had results all six items were dimmed. Preferences → Units already held the related settings (Startup length units, default units), with a note sending the user back to the tree (#172).

The study's Unit system is chosen in Preferences → Units, in a first section, This study, labelled as saved with the study, not on this computer; the settings kept on this computer follow under New studies and defaults. With no study open the section says so instead of offering a choice. A choice there is the named command Change length units (ADR 0015), made at once: Edit → Undo names it and puts it back, while the window's Cancel puts back only this computer's settings. Changing the unit system keeps the model's size and converts what is shown and typed; it changes no physical value (only the saved choice of unit system), so nothing the case files are written from changes (the case-update fingerprint holds no unit system). Keeping the numbers and resizing the model is a geometry fix, so it belongs to Model unit…, which already set the unit of the model's numbers: its "Resize the setup with the model" check box multiplies every length of the setup (flow box, mesh sizes, refinement regions, slice offsets, the internal-flow settings kept while External flow is selected) by the same factor as the model, in the same named command Change model unit.

## Considered options

- **Keep the items in the Geometry menu:** rejected. The unit system is study-wide, not a property of the geometry, and six mostly dimmed items crowd the menu's real actions.
- **A separate Study settings dialog:** rejected. It would hold one setting today, and users already look for units in Preferences → Units.
- **Keep the resize choice with the unit system:** rejected. It mixes a display choice with a change of the model's size; Model unit… is where the model's size is fixed, and the unit system can then stay display only.

## Consequences

- Preferences shows one study setting. It is labelled as saved with the study, and its change is a command, not a preference: it is not in the preferences file, Restore page defaults leaves it, and Cancel does not undo it.
- Results no longer lock the unit system, as ADR 0007 had it. The lock kept a resize from leaving results made at another size; a display-only change writes no case file and marks nothing stale (checked by `a_unit_system_change_writes_no_case_file_and_keeps_the_results`), so results stay valid. Model unit… changes the model's size and, as before, the case files follow it.
- A study whose model was read at the wrong size is fixed with Model unit…; checking Resize the setup with the model keeps what was set up around the model in proportion to it. The study's unit system is not changed by it, so the setup's lengths show the new size in the same unit (1 mm becomes 25.4 mm for mm → in).
