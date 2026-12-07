### Changed

- The study's Unit system moved from the Geometry row's right-click menu to
  Preferences → Units, under This study, labelled as saved with the study (#172). The six
  "Change length units to …" items are gone from the Geometry menu, and the Geometry
  row's description says "Shift+F10 for Import geometry, Model unit and its other
  actions". With no study open the section says so. Changing the unit system keeps the
  model's size and converts the numbers shown and typed; it is still the named command
  Change length units, which Edit → Undo names. The settings kept on this computer
  (Startup length units and the default units) follow under New studies and defaults.
- Results no longer lock the study's Unit system (#172): changing it is display only,
  writes no case file and leaves the results valid.
- Keeping the numbers and resizing the model, formerly "Resize the model" in the Change
  length units dialog, is now Model unit…'s "Resize the setup with the model" check box:
  the model and every length of the setup (external volume, mesh sizes,
  refinement regions, plane offsets) grow or shrink by the same factor, as one
  Change model unit that Undo puts back (#172).

### Removed

- The Change length units dialog (#172): its unit choice is in Preferences → Units, its
  resize in Model unit….
