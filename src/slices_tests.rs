use super::*;
use serde_json::json;

const BOUNDS: [[f64; 3]; 2] = [[0.0, 0.0, 0.0], [4.0, 1.0, 2.0]];

#[test]
fn slices_are_named_in_order_and_the_new_one_is_selected() {
    let mut s = Slices::default();
    let a = s.add_default(&BOUNDS).unwrap();
    let b = s.add_default(&BOUNDS).unwrap();
    let c = s.add_default(&BOUNDS).unwrap();
    let names: Vec<&str> = s.items().iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names, ["Plane 1", "Plane 2", "Plane 3"]);
    assert_eq!(s.selected(), Some(c));
    // The first takes the default plane (normal to the smallest extent), the
    // next ones the axes not used yet, through the centre.
    assert_eq!(
        [a, b, c].map(|id| { s.get(id).map(|x| (x.axis, x.offset)).unwrap() }),
        [(Axis::Y, 0.5), (Axis::X, 2.0), (Axis::Z, 1.0)]
    );
    assert!(s.items().iter().all(|x| x.visible));
}

#[test]
fn removing_a_slice_selects_its_neighbour_and_names_keep_counting() {
    let mut s = Slices::default();
    let a = s.add_default(&BOUNDS).unwrap();
    let b = s.add_default(&BOUNDS).unwrap();
    let c = s.add_default(&BOUNDS).unwrap();
    s.select(b);
    assert_eq!(s.remove(b).map(|x| x.name), Some("Plane 2".into()));
    assert_eq!(s.selected(), Some(c), "the next one");
    assert_eq!(s.remove(c).map(|x| x.name), Some("Plane 3".into()));
    assert_eq!(s.selected(), Some(a), "the previous one at the end");
    assert!(s.remove(c).is_none(), "already gone");
    let d = s.add_default(&BOUNDS).unwrap();
    assert_eq!(s.get(d).unwrap().name, "Plane 4", "names are not reused");
    s.remove(a);
    s.remove(d);
    assert_eq!(s.selected(), None);
    assert!(s.items().is_empty());
}

#[test]
fn hiding_a_slice_keeps_it_and_leaves_it_out_of_the_visible_ones() {
    let mut s = Slices::default();
    let a = s.add_default(&BOUNDS).unwrap();
    let b = s.add_default(&BOUNDS).unwrap();
    assert!(s.set_visible(a, false));
    assert!(!s.set_visible(a, false), "no change");
    assert_eq!(s.items().len(), 2);
    let visible: Vec<u32> = s.visible().map(|x| x.id).collect();
    assert_eq!(visible, [b]);
}

#[test]
fn slices_round_trip_through_the_document_view() {
    let mut s = Slices::default();
    let a = s.add_default(&BOUNDS).unwrap();
    let b = s.add_default(&BOUNDS).unwrap();
    s.set_visible(a, false);
    s.get_mut(b).unwrap().offset = 0.25;
    s.select(a);
    s.range = Range::Selected;
    let value = s.value();
    assert_eq!(value["version"], 2);
    assert_eq!(
        value["items"][1],
        json!({"name": "Plane 2", "normal": "X", "offset": 0.25, "visible": true})
    );
    let back = Slices::from_value(&value);
    assert!(back.defined());
    assert_eq!(back.items().len(), 2);
    assert_eq!(back.items()[0].name, "Plane 1");
    assert!(!back.items()[0].visible);
    assert_eq!(
        (back.items()[1].axis, back.items()[1].offset),
        (Axis::X, 0.25)
    );
    assert_eq!(back.selected(), Some(back.items()[0].id));
    assert_eq!(back.range, Range::Selected);
    // An empty list is kept: every slice was removed on purpose.
    let mut none = Slices::default();
    let x = none.add_default(&BOUNDS).unwrap();
    none.remove(x);
    let back = Slices::from_value(&none.value());
    assert!(back.defined() && back.items().is_empty());
    let mut back = back;
    assert_eq!(back.add_default(&BOUNDS), Some(back.items()[0].id));
    assert_eq!(
        back.items()[0].name,
        "Plane 2",
        "naming continues after a reopen"
    );
}

/// A document from before slices has no `slices` entry: it showed the one
/// default section on load, so it opens with no slice defined yet and takes
/// that default slice when its field loads.
#[test]
fn a_document_without_slices_migrates_to_the_one_default_slice() {
    let mut legacy = Slices::from_value(&serde_json::Value::Null);
    assert!(!legacy.defined());
    assert!(legacy.value().is_null(), "an undefined list is not saved");
    assert!(legacy.ensure_default(&BOUNDS), "the default slice is added");
    assert!(!legacy.ensure_default(&BOUNDS), "only once");
    assert_eq!(legacy.items().len(), 1);
    let only = &legacy.items()[0];
    assert_eq!(
        (only.name.as_str(), only.axis, only.offset),
        ("Plane 1", Axis::Y, 0.5)
    );
    assert!(legacy.value()["items"]
        .as_array()
        .is_some_and(|i| i.len() == 1));
    // A defined, empty list stays empty.
    let mut emptied = Slices::from_value(&json!({"version": 1, "items": []}));
    assert!(!emptied.ensure_default(&BOUNDS));
    assert!(emptied.items().is_empty());
}

#[test]
fn damaged_entries_are_skipped_and_unknown_values_default() {
    let s = Slices::from_value(&json!({
        "version": 1,
        "items": [
            {"name": "Plane 1", "normal": "Q", "offset": 0.0},
            {"name": "Plane 2", "normal": "Z", "offset": "far"},
            {"name": "", "normal": "Z", "offset": 1e300},
            {"normal": "Z", "offset": 0.5},
            {"name": "Mine", "normal": "X", "offset": -1.0},
            7
        ],
        "selected": 99,
        "range": "sideways"
    }));
    let names: Vec<&str> = s.items().iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names, ["Plane 1", "Mine"], "unnamed ones get a name");
    assert!(s.items().iter().all(|x| x.visible), "visible by default");
    assert_eq!(
        s.selected(),
        Some(s.items()[0].id),
        "an unknown selection falls back"
    );
    assert_eq!(s.range, Range::Visible);
    // A slice list that is not a list is not trusted, but counts as defined.
    let s = Slices::from_value(&json!({"version": 1, "items": {"a": 1}}));
    assert!(s.defined() && s.items().is_empty());
}

/// Hostile numbers in a saved list never overflow: names past the cap do
/// not move the counter, and `next` is capped.
#[test]
fn hostile_next_and_names_do_not_overflow() {
    let mut s = Slices::from_value(&json!({
        "version": 1,
        "items": [{"name": format!("Plane {}", u32::MAX), "normal": "X", "offset": 0.0}],
        "next": u64::MAX,
    }));
    let id = s.add_default(&BOUNDS).expect("room for one more");
    let name = s.get(id).unwrap().name.clone();
    let n: u32 = name.strip_prefix("Plane ").unwrap().parse().unwrap();
    assert!(n <= MAX_NUMBER, "{name}");
    let mut s =
        Slices::from_value(&json!({"version": 1, "items": [], "next": MAX_NUMBER as u64 + 5}));
    for _ in 0..3 {
        s.add_default(&BOUNDS).unwrap();
    }
    assert_eq!(s.items().len(), 3);
}

/// A saved list holds at most `MAX_SLICES`, with names cut to `MAX_NAME`
/// characters; the list refuses more.
#[test]
fn loaded_slices_and_names_are_capped() {
    let long = "é".repeat(MAX_NAME + 50);
    let items: Vec<_> = (0..MAX_SLICES + 10)
        .map(|i| json!({"name": if i == 0 { long.clone() } else { format!("S{i}") }, "normal": "Y", "offset": 0.0}))
        .collect();
    let mut s = Slices::from_value(&json!({"version": 1, "items": items}));
    assert_eq!(s.items().len(), MAX_SLICES);
    assert_eq!(s.items()[0].name.chars().count(), MAX_NAME);
    assert_eq!(s.add_default(&BOUNDS), None, "full");
    let first = s.items()[0].id;
    s.remove(first);
    assert!(s.add_default(&BOUNDS).is_some());
}

/// Two saved slices with one name are told apart.
#[test]
fn duplicate_names_are_made_unique_on_load() {
    let s = Slices::from_value(&json!({"version": 1, "items": [
        {"name": "Mine", "normal": "Y", "offset": 0.0},
        {"name": "Mine", "normal": "X", "offset": 0.0},
        {"name": "Mine (2)", "normal": "Z", "offset": 0.0},
    ]}));
    let names: Vec<&str> = s.items().iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names, ["Mine", "Mine (2)", "Mine (2) (2)"]);
}

/// Without a saved `next`, new names follow the highest loaded number.
#[test]
fn naming_continues_from_loaded_names_without_next() {
    let mut s = Slices::from_value(&json!({"version": 1, "items": [
        {"name": "Plane 7", "normal": "Y", "offset": 0.0},
        {"name": "Plane 3", "normal": "X", "offset": 0.0},
    ]}));
    let id = s.add_default(&BOUNDS).unwrap();
    assert_eq!(s.get(id).unwrap().name, "Plane 8");
}

#[test]
fn a_document_from_before_planes_reads_its_default_names_as_planes() {
    // #156: "Slice N" was the default name; it reads as "Plane N", and the
    // numbering goes on from it. A name the user typed is kept.
    let s = Slices::from_value(&json!({"version": 1, "next": 3, "items": [
        {"name": "Slice 2", "normal": "X", "offset": 0.25, "visible": true},
        {"name": "Slice of pipe", "normal": "Y", "offset": 0.0, "visible": true},
    ]}));
    let names: Vec<&str> = s.items().iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names, ["Plane 2", "Slice of pipe"]);
    let mut s = s;
    let id = s.add_default(&BOUNDS).unwrap();
    assert_eq!(s.get(id).unwrap().name, "Plane 3");
}

#[test]
fn a_typed_slice_name_is_never_renamed() {
    // "Slice 5" with the numbering only at 3 was not a default name: typed.
    let s = Slices::from_value(&json!({"version": 1, "next": 3, "items": [
        {"name": "Slice 5", "normal": "X", "offset": 0.25, "visible": true},
    ]}));
    assert_eq!(s.items()[0].name, "Slice 5");
    // Saved since planes: any "Slice N" is one the user typed.
    let s = Slices::from_value(&json!({"version": 2, "next": 9, "items": [
        {"name": "Slice 2", "normal": "X", "offset": 0.25, "visible": true},
    ]}));
    assert_eq!(s.items()[0].name, "Slice 2");
    assert_eq!(s.value()["version"], 2);
}
