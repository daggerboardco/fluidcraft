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
    for (group, patch) in SIDES
        .iter()
        .enumerate()
        .map(|(i, patch)| (["lower", "upper", "sides"][i], *patch))
    {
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
