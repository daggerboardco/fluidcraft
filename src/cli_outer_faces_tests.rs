//! The External volume's outer faces on the command line (#159): `new
//! --domain` takes `outer_faces`, and the case's field files get each side
//! group's condition.
use super::*;

/// A Flow box setup with `extra` added to its keys.
fn domain(extra: &str) -> String {
    let comma = if extra.is_empty() { "" } else { "," };
    format!(
        r#"{{"envelope_min":[0,0,0],"envelope_max":[1,1,1],"fluid_point":[0.05,0.05,0.05],"cell_size":0.1,"inlet_velocity":[0.25,0,0]{comma}{extra}}}"#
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

const SIDES: [&str; 3] = ["lowerWall", "upperWall", "sideWalls"];

/// Each side group's key, with its patch in [`SIDES`].
const GROUPS: [&str; 3] = ["lower", "upper", "sides"];

/// Each field's condition on a Slip/Symmetry side group.
const SLIP: [&str; 4] = [
    "type slip;",
    "type zeroGradient;",
    "type zeroGradient;",
    "type zeroGradient;",
];

/// With nothing set, every side group is Slip/Symmetry (docs/adr/0026),
/// with or without an explicit Flow box.
#[tokio::test]
async fn with_nothing_set_every_side_is_slip() {
    let explicit = domain("");
    for args in [vec![], vec!["--domain", explicit.as_str()]] {
        let written = fields(&args).await;
        for (field, slip) in written.iter().zip(SLIP) {
            for side in SIDES {
                assert_eq!(condition(field, side), slip, "{args:?} {side}: {field}");
            }
        }
    }
}

/// Each field's condition on a no-slip side group: the box's walls before
/// #159.
const WALL: [&str; 4] = [
    "type noSlip;",
    "type zeroGradient;",
    "type zeroGradient;",
    "type fixedValue; value uniform 1e-05;",
];

/// Each side group set to a wall on its own is written as no-slip; the
/// others stay Slip/Symmetry, and the inlet and outlet keep their
/// conditions whatever is chosen.
#[tokio::test]
async fn each_side_group_can_be_a_wall_on_its_own() {
    let plain = fields(&["--domain", &domain("")]).await;
    let ends = |written: &[String; 4]| {
        (written.iter())
            .flat_map(|field| ["inlet", "outlet"].map(|end| condition(field, end)))
            .collect::<Vec<_>>()
    };
    for (group, patch) in GROUPS.into_iter().zip(SIDES) {
        let setup = domain(&format!(r#""outer_faces":{{"{group}":"wall"}}"#));
        let written = fields(&["--domain", &setup]).await;
        for (i, field) in written.iter().enumerate() {
            for side in SIDES {
                let expected = if side == patch { WALL[i] } else { SLIP[i] };
                assert_eq!(condition(field, side), expected, "{group} {side}: {field}");
            }
        }
        assert_eq!(ends(&written), ends(&plain), "{group}");
    }
}

/// The baseline box (no --domain) takes the side groups from
/// `--outer-faces` (#157): each one set to a wall on its own is written
/// as no-slip, the others stay Slip/Symmetry.
#[tokio::test]
async fn the_baseline_box_takes_outer_faces_without_a_domain() {
    for (group, patch) in GROUPS.into_iter().zip(SIDES) {
        let faces = format!(r#"{{"{group}":"wall"}}"#);
        let written = fields(&["--outer-faces", &faces]).await;
        for (i, field) in written.iter().enumerate() {
            for side in SIDES {
                let expected = if side == patch { WALL[i] } else { SLIP[i] };
                assert_eq!(condition(field, side), expected, "{group} {side}: {field}");
            }
        }
    }
}

/// `--outer-faces` goes with the baseline box only: with --domain (whose
/// setup takes `outer_faces`) or --internal-flow it is refused, and its
/// keys and values are checked like the setup's.
#[test]
fn outer_faces_alone_are_checked_and_not_given_twice() {
    let parse = |args: &[&str]| {
        let all = ["fluidcraft", "new", "case"]
            .into_iter()
            .chain(args.iter().copied());
        Args::try_parse_from(all)
            .map(|_| ())
            .unwrap_err()
            .to_string()
    };
    let explicit = domain("");
    let error = parse(&[
        "--outer-faces",
        r#"{"lower":"wall"}"#,
        "--domain",
        &explicit,
    ]);
    assert!(error.contains("cannot be used with"), "{error}");
    for (faces, says) in [
        (r#"{"inlet":"wall"}"#, "the inlet keeps its condition"),
        (r#"{"lower":"open"}"#, "unknown variant `open`"),
        (
            r#"{"lower":"wall","lower":"slip"}"#,
            "`lower` is assigned twice",
        ),
    ] {
        let error = parse(&["--outer-faces", faces]);
        assert!(error.contains(says), "{faces}: {error}");
    }
}

/// The inlet and outlet, an unknown group or value, or a group given twice
/// are refused when the command line is read, before anything is written,
/// with a message that names them.
#[test]
fn an_unknown_or_unchoosable_face_or_value_is_refused_by_name() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = dir.path().join("case");
    for (faces, names) in [
        (r#"{"inlet":"wall"}"#, "the inlet keeps its condition"),
        (r#"{"outlet":"slip"}"#, "the outlet keeps its condition"),
        (r#"{"front":"wall"}"#, "unknown side group `front`"),
        (
            r#"{"lower":"symmetry"}"#,
            "`lower`: unknown variant `symmetry`, expected `slip` or `wall`",
        ),
        (r#"{"lower":true}"#, "`lower`: invalid type"),
        (r#"["lower"]"#, "lower, upper, sides"),
        (
            r#"{"lower":"wall","lower":"slip"}"#,
            "`lower` is assigned twice",
        ),
    ] {
        let setup = domain(&format!(r#""outer_faces":{faces}"#));
        let error = Args::try_parse_from([
            "fluidcraft",
            "new",
            &case.display().to_string(),
            "--domain",
            &setup,
        ])
        .unwrap_err()
        .to_string();
        assert!(error.contains(names), "{faces}: {error}");
        assert!(
            error.contains("Outer faces") || error.contains("assigned twice"),
            "{faces}: {error}"
        );
        assert!(!case.exists(), "{faces}");
    }
}

/// Internal flow takes no outer faces on the command line either: they
/// are refused by name before anything is written.
#[test]
fn internal_flow_refuses_outer_faces() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = dir.path().join("case");
    let flow = r#"{"cell_size":0.001,"wall_layers":0,"boundaries":{"inlet":{"type":"velocity_inlet","speed":0.1},"outlet":{"type":"pressure_outlet","pressure_pa":0},"wall":{"type":"wall"}},"outer_faces":{"sides":"wall"}}"#;
    let error = Args::try_parse_from([
        "fluidcraft",
        "new",
        &case.display().to_string(),
        "--geometry",
        "fluid.stl",
        "--internal-flow",
        flow,
    ])
    .unwrap_err()
    .to_string();
    assert!(error.contains("`outer_faces`"), "{error}");
    // Named as Internal flow's, not as an unknown key (#157 story 25).
    assert!(error.contains("Internal flow has none"), "{error}");
    assert!(!error.contains("unknown field"), "{error}");
    assert!(!case.exists());
}

/// The case keeps the choice in `fluidcraft-domain.json`, only off the
/// default.
#[tokio::test]
async fn the_case_keeps_the_choice_only_off_the_default() {
    let dir = crate::test_dirs::tempdir().unwrap();
    for (name, extra, saved) in [
        ("plain", String::new(), serde_json::Value::Null),
        (
            "wall",
            r#""outer_faces":{"sides":"wall","upper":"slip"}"#.to_string(),
            serde_json::json!({"sides": "wall"}),
        ),
    ] {
        let case = dir.path().join(name);
        let setup = domain(&extra);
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
        assert_eq!(kept["outer_faces"], saved, "{name}: {kept}");
    }
}
