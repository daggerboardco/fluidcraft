use super::*;

fn keys(list: &[&str]) -> Vec<String> {
    list.iter().map(|k| k.to_string()).collect()
}

fn default(kind: MaterialType, id: &str) -> Material {
    lookup(&reference(Library::Default, kind, id)).unwrap()
}

#[test]
fn the_default_library_has_the_default_fluids_by_group_and_42_solids() {
    let fluids = materials(Library::Default, MaterialType::Fluid);
    // Every Default fluid (#66), group by group.
    assert_eq!(fluids.len(), crate::default_fluids::fluids().len());
    assert_eq!(fluids.len(), 25);
    let groups: Vec<Option<&str>> = grouped(&fluids).into_iter().map(|(g, _)| g).collect();
    let expected: Vec<Option<&str>> = crate::default_fluids::GROUPS.map(Some).to_vec();
    assert_eq!(groups, expected);
    let water = default(MaterialType::Fluid, "water");
    assert_eq!(water.name, "Water");
    assert_eq!(group(&water), Some("Water and solutions"));
    assert_eq!(
        group(&default(MaterialType::Fluid, "n_dodecane")),
        Some("Fuel and solvent")
    );
    assert_eq!(fluid_name("dry_air"), "Dry air");
    // Edit material still offers Water first.
    assert_eq!(
        first_choice(Library::Default, MaterialType::Fluid).as_deref(),
        Some("default/fluid/water")
    );
    let solids = materials(Library::Default, MaterialType::Solid);
    assert_eq!(solids.len(), 42);
    // Solids have no fluid group: one run, no heading.
    assert_eq!(grouped(&solids).len(), 1);
    assert_eq!(grouped(&solids)[0].0, None);
    let aluminium = &solids[0];
    assert_eq!(aluminium.reference, "default/solid/aluminium-6061-t6");
    assert_eq!(aluminium.name, "Aluminium 6061-T6");
    let solid = aluminium.solid().unwrap();
    assert_eq!(solid.density_kg_m3.value, 2713.0);
    assert_eq!(solid.conductivity_w_m_k.as_ref().unwrap().value, 154.0);
    // Each solid carries the citation of every source it uses.
    assert_eq!(
        solid.sources.keys().map(String::as_str).collect::<Vec<_>>(),
        ["M", "N"]
    );
    // Every value links to its source: the source's link, or the item
    // its cell names (docs/materials/default-solids.md).
    for material in materials(Library::Default, MaterialType::Solid) {
        let solid = material.solid().unwrap();
        let values = [
            Some(&solid.density_kg_m3),
            solid.conductivity_w_m_k.as_ref(),
            solid.specific_heat_j_kg_k.as_ref(),
        ];
        for v in values.into_iter().flatten() {
            let source = &solid.sources[&v.source];
            assert!(!source.source.trim().is_empty(), "{}: {}", solid.id, v.text);
            assert!(
                source.link.starts_with("https://"),
                "{}: {}",
                solid.id,
                v.text
            );
            assert!(
                v.url.starts_with("https://") && !v.url.contains('{'),
                "{}: {} links to {}",
                solid.id,
                v.text,
                v.url
            );
        }
    }
    let silicon = default(MaterialType::Solid, "silicon");
    let silicon = silicon.solid().unwrap();
    assert_eq!(
        silicon.conductivity_w_m_k.as_ref().unwrap().url,
        "https://www.wikidata.org/wiki/Q670"
    );
    // Gaps stay empty: magnesium alloy has density only.
    let magnesium = default(MaterialType::Solid, "magnesium-alloy-az31b");
    let magnesium = magnesium.solid().unwrap();
    assert!(magnesium.conductivity_w_m_k.is_none() && magnesium.specific_heat_j_kg_k.is_none());
    // Every Default record passes the checks a saved Local copy must pass.
    for material in default_library() {
        assert!(material.check(), "{}", material.reference);
    }
    assert!(materials(Library::MyMaterials, MaterialType::Fluid).is_empty());
    assert!(materials(Library::MyMaterials, MaterialType::Solid).is_empty());
}

#[test]
fn every_body_starts_unassigned() {
    let study = StudyMaterials::default();
    let bodies = keys(&["body", "flow_box"]);
    assert_eq!(study.unassigned(&bodies).len(), 2);
    assert!(study.scenario_fluid().is_none());
    assert_eq!(study.environment.pressure_pa, 101_325.0);
    assert_eq!(study.environment.temperature_k, 293.15);
}

#[test]
fn a_scenario_has_one_fluid_and_unused_local_copies_are_dropped() {
    let mut study = StudyMaterials::default();
    let all = keys(&["a", "b", "c"]);
    let water = default(MaterialType::Fluid, "water");
    let air = default(MaterialType::Fluid, "dry_air");
    let steel = default(MaterialType::Solid, "stainless-steel-304");
    assert_eq!(
        study.assign(&keys(&["a", "b"]), &water).also,
        Vec::<String>::new()
    );
    study.assign(&keys(&["c"]), &steel);
    assert_eq!(study.locals().count(), 2);
    // Air on a: b had water too and moves to air; the solid stays.
    assert_eq!(study.would_reassign(&air, &keys(&["a"]), &all), ["b"]);
    assert!(study.would_reassign(&steel, &keys(&["a"]), &all).is_empty());
    assert_eq!(study.assign(&keys(&["a"]), &air).also, ["b"]);
    assert_eq!(study.reference_of("a"), Some("default/fluid/dry_air"));
    assert_eq!(study.reference_of("b"), Some("default/fluid/dry_air"));
    assert_eq!(
        study.reference_of("c"),
        Some("default/solid/stainless-steel-304")
    );
    assert_eq!(study.scenario_fluid().unwrap().name, "Dry air");
    // Water is used by no body any more: its Local copy is gone.
    let locals: Vec<&str> = study.locals().map(|m| m.reference.as_str()).collect();
    assert_eq!(
        locals,
        ["default/fluid/dry_air", "default/solid/stainless-steel-304"]
    );
    assert_eq!(study.fluid_bodies(&all), [&all[0], &all[1]]);
    // A solid on every body leaves no fluid.
    study.assign(&all, &steel);
    assert!(study.scenario_fluid().is_none());
    assert_eq!(study.locals().count(), 1);
}

#[test]
fn the_saved_form_round_trips_exactly() {
    let mut study = StudyMaterials::at(310.0);
    study.environment.pressure_pa = 200_000.0;
    study.assign(&keys(&["body"]), &default(MaterialType::Fluid, "water"));
    study.assign(&keys(&["part:2"]), &default(MaterialType::Solid, "lead"));
    let value = study.value();
    assert_eq!(value["assignments"]["body"], "default/fluid/water");
    assert_eq!(value["local"]["default/fluid/water"]["type"], "fluid");
    assert_eq!(value["local"]["default/fluid/water"]["library"], "default");
    assert_eq!(value["local"]["default/fluid/water"]["name"], "Water");
    assert_eq!(
        value["local"]["default/solid/lead"]["data"]["density_kg_m3"]["value"],
        11350.0
    );
    let text = serde_json::to_string(&value).unwrap();
    let back = StudyMaterials::from_value(&serde_json::from_str(&text).unwrap());
    assert_eq!(back, study);
}

/// A study keeps its Local copy: after the library changes, opening it
/// gives the same values, and a new assignment of the same material keeps
/// the study's copy too.
#[test]
fn a_study_opens_with_its_local_copy_after_the_library_changes() {
    let mut study = StudyMaterials::default();
    study.assign(&keys(&["body"]), &default(MaterialType::Fluid, "water"));
    let saved = study.value().to_string();
    let before = study
        .scenario_fluid()
        .unwrap()
        .fluid_at(293.15)
        .unwrap()
        .unwrap();
    edit_library_for_tests(Some(Box::new(|m: &mut Material| {
        if let MaterialData::Fluid(d) = &mut m.data {
            for s in &mut d.samples {
                s.density_kg_m3 *= 2.0;
            }
        }
    })));
    let changed = lookup("default/fluid/water").unwrap();
    assert_ne!(
        changed.fluid_at(293.15).unwrap().unwrap().density_kg_m3,
        before.density_kg_m3,
        "the hook changed the library"
    );
    let mut reopened = StudyMaterials::from_value(&serde_json::from_str(&saved).unwrap());
    let after = reopened
        .scenario_fluid()
        .unwrap()
        .fluid_at(293.15)
        .unwrap()
        .unwrap();
    assert_eq!(after.density_kg_m3, before.density_kg_m3);
    assert_eq!(after.dynamic_viscosity_pa_s, before.dynamic_viscosity_pa_s);
    reopened.assign(&keys(&["flow_box"]), &changed);
    let again = reopened
        .material_of("flow_box")
        .unwrap()
        .fluid_at(293.15)
        .unwrap()
        .unwrap();
    assert_eq!(again.density_kg_m3, before.density_kg_m3);
    edit_library_for_tests(None);
}

#[test]
fn malformed_saved_entries_are_ignored_never_trusted() {
    let mut study = StudyMaterials::default();
    study.assign(&keys(&["body"]), &default(MaterialType::Fluid, "water"));
    study.assign(&keys(&["solid"]), &default(MaterialType::Solid, "lead"));
    let good = study.value();
    let read = |edit: &dyn Fn(&mut Value)| {
        let mut value = good.clone();
        edit(&mut value);
        StudyMaterials::from_value(&value)
    };
    // Not an object at all, or a newer version: nothing assigned.
    assert_eq!(
        StudyMaterials::from_value(&json!("text")),
        StudyMaterials::default()
    );
    assert_eq!(
        read(&|v| v["version"] = json!(2)),
        StudyMaterials::default()
    );
    // An Environment out of range takes the default.
    for bad in [json!(-1.0), json!(0.0), json!(1e12), json!("x")] {
        let s = read(&|v| v["environment"]["pressure_pa"] = bad.clone());
        assert_eq!(s.environment, Environment::default(), "{bad}");
    }
    // A damaged fluid table: the Local copy and its body's assignment go.
    let s = read(&|v| v["local"]["default/fluid/water"]["data"]["samples"] = json!([]));
    assert!(s.material_of("body").is_none());
    assert!(s.material_of("solid").is_some());
    // Unknown fields, a reference that disagrees with the record, a
    // negative density, a missing Local copy.
    let s = read(&|v| v["local"]["default/fluid/water"]["extra"] = json!(1));
    assert!(s.material_of("body").is_none());
    let s = read(&|v| {
        let copy = v["local"]["default/solid/lead"].clone();
        v["local"]["default/fluid/lead"] = copy;
        v["assignments"]["solid"] = json!("default/fluid/lead");
    });
    assert!(s.material_of("solid").is_none());
    let s =
        read(&|v| v["local"]["default/solid/lead"]["data"]["density_kg_m3"]["value"] = json!(-5));
    assert!(s.material_of("solid").is_none());
    let s = read(&|v| v["assignments"]["other"] = json!("default/fluid/dry_air"));
    assert!(s.material_of("other").is_none());
    // Too long a key, too many assignments.
    let long = "x".repeat(MAX_KEY + 1);
    let s = read(&|v| v["assignments"][long.as_str()] = json!("default/fluid/water"));
    assert!(s.material_of(&long).is_none());
    let s = read(&|v| {
        for i in 0..MAX_ASSIGNMENTS * 2 {
            v["assignments"][format!("part:{i}")] = json!("default/solid/lead");
        }
    });
    assert_eq!(s.assignments().count(), MAX_ASSIGNMENTS);
    // Two fluids: the first body's (in key order) is kept, the other body
    // is Unassigned.
    let s = read(&|v| {
        let mut air = serde_json::to_value(LocalCopy {
            library: Library::Default,
            name: "Dry air".into(),
            data: default(MaterialType::Fluid, "dry_air").data,
        })
        .unwrap();
        std::mem::swap(&mut v["local"]["default/fluid/dry_air"], &mut air);
        v["assignments"]["a-first"] = json!("default/fluid/dry_air");
    });
    assert_eq!(s.reference_of("a-first"), Some("default/fluid/dry_air"));
    assert!(s.material_of("body").is_none());
}

#[test]
fn a_document_from_before_materials_assigns_its_fluid_and_temperature() {
    let s = StudyMaterials::from_legacy(Some("dry_air"), Some(300.0), &keys(&["body"]));
    assert_eq!(s.reference_of("body"), Some("default/fluid/dry_air"));
    assert_eq!(s.environment.temperature_k, 300.0);
    assert_eq!(s.legacy_fluid_id(), Some("dry_air"));
    // No fluid saved: water, as older versions read it.
    let s = StudyMaterials::from_legacy(None, None, &keys(&["body"]));
    assert_eq!(s.legacy_fluid_id(), Some("water"));
    assert_eq!(s.environment.temperature_k, 293.15);
    // An unknown fluid assigns nothing; a bad temperature keeps 20 °C.
    let s = StudyMaterials::from_legacy(Some("no_such_fluid"), Some(-3.0), &keys(&["body"]));
    assert!(s.scenario_fluid().is_none());
    assert_eq!(s.environment.temperature_k, 293.15);
}

#[test]
fn outside_its_data_a_fluid_names_its_range_and_the_end_used() {
    let water = default(MaterialType::Fluid, "water");
    assert!(water.outside_data(293.15).is_none());
    let out = water.outside_data(400.0).unwrap();
    assert_eq!(out.name, "Water");
    assert_eq!(
        (out.low_k, out.high_k, out.used_k),
        (278.15, 368.15, 368.15)
    );
    let snapshot = water.fluid_at(400.0).unwrap().unwrap();
    assert_eq!(snapshot.temperature_k, 368.15);
    assert_eq!(snapshot.environment_temperature_k, Some(400.0));
    assert!(default(MaterialType::Solid, "lead")
        .outside_data(400.0)
        .is_none());
}

/// #147 with #149: a study saved before bodies were pieces assigned the
/// whole model's material to `body`. Once the model reads as several
/// bodies that key has no row: its material goes to each body that has
/// none (a body's own assignment is kept), and the key goes. All or
/// nothing: with no room for every body, nothing changes.
#[test]
fn the_whole_models_material_becomes_each_bodys() {
    let water = default(MaterialType::Fluid, "water");
    let steel = default(MaterialType::Solid, "stainless-steel-304");
    let bodies = keys(&["body:1", "body:2", "body:3"]);
    let mut study = StudyMaterials::default();
    study.assign(&keys(&["body"]), &water);
    study.assign(&keys(&["body:2"]), &steel);
    assert!(study.migrate_key("body", &bodies));
    assert_eq!(study.reference_of("body"), None);
    assert_eq!(study.reference_of("body:1"), Some("default/fluid/water"));
    assert_eq!(
        study.reference_of("body:2"),
        Some("default/solid/stainless-steel-304")
    );
    assert_eq!(study.reference_of("body:3"), Some("default/fluid/water"));
    assert!(study.local("default/fluid/water").is_some());
    // Nothing to move: no change.
    let before = study.clone();
    assert!(!study.migrate_key("body", &bodies));
    assert!(!study.migrate_key("body", &[]));
    assert_eq!(study, before);
    // No room for every body: the whole model keeps its material.
    let mut full = StudyMaterials::default();
    full.assign(&keys(&["body"]), &steel);
    let others: Vec<String> = (0..MAX_ASSIGNMENTS - 2)
        .map(|n| format!("other {n}"))
        .collect();
    full.assign(&others, &steel);
    assert_eq!(full.assignments().count(), MAX_ASSIGNMENTS - 1);
    let before = full.clone();
    assert!(!full.migrate_key("body", &bodies));
    assert_eq!(full, before);
    // Room for exactly every body.
    let two = keys(&["body:1", "body:2"]);
    assert!(full.migrate_key("body", &two));
    assert_eq!(full.assignments().count(), MAX_ASSIGNMENTS);
    assert_eq!(full.reference_of("body"), None);
}

#[test]
fn a_solid_saved_before_source_links_still_loads() {
    let lead = default(MaterialType::Solid, "lead");
    let mut value = serde_json::to_value(lead.solid().unwrap()).unwrap();
    // As a Local copy written before values and sources had links.
    for (_, source) in value["sources"].as_object_mut().unwrap() {
        source.as_object_mut().unwrap().remove("link");
    }
    for property in [
        "density_kg_m3",
        "conductivity_w_m_k",
        "specific_heat_j_kg_k",
    ] {
        let v = value[property].as_object_mut().unwrap();
        v.remove("item");
        v.remove("url");
    }
    let old: Solid = serde_json::from_value(value).unwrap();
    assert_eq!(old.density_kg_m3.url, "");
    assert_eq!(old.specific_heat_j_kg_k.as_ref().unwrap().item, "");
    let copy = Material {
        data: MaterialData::Solid(Box::new(old)),
        ..lead.clone()
    };
    assert!(copy.check());
}

#[test]
fn a_fluid_with_too_many_sources_fails_the_check() {
    let mut water = default(MaterialType::Fluid, "water");
    let MaterialData::Fluid(definition) = &mut water.data else {
        panic!("water is a fluid")
    };
    assert!(!definition.sources.is_empty());
    let first = definition.sources[0].clone();
    definition.sources = vec![first; 65];
    assert!(!water.check());
}

/// The Local copy format of the build before the Default library recorded
/// sources and links (master before #66): every struct refuses unknown
/// fields, so a copy carrying `sources`, `item`, `url` or `link` would be
/// dropped there and its bodies opened Unassigned.
mod before_sources {
    use serde::Deserialize;
    use std::collections::BTreeMap;

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)]
    pub struct Sample {
        temperature_k: f64,
        density_kg_m3: f64,
        dynamic_viscosity_pa_s: f64,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)]
    pub struct Definition {
        schema_version: u32,
        id: String,
        composition: String,
        source: String,
        redistribution: String,
        phase: String,
        pressure_pa: f64,
        single_phase_min_k: f64,
        single_phase_max_k: f64,
        samples: Vec<Sample>,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)]
    pub struct SolidValue {
        value: f64,
        source: String,
        qualifier: String,
        source_note: String,
        check: bool,
        text: String,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)]
    pub struct SolidSource {
        source: String,
        licence: String,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)]
    pub struct Solid {
        number: u32,
        id: String,
        name: String,
        group: String,
        grade: String,
        density_kg_m3: SolidValue,
        conductivity_w_m_k: Option<SolidValue>,
        specific_heat_j_kg_k: Option<SolidValue>,
        notes: String,
        check: bool,
        #[serde(default)]
        sources: BTreeMap<String, SolidSource>,
    }

    #[derive(Deserialize)]
    #[serde(tag = "type", content = "data", rename_all = "snake_case")]
    #[allow(dead_code)]
    pub enum MaterialData {
        Fluid(Definition),
        Solid(Box<Solid>),
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)]
    pub struct LocalCopy {
        library: String,
        name: String,
        #[serde(flatten)]
        data: MaterialData,
    }
}

/// A study saved by this build opens in the build before sources were
/// recorded: every Default material's Local copy reads with that build's
/// format. Its citations are looked up in the library by reference
/// instead of being saved.
#[test]
fn local_copies_saved_now_open_in_the_build_before_sources() {
    for material in default_library() {
        let mut study = StudyMaterials::default();
        study.assign(&keys(&["body"]), material);
        let value = study.value();
        let copy = &value["local"][&material.reference];
        assert!(copy.is_object(), "{}", material.reference);
        if let Err(e) = serde_json::from_value::<before_sources::LocalCopy>(copy.clone()) {
            panic!(
                "{} does not open in the older build: {e}\n{copy}",
                material.reference
            );
        }
        // What the study holds is what it saved: no citations either way.
        let held = study.local(&material.reference).unwrap();
        match &held.data {
            MaterialData::Fluid(d) => assert!(d.sources.is_empty()),
            MaterialData::Solid(s) => {
                assert!(s.sources.values().all(|source| source.link.is_empty()));
                for v in [&s.density_kg_m3]
                    .into_iter()
                    .chain(&s.conductivity_w_m_k)
                    .chain(&s.specific_heat_j_kg_k)
                {
                    assert!(v.url.is_empty() && v.item.is_empty());
                }
            }
        }
        // The library still has them, found by the copy's reference.
        let library = lookup(&held.reference).unwrap();
        match &library.data {
            MaterialData::Fluid(d) => assert!(!d.sources.is_empty()),
            MaterialData::Solid(s) => assert!(!s.density_kg_m3.url.is_empty()),
        }
    }
}

/// A Local copy holds no citations (they are looked up by reference), so
/// it is still the same record as the library material it was taken from:
/// Edit material does not offer the library's version of an unchanged
/// material, and taking a version stores it as a Local copy.
#[test]
fn a_local_copy_is_the_same_record_as_its_library_material() {
    for material in default_library() {
        let mut study = StudyMaterials::default();
        study.assign(&keys(&["body"]), material);
        let copy = study.local(&material.reference).unwrap();
        assert!(copy.same_record(material), "{}", material.reference);
        assert!(material.same_record(copy), "{}", material.reference);
    }
    let water = default(MaterialType::Fluid, "water");
    let mut study = StudyMaterials::default();
    study.assign(&keys(&["body"]), &water);
    let mut edited = water.clone();
    if let MaterialData::Fluid(d) = &mut edited.data {
        d.samples[0].density_kg_m3 += 1.0;
    }
    assert!(!edited.same_record(study.local(&water.reference).unwrap()));
    assert!(study.take_version(&edited));
    let MaterialData::Fluid(taken) = &study.local(&water.reference).unwrap().data else {
        panic!("a fluid")
    };
    assert!(taken.sources.is_empty(), "taken as a Local copy");
}

/// #39: the assignments whose key matches are removed, the others kept; the
/// result says whether any was removed.
#[test]
fn unassign_where_removes_only_the_matching_assignments() {
    let water = lookup("default/fluid/water").unwrap();
    let mut materials = StudyMaterials::default();
    materials.assign(
        &["body:1".to_owned(), "body:2".to_owned(), "lid".to_owned()],
        &water,
    );
    assert!(materials.unassign_where(|key| key == "body:2"));
    let left: Vec<&str> = materials.assignments().map(|(key, _)| key).collect();
    assert_eq!(left, ["body:1", "lid"]);
    assert!(
        !materials.unassign_where(|key| key == "body:2"),
        "already gone"
    );
    assert_eq!(materials.assignments().count(), 2);
}

/// The library names the Material DB Name shows (#201).
#[test]
fn library_names_are_the_dialog_names() {
    assert_eq!(Library::Default.name(), "Default");
    assert_eq!(Library::MyMaterials.name(), "My Materials");
}

/// check() refuses a blank name, a zero solid value and a source text
/// past the readable length (#201).
#[test]
fn a_blank_name_zero_value_or_long_source_text_fails_the_check() {
    let mut water = default(MaterialType::Fluid, "water");
    water.name = "   ".into();
    assert!(!water.check(), "a blank name");

    let mut aluminium = default(MaterialType::Solid, "aluminium-6061-t6");
    assert!(aluminium.check());
    {
        let MaterialData::Solid(solid) = &mut aluminium.data else {
            panic!("a solid")
        };
        solid.density_kg_m3.value = 0.0;
    }
    assert!(!aluminium.check(), "a zero value");
    {
        let MaterialData::Solid(solid) = &mut aluminium.data else {
            panic!("a solid")
        };
        solid.density_kg_m3.value = 2713.0;
        solid.sources.get_mut("M").unwrap().licence = "x".repeat(MAX_TEXT + 1);
    }
    assert!(!aluminium.check(), "a source text past the limit");
}

/// A My Materials fluid has no Default group, even when its id is a
/// Default fluid's (#201).
#[test]
fn a_my_materials_fluid_has_no_group() {
    let mut mine = default(MaterialType::Fluid, "water");
    mine.library = Library::MyMaterials;
    mine.reference = reference(Library::MyMaterials, MaterialType::Fluid, "water");
    assert_eq!(group(&mine), None);
}

/// An Environment at absolute zero is not valid (#201).
#[test]
fn an_environment_at_zero_kelvin_is_not_valid() {
    let env = Environment {
        temperature_k: 0.0,
        ..Environment::default()
    };
    assert!(!env.valid());
}

/// assign keeps its key bounds: no empty key, the longest key still
/// fits, and a full study takes no more (#201).
#[test]
fn assign_keeps_its_key_bounds() {
    let water = default(MaterialType::Fluid, "water");
    let mut study = StudyMaterials::default();
    study.assign(&keys(&[""]), &water);
    assert!(study.material_of("").is_none(), "an empty key");
    let longest = "k".repeat(MAX_KEY);
    study.assign(&keys(&[&longest]), &water);
    assert!(
        study.material_of(&longest).is_some(),
        "the longest key"
    );
    let mut full = StudyMaterials::default();
    let many: Vec<String> = (0..MAX_ASSIGNMENTS).map(|i| format!("k{i}")).collect();
    full.assign(&many, &water);
    assert_eq!(full.material_of("k0").unwrap().reference, water.reference);
    full.assign(&keys(&["one too many"]), &water);
    assert!(
        full.material_of("one too many").is_none(),
        "a full study"
    );
}

/// take_version says whether the study had a Local copy that differed
/// (#201): none, or one that is already the record, says no.
#[test]
fn take_version_says_only_a_differing_copy_is_taken() {
    let water = default(MaterialType::Fluid, "water");
    let mut study = StudyMaterials::default();
    assert!(!study.take_version(&water), "no Local copy");
    study.assign(&keys(&["body"]), &water);
    assert!(!study.take_version(&water), "the copy is the record");
}

/// migrate_key refuses an empty target key (#201).
#[test]
fn migrate_key_refuses_an_empty_target_key() {
    let water = default(MaterialType::Fluid, "water");
    let mut study = StudyMaterials::default();
    study.assign(&keys(&["body"]), &water);
    assert!(!study.migrate_key("body", &keys(&[""])));
    assert!(study.material_of("body").is_some(), "nothing changed");
}
