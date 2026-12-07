//! Opt-in check of Autosize on the pipe example (#29): the app's STEP-face
//! import, Autosize, the case writer and the OpenFOAM mesher. Needs the
//! OpenFOAM Foundation 14 environment and the STEP converter:
//!
//! `cargo test --release --test mesh_sizing_openfoam -- --ignored --nocapture`
//!
//! `FLUIDCRAFT_KEEP_CASE=<dir>` writes the case there and keeps it (for
//! `scripts/measure_layers.py`).
mod common;
#[path = "../src/test_dirs.rs"]
mod test_dirs;

use fluidcraft::{
    domain::Setup,
    example::Definition,
    internal_flow::{FluidRegion, InternalFlow},
    mesh_sizing,
    of::{self, GeometryProfile},
    step_faces,
};
use std::path::{Path, PathBuf};

const MILLIMETRE: f64 = 0.001;

/// The pipe example's Fluid region with its named faces.
async fn pipe_surface(dir: &Path) -> (FluidRegion, PathBuf) {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/pipe");
    let definition = Definition::read(&example).unwrap();
    let solidcraft = fluidcraft::geometry::locate_solidcraft(None).unwrap();
    let faces = step_faces::step_to_faces(&example.join(&definition.fluid_region), &solidcraft)
        .await
        .unwrap();
    let surface = step_faces::named_region(&faces, &definition.face_names()).unwrap();
    let stl = dir.join("fluid.stl");
    std::fs::write(&stl, surface.to_ascii()).unwrap();
    (surface, stl)
}

/// Autosize on the pipe example gives a mesh that passes checkMesh (the
/// mesher's quality gate) with three wall layers.
#[tokio::test]
#[ignore = "requires OpenFOAM 14 tools and solidcraft-cli on PATH"]
async fn autosize_on_the_pipe_example_meshes_with_three_wall_layers() {
    let _lock = common::openfoam_lock::openfoam_lock();
    let temp = test_dirs::tempdir().unwrap();
    let dir = std::env::var_os("FLUIDCRAFT_KEEP_CASE")
        .map(PathBuf::from)
        .unwrap_or_else(|| temp.path().to_owned());
    std::fs::create_dir_all(&dir).unwrap();
    let (surface, stl) = pipe_surface(&dir).await;
    let flow = InternalFlow::default()
        .autosized(&surface, MILLIMETRE)
        .unwrap();
    assert_eq!(flow.wall_layers, 3);
    // The openings' 10 mm over 20 is the background; the wall's own size
    // (its thickness 4 V / A over 20) is in the same halving step, so the
    // bend is not meshed coarser than the openings.
    assert!(
        (flow.cell_size / MILLIMETRE - 0.498).abs() < 0.001,
        "{}",
        flow.cell_size
    );
    assert_eq!(flow.surface_level("wall"), 0);
    assert!(flow.sizes["wall"] <= flow.cell_size, "{:?}", flow.sizes);
    println!(
        "Autosize: cell size {:.4} mm; sizes {:?} (mm); about {:.0} cells",
        flow.cell_size / MILLIMETRE,
        flow.sizes
            .iter()
            .map(|(k, v)| (k.as_str(), (v / MILLIMETRE * 1e4).round() / 1e4))
            .collect::<Vec<_>>(),
        mesh_sizing::estimate_cells(
            &surface.scaled(MILLIMETRE).unwrap(),
            &flow.boundaries,
            &flow.sizes,
            flow.wall_layers
        )
    );
    let three = mesh(&dir.join("case"), &stl, flow.clone()).await;
    let none = mesh(
        &dir.join("case-no-layers"),
        &stl,
        InternalFlow {
            wall_layers: 0,
            ..flow
        },
    )
    .await;
    // Each wall face with three layers adds three cells.
    let added = (three.cells - none.cells) as f64 / three.wall_faces as f64;
    println!(
        "{} cells with 3 wall layers, {} without; {} wall faces: {added:.3} layers per wall face",
        three.cells, none.cells, three.wall_faces
    );
    assert!(added > 2.9 && added < 3.05, "{added}");
}

struct Meshed {
    cells: u64,
    wall_faces: u64,
}

/// Create the case in `case`, mesh it (blockMesh, snappyHexMesh and the
/// checkMesh gate) and count its cells and wall faces.
async fn mesh(case: &Path, stl: &Path, flow: InternalFlow) -> Meshed {
    let setup = Setup {
        internal: Some(flow),
        ..Default::default()
    };
    of::create_case_with_setup(
        case,
        false,
        Some(GeometryProfile {
            input: stl.to_owned(),
            scale: MILLIMETRE as f32,
            solidcraft: None,
            add_layers: false,
        }),
        Some(&setup),
        &fluidcraft::of::CaseOptions::default(),
    )
    .await
    .unwrap();
    of::mesh(case).await.unwrap();
    let poly = case.join("constant/polyMesh");
    let owner = std::fs::read_to_string(poly.join("owner")).unwrap();
    let cells = owner
        .split("nCells:")
        .nth(1)
        .and_then(|s| s.split_whitespace().next())
        .and_then(|n| n.trim_matches('"').parse().ok())
        .expect("nCells in the owner file's note");
    let boundary = std::fs::read_to_string(poly.join("boundary")).unwrap();
    let wall = boundary.split("    wall\n").nth(1).expect("a wall patch");
    let wall_faces = wall
        .split("nFaces")
        .nth(1)
        .and_then(|s| s.trim().trim_end_matches(';').split(';').next())
        .and_then(|n| n.trim().parse().ok())
        .expect("the wall's nFaces");
    Meshed { cells, wall_faces }
}
