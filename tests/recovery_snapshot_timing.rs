//! Recovery snapshot timing on a real solved case (#93). Opt-in:
//!
//! ~~~sh
//! FLUIDCRAFT_SNAPSHOT_CASE=<a copy of a solved case> \
//!   cargo test --release --test recovery_snapshot_timing -- --ignored --nocapture
//! ~~~
//!
//! The case is only read, but capturing it takes its lock, so point the
//! variable at a writable copy. Each round captures the case into the same
//! document and writes a recovery snapshot, as the app does every interval:
//! the first round is the initial snapshot, rounds 1 and 2 follow a setup
//! edit, and round 3 follows no change.
#[path = "../src/test_dirs.rs"]
mod test_dirs;
use std::time::Instant;

#[test]
#[ignore = "requires FLUIDCRAFT_SNAPSHOT_CASE"]
fn recovery_snapshot_rounds_on_a_solved_case() {
    let case = std::path::PathBuf::from(
        std::env::var("FLUIDCRAFT_SNAPSHOT_CASE").expect("FLUIDCRAFT_SNAPSHOT_CASE"),
    );
    let out = test_dirs::tempdir().unwrap();
    let path = out.path().join("recovery.flc");
    let mut doc = fluidcraft::document::Document::new("bench", Default::default()).unwrap();
    for round in 0..4 {
        if round < 3 {
            doc.set_setup(serde_json::json!({ "round": round }));
        }
        let started = Instant::now();
        fluidcraft::document_case::capture_for_recovery(&mut doc, &case).unwrap();
        let captured = started.elapsed();
        doc.save_snapshot(&path).unwrap();
        let total = started.elapsed();
        println!(
            "round {round}: capture {:.2}s, write {:.2}s, total {:.2}s, retained {} bytes, file {} bytes",
            captured.as_secs_f64(),
            (total - captured).as_secs_f64(),
            total.as_secs_f64(),
            doc.retained_bytes(),
            std::fs::metadata(&path).unwrap().len()
        );
    }
    assert!(!case.join(".fluidcraft-run.lock").exists());
}
