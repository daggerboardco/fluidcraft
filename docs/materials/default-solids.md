# Default solid library

The solids in the read-only **Default** material library. Properties are Constant, at about 20 °C, in SI units: density ρ (kg/m³), thermal conductivity k (W/(m·K)) and specific heat cp (J/(kg·K)). In the first version solids are not part of the calculation, so only **density is required**; conductivity and specific heat are filled where a clean source exists and are needed once heat transfer is added.

Status: agreed list; the data file `data/solids/default-solids.json` is generated from the First version table below by `scripts/generate_solid_table.py` (values copied as written, with their source key; a value marked — stays empty). Run the script again after editing the table.

## Sourcing policy

Every value cites one source we may redistribute, and links to it: the Link column, or for Wikidata the item its cell names ("(D Q758, check)" is item Q758). Where two sources give a value, NIST (N) and the handbooks (M, H694, H698, H722, H700) take priority over compiled report tables (F, B), which take priority over Wikidata (D). Preferred: US federal works (public domain), excluding NIST Standard Reference Data. Allowed with a check flag: Wikidata values (CC0), only after a cross-check. Never used: commercial handbooks, material-database websites, textbooks or manufacturers' datasheets.

| Key | Upstream source | Link | Licence |
|---|---|---|---|
| M | MIL-HDBK-5J, *Metallic Materials and Elements for Aerospace Vehicle Structures*, US Department of Defense (31 January 2003), Distribution Statement A | https://everyspec.com/MIL-HDBK/MIL-HDBK-0001-0099/MIL_HDBK_5J_139/ | US government work, public release |
| N | NIST Cryogenic Materials Properties, NIST Boulder (fits evaluated at 293 K); the link is its index page, which lists each material's page | https://trc.nist.gov/cryogenics/materials/materialproperties.htm | US government work (NIST non-SRD data); ship NIST's public-domain notice |
| W | S. V. Glass and S. L. Zelinka, "Moisture Relations and Physical Properties of Wood", ch. 4 of *Wood Handbook*, FPL-GTR-190, USDA Forest Products Laboratory (2010) | https://research.fs.usda.gov/download/treesearch/37428.pdf | US government work |
| H694 | MIL-HDBK-694A(MR), *Aluminum and Aluminum Alloys*, US Army Materials Research Agency (15 December 1966), Table VI | https://everyspec.com/MIL-HDBK/MIL-HDBK-0600-0699/MIL_HDBK_694A_2073/ | US government work, public release (Notice 2, 1994) |
| H698 | MIL-HDBK-698A, *Copper and Copper Alloys*, US Department of Defense (1 June 1971), Tables VI and XV | https://everyspec.com/MIL-HDBK/MIL-HDBK-0600-0699/MIL_HDBK_698A_1846/ | US government work |
| H722 | MIL-HDBK-722(MR), *Glass*, US Department of Defense (1 August 1969), Tables IV and V | https://everyspec.com/MIL-HDBK/MIL-HDBK-0700-0799/MIL-HDBK-722_9508/ | US government work, public release (Notice 1, 2013) |
| H700 | MIL-HDBK-700A, *Plastics*, Army Materials and Mechanics Research Center (17 March 1975), Table IV | https://everyspec.com/MIL-HDBK/MIL-HDBK-0700-0799/MIL_HDBK_700A_1835/ | US government work |
| Z | J. H. Hubbell and S. M. Seltzer, *Tables of X-Ray Mass Attenuation Coefficients and Mass Energy-Absorption Coefficients*, NISTIR 5632, NIST (1995), Table 1 (element densities) | https://nvlpubs.nist.gov/nistpubs/Legacy/IR/nistir5632.pdf | US government work (NIST non-SRD) |
| F | R. E. Lyon and M. L. Janssens, *Polymer Flammability*, DOT/FAA/AR-05/14, FAA Office of Aviation Research (2005), Table A-3 (values at 295 K) | https://www.fire.tc.faa.gov/pdf/05-14.pdf | US government report; its table compiles values from other publications, so values are used singly, each cited |
| B | R. D. Peacock, S. Davis and B. T. Lee, *An Experimental Data Set for the Accuracy Assessment of Room Fire Models*, NBSIR 88-3752, NBS (1988), Table 2 | https://nvlpubs.nist.gov/nistpubs/Legacy/IR/nbsir88-3752.pdf | US government report; values cited there to other publications, used singly |
| D | Wikidata, the item's density (P2054), thermal conductivity (P2068) or specific heat (P2056); the cell gives the item after the key | https://www.wikidata.org/wiki/{item} | CC0; **check** = no federal or primary reference behind the Wikidata value (a reference to another wiki or a commercial handbook does not count), cross-check before release |

## First version (42 solids)

| # | Solid | Group | Grade | ρ | k | cp | Notes |
|---|---|---|---|---|---|---|---|
| 1 | Aluminium 6061-T6 | Metal | UNS A96061 | 2713 (M) | 154 (N) | 943 (N) | |
| 2 | Aluminium 1100 (commercially pure) | Metal | UNS A91100 | 2699 (Z) | 212 (N) | 897 (D Q663, check) | ρ and cp are for pure Al |
| 3 | Aluminium 7075-T6 | Metal | UNS A97075 | 2796 (M) | 121 at 25 °C (H694) | — | |
| 4 | Carbon steel AISI 1025 | Metal | AMS 5046 | 7861 (M) | 51.9 at 0 °C (M) | 486, 50–100 °C mean (M) | |
| 5 | Stainless steel 304 | Metal | UNS S30400, annealed | 7916 (M) | 15.1 (N) | 471 (N) | |
| 6 | Stainless steel 316 | Metal | UNS S31600, annealed | 7916 (M) | 15.1 (N) | 485 (N) | |
| 7 | Copper, oxygen-free | Metal | C10100/C10200 | 8941 (H698) | 397 (N) | 389 (N) | Also used for PCB copper |
| 8 | Titanium Ti-6Al-4V | Metal | UNS R56400 | 4429 (M) | 7.4 (N) | — | cp only as a curve in M |
| 9 | Nickel alloy 718 | Metal | UNS N07718 | 8221 (M) | 9.7 (N) | — | k slightly extrapolated from data to 293 K |
| 10 | Magnesium alloy AZ31B | Metal | sheet/plate | 1769 (M) | — | — | k and cp only as curves in M |
| 11 | Lead | Metal | pure | 11350 (Z) | 35.4 (N) | 131 (D Q708, check) | |
| 12 | PTFE | Plastic | unfilled | 2150 (F) | 0.273 (N) | 1016 (N) | |
| 13 | Polycarbonate | Plastic | unfilled | 1200 (F) | 0.20 (F) | 1220 (F) | |
| 14 | PVC, rigid | Plastic | unplasticised | 1415 (F) | 0.19 (F) | 980 (F) | |
| 15 | Acrylic (PMMA) | Plastic | cast or extruded | 1175 (F) | 0.20 (F) | 1400 (F) | |
| 16 | Polypropylene | Plastic | homopolymer | 880 (F) | 0.15 (F) | 1880 (F) | |
| 17 | HDPE | Plastic | | 959 (F) | 0.43 (F) | 2000 (F) | |
| 18 | Polyurethane foam, rigid | Foam | closed-cell, 32 kg/m³ | 32 (N) | 0.039, CO2-blown (N) | 1512 (N) | k depends on blowing gas and ageing |
| 19 | Silicon | Electronics | single crystal, undoped | 2330 (Z) | 150 (D Q670, check) | 703 (D Q670, check) | |
| 20 | PCB copper | Electronics | = Copper, oxygen-free | 8941 (H698) | 397 (N) | 389 (N) | For explicitly modelled traces and planes |
| 21 | Borosilicate glass | Glass | low expansion | 2230 (H722) | 1.19 (H722) | 741 (H722) | 20 °C values interpolated from H's 0 and 200 °C data |
| 22 | Southern pine, 12 % moisture | Wood | specific gravity 0.54 | 605 (W) | 0.15 across grain, ≈ 0.27 along grain (W) | 1620 (W) | Conducts differently along and across the grain |
| 23 | Red oak, 12 % moisture | Wood | specific gravity 0.65 | 728 (W) | 0.18 across grain, ≈ 0.32 along grain (W) | 1620 (W) | As above |
| 24 | Aluminium 6063-T6 | Metal | UNS A96063 | 2713 (H694) | 201 at 25 °C (H694) | — | |
| 25 | Zinc | Metal | pure | 7133 (Z) | 120 (D Q758, check) | 388 (D Q758, check) | |
| 26 | Brass, cartridge (70/30) | Metal | C26000 | 8525 (H698) | 121 (H698) | — | |
| 27 | Phosphor bronze | Metal | C51000, wrought | 8858 (H698) | 69.2 (H698) | — | |
| 28 | Tin bronze | Metal | C90300, cast | 8802 (H698) | 74.8 (H698) | — | |
| 29 | Manganese bronze | Metal | C86500, cast | 8332 (M) | 86.5 (M) | 377 (M) | |
| 30 | Soda-lime glass | Glass | window/container | 2480 (H722, range 2460–2490) | 1.03 (H722) | 783 (H722) | 20 °C values interpolated |
| 31 | Fused silica | Glass | | 2200 (H722) | 1.49 (H722) | 699 (H722) | 20 °C values interpolated |
| 32 | ABS | Plastic | unfilled | 1050 (F) | 0.26 (F) | 1500 (F) | |
| 33 | Acetal (POM) | Plastic | unfilled | 1420 (F) | 0.23 (F) | 1370 (F) | Homopolymer or copolymer not stated |
| 34 | PEEK | Plastic | unfilled | 1310 (F) | 0.20 (F) | 1700 (F) | |
| 35 | Nylon 6 (PA6) | Plastic | unfilled | 1130 (F) | 0.24 (F) | 1550 (F) | Moisture state not stated; N's generic nylon gives k 0.338 |
| 36 | Nylon 66 (PA66) | Plastic | unfilled | 1140 (F) | 0.23 (F) | 1570 (F) | As above |
| 37 | Polyimide film | Plastic | | 1395 (F, generic polyimide) | 0.191 (N) | 747 (N) | |
| 38 | EPDM rubber | Elastomer | unfilled | 930 (F) | 0.20 (F) | 2000 (F) | Filled commercial parts are denser |
| 39 | Silicone rubber | Elastomer | unfilled | 970 (F) | 0.23 (F) | 1590 (F) | Filled commercial grades are denser |
| 40 | Concrete, normal weight | Building | | 2280 (B) | 1.8 (B) | 1040 (B) | |
| 41 | Gypsum board | Building | 12.7 mm | 930 (B) | 0.17 (B) | 1090 (B) | Type X and lightweight boards differ |
| 42 | FR-4 laminate (bare, no copper) | Electronics | G-10/FR-4 | 1820 (H700) | 0.60 through the board, 0.85 in-plane (N, G-10 data) | 977 (N, G-10 data) | Uses the through-board value until direction-dependent conductivity exists |

Until direction-dependent conductivity exists, wood uses its across-grain value.

## Missing: needs a redistributable source

| Solid | What is needed |
|---|---|
| Aluminium 6063 | Specific heat |
| Mineral wool | Density (varies 20–200 kg/m³) and specific heat (k = 0.036 from W) |
| Brass and bronzes (except manganese bronze) | Specific heat |
| Grey cast iron, SAC305 solder | All properties from a clean source |
| Alumina, silicon carbide | All properties (alumina: only a single-crystal specific heat found) |
| Common clay brick | All properties |
| Specific heat of Ti-6Al-4V and alloy 718; specific heat of 7075-T6; conductivity and specific heat of AZ31B | Values exist only as curves in M; need a tabulated source or careful digitising |

## Later

| Item | Needs |
|---|---|
| Emissivity | Stored per surface finish, not per material (aluminium ranges from about 0.03 polished to 0.86 black anodised); needed for radiation |
| Direction-dependent conductivity (wood, FR-4, carbon-fibre composite) | Three conductivities in a body's own axes; needed with heat transfer |
| Effective PCB | A calculator from copper layers and coverage, rather than a fixed material |
| Carbon-fibre composite (CFRP) | Direction-dependent conductivity and a clean source |
