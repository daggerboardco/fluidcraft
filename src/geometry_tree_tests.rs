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
        bodies: 1,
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
        bodies: 1,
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
        [
            ("Body", Kind::SolidBody, 1),
            ("External volume", Kind::FlowBox, 1)
        ]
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

#[test]
fn a_model_of_several_bodies_lists_each_body_as_a_piece() {
    // External flow: one row per body, numbered in face order.
    let tree = pieces(Source {
        geometry: true,
        bodies: 3,
        ..Default::default()
    });
    assert_eq!(
        labels(&tree),
        [
            ("Body 1", Kind::SolidBody, 1),
            ("Body 2", Kind::SolidBody, 1),
            ("Body 3", Kind::SolidBody, 1),
        ]
    );
    assert_eq!(tree[1].key, Key::Part(2));
    // Internal flow: each body is fluid, and the boundary regions follow
    // the bodies at the same level (a region may span bodies).
    let regions = names(&["inlet", "wall"]);
    let tree = pieces(Source {
        geometry: true,
        internal: true,
        regions: &regions,
        bodies: 2,
        flow_box: false,
    });
    assert_eq!(
        labels(&tree),
        [
            ("Body 1", Kind::FluidRegion, 1),
            ("Body 2", Kind::FluidRegion, 1),
            ("inlet", Kind::BoundaryRegion, 1),
            ("wall", Kind::BoundaryRegion, 1),
        ]
    );
    // One body (or a count not known yet) is the single piece it always was.
    for bodies in [0, 1] {
        let tree = pieces(Source {
            geometry: true,
            bodies,
            ..Default::default()
        });
        assert_eq!(labels(&tree), [("Body", Kind::SolidBody, 1)], "{bodies}");
    }
}

#[test]
fn hiding_a_body_hides_only_its_faces() {
    let faces = names(&["inlet", "wall", "wall", "outlet"]);
    let bodies = [0, 0, 1, 1];
    let mut hidden = Hidden::default();
    assert!(hidden.set_visible(&Key::Part(2), false));
    assert_eq!(
        hidden.face_visibility_of_bodies(true, &faces, &bodies),
        [true, true, false, false]
    );
    // A region hidden as well hides its faces in the shown body.
    assert!(hidden.set_visible(&Key::Region("wall".into()), false));
    assert_eq!(
        hidden.face_visibility_of_bodies(true, &faces, &bodies),
        [true, false, false, false]
    );
    // The whole-model key, until it is migrated, hides every body of a
    // model of several bodies, and each body's row says so.
    let mut hidden = Hidden::default();
    assert!(hidden.set_visible(&Key::Body, false));
    assert_eq!(
        hidden.face_visibility_of_bodies(false, &faces, &bodies),
        [false; 4]
    );
    assert!(hidden.is_hidden(&Key::Part(1)));
    assert_eq!(
        hidden.face_visibility_of_bodies(false, &faces, &[0; 4]),
        [false; 4]
    );
    // Once the model reads as several bodies, the whole-model key of an
    // older document becomes every body's (review of #147, finding 5).
    hidden.migrate_model_key(2);
    assert!(!hidden.is_hidden(&Key::Body));
    assert!(hidden.is_hidden(&Key::Part(1)) && hidden.is_hidden(&Key::Part(2)));
    assert_eq!(
        hidden.face_visibility_of_bodies(false, &faces, &bodies),
        [false; 4]
    );
    // One body keeps the model's own key; without it nothing changes.
    let mut one = Hidden::default();
    assert!(one.set_visible(&Key::Body, false));
    one.migrate_model_key(1);
    assert!(one.is_hidden(&Key::Body) && one.len() == 1);
    let mut none = Hidden::default();
    none.migrate_model_key(3);
    assert!(none.is_empty());
}

#[test]
fn body_keys_parse_back_and_reject_nonsense() {
    for key in [Key::Part(1), Key::Part(42)] {
        assert_eq!(Key::parse(&key.text()), Some(key));
    }
    assert_eq!(Key::Part(3).text(), "body:3");
    for bad in ["body:0", "body:", "body:-1", "body:x", "body:99999999999"] {
        assert_eq!(Key::parse(bad), None, "{bad}");
    }
}

/// Review of #147 (round 2), finding 6: the whole-model key of an older
/// document is migrated whole or not at all. With no room in the hidden
/// list for every body's key, it stays and still hides every body; no body
/// is shown by a half migration, and none can be shown on its own until
/// there is room. Pruning keeps it while the model has several bodies.
#[test]
fn an_older_hidden_model_is_migrated_whole_or_not_at_all() {
    use crate::geometry_tree::MAX_HIDDEN;
    let faces = names(&["a", "b", "c"]);
    let bodies = [0, 1, 2];
    let mut full = Hidden::default();
    assert!(full.set_visible(&Key::Body, false));
    // Room for one more key only: three bodies need two more than the
    // model's one.
    for n in 0..MAX_HIDDEN - 2 {
        assert!(full.set_visible(&Key::Region(format!("r{n}")), false));
    }
    assert_eq!(full.len(), MAX_HIDDEN - 1);
    full.migrate_model_key(3);
    assert!(full.is_hidden(&Key::Body), "kept: not every body fits");
    assert_eq!(full.len(), MAX_HIDDEN - 1);
    assert_eq!(
        full.face_visibility_of_bodies(false, &faces, &bodies),
        [false; 3],
        "every body stays hidden"
    );
    assert!((1..=3).all(|b| full.is_hidden(&Key::Part(b))));
    // A body cannot be shown on its own while the model's key holds it.
    assert!(!full.set_visible(&Key::Part(2), true));
    assert!(full.is_hidden(&Key::Part(2)));
    // Pruning to the current pieces keeps the model's key.
    let mut current: Vec<Key> = (1..=3).map(Key::Part).collect();
    current.extend((0..MAX_HIDDEN - 2).map(|n| Key::Region(format!("r{n}"))));
    full.prune(&current);
    assert!(full.is_hidden(&Key::Body));
    // With room again (two regions shown), it becomes every body's key.
    assert!(full.set_visible(&Key::Region("r0".into()), true));
    assert!(full.set_visible(&Key::Region("r1".into()), true));
    full.migrate_model_key(3);
    assert!(!full.0.contains(&Key::Body));
    assert!((1..=3).all(|b| full.0.contains(&Key::Part(b))));
    assert_eq!(full.len(), MAX_HIDDEN - 1);
    assert!(full.set_visible(&Key::Part(2), true));
    assert_eq!(
        full.face_visibility_of_bodies(false, &faces, &bodies),
        [false, true, false]
    );
}

/// #39: every hidden body is shown again, the whole model's key kept; the
/// result says whether any body was hidden.
#[test]
fn show_all_parts_shows_every_body_and_says_whether_any_was_hidden() {
    let mut hidden = Hidden::from_value(&serde_json::json!({
        "version": 1,
        "hidden": ["body", "body:1", "body:3"],
    }));
    assert!(hidden.show_all_parts());
    assert_eq!(hidden.value()["hidden"], serde_json::json!(["body"]));
    assert!(!hidden.show_all_parts(), "nothing left to show");
    assert_eq!(hidden.value()["hidden"], serde_json::json!(["body"]));
}

/// #165: a body's custom name round-trips through its saved form.
#[test]
fn body_names_round_trip_through_their_saved_form() {
    let mut names = Names::default();
    assert!(names.is_empty());
    assert!(names.set(&Key::Part(1), "Heater"));
    assert!(names.set(&Key::Part(2), "Housing"));
    assert_eq!(names.get(&Key::Part(1)), Some("Heater"));
    assert_eq!(names.get(&Key::Part(2)), Some("Housing"));
    assert!(names.get(&Key::Part(3)).is_none());
    let value = names.value();
    let read = Names::from_value(&serde_json::json!({ "version": 1, "names": value }));
    assert_eq!(read, names);
    assert_eq!(read.len(), 2);
}

/// #165: blank and over-long names are refused; a name at the limit is kept.
#[test]
fn body_names_refuse_blank_and_over_long_names() {
    let mut names = Names::default();
    assert!(!names.set(&Key::Part(1), ""));
    assert!(!names.set(&Key::Part(1), &"n".repeat(MAX_NAME + 1)));
    assert!(names.is_empty());
    assert!(names.set(&Key::Part(1), &"n".repeat(MAX_NAME)));
    assert_eq!(names.get(&Key::Part(1)).map(str::len), Some(MAX_NAME));
}

/// #165: names of pieces no longer in the model are dropped, so only
/// current pieces count toward the cap.
#[test]
fn body_names_prune_pieces_no_longer_there() {
    let mut names = Names::default();
    for n in 1..=3 {
        assert!(names.set(&Key::Part(n), &format!("B{n}")));
    }
    names.prune(&[Key::Part(1), Key::Part(3)]);
    assert_eq!(names.get(&Key::Part(2)), None);
    assert_eq!(names.get(&Key::Part(1)), Some("B1"));
    assert_eq!(names.get(&Key::Part(3)), Some("B3"));
    names.remove(&Key::Part(1));
    assert!(names.get(&Key::Part(1)).is_none());
}

/// #165: the cap holds; damaged and unknown saved entries are skipped and
/// a newer saved version is ignored.
#[test]
fn hostile_saved_body_names_are_bounded_and_skipped() {
    let mut full = Names::default();
    for n in 0..MAX_NAMES {
        assert!(full.set(&Key::Part(n as u32 + 1), &format!("B{n}")));
    }
    // Full: one more distinct key is refused, an existing key may change.
    assert!(!full.set(&Key::Part(MAX_NAMES as u32 + 1), "one more"));
    assert!(full.set(&Key::Part(1), "changed"));

    let hostile = Names::from_value(&serde_json::json!({
        "version": 1,
        "names": {
            "body:1": "ok",
            "body:2": "",
            "body:3": 5,
            "nonsense": "skipped",
            "body:4": null,
        },
    }));
    assert_eq!(hostile.len(), 1);
    assert_eq!(hostile.get(&Key::Part(1)), Some("ok"));

    let newer = Names::from_value(&serde_json::json!({
        "version": 2,
        "names": { "body:1": "ignored" },
    }));
    assert!(newer.is_empty());

    // More than the cap saved: at most MAX_NAMES are kept.
    let many: serde_json::Map<String, serde_json::Value> = (0..MAX_NAMES + 10)
        .map(|n| {
            (
                format!("body:{}", n + 1),
                serde_json::json!(format!("B{n}")),
            )
        })
        .collect();
    let kept = Names::from_value(&serde_json::json!({ "version": 1, "names": many }));
    assert_eq!(kept.len(), MAX_NAMES);
}

/// The piece's kind in words, as its row's description (#201).
#[test]
fn kind_words_are_the_words_the_rows_show() {
    assert_eq!(Kind::FluidRegion.words(), "Fluid region");
    assert_eq!(Kind::SolidBody.words(), "Solid body");
    assert_eq!(Kind::BoundaryRegion.words(), "Boundary region");
    assert_eq!(Kind::FlowBox.words(), "External volume");
}

/// prune keeps the whole model's key only while the model has several
/// bodies: with one, a stale Body key is pruned like any other (#201).
#[test]
fn pruning_a_single_body_model_forgets_a_stale_model_key() {
    let mut hidden = Hidden::default();
    assert!(hidden.set_visible(&Key::Body, false));
    assert!(hidden.set_visible(&Key::Region("r".into()), false));
    hidden.prune(&[Key::Region("r".into())]);
    assert!(!hidden.is_hidden(&Key::Body), "a stale model key goes");
    assert!(hidden.is_hidden(&Key::Region("r".into())));
    assert_eq!(hidden.len(), 1);
}

/// migrate_model_key migrates when the room is exact: the model's key
/// frees the one slot the last body's key needs (#201).
#[test]
fn a_model_key_migrates_when_the_room_is_exact() {
    let mut hidden = Hidden::default();
    assert!(hidden.set_visible(&Key::Body, false));
    for n in 0..MAX_HIDDEN - 2 {
        assert!(hidden.set_visible(&Key::Region(format!("r{n}")), false));
    }
    assert_eq!(hidden.len(), MAX_HIDDEN - 1);
    // Two bodies need two keys: the model's one freed slot, plus one more.
    hidden.migrate_model_key(2);
    assert!(!hidden.is_hidden(&Key::Body), "the model's key went");
    assert!(hidden.is_hidden(&Key::Part(1)) && hidden.is_hidden(&Key::Part(2)));
    assert_eq!(hidden.len(), MAX_HIDDEN);
}

/// With one body the model's own key decides: a stray body key of an
/// earlier numbering does not hide a single-body model's faces (#201).
#[test]
fn a_single_body_model_is_hidden_only_by_its_own_key() {
    let faces = names(&["inlet", "outlet"]);
    let mut hidden = Hidden::default();
    assert!(hidden.set_visible(&Key::Part(1), false));
    assert_eq!(
        hidden.face_visibility_of_bodies(false, &faces, &[0, 0]),
        [true, true]
    );
    assert!(hidden.set_visible(&Key::Body, false));
    assert_eq!(
        hidden.face_visibility_of_bodies(false, &faces, &[0, 0]),
        [false, false]
    );
}
