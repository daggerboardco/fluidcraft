//! Opt-in real saved-output contract; use a completed reconstructed ASCII case.
#[test]
#[ignore = "requires FLUIDCRAFT_SAVED_FIELD_CASE with real reconstructed saved output"]
fn inspect_real_saved_scalar_and_vector_without_tools() {
    let case = std::path::PathBuf::from(
        std::env::var_os("FLUIDCRAFT_SAVED_FIELD_CASE").expect("case required"),
    );
    let times: Vec<_> = fluidcraft::fields::times(&case)
        .unwrap()
        .into_iter()
        .filter(|time| time.parse::<f64>().is_ok_and(|value| value > 0.0))
        .collect();
    assert!(!times.is_empty(), "completed nonzero output required");
    for time in &times {
        for name in ["p", "U"] {
            let data = fluidcraft::fields::load(&case, time, name).unwrap();
            assert_eq!(data.source, case.canonicalize().unwrap());
            assert_eq!(data.time, *time);
            assert_eq!(data.name, name);
            assert_eq!(data.vector, name == "U");
            assert!(!data.points.is_empty());
            assert!(!data.faces.is_empty());
            assert!(data.range.iter().all(|value| value.is_finite()));
        }
    }
}
