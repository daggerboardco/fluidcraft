//! Opt-in OpenFOAM 14 internal-flow meshing (docs/internal-flow.md).
//!
//! Source the OpenFOAM Foundation 14 environment, then run
//! `cargo test --release --test internal_flow_openfoam -- --ignored --nocapture`.
//! The generated-cylinder test needs only OpenFOAM. The pipe test also needs
//! `FLUIDCRAFT_PIPE_STL`, the pipe example's named-region fluid STL in mm; it
//! meshes at 0.5 mm with 3 wall layers, runs a short laminar solve and prints
//! the pressure drop. The generated case runs three flow-through times; this
//! test overrides that with `FLUIDCRAFT_PIPE_END_TIME` (default 0.2 s) and
//! `FLUIDCRAFT_PIPE_RANKS` (default 1) control that solve.
use fluidcraft::{
    domain::Setup,
    internal_flow::{fixtures, InternalFlow},
    of::{self, GeometryProfile},
};
use std::path::Path;
use std::process::Command;

fn tool(case: &Path, program: &str, args: &[&str]) -> String {
    let output = Command::new(program)
        .args(args)
        .arg("-case")
        .arg(case)
        .output()
        .unwrap_or_else(|e| {
            panic!("{program} unavailable ({e}); source the OpenFOAM 14 environment")
        });
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.status.success(), "{program} failed:\n{text}");
    text
}

fn number_after(text: &str, key: &str) -> f64 {
    let rest = &text[text.find(key).unwrap_or_else(|| panic!("no `{key}`")) + key.len()..];
    rest.split_whitespace()
        .next()
        .unwrap()
        .trim_end_matches(['.', ';'])
        .parse()
        .unwrap()
}

struct Mesh {
    cells: f64,
    volume: f64,
}

/// Create and mesh an internal-flow case; check patches and `checkMesh`.
async fn mesh(case: &Path, stl: &Path, flow: InternalFlow) -> Mesh {
    let setup = Setup {
        internal: Some(flow),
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
    of::mesh(case).await.unwrap();
    let boundary = std::fs::read_to_string(case.join("constant/polyMesh/boundary")).unwrap();
    for (patch, kind) in [("inlet", "patch"), ("outlet", "patch"), ("wall", "wall")] {
        let block = boundary
            .split_once(&format!("    {patch}\n"))
            .unwrap_or_else(|| panic!("patch {patch} missing:\n{boundary}"))
            .1;
        let block = &block[..block.find('}').unwrap()];
        assert!(
            block.contains(&format!("type            {kind};")),
            "{block}"
        );
        assert!(number_after(block, "nFaces") > 0., "{patch} has no faces");
    }
    let check = tool(case, "checkMesh", &[]);
    assert!(check.contains("Mesh OK."), "{check}");
    let mesh = Mesh {
        cells: number_after(&check, "cells:"),
        volume: number_after(&check, "Total volume ="),
    };
    println!(
        "{}: cells {} volume {:.6e} m³, max non-orthogonality {}, max skewness {}",
        case.file_name().unwrap().to_string_lossy(),
        mesh.cells,
        mesh.volume,
        number_after(&check, "Mesh non-orthogonality Max:"),
        number_after(&check, "Max skewness =")
    );
    mesh
}

#[tokio::test]
#[ignore = "requires OpenFOAM 14 tools on PATH"]
async fn generated_cylinder_meshes_its_fluid_region() {
    let dir = tempfile::tempdir().unwrap();
    let (radius, length, segments) = (5., 30., 64);
    let surface = fixtures::cylinder(radius, length, segments);
    let stl = dir.path().join("fluid.stl");
    std::fs::write(&stl, surface.to_ascii()).unwrap();
    let mesh = mesh(&dir.path().join("case"), &stl, InternalFlow::default()).await;
    let expected = surface.signed_volume() * 1e-9;
    assert!(
        (mesh.volume / expected - 1.).abs() < 0.03,
        "volume {} vs {expected}",
        mesh.volume
    );
}

#[tokio::test]
#[ignore = "requires OpenFOAM 14 tools and FLUIDCRAFT_PIPE_STL"]
async fn pipe_example_meshes_and_solves() {
    let stl = std::env::var_os("FLUIDCRAFT_PIPE_STL").expect("FLUIDCRAFT_PIPE_STL");
    let end_time = std::env::var("FLUIDCRAFT_PIPE_END_TIME").unwrap_or_else(|_| "0.2".into());
    let ranks: usize = std::env::var("FLUIDCRAFT_PIPE_RANKS")
        .map(|r| r.parse().unwrap())
        .unwrap_or(1);
    let dir = tempfile::tempdir().unwrap();
    let case = dir.path().join("pipe");
    let mesh = mesh(&case, Path::new(&stl), InternalFlow::default()).await;
    // Pipe example (CONTEXT.md): about 170,000 cells at 0.5 mm with 3 layers;
    // the capped bore encloses 20,580.4 mm³.
    assert!(
        (85_000. ..=255_000.).contains(&mesh.cells),
        "cells {}",
        mesh.cells
    );
    assert!(
        (mesh.volume / 20_580.4e-9 - 1.).abs() < 0.03,
        "volume {}",
        mesh.volume
    );

    // Short laminar water solve: nu = 1e-6 m²/s, 0.1 m/s inlet, outlet p = 0.
    let control = case.join("system/controlDict");
    for (entry, value) in [
        ("endTime", end_time.as_str()),
        ("writeInterval", end_time.as_str()),
    ] {
        tool(
            &case,
            "foamDictionary",
            &[control.to_str().unwrap(), "-entry", entry, "-set", value],
        );
    }
    std::fs::write(
        case.join("constant/transportProperties"),
        "FoamFile { version 2.0; format ascii; class dictionary; object transportProperties; }\ntransportModel Newtonian;\nviscosityModel constant;\nrho 998.2;\nnu 1e-06;\n",
    )
    .unwrap();
    let run = of::solve_parallel(&case, "foamRun", ranks).await.unwrap();
    assert!(run.max_final_residual().is_some_and(f64::is_finite));
    let average = tool(
        &case,
        "foamPostProcess",
        &[
            "-latestTime",
            "-func",
            "patchAverage(patch=inlet, fields=(p))",
        ],
    );
    let inlet = number_after(&average, "areaAverage(inlet) of p =");
    assert!(inlet.is_finite() && inlet > 0., "inlet pressure {inlet}");
    // For scale only, over the bore length L = V / A: fully developed
    // Poiseuille 32 nu L U / D^2, and Shah's (1978) developing-flow apparent
    // friction factor, dp = 2 f_app U^2 L / D with x+ = L / (D Re).
    let (nu, u, d): (f64, f64, f64) = (1e-6, 0.1, 0.01);
    let length = 20_580.4e-9 / (std::f64::consts::PI * (d / 2.).powi(2));
    let poiseuille = 32. * nu * length * u / d.powi(2);
    let re = u * d / nu;
    let x = length / (d * re);
    let f_re =
        3.44 / x.sqrt() + (1.25 / (4. * x) + 16. - 3.44 / x.sqrt()) / (1. + 0.00021 * x.powi(-2));
    let shah = 2. * (f_re / re) * u * u * length / d;
    println!(
        "pressure drop at t = {end_time} s: {inlet:.6e} m²/s² ({:.4} Pa at rho 998.2); over L = {:.1} mm: Poiseuille {poiseuille:.4e}, Shah developing flow {shah:.4e} m²/s²",
        inlet * 998.2,
        length * 1e3
    );
}
