//! Fit to model on the command line (#190): `new --domain '{"fit":true}'`
//! fits the External volume around the model once its size is known, with
//! the app's Fit ([`crate::external_volume::fit`]), and refuses by name,
//! before anything is written, what can't go with it.
use super::*;
use crate::external_volume::{FIT_INTERNAL_FLOW, FIT_NEEDS_MODEL};

/// A 4 × 80 × 120 mm plate (x × y × z) as an STL in millimetres, its
/// corner at the origin: #169's and #192's plate.
fn plate(dir: &std::path::Path) -> std::path::PathBuf {
    box_stl(dir, "plate", [4., 80., 120.])
}

/// A box `size` mm (x × y × z) as an STL `<name>.stl` in millimetres, its
/// corner at the origin.
fn box_stl(dir: &std::path::Path, name: &str, size: [f64; 3]) -> std::path::PathBuf {
    let path = dir.join(format!("{name}.stl"));
    let p = |x: f64, y: f64, z: f64| [x * size[0], y * size[1], z * size[2]];
    let quads = [
        [p(0., 0., 0.), p(0., 1., 0.), p(1., 1., 0.), p(1., 0., 0.)],
        [p(0., 0., 1.), p(1., 0., 1.), p(1., 1., 1.), p(0., 1., 1.)],
        [p(0., 0., 0.), p(1., 0., 0.), p(1., 0., 1.), p(0., 0., 1.)],
        [p(0., 1., 0.), p(0., 1., 1.), p(1., 1., 1.), p(1., 1., 0.)],
        [p(0., 0., 0.), p(0., 0., 1.), p(0., 1., 1.), p(0., 1., 0.)],
        [p(1., 0., 0.), p(1., 1., 0.), p(1., 1., 1.), p(1., 0., 1.)],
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
    std::fs::write(&path, text).unwrap();
    path
}

/// `fluidcraft new <case>` with `args` after it.
fn new_args(case: &std::path::Path, args: &[&str]) -> std::result::Result<Args, clap::Error> {
    let case = case.display().to_string();
    Args::try_parse_from(
        ["fluidcraft", "new", case.as_str()]
            .into_iter()
            .chain(args.iter().copied()),
    )
}

/// The plate through `--domain '{"fit":true,…}'` writes the box that
/// Fit to model makes around the plate's bounds, handed over as the
/// explicit setup: the same blockMeshDict and snappyHexMeshDict, byte for byte,
/// with #192's region near the plate. (The app's own route is compared
/// with the command line in the GUI's tests,
/// `the_command_lines_fit_writes_the_apps_case`.)
#[tokio::test]
async fn fit_writes_the_box_fit_to_model_makes() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let stl = plate(dir.path());
    let stl_arg = stl.display().to_string();
    let fitted = dir.path().join("fitted");
    let fit = r#"{"fit":true}"#;
    let args = ["--geometry", &stl_arg, "--scale", "0.001", "--domain", fit];
    run(new_args(&fitted, &args).unwrap()).await.unwrap();
    // The plate's bounds as the case read them, fitted as the app does.
    let mesh = geometry::read_stl(&fitted.join("constant/geometry/plate.stl")).unwrap();
    let (min, max) = mesh.bounding_box();
    let bounds = crate::meshing::BoundingBox {
        min: min.map(f64::from),
        max: max.map(f64::from),
    };
    let mut setup = crate::domain::Setup::default();
    crate::external_volume::fit(&mut setup, &bounds);
    // Handed over as the window hands over its setup: the command line
    // refuses `near_model` in `--domain`, the name Fit keeps (#192).
    let explicit = dir.path().join("explicit");
    let args = ["--geometry", &stl_arg, "--scale", "0.001"];
    let mut args = new_args(&explicit, &args).unwrap();
    let Command::New { domain, .. } = &mut args.command else {
        unreachable!()
    };
    *domain = Some(Box::new((&setup).into()));
    run(args).await.unwrap();
    for file in [
        "system/blockMeshDict",
        "system/snappyHexMeshDict",
        "fluidcraft-domain.json",
    ] {
        let read = |case: &std::path::Path| std::fs::read_to_string(case.join(file)).unwrap();
        assert_eq!(read(&fitted), read(&explicit), "{file}");
    }
    // #17's clearances and #192's region: 32 mm cells, level 4 near it.
    assert!(
        (setup.envelope_min[0] + 0.6).abs() < 1e-6 && (setup.envelope_max[0] - 1.804).abs() < 1e-6
    );
    let block = std::fs::read_to_string(fitted.join("system/blockMeshDict")).unwrap();
    assert!(block.contains("(75 40 41)"), "{block}");
    let snappy = std::fs::read_to_string(fitted.join("system/snappyHexMeshDict")).unwrap();
    let snappy = snappy.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        snappy.contains("region_near_model { mode inside; level 4; }"),
        "{snappy}"
    );
    // What the command line says it did, to the micrometre.
    assert_eq!(
        crate::external_volume::fitted_text(&setup, crate::units::Unit::Metre),
        "External volume fitted to the model: 15 H downstream and 5 H on every other side; cells of 0.032 m and a refinement region near the model with cells of 0.002 m."
    );
}

/// Fit takes the rest of `--domain` as the app's Fit takes the rest of the
/// setup: the downstream face is the one holding the Pressure (15 H clear
/// on y-min here), and the user's refinement region is kept beside Fit's,
/// checked against the fitted box (it lies outside the default one-metre
/// box the setup starts from).
#[tokio::test]
async fn fit_follows_the_faces_and_keeps_the_users_regions() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let stl = plate(dir.path());
    let stl_arg = stl.display().to_string();
    let case = dir.path().join("case");
    let domain = r#"{"fit":true,"faces":{"x-max":{"type":"slip"},"y-min":{"type":"pressure_outlet","pressure_pa":0}},"refinement_regions":[{"name":"wake","shape":"box","min":[-0.1,-1.5,-0.1],"max":[0.1,-0.5,0.2],"cell_size":0.008}]}"#;
    let args = [
        "--geometry",
        &stl_arg,
        "--scale",
        "0.001",
        "--domain",
        domain,
    ];
    run(new_args(&case, &args).unwrap()).await.unwrap();
    let saved: crate::domain::Setup =
        serde_json::from_slice(&std::fs::read(case.join("fluidcraft-domain.json")).unwrap())
            .unwrap();
    // y-min is 15 × 120 mm below the plate, x-max 5 × 120 mm beyond it.
    assert!((saved.envelope_min[1] + 1.8).abs() < 1e-6, "{saved:?}");
    assert!((saved.envelope_max[0] - 0.604).abs() < 1e-6, "{saved:?}");
    let names: Vec<_> = saved.refinement_regions.iter().map(|r| r.name()).collect();
    assert_eq!(names, ["wake", crate::external_volume::FIT_REGION]);
}

/// The extents, the fluid point or the cell size given with `fit` are
/// refused when the command line is read, naming both; nothing is
/// written.
#[test]
fn what_fit_sets_is_refused_with_it_naming_both() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let stl = plate(dir.path());
    let stl_arg = stl.display().to_string();
    let case = dir.path().join("case");
    for (keys, named) in [
        (
            r#""envelope_min":[-1,-1,-1]"#,
            "`envelope_min` is given with `fit`",
        ),
        (
            r#""envelope_max":[2,1,1]"#,
            "`envelope_max` is given with `fit`",
        ),
        (r#""cell_size":0.01"#, "`cell_size` is given with `fit`"),
        (
            r#""fluid_point":[-0.5,0,0]"#,
            "`fluid_point` is given with `fit`",
        ),
        (
            r#""envelope_min":[-1,-1,-1],"envelope_max":[2,1,1]"#,
            "`envelope_min` and `envelope_max` are given with `fit`",
        ),
        (
            r#""envelope_min":[-1,-1,-1],"envelope_max":[2,1,1],"cell_size":0.1"#,
            "`envelope_min`, `envelope_max` and `cell_size` are given with `fit`",
        ),
    ] {
        let domain = format!(r#"{{"fit":true,{keys}}}"#);
        let args = [
            "--geometry",
            &stl_arg,
            "--scale",
            "0.001",
            "--domain",
            &domain,
        ];
        let error = new_args(&case, &args).unwrap_err().to_string();
        assert!(error.contains(named), "{keys}: {error}");
        assert!(!case.exists(), "{keys}");
    }
    // Only true or false; `fit: false` asks for the extents as before.
    let domain = r#"{"fit":"yes"}"#;
    let error = new_args(&case, &["--domain", domain])
        .unwrap_err()
        .to_string();
    assert!(error.contains("`fit` must be true or false"), "{error}");
    let error = new_args(&case, &["--domain", r#"{"fit":false}"#])
        .unwrap_err()
        .to_string();
    assert!(error.contains("missing field `envelope_min`"), "{error}");
}

/// `fit` without a model is refused by name, before the case folder is
/// made.
#[tokio::test]
async fn fit_without_a_model_is_refused_by_name() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = dir.path().join("case");
    let args = new_args(&case, &["--domain", r#"{"fit":true}"#]).unwrap();
    let error = format!("{:#}", run(args).await.unwrap_err());
    assert_eq!(error, FIT_NEEDS_MODEL);
    assert!(error.contains("`fit`") && error.contains("--geometry"));
    assert!(!case.exists());
    // The case writer refuses it too.
    let error = crate::of::create_case_fitted_to_model(
        &case,
        crate::of::GeometryProfile {
            input: dir.path().join("missing.stl"),
            scale: 1.,
            add_layers: false,
            solidcraft: None,
        },
        &crate::domain::Setup {
            internal: Some(
                serde_json::from_str(
                    r#"{"cell_size":0.001,"wall_layers":3,"boundaries":{"wall":{"type":"wall"}}}"#,
                )
                .unwrap(),
            ),
            ..Default::default()
        },
        &crate::of::CaseOptions::default(),
    )
    .await
    .unwrap_err();
    assert_eq!(error.to_string(), FIT_INTERNAL_FLOW);
    assert!(!case.exists());
}

/// `fit` with Internal flow is refused by name: in `--internal-flow`'s
/// JSON, and `--domain` with `fit` beside `--internal-flow` (the two
/// options never go together). Nothing is written.
#[test]
fn fit_with_internal_flow_is_refused_by_name() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let stl = plate(dir.path());
    let stl_arg = stl.display().to_string();
    let case = dir.path().join("case");
    let flow =
        r#"{"fit":true,"cell_size":0.001,"wall_layers":3,"boundaries":{"wall":{"type":"wall"}}}"#;
    let args = ["--geometry", &stl_arg, "--internal-flow", flow];
    let error = new_args(&case, &args).unwrap_err().to_string();
    assert!(error.contains(FIT_INTERNAL_FLOW), "{error}");
    let flow = r#"{"cell_size":0.001,"wall_layers":3,"boundaries":{"wall":{"type":"wall"}}}"#;
    let args = [
        "--geometry",
        &stl_arg,
        "--internal-flow",
        flow,
        "--domain",
        r#"{"fit":true}"#,
    ];
    let error = new_args(&case, &args).unwrap_err().to_string();
    assert!(
        error.contains("--internal-flow") && error.contains("--domain"),
        "{error}"
    );
    assert!(!case.exists());
}

/// #192's sheet (2 × 200 × 300 mm) can't be resolved within the mesher's
/// cell limit: `new` writes its case, and returns (and prints to stderr)
/// the warning the app shows, lengths in metres. The plate gets none.
#[tokio::test]
async fn fit_warns_when_the_meshers_limit_keeps_the_cells_coarse() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let sheet = box_stl(dir.path(), "sheet", [2., 200., 300.]);
    let profile = |input: &std::path::Path| crate::of::GeometryProfile {
        input: input.to_owned(),
        scale: 0.001,
        add_layers: false,
        solidcraft: None,
    };
    let setup = crate::domain::Setup::default();
    let options = crate::of::CaseOptions::default();
    let case = dir.path().join("sheet-case");
    let fitted = crate::of::create_case_fitted_to_model(&case, profile(&sheet), &setup, &options)
        .await
        .unwrap();
    assert_eq!(
        fitted.warning.as_deref(),
        Some("Mesh: the model's thinnest part is 0.002 m thick and needs cells of 0.001 m or finer to be resolved, but within the mesher's 500,000-cell limit it can make only cells of 0.008 m near it, so the thickness can't be resolved. Make the External volume smaller to give it finer cells.")
    );
    assert!(case.join("system/snappyHexMeshDict").exists());
    // On the command line it is a warning: the case is written.
    let cli = dir.path().join("sheet-cli");
    let stl = sheet.display().to_string();
    let args = [
        "--geometry",
        &stl,
        "--scale",
        "0.001",
        "--domain",
        r#"{"fit":true}"#,
    ];
    run(new_args(&cli, &args).unwrap()).await.unwrap();
    assert!(cli.join("system/blockMeshDict").exists());
    let plate = plate(dir.path());
    let case = dir.path().join("plate-case");
    let fitted = crate::of::create_case_fitted_to_model(&case, profile(&plate), &setup, &options)
        .await
        .unwrap();
    assert_eq!(fitted.warning, None);
}

/// A region named `near_model` with `fit` is refused before anything is
/// written, naming both: Fit makes that region itself and would replace
/// it. A region of another name goes with `fit` (#190, #192).
#[tokio::test]
async fn near_model_with_fit_is_refused_naming_both() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let stl = plate(dir.path()).display().to_string();
    let case = dir.path().join("case");
    let region = |name: &str| {
        format!(
            r#"{{"fit":true,"refinement_regions":[{{"name":"{name}","shape":"box","min":[-0.1,-0.1,-0.1],"max":[0.2,0.2,0.2],"cell_size":0.008}}]}}"#
        )
    };
    let given = region("near_model");
    let args = ["--geometry", &stl, "--scale", "0.001", "--domain", &given];
    let error = new_args(&case, &args).unwrap_err().to_string();
    assert!(
        error.contains("Refinement region \"near_model\" is given with `fit`")
            && error.contains("Fit to model makes the region near the model itself"),
        "{error}"
    );
    assert!(!case.exists());
    // Off, Fit leaves `near_model` alone, but the name is still its own.
    let off = given.replace(r#""fit":true,"#, r#""fit":true,"refine_near_model":false,"#);
    let args = ["--geometry", &stl, "--scale", "0.001", "--domain", &off];
    assert!(new_args(&case, &args).is_err());
    let other = region("near_wake");
    let args = ["--geometry", &stl, "--scale", "0.001", "--domain", &other];
    run(new_args(&case, &args).unwrap()).await.unwrap();
    let saved: crate::domain::Setup =
        serde_json::from_slice(&std::fs::read(case.join("fluidcraft-domain.json")).unwrap())
            .unwrap();
    let names: Vec<_> = saved.refinement_regions.iter().map(|r| r.name()).collect();
    assert_eq!(names, ["near_wake", crate::external_volume::FIT_REGION]);
}

/// The `fluidcraft-domain.json` a fitted case records, given back to
/// `new --domain` without `fit`, writes the same snappyHexMeshDict and
/// blockMeshDict, with Refine near the model on and off (#190, #192).
#[tokio::test]
async fn the_fitted_record_given_back_writes_the_same_case() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let stl = plate(dir.path()).display().to_string();
    for (name, domain) in [
        ("on", r#"{"fit":true}"#),
        ("off", r#"{"fit":true,"refine_near_model":false}"#),
    ] {
        let fitted = dir.path().join(format!("fitted-{name}"));
        let args = ["--geometry", &stl, "--scale", "0.001", "--domain", domain];
        run(new_args(&fitted, &args).unwrap()).await.unwrap();
        let record = std::fs::read_to_string(fitted.join("fluidcraft-domain.json")).unwrap();
        let again = dir.path().join(format!("again-{name}"));
        let args = ["--geometry", &stl, "--scale", "0.001", "--domain", &record];
        run(new_args(&again, &args).unwrap()).await.unwrap();
        for file in [
            "system/snappyHexMeshDict",
            "system/blockMeshDict",
            "fluidcraft-domain.json",
        ] {
            let read = |case: &std::path::Path| std::fs::read_to_string(case.join(file)).unwrap();
            assert_eq!(read(&again), read(&fitted), "{name}: {file}");
        }
        let snappy = std::fs::read_to_string(fitted.join("system/snappyHexMeshDict")).unwrap();
        assert_eq!(snappy.contains("region_near_model"), name == "on", "{name}");
    }
}

/// `"refine_near_model": false` with `fit`: Fit makes no region, and
/// what `new` says of it names none (#192's Refine near the model off).
#[tokio::test]
async fn fit_with_refine_near_model_off_adds_no_region() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let stl = plate(dir.path());
    let setup: crate::domain::Setup =
        serde_json::from_str(r#"{"envelope_min":[0,0,0],"envelope_max":[1,1,1],"fluid_point":[0.05,0.05,0.05],"cell_size":0.1,"refine_near_model":false}"#).unwrap();
    let case = dir.path().join("case");
    let fitted = crate::of::create_case_fitted_to_model(
        &case,
        crate::of::GeometryProfile {
            input: stl,
            scale: 0.001,
            add_layers: false,
            solidcraft: None,
        },
        &setup,
        &crate::of::CaseOptions::default(),
    )
    .await
    .unwrap();
    assert!(
        fitted.setup.refinement_regions.is_empty(),
        "{:?}",
        fitted.setup
    );
    let said = crate::external_volume::fitted_text(&fitted.setup, crate::units::Unit::Metre);
    assert!(!said.contains("refinement region"), "{said}");
    assert!(said.ends_with("cells of 0.021 m."), "{said}");
    // The cells near the plate are then too coarse, and `new` says so.
    assert!(
        (fitted.warning.as_deref()).is_some_and(|w| w.starts_with("Mesh: the cell size (0.021 m)")),
        "{:?}",
        fitted.warning
    );
    let snappy = std::fs::read_to_string(case.join("system/snappyHexMeshDict")).unwrap();
    assert!(!snappy.contains("region_near_model"), "{snappy}");
    // The command line takes the key with `fit`.
    let cli = dir.path().join("cli");
    let stl = dir.path().join("plate.stl").display().to_string();
    let off = r#"{"fit":true,"refine_near_model":false}"#;
    let args = ["--geometry", &stl, "--scale", "0.001", "--domain", off];
    run(new_args(&cli, &args).unwrap()).await.unwrap();
    let saved = std::fs::read_to_string(cli.join("fluidcraft-domain.json")).unwrap();
    assert!(saved.contains("\"refine_near_model\": false"), "{saved}");
}
