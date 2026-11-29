use super::*;

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

fn labels(pieces: &[Piece]) -> Vec<(&str, Kind, u8)> {
    pieces
        .iter()
        .map(|p| (p.label.as_str(), p.kind, p.depth))
        .collect()
}

#[test]
fn internal_flow_lists_the_fluid_region_and_its_boundary_regions_under_it() {
    let regions = names(&["inlet", "outlet", "wall", "baffle"]);
    let tree = pieces(Source {
        geometry: true,
        internal: true,
        regions: &regions,
        flow_box: false,
    });
    assert_eq!(
        labels(&tree),
        [
            ("Fluid region", Kind::FluidRegion, 1),
            ("inlet", Kind::BoundaryRegion, 2),
            ("outlet", Kind::BoundaryRegion, 2),
            ("wall", Kind::BoundaryRegion, 2),
            ("baffle", Kind::BoundaryRegion, 2),
        ]
    );
    assert_eq!(tree[3].key, Key::Region("wall".into()));
}

#[test]
fn external_flow_lists_a_solid_body_and_no_regions() {
    let regions = names(&["inlet"]);
    let tree = pieces(Source {
        geometry: true,
        internal: false,
        regions: &regions,
        flow_box: false,
    });
    assert_eq!(labels(&tree), [("Body", Kind::SolidBody, 1)]);
}

#[test]
fn no_geometry_lists_nothing_and_the_flow_box_hook_adds_its_row() {
    assert!(pieces(Source::default()).is_empty());
    let tree = pieces(Source {
        geometry: true,
        flow_box: true,
        ..Default::default()
    });
    assert_eq!(
        labels(&tree),
        [("Body", Kind::SolidBody, 1), ("Flow box", Kind::FlowBox, 1)]
    );
    // Internal flow has no flow box.
    let tree = pieces(Source {
        geometry: true,
        internal: true,
        flow_box: true,
        ..Default::default()
    });
    assert_eq!(labels(&tree), [("Fluid region", Kind::FluidRegion, 1)]);
}

#[test]
fn pieces_take_their_kind_of_material() {
    assert_eq!(Kind::FluidRegion.material(), Some(MaterialClass::Fluid));
    assert_eq!(Kind::FlowBox.material(), Some(MaterialClass::Fluid));
    assert_eq!(Kind::SolidBody.material(), Some(MaterialClass::Solid));
    assert_eq!(Kind::BoundaryRegion.material(), None);
}

#[test]
fn hiding_a_region_hides_only_its_faces_and_hiding_the_body_hides_all() {
    let faces = names(&["outlet", "inlet", "wall", "wall"]);
    let mut hidden = Hidden::default();
    assert_eq!(hidden.face_visibility(true, &faces), [true; 4]);
    assert!(hidden.set_visible(&Key::Region("wall".into()), false));
    assert_eq!(
        hidden.face_visibility(true, &faces),
        [true, true, false, false]
    );
    // Regions only apply to internal flow, where they are listed.
    assert_eq!(hidden.face_visibility(false, &faces), [true; 4]);
    assert!(hidden.set_visible(&Key::Body, false));
    assert_eq!(hidden.face_visibility(true, &faces), [false; 4]);
    assert_eq!(hidden.face_visibility(false, &faces), [false; 4]);
    assert!(hidden.set_visible(&Key::Body, true));
    assert!(hidden.set_visible(&Key::Region("wall".into()), true));
    assert!(hidden.is_empty());
}

#[test]
fn the_hidden_set_survives_its_saved_form() {
    let mut hidden = Hidden::default();
    hidden.set_visible(&Key::Region("wall".into()), false);
    hidden.set_visible(&Key::Region("a:b".into()), false);
    hidden.set_visible(&Key::Body, false);
    let saved = hidden.value();
    assert_eq!(saved["version"], 1);
    let text = serde_json::to_string(&saved).unwrap();
    let back = Hidden::from_value(&serde_json::from_str(&text).unwrap());
    assert_eq!(back, hidden);
    assert!(back.is_hidden(&Key::Region("a:b".into())));
}

#[test]
fn an_older_document_hides_nothing() {
    for old in [Value::Null, json!({}), json!({"version": 1})] {
        assert!(Hidden::from_value(&old).is_empty(), "{old}");
    }
}

#[test]
fn hostile_saved_state_is_bounded_and_unknown_entries_skipped() {
    let long = format!("region:{}", "x".repeat(MAX_KEY));
    let saved = json!({"version": 1, "hidden": [
        "body", "body", "nonsense", "region:", 7, null, {"a": 1}, long, "flow_box",
    ]});
    let hidden = Hidden::from_value(&saved);
    assert_eq!(hidden.len(), 2);
    assert!(hidden.is_hidden(&Key::Body) && hidden.is_hidden(&Key::FlowBox));
    // Not a list.
    assert!(Hidden::from_value(&json!({"hidden": "body"})).is_empty());
    // A huge list keeps at most MAX_HIDDEN.
    let many: Vec<String> = (0..100_000).map(|i| format!("region:r{i}")).collect();
    let hidden = Hidden::from_value(&json!({ "hidden": many }));
    assert_eq!(hidden.len(), MAX_HIDDEN);
    // A full list refuses one more, but showing still works.
    let mut full = hidden;
    assert!(!full.set_visible(&Key::Region("new".into()), false));
    assert!(full.set_visible(&Key::Region("r0".into()), true));
    assert!(full.set_visible(&Key::Region("new".into()), false));
    // A name too long to save is never hidden.
    let mut one = Hidden::default();
    assert!(!one.set_visible(&Key::Region("y".repeat(MAX_KEY)), false));
    assert!(one.is_empty());
}

#[test]
fn a_newer_saved_version_is_ignored() {
    for version in [2, 42] {
        let saved = json!({"version": version, "hidden": ["body", "region:wall"]});
        assert!(Hidden::from_value(&saved).is_empty(), "{version}");
    }
    // Version 1 and an unversioned list are read.
    for saved in [
        json!({"version": 1, "hidden": ["body"]}),
        json!({"hidden": ["body"]}),
    ] {
        assert!(Hidden::from_value(&saved).is_hidden(&Key::Body));
    }
}

#[test]
fn pruning_keeps_only_current_pieces_so_stale_keys_free_the_cap() {
    let stale: Vec<String> = (0..MAX_HIDDEN).map(|i| format!("region:old{i}")).collect();
    let mut hidden = Hidden::from_value(&json!({ "hidden": stale }));
    assert_eq!(hidden.len(), MAX_HIDDEN);
    assert!(!hidden.set_visible(&Key::Region("wall".into()), false));
    let current = [
        Key::Body,
        Key::Region("wall".into()),
        Key::Region("old3".into()),
    ];
    hidden.prune(&current);
    assert_eq!(hidden.len(), 1);
    assert!(hidden.is_hidden(&Key::Region("old3".into())));
    assert!(hidden.set_visible(&Key::Region("wall".into()), false));
}

#[test]
fn keys_parse_back_from_their_text() {
    for key in [Key::Body, Key::FlowBox, Key::Region("in let".into())] {
        assert_eq!(Key::parse(&key.text()), Some(key));
    }
    assert_eq!(Key::parse("region:"), None);
    assert_eq!(Key::parse("Body"), None);
}
