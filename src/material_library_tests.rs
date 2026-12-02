use super::*;

fn keys(list: &[&str]) -> Vec<String> {
    list.iter().map(|k| k.to_string()).collect()
}

fn default(kind: MaterialType, id: &str) -> Material {
    lookup(&reference(Library::Default, kind, id)).unwrap()
}

#[test]
fn the_default_library_has_the_built_in_fluids_and_42_solids() {
    let fluids = materials(Library::Default, MaterialType::Fluid);
    let names: Vec<&str> = fluids.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["Water", "Dry air", "Liquid sodium"]);
    assert_eq!(fluids[0].reference, "default/fluid/water");
    let solids = materials(Library::Default, MaterialType::Solid);
    assert_eq!(solids.len(), 42);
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
