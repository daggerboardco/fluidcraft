# Default fluid library

The fluids in the read-only **Default** material library. All are Newtonian and single-phase at 101 325 Pa. Properties are tabulated against temperature and used as **Piecewise linear** at the scenario **Environment**. Unless stated, tables are generated with CoolProp 7.2.0 (MIT licence; see `LICENSES/CoolProp.txt`). Concentrations are by mass.

Status: tables generated for every CoolProp fluid below (`data/fluids/`, by `scripts/generate_fluid_tables.py`; the list the app reads is `data/fluids/library.json`). The generic mineral oils (rows 32–36) are still to be made. Acetone (row 31) moved to the missing list: CoolProp's only acetone viscosity is about 20 % off.

## First version

The valid range is the range of the table, in whole degrees: its first and last sample temperatures. How the ranges were chosen is [below](#how-the-ranges-were-chosen).

| # | Fluid | Group | Source (CoolProp id) | Upstream source | Valid range at 1 atm | Notes |
|---|---|---|---|---|---|---|
| 1 | Dry air | Gas | `HEOS::Air` | ρ: Lemmon et al. (2000); μ: Lemmon and Jacobsen (2004) | −20 to 100 °C | |
| 2 | Nitrogen | Gas | `HEOS::Nitrogen` | ρ: Span et al. (2000); μ: Lemmon and Jacobsen (2004) | −190 to 1000 °C | |
| 3 | Oxygen | Gas | `HEOS::Oxygen` | ρ: Schmidt and Wagner (1985), Stewart et al. (1991); μ: Lemmon and Jacobsen (2004) | −177 to 1000 °C | |
| 4 | Carbon dioxide (gas) | Gas | `HEOS::CarbonDioxide` | ρ: Span and Wagner (1996); μ: Laesecke and Muzny (2017) | −55 to 1000 °C | CoolProp's model starts at the triple point, −56.6 °C |
| 5 | Helium | Gas | `HEOS::Helium` | ρ: Ortiz-Vega et al. (2019); μ: Arp et al. (1998) | −170 to 1000 °C | CoolProp's helium viscosity jumps by 2 % at 100 K (−173 °C), where its correlation changes, so the table starts above it |
| 6 | Hydrogen | Gas | `HEOS::Hydrogen` | ρ: Leachman et al. (2009); μ: Muzny et al. (2013) | −247 to 700 °C | |
| 7 | Argon | Gas | `HEOS::Argon` | ρ: Tegeler et al. (1999); μ: Lemmon and Jacobsen (2004) | −180 to 1000 °C | |
| 8 | Methane | Gas | `HEOS::Methane` | ρ: Setzmann and Wagner (1991); μ: Quiñones-Cisneros and Deiters (2006) | −156 to 350 °C | |
| 9 | Steam (superheated) | Gas | `HEOS::Water` | ρ: Wagner and Pruß (2002); μ: Huber et al. (2009) | 105 to 700 °C | No condensation; not valid at the 20 °C default |
| 10 | Propane (gas) | Gas | `HEOS::n-Propane` | ρ: Lemmon et al. (2009); μ: Vogel et al. (1998) | −37 to 350 °C | |
| 11 | Ammonia (gas) | Gas | `HEOS::Ammonia` | ρ: Gao et al. (2023); μ: Fenghour et al. (1995) | −28 to 400 °C | |
| 12 | Natural gas (typical) | Gas | `HEOS::TypicalNaturalGas.mix` | Its components' models in CoolProp's mixture model; see [References](#natural-gas-typical) | −55 to 225 °C | Mixture, 95 % methane by mole; lower accuracy. Viscosity comes from CoolProp's approximate mixing rule. Ends below 227 °C, the upper limit of its isopentane model |
| 13 | Water | Water and solutions | `HEOS::Water` | ρ: Wagner and Pruß (2002); μ: Huber et al. (2009) | 5 to 95 °C | |
| 14 | Sea water (35 g/kg) | Water and solutions | `INCOMP::MITSW[0.035]` | Sharqawy et al. (2010) | 4 to 95 °C | Freezes at −1.9 °C |
| 15 | Ethylene glycol–water 30 % | Water and solutions | `INCOMP::MEG[0.3]` | Melinder (2010) | −9 to 95 °C | Freezes at −14.6 °C |
| 16 | Ethylene glycol–water 50 % | Water and solutions | `INCOMP::MEG[0.5]` | Melinder (2010) | −30 to 95 °C | Freezes at −36.0 °C |
| 17 | Propylene glycol–water 30 % | Water and solutions | `INCOMP::MPG[0.3]` | Melinder (2010) | −7 to 95 °C | Freezes at −12.8 °C. Not `MPG2` (its viscosity is about 10× too low) |
| 18 | Propylene glycol–water 50 % | Water and solutions | `INCOMP::MPG[0.5]` | Melinder (2010) | −27 to 95 °C | Freezes at −32.2 °C. Not `MPG2`. Viscosity runs high below −10 °C: about 10 % at −10 °C and 20 % at −25 °C against published tables |
| 19 | Glycerol–water 50 % | Water and solutions | `INCOMP::MGL[0.5]` | Melinder (2010) | −18 to 40 °C | Freezes at −23.2 °C; CoolProp's fit ends at 40 °C. Viscosity about 6 % low at 0 °C against Segur and Oberstar (1951) |
| 25 | Solar salt (60 % NaNO3, 40 % KNO3) | Molten salt | `INCOMP::NaK` | Zavoico (2001) | 300 to 595 °C | CoolProp names it "NaK"; it is **not** the sodium–potassium alloy; not valid at 20 °C. CoolProp's fit covers 300 to 600 °C |
| 26 | Liquid sodium | Liquid metal | `INCOMP::LiqNa` | Fink and Leibowitz (1995) | 127 to 727 °C | Not valid at 20 °C |
| 27 | Ethanol | Fuel and solvent | `HEOS::Ethanol` | ρ: Schroeder et al. (2014); μ: Kiselev et al. (2005) | −109 to 73 °C | |
| 28 | Methanol | Fuel and solvent | `HEOS::Methanol` | ρ: de Reuck and Craven (1993); μ: Xiang et al. (2006) | −92 to 59 °C | |
| 29 | n-Heptane (gasoline stand-in) | Fuel and solvent | `HEOS::n-Heptane` | ρ: Span and Wagner (2003); μ: Michailidou et al. (2014) | −85 to 93 °C | Labelled as a stand-in, not gasoline |
| 30 | n-Dodecane (diesel and jet fuel stand-in) | Fuel and solvent | `HEOS::n-Dodecane` | ρ: Lemmon and Huber (2004); μ: Huber et al. (2004) | −4 to 211 °C | Labelled as a stand-in |
| 32–36 | Generic mineral oil ISO VG 32, 46, 68, 100, 220 | Oil | Fluidcraft model | — | to be set | **Representative, not measured.** Kinematic viscosity at 40 °C is the grade's mid-point (ISO 3448), with temperature dependence from the Walther equation (ASTM D341) and an assumed viscosity index and density. Names say "generic". The standards' texts are still to be checked before the tables are made |

## How the ranges were chosen

Each table gives density and dynamic viscosity at 101 325 Pa. Its file records two kinds of limit:

- **Single-phase bounds** (`single_phase_min_k`, `single_phase_max_k`): the phase changes at 1 atm, or the limit of CoolProp's model where no phase change applies. Gases: from the dew point at 1 atm (CoolProp saturation) to the upper limit of CoolProp's model. Pure liquids: from the triple point to the boiling point at 1 atm. Water solutions: from the freezing point (CoolProp `T_freeze`; for sea water −1.92 °C from the UNESCO 1983 formula) to water's boiling point, which solutions of salt, glycols and glycerol exceed. Solar salt: from its liquidus, 238 °C (Zavoico 2001, SAND2001-2100), to 600 °C.
- **Samples**: inside CoolProp's limits (for the incompressible fits, its `Tmin` and `Tmax`) and about 5 K from a phase change: at least 5 K, except that water and its solutions end at 95 °C, 4.97 K below water's boiling point. The step between samples is the largest of 20, 10, 5, 2 and 1 K that keeps linear interpolation within 0.1 % of CoolProp at the middle of each interval; the generator rejects a table whose error there exceeds 0.5 %. The largest error of each table, both properties, is recorded in `data/fluids/library.json` (all are below 0.13 %). The three older tables (dry air, water, liquid sodium) keep their 1 K steps and are regenerated unchanged.

## References

The primary literature behind each table, by property: ρ is density, μ dynamic viscosity. `scripts/generate_fluid_tables.py` writes them into each table's `sources` (and `data/fluids/library.json`) from CoolProp 7.2.0: for its Helmholtz-energy (HEOS) fluids, the keys CoolProp gives for the equation of state and the viscosity model (`get_fluid_param_string(name, "BibTeX-EOS")` and `"BibTeX-VISCOSITY"`), resolved in the BibTeX library CoolProp ships; for its incompressible (INCOMP) fluids, the reference in CoolProp's incompressible data. The values are computed from CoolProp's MIT-licensed models and fits of this literature, not copied from its tables. A study's Local copy of a fluid saves its values and its `source` text but not these citations, so studies keep the format earlier versions open; the citations are looked up in the library by the copy's reference.

Links: each DOI was checked with Crossref. CoolProp's library cites the ammonia equation as a 2020 preprint; the table cites the published paper (Gao et al. 2023). The helium equation was unpublished when CoolProp took its coefficients; its DOI is NIST IR 8474 (2023), which documents it. Thol et al. (2019a, b) have no DOI (CoolProp gives the journal but no volume or pages); their link is CoolProp's entry. Melinder (2010) is a book with no DOI; its link is the author's paper introducing it (Int. J. Refrig. 33, 1506–1512). de Reuck and Craven (1993) links to its catalogue record (ISBN 0-632-03455-6).

- The glycol and glycerol solutions (`MEG`, `MPG`, `MGL`) are CoolProp's fits of Melinder's data.
- Liquid sodium: CoolProp's `LiqNa` data (`dev/incompressible_liquids/CPIncomp/PureFluids.py`) names no publication. Its points are the recommended values of Fink and Leibowitz (1995), the Argonne National Laboratory report, to the digits given (density from section 1.3.1, viscosity from section 2.2), so the table cites that report. A test checks both: CoolProp's points against the report's equations, and the table, which is CoolProp's fit of those points rather than the report's equations. The fit is furthest from the report at 400 K, the table's first sample: density 0.84 % above it, viscosity 2.0 % below (the test allows 0.9 % and 2.1 %).

- **Arp et al. (1998)**: V.D. Arp, R.D. McCarty and D.G Friend (1998). Thermophysical Properties of Helium-4 from 0.8 to 1500 K with Pressures to 2000 MPa - NIST Technical Note 1334 (revised). NIST. doi:[10.6028/NIST.TN.1334](https://doi.org/10.6028/NIST.TN.1334)
- **Buecker and Wagner (2006a)**: D. Buecker and W. Wagner (2006). A Reference Equation of State for the Thermodynamic Properties of Ethane for Temperatures from the Melting Line to 675 K and Pressures up to 900 MPa. J. Phys. Chem. Ref. Data 35, 205–266. doi:[10.1063/1.1859286](https://doi.org/10.1063/1.1859286)
- **Buecker and Wagner (2006b)**: D. Buecker and W. Wagner (2006). Reference Equations of State for the Thermodynamic Properties of Fluid Phase n-Butane and Isobutane. J. Phys. Chem. Ref. Data 35, 929–1019. doi:[10.1063/1.1901687](https://doi.org/10.1063/1.1901687)
- **Chung et al. (1988)**: Chung, Ting Horng, Ajlan, Mohammad, Lee, Lloyd L and Starling, Kenneth E (1988). Generalized multiparameter correlation for nonpolar and polar fluid transport properties. Ind. Eng. Chem. Res. 27, 671–679. doi:[10.1021/ie00076a024](https://doi.org/10.1021/ie00076a024)
- **Fenghour et al. (1995)**: A. Fenghour, W.A. Wakeham, V. Vesovic, J.T.R. Watson, J. Millat and E. Vogel (1995). The Viscosity of Ammonia. J. Phys. Chem. Ref. Data 24, 1649–1667. doi:[10.1063/1.555961](https://doi.org/10.1063/1.555961)
- **Fink and Leibowitz (1995)**: J. K. Fink and L. Leibowitz (1995). Thermodynamic and Transport Properties of Sodium Liquid and Vapor. Report ANL/RE-95/2, Argonne National Laboratory. doi:[10.2172/94649](https://doi.org/10.2172/94649)
- **Friend et al. (1991)**: Daniel G. Friend, Hepburn Ingham and James F. Ely (1991). Thermophysical Properties of Ethane. J. Phys. Chem. Ref. Data 20, 275–347. doi:[10.1063/1.555881](https://doi.org/10.1063/1.555881)
- **Gao et al. (2023)**: K. Gao, J. Wu, I. H. Bell, A. H. Harvey and E. W. Lemmon (2023). A Reference Equation of State with an Associating Term for the Thermodynamic Properties of Ammonia. J. Phys. Chem. Ref. Data 52, 013102. doi:[10.1063/5.0128269](https://doi.org/10.1063/5.0128269)
- **Gernert (2013)**: Georg Johannes Gernert (2013). A New Helmholtz Energy Model for Humid Gases and CCS Mixtures. Dissertation, Ruhr-Universität Bochum. <https://hss-opus.ub.ruhr-uni-bochum.de/opus4/frontdoor/index/index/docId/3673>
- **Huber et al. (2004)**: Marcia L. Huber, Arno Laesecke and Richard Perkins (2004). Transport Properties of n-Dodecane. Energy & Fuels 18, 968–975. doi:[10.1021/ef034109e](https://doi.org/10.1021/ef034109e)
- **Huber et al. (2009)**: M.L. Huber, R.A. Perkins, A. Laesecke, D.G. Friend, J.V. Sengers, M.J Assael, I.M. Metaxa, E. Vogel, R. Mareš and K. Miyagawa (2009). New International Formulation for the Viscosity of H2O. J. Phys. Chem. Ref. Data 38, 101–125. doi:[10.1063/1.3088050](https://doi.org/10.1063/1.3088050)
- **Kiselev et al. (2005)**: S. B. Kiselev, J. F. Ely, I. M. Abdulagatov and M. L. Huber (2005). Generalized SAFT-DFT/DMT Model for the Thermodynamic, Interfacial, and Transport Properties of Associating Fluids: Application for n-Alkanols. Ind. Eng. Chem. Res. 44, 6916–6927. doi:[10.1021/ie050010e](https://doi.org/10.1021/ie050010e)
- **Kunz and Wagner (2012)**: O. Kunz and W. Wagner (2012). The GERG-2008 Wide-Range Equation of State for Natural Gases and Other Mixtures: An Expansion of GERG-2004. J. Chem. Eng. Data 57, 3032–3091. doi:[10.1021/je300655b](https://doi.org/10.1021/je300655b)
- **Laesecke and Muzny (2017)**: A. Laesecke and C. D. Muzny (2017). Reference Correlation for the Viscosity of Carbon Dioxide. Journal of Physical and Chemical Reference Data 46. doi:[10.1063/1.4977429](https://doi.org/10.1063/1.4977429)
- **Leachman et al. (2009)**: J.W. Leachman, R.T. Jacobsen, S.G. Penoncello and E.W. Lemmon (2009). Fundamental Equations of State for Parahydrogen, Normal Hydrogen, and Orthohydrogen. J. Phys. Chem. Ref. Data 38, 721–748. doi:[10.1063/1.3160306](https://doi.org/10.1063/1.3160306)
- **Lemmon and Huber (2004)**: Eric W. Lemmon and Marcia L. Huber (2004). Thermodynamic Properties of n-Dodecane. Energy & Fuels 18, 960–967. doi:[10.1021/ef0341062](https://doi.org/10.1021/ef0341062)
- **Lemmon and Jacobsen (2004)**: E. W. Lemmon and R. T Jacobsen (2004). Viscosity and Thermal Conductivity Equations for Nitrogen, Oxygen, Argon, and Air. Int. J. Thermophys. 25, 21–69. doi:[10.1023/B:IJOT.0000022327.04529.f3](https://doi.org/10.1023/B:IJOT.0000022327.04529.f3)
- **Lemmon and Span (2006)**: E.W. Lemmon and R. Span (2006). Short Fundamental Equations of State for 20 Industrial Fluids. J. Chem. Eng. Data 51, 785–850. doi:[10.1021/je050186n](https://doi.org/10.1021/je050186n)
- **Lemmon et al. (2000)**: Eric W. Lemmon, Richard T. Jacobsen, Steven G. Penoncello and Daniel G. Friend (2000). Thermodynamic Properties of Air and Mixtures of Nitrogen, Argon, and Oxygen from 60 to 2000 K at Pressures to 2000 MPa. J. Phys. Chem. Ref. Data 29, 331–385. doi:[10.1063/1.1285884](https://doi.org/10.1063/1.1285884)
- **Lemmon et al. (2009)**: Eric W. Lemmon, Mark O. McLinden and Wolfgang Wagner (2009). Thermodynamic Properties of Propane. III. A Reference Equation of State for Temperatures from the Melting Line to 650 K and Pressures up to 1000 MPa. J. Chem. Eng. Data 54, 3141–3180. doi:[10.1021/je900217v](https://doi.org/10.1021/je900217v)
- **Melinder (2010)**: Åke Melinder (2010). Properties of Secondary Working Fluids for Indirect Systems. IIF-IIR Publishing. <https://doi.org/10.1016/j.ijrefrig.2010.07.014>
- **Michailidou et al. (2013)**: E. K. Michailidou, M. J. Assael, M. L. Huber and R. A. Perkins (2013). Reference Correlation of the Viscosity of n-Hexane from the Triple Point to 600 K and up to 100 MPa. J. Phys. Chem. Ref. Data 42, 033104:1–12. doi:[10.1063/1.4818980](https://doi.org/10.1063/1.4818980)
- **Michailidou et al. (2014)**: E. K. Michailidou, M. J. Assael, M. L. Huber, I. M. Abdulagatov and R. A. Perkins (2014). Reference Correlation of the Viscosity of n-Heptane from the Triple Point to 600 K and up to 248 MPa. J. Phys. Chem. Ref. Data 43, 023103. doi:[10.1063/1.4875930](https://doi.org/10.1063/1.4875930)
- **Muzny et al. (2013)**: Chris D. Muzny, Marcia L. Huber and Andrei F. Kazakov (2013). Correlation for the Viscosity of Normal Hydrogen Obtained from Symbolic Regression. J. Chem. Eng. Data. doi:[10.1021/je301273j](https://doi.org/10.1021/je301273j)
- **Ortiz-Vega et al. (2019)**: D. O. Ortiz-Vega, K. R. Hall, J. C. Holste, V. D. Arp, A. H. Harvey and E. W. Lemmon (2019). Equation of state for Helium-4. doi:[10.6028/NIST.IR.8474](https://doi.org/10.6028/NIST.IR.8474)
- **Quiñones-Cisneros and Deiters (2006)**: Sergio E. Quiñones-Cisneros and Ulrich K. Deiters (2006). Generalization of the Friction Theory for Viscosity Modeling. J. Phys. Chem. B 110, 12820–12834. doi:[10.1021/jp0618577](https://doi.org/10.1021/jp0618577)
- **Schmidt and Wagner (1985)**: Schmidt, R. and Wagner, W. (1985). A New Form of the Equation of State for Pure Substances and its Application to Oxygen. Fluid Phase Equilib. 19, 175–200. doi:[10.1016/0378-3812(85)87016-3](https://doi.org/10.1016/0378-3812(85)87016-3)
- **Schroeder et al. (2014)**: Schroeder, J. A., Penoncello, S. G. and Schroeder, J. S. (2014). A Fundamental Equation of State for Ethanol. J. Phys. Chem. Ref. Data 43, 043102. doi:[10.1063/1.4895394](https://doi.org/10.1063/1.4895394)
- **Setzmann and Wagner (1991)**: U. Setzmann and W. Wagner (1991). A New Equation of State and Tables of Thermodynamic Properties for Methane Covering the Range from the Melting Line to 625 K at Pressures up to 1000 MPa. J. Phys. Chem. Ref. Data 20, 1061–1151. doi:[10.1063/1.555898](https://doi.org/10.1063/1.555898)
- **Sharqawy et al. (2010)**: Mostafa H. Sharqawy, John H. Lienhard V and Syed M. Zubair (2010). Thermophysical properties of seawater: A review of existing correlations and data. Desalination and Water Treatment 16, 354–380. doi:[10.5004/dwt.2010.1079](https://doi.org/10.5004/dwt.2010.1079)
- **Span and Wagner (1996)**: R. Span and W. Wagner (1996). A New Equation of State for Carbon Dioxide Covering the Fluid Region from the Triple Point Temperature to 1100 K at Pressures up to 800 MPa. J. Phys. Chem. Ref. Data 25, 1509–1596. doi:[10.1063/1.555991](https://doi.org/10.1063/1.555991)
- **Span and Wagner (2003)**: R. Span and W. Wagner (2003). Equations of State for Technical Applications. II. Results for Nonpolar Fluids. Int. J. Thermophys. 24, 41–109. doi:[10.1023/A:1022310214958](https://doi.org/10.1023/A:1022310214958)
- **Span et al. (2000)**: Roland Span, Eric W. Lemmon, Richard T. Jacobsen, Wolfgang Wagner and Akimichi Yokozeki (2000). A Reference Equation of State for the Thermodynamic Properties of Nitrogen for Temperatures from 63.151 to 1000 K and Pressures to 2200 MPa. J. Phys. Chem. Ref. Data 29, 1361–1433. doi:[10.1063/1.1349047](https://doi.org/10.1063/1.1349047)
- **Stewart et al. (1991)**: Richard B. Stewart, Richard T. Jacobsen and W. Wagner (1991). Thermodynamic Properties of Oxygen from the Triple Point to 300 K with Pressures to 80 MPa. J. Phys. Chem. Ref. Data 20, 917–1021. doi:[10.1063/1.555897](https://doi.org/10.1063/1.555897)
- **Tegeler et al. (1999)**: Ch. Tegeler, R. Span and W. Wagner (1999). A New Equation of State for Argon Covering the Fluid Region for Temperatures From the Melting Line to 700 K at Pressures up to 1000 MPa. J. Phys. Chem. Ref. Data 28, 779–850. doi:[10.1063/1.556037](https://doi.org/10.1063/1.556037)
- **Thol et al. (2019a)**: M. Thol, Y. Wang, E.W. Lemmon and R. Span (2019). Fundamental Equations of State for Hydrocarbons. Part II. n-Hexane. Fluid Phase Equilib. <https://github.com/CoolProp/CoolProp/blob/v7.2.0/CoolPropBibTeXLibrary.bib#L3264>
- **Thol et al. (2019b)**: M. Thol, T. Uhde, E.W. Lemmon and R. Span (2019). Fundamental Equations of State for Hydrocarbons. Part I. n-Pentane. Fluid Phase Equilib. <https://github.com/CoolProp/CoolProp/blob/v7.2.0/CoolPropBibTeXLibrary.bib#L3257>
- **Vogel et al. (1998)**: E. Vogel, C. Küchenmeister, E. Bich and A. Laesecke (1998). Reference Correlation of the Viscosity of Propane. J. Phys. Chem. Ref. Data 27, 947–970. doi:[10.1063/1.556025](https://doi.org/10.1063/1.556025)
- **Vogel et al. (1999)**: E. Vogel, C. Kuechenmeister and E. Bich (1999). Viscosity for n-Butane in the Fluid Region. High Temp. - High Pressures 31, 173–186. doi:[10.1068/htrt154](https://doi.org/10.1068/htrt154)
- **Vogel et al. (2000)**: E. Vogel, C. Kuechenmeister and E. Bich (2000). Viscosity Correlation for Isobutane over Wide Ranges of the Fluid Region. Int. J. Thermophys 21, 343–356. doi:[10.1023/A:1006623310780](https://doi.org/10.1023/A:1006623310780)
- **Wagner and Pruß (2002)**: W. Wagner and A. Pruß (2002). The IAPWS Formulation 1995 for the Thermodynamic Properties of Ordinary Water Substance for General and Scientific Use. J. Phys. Chem. Ref. Data 31, 387–535. doi:[10.1063/1.1461829](https://doi.org/10.1063/1.1461829)
- **Xiang et al. (2006)**: Hong Wei Xiang, Arno Laesecke and Marcia L. Huber (2006). A New Reference Correlation for the Viscosity of Methanol. J. Phys. Chem. Ref. Data 35, 1597–1:24. doi:[10.1063/1.2360605](https://doi.org/10.1063/1.2360605)
- **Zavoico (2001)**: Alexis B. Zavoico (2001). Solar Power Tower Design Basis Document. Sandia National Laboratories. doi:[10.2172/786629](https://doi.org/10.2172/786629)
- **de Reuck and Craven (1993)**: K. M. de Reuck and R. J. B. Craven (1993). Methanol: International Thermodynamic Tables of the Fluid State - 12. Blackwell Scientific Publications, Oxford, United Kingdom. <https://openlibrary.org/books/OL16520121M>

### Natural gas (typical)

CoolProp's mixture model combines the components' equations of state with binary-pair parameters; its viscosity is CoolProp's approximate mixing rule, the mole-fraction-weighted mean of the logarithms of the components' viscosities.

ρ: Setzmann and Wagner (1991), Span et al. (2000), Span and Wagner (1996), Buecker and Wagner (2006a), Lemmon et al. (2009), Buecker and Wagner (2006b), Lemmon and Span (2006), Thol et al. (2019b), Thol et al. (2019a), Kunz and Wagner (2012), Gernert (2013).

μ: Quiñones-Cisneros and Deiters (2006), Lemmon and Jacobsen (2004), Laesecke and Muzny (2017), Friend et al. (1991), Vogel et al. (1998), Vogel et al. (2000), Vogel et al. (1999), Chung et al. (1988), Michailidou et al. (2013).

## Missing: needs a redistributable source

No property source found yet that can be shipped in this repository. Add each one when a source with clear reuse terms is found.

| Fluid | What is needed |
|---|---|
| Gasoline, diesel, kerosene and Jet A (real blends) | Open property correlations for the blends (stand-ins are used meanwhile) |
| Engine oils (SAE grades) and measured hydraulic oils | Measured data with reuse terms (generic ISO VG oils are used meanwhile) |
| Commercial synthetic heat-transfer fluids (terphenyl, biphenyl–diphenyl oxide, alkylbenzene and silicone types) | Their CoolProp fits come from manufacturers' data; need data with reuse terms (ADR 0009) |
| Aviation hydraulic fluids | Proprietary products; manufacturer data with reuse terms |
| Acetone | A viscosity with reuse terms: `HEOS::Acetone` has none, and `INCOMP::Acetone` gives about 20 % more than published values (0.371 against 0.306 mPa·s at 25 °C) |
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
