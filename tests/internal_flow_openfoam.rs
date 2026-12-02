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
    mesh_with(
        case,
        stl,
        flow,
        &fluidcraft::initial::FieldInputs::default(),
    )
    .await
}

/// [`mesh`] with the case's field inputs (its fluid density).
async fn mesh_with(
    case: &Path,
    stl: &Path,
    flow: InternalFlow,
    inputs: &fluidcraft::initial::FieldInputs,
) -> Mesh {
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
    of::create_case_with_setup(case, false, Some(profile), Some(&setup), inputs)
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

/// The flow through `patch` at the latest time, m³/s: positive out of the
/// fluid (OpenFOAM's flux sign).
fn patch_flow(case: &Path, patch: &str) -> f64 {
    let text = tool(
        case,
        "foamPostProcess",
        &[
            "-latestTime",
            "-func",
            &format!("patchFlowRate(patch={patch})"),
        ],
    );
    number_after(&text, &format!("sum({patch}) of phi ="))
}

/// #150 (docs/adr/0010) in OpenFOAM: a velocity in and a Static pressure
/// out carry the set flow through the pipe; Reverse makes it leave through
/// the velocity surface, and a Total pressure opening then draws it in
/// from still surroundings.
#[tokio::test]
#[ignore = "requires OpenFOAM 14 tools on PATH"]
async fn boundary_conditions_drive_the_flow_as_set() {
    use fluidcraft::internal_flow::{Boundary, Profile};
    let dir = tempfile::tempdir().unwrap();
    let (radius, length, segments) = (5., 30., 48);
    let surface = fixtures::cylinder(radius, length, segments);
    let stl = dir.path().join("fluid.stl");
    std::fs::write(&stl, surface.to_ascii()).unwrap();
    let speed = 0.05;
    let area = surface
        .regions
        .iter()
        .find(|r| r.name == "inlet")
        .unwrap()
        .triangles
        .iter()
        .map(|t| {
            let (a, b) = (
                [t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]],
                [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]],
            );
            let c = [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ];
            0.5 * (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt()
        })
        .sum::<f64>()
        * 1e-6;
    let q = speed * area;
    for (name, reverse, total) in [("into", false, false), ("reversed", true, true)] {
        let mut flow = InternalFlow {
            cell_size: 0.001,
            wall_layers: 0,
            ..Default::default()
        };
        flow.boundaries.insert(
            "inlet".into(),
            Boundary::VelocityInlet {
                speed,
                profile: Profile::Constant,
                reverse,
            },
        );
        flow.boundaries.insert(
            "outlet".into(),
            Boundary::PressureOutlet {
                pressure_pa: 0.,
                absolute: false,
                total,
                other_fluid: false,
            },
        );
        let case = dir.path().join(name);
        mesh(&case, &stl, flow).await;
        let control = case.join("system/controlDict");
        for (entry, value) in [("endTime", "0.3"), ("writeInterval", "0.3")] {
            tool(
                &case,
                "foamDictionary",
                &[control.to_str().unwrap(), "-entry", entry, "-set", value],
            );
        }
        let run = of::solve_parallel(&case, "foamRun", 1).await.unwrap();
        assert!(run.max_final_residual().is_some_and(f64::is_finite));
        let (inlet, outlet) = (patch_flow(&case, "inlet"), patch_flow(&case, "outlet"));
        println!(
            "{name}: set {q:.4e} m³/s; inlet {inlet:.4e}, outlet {outlet:.4e} (positive leaves)"
        );
        let sign = if reverse { 1. } else { -1. };
        assert!(
            (inlet / (sign * q) - 1.).abs() < 0.02,
            "{name}: inlet {inlet} vs {q}"
        );
        assert!(
            (outlet / (-sign * q) - 1.).abs() < 0.02,
            "{name}: outlet {outlet} vs {q}"
        );
    }
}

/// k-omega SST with ADR 0011's inlet turbulence (#153), per inlet: a duct
/// with two inlets of different speeds and sizes. foamRun accepts the fixed
/// inlet k and omega and keeps each at its own k = ½ (I U)² and omega =
/// √k / (Cμ^¼ · 0.07 D_h), worked out here from the ADR's formula and the
/// inlets' own numbers, and the run stays finite.
#[tokio::test]
#[ignore = "requires OpenFOAM 14 tools on PATH"]
async fn sst_inlet_turbulence_is_fixed_as_adr_0011_defines_it() {
    use fluidcraft::internal_flow::{Boundary, Momentum, Profile, Region};
    let dir = tempfile::tempdir().unwrap();
    // A 20 × 10 × 10 mm duct: "inlet" is the x = 0 face (10 × 10 mm), "feed"
    // the top face (20 × 10 mm), "outlet" the x = 20 face.
    let mut surface = fixtures::cuboid([0., 0., 0.], [20., 10., 10.]);
    let wall = surface
        .regions
        .iter_mut()
        .find(|r| r.name == "wall")
        .unwrap();
    let top: Vec<_> = wall.triangles.drain(2..4).collect();
    assert!(top.iter().flatten().all(|v| v[2] == 10.), "the top face");
    surface.regions.push(Region {
        name: "feed".into(),
        triangles: top,
    });
    let stl = dir.path().join("fluid.stl");
    std::fs::write(&stl, surface.to_ascii()).unwrap();
    let intensity = 0.05;
    // The feed: 0.2 m/s over its 200 mm², as a volume flow rate.
    let (inlet_speed, feed_speed) = (0.5, 0.2);
    let mut flow = InternalFlow {
        cell_size: 0.001,
        wall_layers: 0,
        momentum: Momentum::KOmegaSst {
            turbulence_intensity: intensity,
            mixing_length: None,
        },
        ..Default::default()
    };
    flow.boundaries
        .insert("inlet".into(), Boundary::velocity(inlet_speed));
    flow.boundaries.insert(
        "feed".into(),
        Boundary::VolumeFlowRate {
            volume_flow_m3_s: feed_speed * 200e-6,
            profile: Profile::Constant,
            reverse: false,
        },
    );
    let case = dir.path().join("sst");
    mesh(&case, &stl, flow).await;
    let control = case.join("system/controlDict");
    for (entry, value) in [("endTime", "0.02"), ("writeInterval", "0.02")] {
        tool(
            &case,
            "foamDictionary",
            &[control.to_str().unwrap(), "-entry", entry, "-set", value],
        );
    }
    let run = of::solve_parallel(&case, "foamRun", 1).await.unwrap();
    assert!(run.max_final_residual().is_some_and(f64::is_finite));
    // ADR 0011 by hand: k = ½ (I U)²; omega = √k / (0.09^¼ · 0.07 D_h),
    // D_h = 4 A / P: 10 mm for the 10 × 10 mm inlet, 13.33 mm for the
    // 20 × 10 mm feed.
    let adr = |speed: f64, d_h: f64| {
        let k = 0.5 * (intensity * speed) * (intensity * speed);
        (k, k.sqrt() / (0.09_f64.sqrt().sqrt() * 0.07 * d_h))
    };
    let expected = [
        ("inlet", adr(inlet_speed, 0.010)),
        ("feed", adr(feed_speed, 4. * 200e-6 / 0.060)),
    ];
    // The two inlets' values differ: a mix-up between them fails below.
    assert!(expected[0].1 .0 > 6. * expected[1].1 .0);
    // The last written time's inlet values are still the fixed ones.
    let last = std::fs::read_dir(&case)
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().to_str()?.parse::<f64>().ok())
        .fold(0.0, f64::max);
    assert!(last > 0.0, "no time written");
    let time = case.join(format!("{last}"));
    for (patch, (k, omega)) in expected {
        for (field, want) in [("k", k), ("omega", omega)] {
            let value = tool(
                &case,
                "foamDictionary",
                &[
                    time.join(field).to_str().unwrap(),
                    "-entry",
                    &format!("boundaryField/{patch}/value"),
                    "-value",
                ],
            );
            let got: f64 = value
                .trim()
                .trim_start_matches("uniform")
                .trim()
                .parse()
                .unwrap_or_else(|_| panic!("{patch} {field}: {value}"));
            println!("{patch} {field}: {got:e} (ADR 0011: {want:e})");
            assert!(
                (got / want - 1.).abs() < 1e-5,
                "{patch} {field} {got} vs {want}"
            );
        }
    }
}

/// Gravity through the pressure (#154, docs/adr/0017) in OpenFOAM, on a
/// vertical pipe 10 mm across and 100 mm tall (inlet at the bottom, outlet
/// at the top, ν 1.4e-5 m²/s, water's 1000 kg/m³ for the pascals):
/// - a closed box of still fluid is solved with a uniform pressure and,
///   with the gravity its case records, shows the hydrostatic pressure
///   once ρ g·r is added back (without gravity, none);
/// - two openings into the same fluid at their hydrostatic pressures give
///   no flow;
/// - a bottom pressure δ above hydrostatic drives the flow the
///   gravity-free pipe gets from δ, and the Poiseuille flow within the
///   mesh error.
#[tokio::test]
#[ignore = "requires OpenFOAM 14 tools on PATH"]
async fn gravity_through_the_pressure_drives_only_what_it_should() {
    use fluidcraft::internal_flow::Boundary;
    let dir = tempfile::tempdir().unwrap();
    let (radius, height) = (5., 100.);
    let surface = fixtures::cylinder(radius, height, 48);
    let stl = dir.path().join("fluid.stl");
    std::fs::write(&stl, surface.to_ascii()).unwrap();
    let inputs = fluidcraft::initial::FieldInputs::with_density(1000.);
    let g = 9.80665;
    let down = Some([0., 0., -g]);
    let (r, h, nu) = (radius * 1e-3, height * 1e-3, 1.4e-5);
    // δ for a 0.01 m/s mean speed: 8 ν U L / R², kinematic, then in Pa.
    let delta_pa = 8. * nu * 0.01 * h / (r * r) * 1000.;
    let poiseuille = std::f64::consts::PI * r.powi(4) * (delta_pa / 1000.) / (8. * nu * h);
    let run = |name: &'static str,
               end: &'static str,
               gravity: Option<[f64; 3]>,
               bottom: Boundary,
               top: Boundary| {
        let mut flow = InternalFlow {
            cell_size: 0.001,
            wall_layers: 0,
            gravity,
            ..Default::default()
        };
        flow.boundaries.insert("inlet".into(), bottom);
        flow.boundaries.insert("outlet".into(), top);
        let case = dir.path().join(name);
        let (stl, inputs) = (stl.clone(), inputs);
        async move {
            mesh_with(&case, &stl, flow, &inputs).await;
            let control = case.join("system/controlDict");
            for (entry, value) in [("endTime", end), ("writeInterval", end)] {
                tool(
                    &case,
                    "foamDictionary",
                    &[control.to_str().unwrap(), "-entry", entry, "-set", value],
                );
            }
            let started = std::time::Instant::now();
            let solved = of::solve_parallel(&case, "foamRun", 1).await.unwrap();
            println!(
                "{name}: solved to {end} s in {:.1} s",
                started.elapsed().as_secs_f64()
            );
            assert!(solved.max_final_residual().is_some_and(f64::is_finite));
            case
        }
    };
    let pressure = |pa: f64| Boundary::pressure(pa);
    // Closed: slip ends, no flow condition. Nothing in the case drives a
    // flow, so the speed alone proves nothing; what is checked is the
    // pressure: the solver's leaves out the hydrostatic part (uniform), and
    // the gravity the case records, read as the app reads it for results,
    // puts ρ g Δz back. The same box without gravity shows none.
    let limits = fluidcraft::fields::Limits::default();
    let progress = fluidcraft::fields::Progress::default();
    let shown_range = |case: &Path| -> (f64, f64, f64) {
        let mesh = fluidcraft::fields::load_mesh(case, &limits, &progress).unwrap();
        let raw = fluidcraft::fields::load_field(&mesh, "0.05", "p", &limits, &progress).unwrap();
        let solved = raw.range[1] - raw.range[0];
        let shown = match fluidcraft::pressure::case_gravity(case).unwrap() {
            Some(g) => raw.with_height(&mesh, g),
            None => raw,
        }
        .as_static_pressure(1000.);
        let centres = mesh.cell_centres();
        let (low, high) = centres
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, hi), c| {
                (l.min(c[2]), hi.max(c[2]))
            });
        (solved, shown.range[1] - shown.range[0], high - low)
    };
    let case = run("closed", "0.05", down, Boundary::Slip {}, Boundary::Slip {}).await;
    assert_eq!(
        fluidcraft::pressure::case_gravity(&case).unwrap(),
        down,
        "the case records gravity"
    );
    let (solved, shown, dz) = shown_range(&case);
    let hydrostatic = 1000. * g * dz;
    println!(
        "closed: solved p range {solved:e} m²/s², shown {shown:.4} Pa, ρ g Δz {hydrostatic:.4} Pa"
    );
    assert!(
        solved < 1e-6 * g * dz,
        "the solver leaves out the height: {solved}"
    );
    assert!(
        (shown / hydrostatic - 1.).abs() < 1e-6,
        "{shown} vs {hydrostatic}"
    );
    let plain = run(
        "closed-no-gravity",
        "0.05",
        None,
        Boundary::Slip {},
        Boundary::Slip {},
    )
    .await;
    assert_eq!(fluidcraft::pressure::case_gravity(&plain).unwrap(), None);
    let (_, shown_plain, _) = shown_range(&plain);
    println!("closed without gravity: shown {shown_plain:e} Pa");
    assert!(shown_plain < 1e-6 * hydrostatic, "{shown_plain}");
    // Openings into the same fluid at its hydrostatic pressures: no flow.
    let still = run("still", "5", down, pressure(1000. * g * h), pressure(0.)).await;
    let q_still = patch_flow(&still, "outlet");
    // δ above hydrostatic at the bottom: the flow δ drives without gravity.
    let driven = run(
        "driven",
        "5",
        down,
        pressure(1000. * g * h + delta_pa),
        pressure(0.),
    )
    .await;
    let q_driven = patch_flow(&driven, "outlet");
    let level = run("level", "5", None, pressure(delta_pa), pressure(0.)).await;
    let q_level = patch_flow(&level, "outlet");
    println!(
        "still {q_still:.4e} m³/s; driven {q_driven:.4e}; gravity-free {q_level:.4e}; Poiseuille {poiseuille:.4e} (δ {delta_pa:.4} Pa)"
    );
    assert!(q_still.abs() < 1e-3 * poiseuille, "false flow {q_still}");
    assert!(
        (q_driven / q_level - 1.).abs() < 1e-3,
        "{q_driven} vs {q_level}"
    );
    assert!(
        (q_driven / poiseuille - 1.).abs() < 0.1,
        "{q_driven} vs {poiseuille}"
    );
}
