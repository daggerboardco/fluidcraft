//! Opt-in: a **New case** whose Study folder path and Design and Scenario
//! folders have spaces meshes and solves in place with OpenFOAM 14
//! (docs/adr/0024, #122).
//!
//! Source the OpenFOAM Foundation 14 environment, then run
//! `cargo test --release --test case_paths_openfoam -- --ignored --nocapture`.
#[path = "../src/test_dirs.rs"]
mod test_dirs;
mod common;

use fluidcraft::{
    domain::Setup,
    internal_flow::{fixtures, InternalFlow},
    of::{self, case_paths, GeometryProfile},
    study::Study,
};
use std::path::{Path, PathBuf};

/// A new study named `name` in `location`, as the New case dialog makes it:
/// its Case folder is `<location>/<name>/Design 1/Scenario 1`.
fn new_study(location: &Path, name: &str) -> PathBuf {
    let (study, root) = Study::create(location, name).unwrap();
    let case = study.case_folder(&root);
    assert!(case.ends_with("Design 1/Scenario 1"), "{}", case.display());
    assert!(case_paths::path_refused(&case));
    // `create_case_with_setup` refuses a folder that is already a case; the
    // new study's Case folder is empty.
    std::fs::remove_dir(&case).unwrap();
    case
}

/// No generated dictionary names the case's own path, so its spaces never
/// reach OpenFOAM's dictionary reader.
fn no_dictionary_names_the_path(case: &Path) {
    let path = case.to_string_lossy();
    for folder in ["system", "constant", "0"] {
        for entry in std::fs::read_dir(case.join(folder)).unwrap() {
            let file = entry.unwrap().path();
            if let Ok(text) = std::fs::read_to_string(&file) {
                assert!(
                    !text.contains(path.as_ref()),
                    "{} names the case path",
                    file.display()
                );
            }
        }
    }
}

async fn mesh_and_solve(case: &Path, ranks: usize) {
    no_dictionary_names_the_path(case);
    {
        let mut lock = fluidcraft::reports::RunLock::acquire(case).unwrap();
        let result = of::mesh(case).await;
        lock.retain_on_uncertain_cleanup(&result);
        result.unwrap_or_else(|e| panic!("meshing {} failed: {e:#}", case.display()));
    }
    assert_eq!(
        std::fs::read_to_string(case.join(case_paths::CONFIG)).unwrap(),
        case_paths::CONFIG_TEXT
    );
    let run = fluidcraft::reports::execute(case, "foamRun", ranks)
        .await
        .unwrap_or_else(|e| panic!("solving {} failed: {e:#}", case.display()));
    assert!(!run.residuals.is_empty(), "no residuals: {run:?}");
}

#[tokio::test]
#[ignore = "requires OpenFOAM 14 tools on PATH"]
async fn a_new_case_under_folders_with_spaces_meshes_and_solves() {
    let _lock = common::openfoam_lock::openfoam_lock();
    let dir = test_dirs::tempdir().unwrap();
    let location = dir.path().join("My Studies");
    let surface = fixtures::cylinder(5., 30., 32);
    let stl = dir.path().join("fluid.stl");
    std::fs::write(&stl, surface.to_ascii()).unwrap();
    for (name, ranks) in [("Pump test", 1), ("Bob's pump", 2)] {
        let case = new_study(&location, name);
        create_case(&case, &stl).await;
        mesh_and_solve(&case, ranks).await;
        println!("{}: meshed and solved on {ranks} rank(s)", case.display());
    }
}

async fn create_case(case: &Path, stl: &Path) {
    let setup = Setup {
        internal: Some(InternalFlow::default()),
        ..Default::default()
    };
    let profile = GeometryProfile {
        input: stl.to_path_buf(),
        scale: 0.001,
        solidcraft: None,
        add_layers: false,
    };
    of::create_case_with_setup(
        case,
        false,
        Some(profile),
        Some(&setup),
        &fluidcraft::initial::FieldInputs::default(),
    )
    .await
    .unwrap();
}

/// A case opened through a link without spaces still runs with its real
/// path as OpenFOAM's working folder (`getcwd`), so it needs the file too.
#[tokio::test]
#[ignore = "requires OpenFOAM 14 tools on PATH"]
async fn a_case_opened_through_a_link_without_spaces_meshes() {
    let _lock = common::openfoam_lock::openfoam_lock();
    let dir = test_dirs::tempdir().unwrap();
    let stl = dir.path().join("fluid.stl");
    std::fs::write(&stl, fixtures::cylinder(5., 30., 32).to_ascii()).unwrap();
    let case = new_study(&dir.path().join("My Studies"), "Linked pump");
    create_case(&case, &stl).await;
    // The link itself in a folder without spaces: the case it reaches is
    // still under "My Studies".
    #[allow(clippy::disallowed_methods)] // this test needs a path without spaces
    let plain = tempfile::tempdir().unwrap();
    let link = plain.path().join("linked_case");
    std::os::unix::fs::symlink(&case, &link).unwrap();
    assert!(!case_paths::path_refused(&link), "{}", link.display());
    {
        let mut lock = fluidcraft::reports::RunLock::acquire(&link).unwrap();
        let result = of::mesh(&link).await;
        lock.retain_on_uncertain_cleanup(&result);
        result.unwrap_or_else(|e| panic!("meshing {} failed: {e:#}", link.display()));
    }
    assert_eq!(
        std::fs::read_to_string(case.join(case_paths::CONFIG)).unwrap(),
        case_paths::CONFIG_TEXT
    );
    println!("{} (a link to {}): meshed", link.display(), case.display());
}
