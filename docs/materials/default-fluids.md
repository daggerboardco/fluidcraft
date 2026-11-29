# Default fluid library

The fluids in the read-only **Default** material library. All are Newtonian and single-phase at 101 325 Pa. Properties are tabulated against temperature and used as **Piecewise linear** at the scenario **Environment**. Unless stated, tables are generated with CoolProp 7.2.0 (MIT licence; see `LICENSES/CoolProp.txt`). Concentrations are by mass.

Status: agreed list; tables not yet generated except where marked "exists". Ranges of tables not yet generated are provisional: each end point must be evaluated, and the range corrected, when the table is made.

## First version

| # | Fluid | Group | Source (CoolProp id) | Valid range at 1 atm | Notes |
|---|---|---|---|---|---|
| 1 | Air (dry) | Gas | `HEOS::Air` | −20 to 100 °C (exists) | |
| 2 | Nitrogen | Gas | `HEOS::Nitrogen` | −190 to 1000 °C | |
| 3 | Oxygen | Gas | `HEOS::Oxygen` | −180 to 1000 °C | |
| 4 | Carbon dioxide (gas) | Gas | `HEOS::CarbonDioxide` | −55 to 1000 °C | |
| 5 | Helium | Gas | `HEOS::Helium` | −260 to 1000 °C | |
| 6 | Hydrogen | Gas | `HEOS::Hydrogen` | −250 to 700 °C | |
| 7 | Argon | Gas | `HEOS::Argon` | −185 to 1000 °C | |
| 8 | Methane | Gas | `HEOS::Methane` | −160 to 350 °C | |
| 9 | Steam (superheated) | Gas | `HEOS::Water` | 105 to 700 °C | No condensation; not valid at the 20 °C default |
| 10 | Propane (gas) | Gas | `HEOS::n-Propane` | −40 to 350 °C | |
| 11 | Ammonia (gas) | Gas | `HEOS::Ammonia` | −30 to 400 °C | |
| 12 | Natural gas (typical) | Gas | `HEOS::TypicalNaturalGas.mix` | −55 to 235 °C | Mixture; lower accuracy; viscosity approximate |
| 13 | Water | Water and solutions | `HEOS::Water` | 5 to 95 °C (exists) | |
| 14 | Sea water (35 g/kg) | Water and solutions | `INCOMP::MITSW[0.035]` | 0 to 99 °C | |
| 15 | Ethylene glycol–water 30 % | Water and solutions | `INCOMP::MEG[0.3]` | −12 to 100 °C | |
| 16 | Ethylene glycol–water 50 % | Water and solutions | `INCOMP::MEG[0.5]` | −33 to 100 °C | |
| 17 | Propylene glycol–water 30 % | Water and solutions | `INCOMP::MPG[0.3]` | −10 to 100 °C | Not `MPG2` (its viscosity is about 10× too low) |
| 18 | Propylene glycol–water 50 % | Water and solutions | `INCOMP::MPG[0.5]` | −30 to 100 °C | Not `MPG2` |
| 19 | Glycerol–water 50 % | Water and solutions | `INCOMP::MGL[0.5]` | −20 to 40 °C | Narrow range |
| 25 | Solar salt (60 % NaNO3, 40 % KNO3) | Molten salt | `INCOMP::NaK` | 300 to 600 °C | CoolProp names it "NaK"; it is **not** the sodium–potassium alloy; not valid at 20 °C |
| 26 | Liquid sodium | Liquid metal | `INCOMP::LiqNa` | 127 to 727 °C (exists) | Not valid at 20 °C |
| 27 | Ethanol | Fuel and solvent | `HEOS::Ethanol` | −110 to 75 °C | |
| 28 | Methanol | Fuel and solvent | `HEOS::Methanol` | −95 to 60 °C | |
| 29 | n-Heptane (gasoline stand-in) | Fuel and solvent | `HEOS::n-Heptane` | −90 to 95 °C | Labelled as a stand-in, not gasoline |
| 30 | n-Dodecane (diesel and jet fuel stand-in) | Fuel and solvent | `HEOS::n-Dodecane` | −9 to 210 °C | Labelled as a stand-in |
| 31 | Acetone | Fuel and solvent | `INCOMP::Acetone` | −74 to 50 °C | `HEOS::Acetone` has no viscosity |
| 32–36 | Generic mineral oil ISO VG 32, 46, 68, 100, 220 | Oil | Fluidcraft model | to be set | **Representative, not measured.** Kinematic viscosity at 40 °C is the grade's mid-point (ISO 3448), with temperature dependence from the Walther equation (ASTM D341) and an assumed viscosity index and density. Names say "generic". The standards' texts are still to be checked before the tables are made |

## Missing: needs a redistributable source

No property source found yet that can be shipped in this repository. Add each one when a source with clear reuse terms is found.

| Fluid | What is needed |
|---|---|
| Gasoline, diesel, kerosene and Jet A (real blends) | Open property correlations for the blends (stand-ins are used meanwhile) |
| Engine oils (SAE grades) and measured hydraulic oils | Measured data with reuse terms (generic ISO VG oils are used meanwhile) |
| Therminol 66 and VP-1, Dowtherm Q and J, Syltherm 800 (heat-transfer fluids) | Their CoolProp fits come from manufacturers' data; need data with reuse terms (ADR 0009) |
| Aviation hydraulic fluids | Proprietary products; manufacturer data with reuse terms |
| Pure glycerol, pure ethylene glycol | Published correlations with reuse terms (only water mixtures are available) |
| Mercury | Open correlations with reuse terms |
| NaK alloy (22 % Na, 78 % K) | Open correlations with reuse terms |
| Lead, lead–bismuth eutectic | Open handbook data with reuse terms |
| Gallium and gallium alloys | Open correlations with reuse terms |

## Later: needs a feature first

| Fluid | Needs |
|---|---|
| Refrigerant liquids (R-134a, R-1234yf, R-1234ze(E), R-32, R-410A, R-404A, R-407C, R-454B, R-513A) | Tables at a pressure above 1 atm (data is available) |
| Liquid ammonia, propane, butane and methane; liquid or supercritical CO2; compressed natural gas | Same |
| Saturated steam, two-phase flow, moist air | Phase change and humidity |
| Blood, milk and food products, polymer melts | Non-Newtonian viscosity models |
