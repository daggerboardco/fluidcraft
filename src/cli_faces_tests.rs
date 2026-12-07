//! The External volume's faces on the command line (#182), the second
//! route after the app: `new --domain` takes `faces`, each face's
//! condition reaches the case's field files, and `--outer-faces` is gone.
use super::*;

/// An External volume setup with `extra` added to its keys.
fn domain(extra: &str) -> String {
    let comma = if extra.is_empty() { "" } else { "," };
    format!(
        r#"{{"envelope_min":[0,0,0],"envelope_max":[1,1,1],"fluid_point":[0.05,0.05,0.05],"cell_size":0.1{comma}{extra}}}"#
    )
}

/// The condition of `patch` in a written field file: what is between its
/// braces, with the spacing made single.
fn condition(field: &str, patch: &str) -> String {
    let words = field.split_whitespace().collect::<Vec<_>>().join(" ");
    let start = words
        .find(&format!(" {patch} {{ "))
        .unwrap_or_else(|| panic!("no {patch} in {field}"))
        + patch.len()
        + 4;
    let end = start + words[start..].find(" }").unwrap();
    words[start..end].to_string()
}

/// `new` with `args` after the case path: each of `0/U`, `0/p`, `0/nut`
/// and `0/nuTilda` as written.
async fn fields(args: &[&str]) -> [String; 4] {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = dir.path().join("case");
    let case_arg = case.display().to_string();
    let all = ["fluidcraft", "new", case_arg.as_str()]
        .into_iter()
        .chain(args.iter().copied());
    run(Args::try_parse_from(all).unwrap()).await.unwrap();
    ["U", "p", "nut", "nuTilda"]
        .map(|name| std::fs::read_to_string(case.join("0").join(name)).unwrap())
}

/// `new` with `--domain setup` refused when the command line is read:
/// its message. Nothing is written.
fn refused(setup: &str) -> String {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = dir.path().join("case");
    let error = Args::try_parse_from([
        "fluidcraft",
        "new",
        &case.display().to_string(),
        "--domain",
        setup,
    ])
    .unwrap_err()
    .to_string();
    assert!(!case.exists(), "{setup}");
    error
}

/// With no faces given, the generated box and a set size both start as a
/// new study does: a Velocity inlet on x-min, a Pressure outlet on x-max,
/// Slip/Symmetry on the other four (docs/adr/0026).
#[tokio::test]
async fn with_no_faces_given_the_new_study_conditions_are_written() {
    let explicit = domain("");
    for args in [vec![], vec!["--domain", explicit.as_str()]] {
        let [u, p, ..] = fields(&args).await;
        assert_eq!(
            condition(&u, "xMin"),
            "type fixedValue; value uniform (0.1 0 0);"
        );
        assert_eq!(condition(&p, "xMax"), "type fixedValue; value uniform 0;");
        for side in ["yMin", "yMax", "zMin", "zMax"] {
            assert_eq!(condition(&u, side), "type slip;", "{args:?} {side}");
            assert_eq!(condition(&p, side), "type zeroGradient;", "{args:?} {side}");
        }
    }
}

/// `faces` gives any face any condition: here the inlet on y-max blowing
/// down, the outlet on y-min, a ground plane on z-min, and the x faces
/// Slip/Symmetry. Faces left out keep their default.
#[tokio::test]
async fn domain_faces_reach_each_field() {
    let setup = domain(
        r#""faces":{"y-max":{"type":"velocity_inlet","speed":2},"y-min":{"type":"pressure_outlet","pressure_pa":0},"z-min":{"type":"wall"},"x-min":{"type":"slip"},"x-max":{"type":"slip"}}"#,
    );
    let [u, p, nut, nu_tilda] = fields(&["--domain", &setup]).await;
    let table = [
        (
            "yMax",
            "type fixedValue; value uniform (0 -2 0);",
            "type zeroGradient;",
            "type fixedValue; value uniform 1e-05;",
        ),
        (
            "yMin",
            "type pressureInletOutletVelocity; value uniform (0 0 0);",
            "type fixedValue; value uniform 0;",
            "type zeroGradient;",
        ),
        (
            "zMin",
            "type noSlip;",
            "type zeroGradient;",
            "type fixedValue; value uniform 1e-05;",
        ),
        (
            "zMax",
            "type slip;",
            "type zeroGradient;",
            "type zeroGradient;",
        ),
        (
            "xMin",
            "type slip;",
            "type zeroGradient;",
            "type zeroGradient;",
        ),
        (
            "xMax",
            "type slip;",
            "type zeroGradient;",
            "type zeroGradient;",
        ),
    ];
    for (patch, u_expected, p_expected, nu_tilda_expected) in table {
        assert_eq!(condition(&u, patch), u_expected, "{patch}");
        assert_eq!(condition(&p, patch), p_expected, "{patch}");
        assert_eq!(condition(&nut, patch), "type zeroGradient;", "{patch}");
        assert_eq!(condition(&nu_tilda, patch), nu_tilda_expected, "{patch}");
    }
}

/// An unknown face, type or key, a face given twice or both ways, and a
/// face value that can't be written are refused by name when the command
/// line is read, before anything is written.
#[test]
fn faces_are_refused_by_name_before_anything_is_written() {
    let table = [
        (
            r#""faces":{"front":{"type":"wall"}}"#,
            "unknown face `front`",
        ),
        (
            r#""faces":{"z-min":{"type":"door"}}"#,
            "Faces `z-min`: unknown variant `door`",
        ),
        (
            r#""faces":{"z-min":{"type":"wall","speed":1}}"#,
            "Faces `z-min`: unknown field `speed`",
        ),
        (
            r#""faces":{"z-min":{"type":"wall"},"z-min":{"type":"slip"}}"#,
            "`z-min` is assigned twice",
        ),
        (
            r#""faces":{"x-min":{"type":"slip"}},"inlet_velocity":[1,0,0]"#,
            "x-min is given in `faces` and by the older `inlet_velocity`",
        ),
        (
            r#""faces":{"z-min":{"type":"wall"}},"outer_faces":{"sides":"wall"}"#,
            "`outer_faces` is the older form",
        ),
        (
            r#""faces":{"y-min":{"type":"velocity_inlet","speed":0}}"#,
            "Velocity `y-min` needs a speed above 0",
        ),
    ];
    for (extra, says) in table {
        let error = refused(&domain(extra));
        assert!(error.contains(says), "{extra}: {error}");
    }
}

/// Faces without an inflow or a pressure condition are written as given,
/// so the case can be meshed: only Solve needs them (docs/adr/0010).
#[tokio::test]
async fn faces_without_an_inflow_or_a_pressure_are_written() {
    for (extra, patch, expected) in [
        (r#""faces":{"x-min":{"type":"slip"}}"#, "xMin", "type slip;"),
        (
            r#""faces":{"x-max":{"type":"wall"}}"#,
            "xMax",
            "type noSlip;",
        ),
    ] {
        let [u, ..] = fields(&["--domain", &domain(extra)]).await;
        assert_eq!(condition(&u, patch), expected, "{extra}");
    }
}

/// `--outer-faces` is gone: `--domain`'s `faces` replaces it.
#[test]
fn the_outer_faces_option_is_gone() {
    let error = Args::try_parse_from([
        "fluidcraft",
        "new",
        "case",
        "--outer-faces",
        r#"{"lower":"wall"}"#,
    ])
    .unwrap_err()
    .to_string();
    assert!(
        error.contains("unexpected argument '--outer-faces'"),
        "{error}"
    );
}

/// Internal flow has no External volume: `faces` and `outer_faces` are
/// refused by name, not as unknown keys (#157 story 25).
#[test]
fn internal_flow_refuses_faces() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = dir.path().join("case");
    for (extra, key) in [
        (r#""faces":{"z-min":{"type":"wall"}}"#, "`faces`"),
        (r#""outer_faces":{"sides":"wall"}"#, "`outer_faces`"),
    ] {
        let flow = format!(
            r#"{{"cell_size":0.001,"wall_layers":0,"boundaries":{{"inlet":{{"type":"velocity_inlet","speed":0.1}},"outlet":{{"type":"pressure_outlet","pressure_pa":0}},"wall":{{"type":"wall"}}}},{extra}}}"#
        );
        let error = Args::try_parse_from([
            "fluidcraft",
            "new",
            &case.display().to_string(),
            "--geometry",
            "fluid.stl",
            "--internal-flow",
            &flow,
        ])
        .unwrap_err()
        .to_string();
        assert!(error.contains(key), "{error}");
        assert!(error.contains("Internal flow has none"), "{error}");
        assert!(!error.contains("unknown field"), "{error}");
        assert!(!case.exists());
    }
}

/// The case keeps every face's condition in `fluidcraft-domain.json`, and
/// none of the older keys.
#[tokio::test]
async fn the_case_keeps_every_faces_condition() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = dir.path().join("case");
    let setup = domain(r#""inlet_velocity":[0.25,0,0],"faces":{"z-min":{"type":"wall"}}"#);
    let args = [
        "fluidcraft",
        "new",
        &case.display().to_string(),
        "--domain",
        &setup,
    ];
    run(Args::try_parse_from(args).unwrap()).await.unwrap();
    let kept: serde_json::Value =
        serde_json::from_slice(&std::fs::read(case.join("fluidcraft-domain.json")).unwrap())
            .unwrap();
    assert_eq!(
        kept["faces"]["z-min"],
        serde_json::json!({"type": "wall"}),
        "{kept}"
    );
    assert_eq!(
        kept["faces"]["x-min"],
        serde_json::json!({"type": "velocity_inlet", "speed": 0.25}),
        "{kept}"
    );
    assert_eq!(
        kept["faces"]["y-max"],
        serde_json::json!({"type": "slip"}),
        "{kept}"
    );
    assert_eq!(kept.get("inlet_velocity"), None, "{kept}");
}

/// #192: the `fluidcraft-domain.json` the app writes for a fitted model,
/// with Refine near the model on and off, goes back through `new --domain`
/// as it is: Fit's region `near_model` is then a region like any other,
/// meshed as Refine near the model says, and the case gets the same
/// snappyHexMeshDict.
#[tokio::test]
async fn the_apps_domain_file_goes_back_through_domain() {
    use crate::meshing::BoundingBox;
    let dir = crate::test_dirs::tempdir().unwrap();
    // The 4 × 80 × 120 mm plate, in metres.
    let stl = dir.path().join("plate.stl");
    let (x, y, z) = (0.004, 0.08, 0.12);
    let p = |i: u8, j: u8, k: u8| [f64::from(i) * x, f64::from(j) * y, f64::from(k) * z];
    let quads = [
        [p(0, 0, 0), p(0, 1, 0), p(1, 1, 0), p(1, 0, 0)],
        [p(0, 0, 1), p(1, 0, 1), p(1, 1, 1), p(0, 1, 1)],
        [p(0, 0, 0), p(1, 0, 0), p(1, 0, 1), p(0, 0, 1)],
        [p(0, 1, 0), p(0, 1, 1), p(1, 1, 1), p(1, 1, 0)],
        [p(0, 0, 0), p(0, 0, 1), p(0, 1, 1), p(0, 1, 0)],
        [p(1, 0, 0), p(1, 1, 0), p(1, 1, 1), p(1, 0, 1)],
    ];
    let mut text = String::from("solid plate\n");
    for [a, b, c, d] in quads {
        for t in [[a, b, c], [a, c, d]] {
            text.push_str("facet normal 0 0 0\nouter loop\n");
            for v in t {
                text.push_str(&format!("vertex {} {} {}\n", v[0], v[1], v[2]));
            }
            text.push_str("endloop\nendfacet\n");
        }
    }
    text.push_str("endsolid plate\n");
    std::fs::write(&stl, text).unwrap();
    let plate = BoundingBox {
        min: [0.; 3],
        max: [x, y, z],
    };
    for on in [true, false] {
        let mut setup = crate::domain::Setup::default();
        crate::external_volume::fit(&mut setup, &plate);
        crate::external_volume::set_refine_near_model(&mut setup, &plate, on);
        // As the app writes it into the case.
        let written = String::from_utf8(serde_json::to_vec_pretty(&setup).unwrap()).unwrap();
        let new = |name: &str, domain: String| {
            let case = dir.path().join(format!("{name}-{on}"));
            let args = [
                "fluidcraft".to_owned(),
                "new".into(),
                case.display().to_string(),
                "--geometry".into(),
                stl.display().to_string(),
                "--domain".into(),
                domain,
            ];
            (case, Args::try_parse_from(args).unwrap())
        };
        let (first, args) = new("first", written);
        run(args).await.unwrap();
        let again = std::fs::read_to_string(first.join("fluidcraft-domain.json")).unwrap();
        let (second, args) = new("second", again);
        run(args).await.unwrap();
        let snappy = |case: &std::path::Path| {
            std::fs::read_to_string(case.join("system/snappyHexMeshDict")).unwrap()
        };
        assert_eq!(snappy(&first), snappy(&second), "on: {on}");
        assert_eq!(snappy(&first).contains("region_near_model"), on, "on: {on}");
    }
}

/// #192: `--domain` takes Refine near the model off, saves it in the
/// case's `fluidcraft-domain.json`, and a setup read back from that file
/// leaves Fit's region out of the case; the user's regions are meshed.
#[tokio::test]
async fn domain_keeps_refine_near_model_off() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = dir.path().join("case");
    let case_arg = case.display().to_string();
    let given = r#"{"envelope_min":[0,0,0],"envelope_max":[1,1,1],"fluid_point":[0.05,0.05,0.05],"cell_size":0.1,"refine_near_model":false,"refinement_regions":[{"name":"wake","shape":"box","min":[0.2,0.2,0.2],"max":[0.4,0.4,0.4],"cell_size":0.025}]}"#;
    run(Args::try_parse_from(["fluidcraft", "new", case_arg.as_str(), "--domain", given]).unwrap())
        .await
        .unwrap();
    let saved = std::fs::read_to_string(case.join("fluidcraft-domain.json")).unwrap();
    let mut setup: crate::domain::Setup = serde_json::from_str(&saved).unwrap();
    assert!(!setup.refine_near_model, "{saved}");
    let snappy = std::fs::read_to_string(case.join("system/snappyHexMeshDict")).unwrap();
    assert!(snappy.contains("region_wake"), "{snappy}");
    // Fit's region in the setup read back: left out of the case while off.
    setup
        .refinement_regions
        .push(crate::domain::RefinementRegion::Box {
            name: crate::external_volume::FIT_REGION.into(),
            min: [0.45; 3],
            max: [0.55; 3],
            cell_size: 0.025,
        });
    let (_, written) = crate::of::box_dicts(Some(&setup));
    assert!(written.contains("region_wake") && !written.contains("region_near_model"));
    setup.refine_near_model = true;
    let (_, written) = crate::of::box_dicts(Some(&setup));
    assert!(written.contains("region_near_model"), "{written}");
}
