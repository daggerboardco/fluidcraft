# Materials come from a read-only default library with redistributable data

Every body needs a material, and users expect a ready-made list of common fluids and solids, plus their own materials.

The **Material library** has three parts: **Default**, built in and read-only; **My Materials**, the user's own; and a **Local** copy inside each Design study of every material it uses, so a study opens the same even if a library changes. Materials are assigned with a dialog (Material DB Name, Type, Name, Apply). Properties are Constant or Piecewise linear in temperature and are worked out at the Scenario's **Environment** (101 325 Pa and 20 °C by default). The Default library ships 36 fluids and 42 solids (docs/materials/default-fluids.md, default-solids.md). Every value cites a source we may redistribute: CoolProp for fluids; US federal works (excluding NIST Standard Reference Data) first for solids, then federal report tables used value by value, then Wikidata (CC0) only when cross-checked. Commercial handbooks, material-database websites, textbooks, manufacturers' datasheets and other tools' material values are never used. Materials without such a source are listed as missing rather than filled from elsewhere.

## Considered options

- Copy a material list from a commercial product or database: rejected; not redistributable under Apache-2.0.
- Ship only a few materials and let users enter the rest: rejected; beginners need common materials ready.

## Consequences

- Some common materials (real fuels, engine oils, cast iron, several ceramics) stay missing until a clean source is found.
- Outside a material's data range, the nearest end of its data is used and Solve warns, as established tools do; Solve is not blocked. Phase changes are not modelled.
- Fluids whose data comes from manufacturers' datasheets (Therminol, Dowtherm and Syltherm heat-transfer fluids) are moved to the missing list until a source with reuse terms is found.
- Variable properties, liquids above 1 atm, emissivity per surface finish and direction-dependent conductivity are later features.
