# Values are stored in SI; units are for display and entry

Users work in many units (mm models, psi, °F), and established CFD tools let each study choose a unit system and each field choose its own unit. Some of them store values in the study's own units.

Fluidcraft stores and computes every value in SI (temperatures in kelvin) and converts only when showing or reading a value. A **Unit system** (mm by default, because most users work in mm, or cm, metre, foot, inch with °F, inch with °C) is set per **Design study** (on the Geometry branch; since #172 in Preferences → Units, ADR 0027), was locked once any Scenario had results (no longer since #172: the change is display only, ADR 0027), and decides the default units. Users set per-user **Default units** in Preferences → Units, every value field has its own unit selector, and results units are changed from the legend. A STEP file that states its length unit sets the unit system of a new study; otherwise it is the user's startup length units, mm unless changed. Velocity starts in m/s whatever the length unit, because that is how flow speed is usually stated; mm/s and other units remain available per field.

## Considered options

- Store values in the study's own unit system: rejected; it complicates every calculation and the OpenFOAM case writing, and users cannot see the difference.
- One global SI/imperial switch: rejected; real work mixes units, and per-field selectors are expected.

## Consequences

- Every place a value is shown or typed goes through the one units API, so conversion bugs stay in one place.
