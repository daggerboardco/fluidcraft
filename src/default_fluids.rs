//! The fluids of the read-only Default material library
//! (docs/materials/default-fluids.md): their names and groups, from
//! data/fluids/library.json, and each one's table, built into the binary.
//! scripts/generate_fluid_tables.py writes both from CoolProp, with the
//! primary literature behind each property ([`Fluid::sources`]).
use crate::materials::Source;
use serde::Deserialize;
use std::sync::OnceLock;

/// One fluid of the Default library and how its table was generated.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fluid {
    pub id: String,
    /// The name shown.
    pub name: String,
    /// One of [`GROUPS`].
    pub group: String,
    /// The CoolProp fluid the table comes from.
    pub source: String,
    /// The publications behind CoolProp's model of it, per property
    /// ("density", "dynamic_viscosity"); the same list as its table's.
    pub sources: Vec<Source>,
    pub coolprop_version: String,
    pub coolprop_revision: String,
    pub phase: String,
    pub single_phase_min_k: f64,
    pub single_phase_max_k: f64,
    /// The first and last sample temperatures.
    pub first_k: f64,
    pub last_k: f64,
    pub min_step_k: f64,
    pub max_step_k: f64,
    /// The largest relative difference between linear interpolation at an
    /// interval's midpoint and CoolProp's value there.
    pub max_midpoint_error_density: f64,
    pub max_midpoint_error_viscosity: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Library {
    schema_version: u32,
    pressure_pa: f64,
    /// The bound every table's midpoint errors keep within.
    max_midpoint_error: f64,
    fluids: Vec<Fluid>,
}

/// The groups, in the order they are listed.
pub const GROUPS: [&str; 5] = [
    "Gas",
    "Water and solutions",
    "Molten salt",
    "Liquid metal",
    "Fuel and solvent",
];

/// Each fluid's table by id. A test checks this list against library.json.
macro_rules! tables {
    ($($id:literal),* $(,)?) => {
        const TABLES: &[(&str, &str)] = &[
            $(($id, include_str!(concat!("../data/fluids/", $id, ".json")))),*
        ];
    };
}

tables!(
    "dry_air",
    "nitrogen",
    "oxygen",
    "carbon_dioxide",
    "helium",
    "hydrogen",
    "argon",
    "methane",
    "steam",
    "propane",
    "ammonia",
    "natural_gas",
    "water",
    "sea_water",
    "ethylene_glycol_30",
    "ethylene_glycol_50",
    "propylene_glycol_30",
    "propylene_glycol_50",
    "glycerol_50",
    "solar_salt",
    "liquid_sodium",
    "ethanol",
    "methanol",
    "n_heptane",
    "n_dodecane",
);

fn library() -> &'static Library {
    static LIBRARY: OnceLock<Library> = OnceLock::new();
    LIBRARY.get_or_init(|| {
        let library: Library = serde_json::from_str(include_str!("../data/fluids/library.json"))
            .expect("data/fluids/library.json is checked by the tests");
        assert!(
            library.schema_version == 1 && library.pressure_pa == 101_325.,
            "data/fluids/library.json: schema 1 at 101 325 Pa"
        );
        library
    })
}

/// The bound every table's midpoint interpolation errors keep within.
pub fn max_midpoint_error() -> f64 {
    library().max_midpoint_error
}

/// The Default library's fluids, in the order they are listed.
pub fn fluids() -> &'static [Fluid] {
    &library().fluids
}

/// The fluid with this id.
pub fn find(id: &str) -> Option<&'static Fluid> {
    fluids().iter().find(|f| f.id == id)
}

/// The JSON table of the fluid with this id.
pub fn table(id: &str) -> Option<&'static str> {
    TABLES.iter().find(|(t, _)| *t == id).map(|(_, json)| *json)
}

/// The ids, comma-separated, for messages.
pub fn ids() -> String {
    TABLES
        .iter()
        .map(|(id, _)| *id)
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::materials::{builtin, Definition};
    use std::path::Path;

    fn root() -> &'static Path {
        Path::new(env!("CARGO_MANIFEST_DIR"))
    }

    fn definition(id: &str) -> Definition {
        builtin(id).unwrap_or_else(|e| panic!("{id}: {e}"))
    }

    /// Density and dynamic viscosity of `id` at `celsius`.
    fn at(id: &str, celsius: f64) -> (f64, f64) {
        let s = definition(id).evaluate(celsius + 273.15, None).unwrap();
        (s.density_kg_m3, s.dynamic_viscosity_pa_s)
    }

    fn near(id: &str, what: &str, value: f64, reference: f64, tolerance: f64) {
        let off = (value - reference).abs() / reference;
        assert!(
            off <= tolerance,
            "{id} {what}: {value} is {:.2} % from {reference}",
            off * 100.
        );
    }

    #[test]
    fn the_index_and_the_built_in_tables_list_the_same_fluids() {
        let index: Vec<_> = fluids().iter().map(|f| f.id.as_str()).collect();
        let built: Vec<_> = TABLES.iter().map(|(id, _)| *id).collect();
        assert_eq!(index, built);
        let mut unique = index.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), index.len(), "ids are unique");
        assert_eq!(max_midpoint_error(), 0.005);
    }

    #[test]
    fn the_data_folder_holds_exactly_the_listed_tables() {
        let mut files: Vec<String> = std::fs::read_dir(root().join("data/fluids"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n != "library.json")
            .collect();
        files.sort();
        let mut listed: Vec<String> = fluids().iter().map(|f| format!("{}.json", f.id)).collect();
        listed.sort();
        assert_eq!(files, listed);
    }

    #[test]
    fn every_table_is_valid_and_matches_its_index_entry() {
        let bound = max_midpoint_error();
        for fluid in fluids() {
            let id = fluid.id.as_str();
            let d = definition(id);
            assert_eq!(d.id, id);
            assert!(
                GROUPS.contains(&fluid.group.as_str()),
                "{id}: {}",
                fluid.group
            );
            assert_eq!(d.phase, fluid.phase, "{id}");
            assert_eq!(d.pressure_pa, 101_325., "{id}");
            assert_eq!(d.single_phase_min_k, fluid.single_phase_min_k, "{id}");
            assert_eq!(d.single_phase_max_k, fluid.single_phase_max_k, "{id}");
            assert!(d.source.contains(&fluid.source), "{id}: {}", d.source);
            assert!(
                d.source
                    .starts_with(&format!("CoolProp 7.2.0 ({})", fluid.coolprop_revision)),
                "{id}: {}",
                d.source
            );
            assert_eq!(fluid.coolprop_version, "7.2.0");
            assert!(!fluid.source.starts_with("INCOMP::MPG2"), "{id}: MPG2");
            let first = &d.samples[0];
            let last = &d.samples[d.samples.len() - 1];
            assert_eq!(first.temperature_k, fluid.first_k, "{id}");
            assert_eq!(last.temperature_k, fluid.last_k, "{id}");
            for pair in d.samples.windows(2) {
                let step = pair[1].temperature_k - pair[0].temperature_k;
                assert!(step > 0., "{id}: temperatures increase");
                assert!(
                    step <= fluid.max_step_k + 1e-9 && step >= fluid.min_step_k - 1e-9,
                    "{id}: step {step}"
                );
            }
            for s in &d.samples {
                for v in [s.density_kg_m3, s.dynamic_viscosity_pa_s] {
                    assert!(v.is_finite() && v > 0., "{id}: {v}");
                }
            }
            // Evaluation, which checks the table, works at both ends.
            for t in [first.temperature_k, last.temperature_k] {
                assert!(d.evaluate(t, None).is_ok(), "{id} at {t} K");
            }
            assert!(fluid.max_midpoint_error_density <= bound, "{id}");
            assert!(fluid.max_midpoint_error_viscosity <= bound, "{id}");
            // A gas is light and a liquid dense; a wrong phase shows here.
            let gas = d.phase == "gas";
            for s in &d.samples {
                assert_eq!(s.density_kg_m3 < 50., gas, "{id} at {}", s.temperature_k);
            }
        }
    }

    /// The properties every Default fluid gives, as its sources name them.
    const PROPERTIES: [&str; 2] = ["density", "dynamic_viscosity"];

    #[test]
    fn every_fluid_cites_a_source_for_each_property() {
        for fluid in fluids() {
            let id = fluid.id.as_str();
            // The index and the table built into the binary agree.
            assert_eq!(definition(id).sources, fluid.sources, "{id}");
            for property in PROPERTIES {
                let cited: Vec<_> = fluid
                    .sources
                    .iter()
                    .filter(|s| s.property == property)
                    .collect();
                assert!(!cited.is_empty(), "{id}: no source for {property}");
                for s in cited {
                    for text in [&s.key, &s.short, &s.citation] {
                        assert!(!text.trim().is_empty(), "{id} {property}: {s:?}");
                    }
                    // "Name (2006b)": the citation gives the year, 2006.
                    let year = s.short.rsplit('(').next().unwrap_or_default();
                    let year: String = year.chars().take_while(char::is_ascii_digit).collect();
                    assert_eq!(year.len(), 4, "{id}: a year in {}", s.short);
                    assert!(
                        s.citation.contains(&format!("({year})")),
                        "{id}: the citation has the year of {}",
                        s.short
                    );
                    assert!(
                        s.doi.as_ref().is_none_or(|d| d.starts_with("10.")),
                        "{id}: {s:?}"
                    );
                }
            }
            assert!(
                fluid
                    .sources
                    .iter()
                    .all(|s| PROPERTIES.contains(&s.property.as_str())),
                "{id}"
            );
        }
        let water = find("water").unwrap();
        assert_eq!(water.sources[0].short, "Wagner and Pruß (2002)");
        assert_eq!(water.sources[0].doi.as_deref(), Some("10.1063/1.1461829"));
        assert_eq!(water.sources[1].property, "dynamic_viscosity");
        assert_eq!(water.sources[1].key, "Huber-JPCRD-2009");
    }

    #[test]
    fn liquid_sodium_follows_the_argonne_correlations() {
        // CoolProp's sodium data names no source; its points are the values
        // of Fink and Leibowitz (1995), ANL/RE-95/2, which the table cites:
        // density, section 1.3.1, Eq. (1); viscosity, section 2.2, Eq. (1).
        let fluid = find("liquid_sodium").unwrap();
        assert!(fluid
            .sources
            .iter()
            .all(|s| s.doi.as_deref() == Some("10.2172/94649")));
        let rho = |t: f64| {
            let x = 1. - t / 2503.7;
            219. + 275.32 * x + 511.58 * x.sqrt()
        };
        let mu = |t: f64| (-6.4406 - 0.3958 * t.ln() + 556.835 / t).exp();
        // CoolProp's points (dev/incompressible_liquids/CPIncomp/
        // PureFluids.py, LiquidSodium) in the table's range are the report's
        // values, rounded to the digits given.
        let points = [
            (400., 919., 5.99e-4),
            (500., 897., 4.15e-4),
            (600., 874., 3.21e-4),
            (700., 852., 2.64e-4),
            (800., 828., 2.27e-4),
            (900., 805., 2.01e-4),
            (1000., 781., 1.81e-4),
        ];
        for (t, density, viscosity) in points {
            assert!((rho(t) - density).abs() <= 0.5, "density at {t} K");
            assert!((mu(t) - viscosity).abs() <= 0.005e-4, "viscosity at {t} K");
        }
        // The table is CoolProp's fit of those points: within 0.9 % of the
        // report's density and 2.1 % of its viscosity.
        for s in &definition("liquid_sodium").samples {
            let t = s.temperature_k;
            near(
                "liquid_sodium",
                &format!("density at {t} K"),
                s.density_kg_m3,
                rho(t),
                0.009,
            );
            near(
                "liquid_sodium",
                &format!("viscosity at {t} K"),
                s.dynamic_viscosity_pa_s,
                mu(t),
                0.021,
            );
        }
    }

    /// A fluid's "Upstream source" cell in docs/materials/default-fluids.md:
    /// the short forms, by property unless one list serves both.
    fn upstream(fluid: &Fluid) -> String {
        if fluid.source.ends_with(".mix") {
            return "Its components' models in CoolProp's mixture model; see \
                    [References](#natural-gas-typical)"
                .into();
        }
        let shorts = |property: &str| {
            fluid
                .sources
                .iter()
                .filter(|s| s.property == property)
                .map(|s| s.short.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let (rho, mu) = (shorts(PROPERTIES[0]), shorts(PROPERTIES[1]));
        if rho == mu {
            rho
        } else {
            format!("ρ: {rho}; μ: {mu}")
        }
    }

    /// The References entry of a source.
    fn reference(s: &Source) -> String {
        let link = match (&s.doi, &s.url) {
            (Some(doi), _) => format!(" doi:[{doi}](https://doi.org/{doi})"),
            (None, Some(url)) => format!(" <{url}>"),
            (None, None) => String::new(),
        };
        format!("- **{}**: {}{link}", s.short, s.citation)
    }

    #[test]
    fn the_document_cites_every_source() {
        let text =
            std::fs::read_to_string(root().join("docs/materials/default-fluids.md")).unwrap();
        let references = text
            .split("\n## References")
            .nth(1)
            .expect("a References section");
        let references = references.split("\n## ").next().unwrap();
        let lines: Vec<&str> = references.lines().collect();
        let mut listed = Vec::new();
        for fluid in fluids() {
            for s in &fluid.sources {
                assert!(
                    lines.contains(&reference(s).as_str()),
                    "{}: References lacks\n{}",
                    fluid.id,
                    reference(s)
                );
                listed.push(reference(s));
            }
        }
        // Nothing else is listed.
        let entries: Vec<&str> = lines
            .iter()
            .copied()
            .filter(|l| l.starts_with("- **"))
            .collect();
        listed.sort();
        listed.dedup();
        assert_eq!(
            entries.len(),
            listed.len(),
            "References lists only the cited sources, once"
        );
        // Natural gas's sources, by property, under its own heading.
        let gas = references
            .split("### Natural gas (typical)")
            .nth(1)
            .unwrap();
        let gas = gas.split("\n### ").next().unwrap();
        for s in &find("natural_gas").unwrap().sources {
            assert!(gas.contains(&s.short), "natural gas: {}", s.short);
        }
    }

    /// The "First version" table's CoolProp rows: (name, group, source,
    /// upstream source, range in °C).
    #[allow(clippy::type_complexity)]
    fn documented() -> Vec<(String, String, String, String, (f64, f64))> {
        let text =
            std::fs::read_to_string(root().join("docs/materials/default-fluids.md")).unwrap();
        let section = text
            .split("## First version")
            .nth(1)
            .unwrap()
            .split("\n## ")
            .next()
            .unwrap();
        let number = |s: &str| s.trim().replace('−', "-").parse::<f64>().unwrap();
        section
            .lines()
            .filter_map(|line| {
                let cells: Vec<&str> = line.split('|').map(str::trim).collect();
                let source = cells.get(4)?.trim_matches('`');
                if !(source.starts_with("HEOS::") || source.starts_with("INCOMP::")) {
                    return None;
                }
                let range = cells[6]
                    .strip_suffix(" °C")
                    .unwrap_or_else(|| panic!("{line}"));
                let (low, high) = range.split_once(" to ").unwrap();
                Some((
                    cells[2].to_owned(),
                    cells[3].to_owned(),
                    source.to_owned(),
                    cells[5].to_owned(),
                    (number(low), number(high)),
                ))
            })
            .collect()
    }

    #[test]
    fn the_documented_list_and_ranges_match_the_tables() {
        let rows = documented();
        assert_eq!(
            rows.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(),
            fluids().iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
            "docs/materials/default-fluids.md lists the same fluids, in the same order"
        );
        for ((name, group, source, cited, (low, high)), fluid) in rows.iter().zip(fluids()) {
            assert_eq!(group, &fluid.group, "{name}");
            assert_eq!(source, &fluid.source, "{name}");
            assert_eq!(cited, &upstream(fluid), "{name}: Upstream source");
            // The document gives whole degrees.
            assert!((fluid.first_k - 273.15 - low).abs() <= 0.5, "{name}: {low}");
            assert!(
                (fluid.last_k - 273.15 - high).abs() <= 0.5,
                "{name}: {high}"
            );
        }
    }

    #[test]
    fn water_matches_the_reference_values_at_20_c() {
        // IAPWS-95 density; ISO/TR 3666 viscosity, 1.0016 mPa·s.
        let (rho, mu) = at("water", 20.);
        near("water", "density", rho, 998.2, 0.001);
        near("water", "viscosity", mu, 1.0016e-3, 0.01);
    }

    #[test]
    fn gases_are_ideal_far_from_condensing() {
        // Far from condensing each gas's density is p M / (R T) within 0.5 %.
        const R: f64 = 8.314_462_618;
        let molar_mass = [
            ("nitrogen", 28.0134e-3),
            ("oxygen", 31.9988e-3),
            ("carbon_dioxide", 44.0095e-3),
            ("helium", 4.002_602e-3),
            ("hydrogen", 2.015_88e-3),
            ("argon", 39.948e-3),
            ("methane", 16.0425e-3),
            ("steam", 18.015_28e-3),
            ("propane", 44.0956e-3),
            ("ammonia", 17.030_52e-3),
        ];
        for (id, m) in molar_mass {
            // Steam is still 0.5 % from ideal at 200 °C; at 400 °C it is not.
            let celsius = if id == "steam" { 400. } else { 200. };
            let (rho, _) = at(id, celsius);
            near(
                id,
                "density",
                rho,
                101_325. * m / (R * (celsius + 273.15)),
                0.005,
            );
        }
    }

    #[test]
    fn viscosities_match_published_values() {
        // Gases at 300 K, within 2 %: published dilute-gas viscosities
        // (µPa·s): N2 17.9, He 19.9, Ar 22.7, CO2 15.0, H2 8.9, CH4 11.2.
        for (id, mu) in [
            ("nitrogen", 17.9e-6),
            ("helium", 19.9e-6),
            ("argon", 22.7e-6),
            ("carbon_dioxide", 15.0e-6),
            ("hydrogen", 8.9e-6),
            ("methane", 11.2e-6),
        ] {
            near(id, "viscosity", at(id, 26.85).1, mu, 0.02);
        }
        // More gases at 300 K, within 2 % (µPa·s; Incropera and DeWitt,
        // Table A.4): O2 20.72, NH3 10.15; propane 8.2 (Vogel et al. 1998).
        for (id, mu) in [
            ("oxygen", 20.72e-6),
            ("ammonia", 10.15e-6),
            ("propane", 8.2e-6),
        ] {
            near(id, "viscosity", at(id, 26.85).1, mu, 0.02);
        }
        // Steam at 400 °C and 1 atm: 24.4 µPa·s (IAPWS 2008 formulation).
        near("steam", "viscosity", at("steam", 400.).1, 24.4e-6, 0.02);
        // Natural gas, 95 % methane by mole, is close to methane at 300 K.
        near(
            "natural_gas",
            "viscosity",
            at("natural_gas", 26.85).1,
            11.2e-6,
            0.03,
        );
        // Liquids at 25 °C, within 3 % (mPa·s): ethanol 1.074, methanol 0.544,
        // n-heptane 0.387, n-dodecane 1.383.
        for (id, mu) in [
            ("ethanol", 1.074e-3),
            ("methanol", 0.544e-3),
            ("n_heptane", 0.387e-3),
            ("n_dodecane", 1.383e-3),
        ] {
            near(id, "viscosity", at(id, 25.).1, mu, 0.03);
        }
        // Glycerol 50 % by mass at 20 °C: 6.00 mPa·s and 1126 kg/m³
        // (Segur and Oberstar 1951).
        let (rho, mu) = at("glycerol_50", 20.);
        near("glycerol_50", "viscosity", mu, 6.00e-3, 0.03);
        near("glycerol_50", "density", rho, 1126., 0.002);
        // Sea water, 35 g/kg, at 20 °C: 1024.8 kg/m³, 1.08 mPa·s (ITTC 2011).
        let (rho, mu) = at("sea_water", 20.);
        near("sea_water", "density", rho, 1024.8, 0.002);
        near("sea_water", "viscosity", mu, 1.08e-3, 0.02);
        // Solar salt at 400 °C, from its correlations (Zavoico 2001):
        // 2090 − 0.636 T kg/m³ and 1.776 mPa·s. Not the NaK alloy, which is
        // about twice as light (~750 kg/m³).
        let (rho, mu) = at("solar_salt", 400.);
        near("solar_salt", "density", rho, 2090. - 0.636 * 400., 0.001);
        near("solar_salt", "viscosity", mu, 1.776e-3, 0.01);
    }

    #[test]
    fn glycol_solutions_are_more_viscous_than_water() {
        // MPG2, about ten times too thin, would fail this.
        for (id, factor) in [
            ("ethylene_glycol_30", 1.8),
            ("ethylene_glycol_50", 3.),
            ("propylene_glycol_30", 2.),
            ("propylene_glycol_50", 5.),
        ] {
            let mu = at(id, 20.).1;
            assert!(mu > factor * 1.0016e-3, "{id}: {mu}");
            assert!(mu < 10. * 1.0016e-3, "{id}: {mu}");
        }
    }

    /// Checks density and viscosity of `id` at `celsius` against a reference,
    /// each within its own relative tolerance.
    fn anchor(id: &str, celsius: f64, (rho, rho_tol): (f64, f64), (mu, mu_tol): (f64, f64)) {
        let (density, viscosity) = at(id, celsius);
        near(
            id,
            &format!("density at {celsius:.1} °C"),
            density,
            rho,
            rho_tol,
        );
        near(
            id,
            &format!("viscosity at {celsius:.1} °C"),
            viscosity,
            mu,
            mu_tol,
        );
    }

    #[test]
    fn solutions_match_reference_values_at_two_temperatures() {
        // The tables come from the Melinder (2010) fits in CoolProp. These
        // anchors use references that are independent of those fits.
        //
        // Ethylene glycol, by mass: a glycol manufacturer's engineering guide
        // gives log10 μ = A − B/(x + C) and a specific-gravity polynomial per
        // temperature (0, 50 and 150 °F here; water at 60 °F is 999.0 kg/m³).
        // A second manufacturer's tables disagree with it by up to about 8 %
        // at the cold end, so viscosity is held to 8 %. The two agree on
        // density to 0.15 %, so density is held to 0.5 %.
        let f = |fahrenheit: f64| (fahrenheit - 32.) / 1.8;
        anchor(
            "ethylene_glycol_30",
            f(50.),
            (1043.4, 0.005),
            (2.836e-3, 0.08),
        );
        anchor(
            "ethylene_glycol_30",
            f(150.),
            (1014.9, 0.005),
            (0.764e-3, 0.08),
        );
        anchor(
            "ethylene_glycol_50",
            f(0.),
            (1082.5, 0.005),
            (19.97e-3, 0.08),
        );
        anchor(
            "ethylene_glycol_50",
            f(150.),
            (1036.3, 0.005),
            (1.180e-3, 0.08),
        );
        // Propylene glycol: a manufacturer's tables for an inhibited fluid
        // (by volume: within 0.1 point of the mass fraction at 50 %, 0.6 point at 30 %).
        // Viscosity is held to the same 8 % spread as ethylene glycol. Its few
        // per cent of inhibitors make it about 0.5 % denser than the pure
        // solution, so density is held to 1 %.
        anchor("propylene_glycol_30", 0., (1037.4, 0.01), (7.07e-3, 0.08));
        anchor("propylene_glycol_30", 40., (1019.6, 0.01), (1.63e-3, 0.08));
        anchor("propylene_glycol_50", 40., (1032.1, 0.01), (3.10e-3, 0.08));
        // Below −10 °C the 50 % table runs high: +10 % at −10 °C and +20 % at
        // −25 °C against this reference, as docs/materials/default-fluids.md
        // says. This anchor is held to 12 % so that the cold end cannot get
        // worse unnoticed; the tolerance is the known gap, not the spread.
        anchor(
            "propylene_glycol_50",
            -10.,
            (1058.0, 0.01),
            (34.51e-3, 0.12),
        );
        // Glycerol 50 % by mass: viscosity from the Cheng (2008) correlation,
        // fitted to Segur and Oberstar (1951) (it gives their 6.00 mPa·s at
        // 20 °C), and density from the Volk and Kähler (2018) correlation
        // (1125.8 kg/m³ at 20 °C, against their 1126). The table is 5.9 % low
        // in viscosity at 0 °C, so viscosity is held to the glycols' 8 % and
        // density, which agrees within 0.1 %, to 0.3 %.
        anchor("glycerol_50", 0., (1134.8, 0.003), (14.58e-3, 0.08));
        anchor("glycerol_50", 40., (1115.7, 0.003), (3.111e-3, 0.08));
    }

    #[test]
    fn an_unknown_fluid_lists_the_ids() {
        let error = builtin("not_a_fluid").unwrap_err().to_string();
        assert!(error.starts_with("unknown fluid; available: dry_air, nitrogen"));
        assert!(error.ends_with("n_dodecane"), "{error}");
    }
}
