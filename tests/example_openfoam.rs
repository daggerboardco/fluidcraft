//! Opt-in: build the pipe example with OpenFOAM 14 and the STEP converter and
//! check that its base run reproduces the reference values (docs/examples.md).
//!
//! `cargo test --release --test example_openfoam -- --ignored --nocapture`
//!
//! `FLUIDCRAFT_EXAMPLE_RANKS` (default 4) sets the base run's ranks.
mod common;
#[path = "../src/test_dirs.rs"]
mod test_dirs;

use fluidcraft::{
    document::Document,
    example::{self, BuildOptions, Definition},
    history::{History, Status},
};
use std::path::Path;

#[tokio::test]
#[ignore = "requires OpenFOAM 14 tools and solidcraft-cli on PATH"]
async fn pipe_example_reproduces_its_reference_values() {
    let _lock = common::openfoam_lock::openfoam_lock();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/pipe");
    let definition = Definition::read(&dir).unwrap();
    let out = test_dirs::tempdir().unwrap();
    let ranks = std::env::var("FLUIDCRAFT_EXAMPLE_RANKS")
        .map(|r| r.parse().expect("FLUIDCRAFT_EXAMPLE_RANKS"))
        .unwrap_or(4);
    let report = example::build(
        &dir,
        out.path(),
        &BuildOptions {
            ranks: Some(ranks),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert!(report.steady_change <= example::STEADY_TOLERANCE);

    for file in [
        "example.json",
        "pipe.flc",
        "reference.json",
        "NOTICE",
        "LICENSE",
        "geometry/fluid.step",
        "geometry/pipe.step",
        "geometry/fluid.stl",
    ] {
        assert!(out.path().join(file).is_file(), "{file}");
    }
    assert!(!out.path().join("work").exists());
    assert!(std::fs::read_to_string(out.path().join("NOTICE"))
        .unwrap()
        .contains("Copyright (c) 2026 The Fluidcraft Authors"));
    assert_ne!(report.openfoam_version, "unknown");

    let document = Document::open(&out.path().join("pipe.flc"), Default::default()).unwrap();
    let view = &document.manifest().view;
    assert_eq!(view["study_stage"], example::RESULTS_STAGE);
    assert_eq!(view["stage"], example::LEGACY_RESULTS_STAGE);
    let slices = fluidcraft::slices::Slices::from_value(&view["slices"]);
    assert_eq!(slices.items().len(), 1);
    assert_eq!(slices.items()[0].name, "Slice 1");
    assert_eq!(slices.selected(), Some(slices.items()[0].id));
    assert!(fluidcraft::geometry_tree::Hidden::from_value(&view["geometry"]).is_empty());
    let history = History::load_from(&document).unwrap();
    let names: Vec<&str> = history
        .scenarios()
        .values()
        .map(|s| s.name.as_str())
        .collect();
    let expected: Vec<&str> = std::iter::once(&definition.base)
        .chain(&definition.variants)
        .map(|v| v.name.as_str())
        .collect();
    assert_eq!(names, expected);
    let runs: Vec<_> = history.simulations().values().collect();
    assert_eq!(runs.len(), 1, "only the base run is solved");
    assert_eq!(runs[0].status(), &Status::Completed);
    let assets = &document.manifest().assets;
    assert!(assets
        .keys()
        .any(|n| n.starts_with("case/constant/polyMesh/")));
    assert!(assets.contains_key(&format!("case/{}/U", report.end_time)));
    for id in history.scenarios().keys().skip(1) {
        assert!(assets.contains_key(&format!("scenarios/{id}/system/controlDict")));
        assert!(!assets
            .keys()
            .any(|n| n.starts_with(&format!("scenarios/{id}/constant/polyMesh/"))));
    }
}
