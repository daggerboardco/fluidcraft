use super::*;
use crate::stage_layout_tests::{click_named, context, focus_label, frame_at, key, labels, SIZES};

/// Residuals of `iterations` steps: Ux and p, each from `value(i)`.
fn history(iterations: usize, value: fn(usize) -> f64) -> Vec<(usize, String, f64)> {
    (1..=iterations)
        .flat_map(|i| {
            [
                (i, "Ux".to_owned(), value(i)),
                (i, "p".to_owned(), value(i) * 0.5),
            ]
        })
        .collect()
}

#[test]
fn steps_are_said_in_plain_words() {
    assert_eq!(
        plain("snappyHexMesh"),
        "Making the mesh around the geometry…"
    );
    assert_eq!(plain("blockMesh"), "Making the background mesh…");
    assert_eq!(plain("checkMesh"), "Checking the mesh…");
    assert_eq!(plain("foamRun"), "Solving…");
    assert_eq!(plain("foamRun on 4 ranks"), "Solving on 4 ranks…");
    assert_eq!(
        plain("decomposePar"),
        "Splitting the case for a parallel solve…"
    );
    assert_eq!(
        plain(fluidcraft::progress::LOADING_ENVIRONMENT),
        "Loading the OpenFOAM environment…"
    );
    assert_eq!(plain("surfaceCheck"), "Running surfaceCheck…");
}

#[test]
fn a_solve_ends_with_why_and_the_case_s_own_convergence_verdict() {
    let case = crate::test_dirs::tempdir().unwrap();
    let mut app = Workspace {
        operation: Some(Operation::Solve),
        case: case.path().to_string_lossy().into_owned(),
        ..Default::default()
    };
    app.output_started(Some(Operation::Solve));
    assert!(
        app.output.messages[0].text.starts_with("Solving: "),
        "{:?}",
        app.output.messages
    );
    // No residualControl in the case: residuals, but no verdict, however
    // small they get.
    app.output.history = history(80, |i| 10f64.powf(-(i as f64) / 10.0));
    app.output_finished(&Ok(()));
    let last = app.output.messages.last().unwrap();
    assert!(
        last.text
            .starts_with("Solve finished. The case sets no convergence criterion"),
        "{}",
        last.text
    );
    assert!(!app
        .output
        .messages
        .iter()
        .any(|m| m.text.contains("converged by")));
    // The case's own criterion decides.
    std::fs::create_dir(case.path().join("system")).unwrap();
    std::fs::write(
        case.path().join("system/fvSolution"),
        "SIMPLE { residualControl { Ux 1e-3; p 1e-3; } }\n",
    )
    .unwrap();
    app.output.messages.clear();
    app.output_started(Some(Operation::Solve));
    app.output.history = history(80, |i| 10f64.powf(-(i as f64) / 10.0));
    app.output_finished(&Ok(()));
    assert!(app.output.messages.iter().any(|m| m
        .text
        .starts_with("Solve finished: converged by the case's own criterion")));
    app.output.messages.clear();
    app.output_started(Some(Operation::Solve));
    app.output.history = history(80, |_| 1e-2);
    app.output_finished(&Ok(()));
    assert!(
        app.output
            .messages
            .last()
            .unwrap()
            .text
            .contains("has not converged by that criterion"),
        "{:?}",
        app.output.messages
    );
    // Stopped and failed.
    app.output_finished(&Err(JobFailure::Cancelled));
    assert_eq!(
        app.output.messages.last().unwrap().text,
        "Stopped by the user."
    );
}

#[test]
fn the_output_bar_is_reached_by_keyboard_and_a_warning_link_opens_its_branch() {
    let ctx = context();
    for size in SIZES {
        let mut app = Workspace::default();
        app.navigate(Route::Setup(GEOMETRY));
        app.output.push(Kind::Info, "Meshing started.", None);
        app.output
            .push(Kind::Warning, "Water: outside its data.", Some(PHYSICS));
        frame_at(&mut app, &ctx, size, vec![]);
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        for name in [
            "Messages",
            "Convergence plot",
            "Copy",
            "Clear",
            "Show details",
            "Meshing started.",
            "Warning: Water: outside its data. (go to Materials)",
        ] {
            assert!(
                names.iter().any(|n| n == name),
                "{size:?}: {name} in {names:?}"
            );
        }
        // Tab reaches the link; Enter opens the branch.
        let mut reached = false;
        for _ in 0..200 {
            frame_at(
                &mut app,
                &ctx,
                size,
                vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
            );
            if focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref()
                == Some("Warning: Water: outside its data. (go to Materials)")
            {
                reached = true;
                break;
            }
        }
        assert!(reached, "{size:?}");
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        assert_eq!(app.route(), Route::Setup(PHYSICS), "{size:?}");
        assert_eq!(app.status, "Materials opened from Messages");
        // Clear empties Messages.
        assert!(click_named(&mut app, &ctx, size, "Clear"));
        assert!(app.output.messages.is_empty());
    }
}

#[test]
fn the_plot_offers_log_scale_only_for_one_quantity_and_saves_csv() {
    let ctx = context();
    let size = SIZES[0];
    let mut app = Workspace::default();
    app.navigate(Route::Setup(GEOMETRY));
    app.output.history = history(50, |i| 1.0 / i as f64);
    app.output.tab = Tab::Plot;
    frame_at(&mut app, &ctx, size, vec![]);
    let tree = frame_at(&mut app, &ctx, size, vec![])
        .platform_output
        .accesskit_update
        .unwrap();
    let node = |name: &str| {
        tree.nodes
            .iter()
            .find(|(_, n)| n.label() == Some(name))
            .map(|(_, n)| n.clone())
    };
    assert!(node("Quantity: All").is_some());
    assert!(
        node("Log scale").unwrap().is_disabled(),
        "All: no log scale"
    );
    let plot = node("Convergence plot").expect("the plot is named");
    assert_eq!(
        plot.description(),
        Some("Initial residuals, iterations 0 to 50: Ux 1.0e0 to 2.0e-2; p 5.0e-1 to 1.0e-2.")
    );
    app.output.quantity = Some("Ux".into());
    frame_at(&mut app, &ctx, size, vec![]);
    let tree = frame_at(&mut app, &ctx, size, vec![])
        .platform_output
        .accesskit_update
        .unwrap();
    let log = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("Log scale"))
        .map(|(_, n)| n.is_disabled());
    assert_eq!(log, Some(false), "one quantity: log scale offered");
    // Save (CSV): the chosen iterations, every quantity.
    let dir = crate::test_dirs::tempdir().unwrap();
    let path = dir.path().join("convergence.csv");
    app.output.start = 49;
    app.save_csv(&path);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "iteration,Ux,p\n49,2.040816326530612e-2,1.020408163265306e-2\n50,2e-2,1e-2\n"
    );
    assert!(app.status.starts_with("Convergence table saved to "));
    // Written through a temporary file: nothing else is left beside it.
    let names: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["convergence.csv"]);
    // A save that can't finish leaves the old file as it was.
    let folder = dir.path().join("readonly");
    std::fs::create_dir(&folder).unwrap();
    let kept = folder.join("kept.csv");
    std::fs::write(&kept, "old").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o500)).unwrap();
        app.save_csv(&kept);
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(app.status.starts_with("Could not save"), "{}", app.status);
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), "old");
    }
    #[cfg(unix)]
    {
        let target = dir.path().join("elsewhere");
        std::fs::create_dir(&target).unwrap();
        let link = dir.path().join("link.csv");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        app.save_csv(&link);
        assert!(app.status.starts_with("Not saved: "), "{}", app.status);
    }
}

/// A meshed case whose only wall misses M1–M3 (#153): four unit squares,
/// half the area covered, a quarter at full depth, a thin stack. The files
/// are written as the mesher writes them.
pub(crate) fn write_failing_wall_case(dir: &std::path::Path) {
    std::fs::create_dir_all(dir.join("constant/polyMesh")).unwrap();
    std::fs::create_dir_all(dir.join("system")).unwrap();
    std::fs::create_dir_all(dir.join("0")).unwrap();
    let mut points = String::from("FoamFile\n{\n    class vecGenerator;\n}\n\n");
    for i in 0..=4 {
        points.push_str(&format!("({i}.0 0.0 0.0)\n({i}.0 1.0 0.0)\n"));
    }
    points.push_str("(5.0 0.0 0.0)\n(5.0 1.0 0.0)\n");
    std::fs::write(dir.join("constant/polyMesh/points"), points).unwrap();
    let mut faces = String::from("FoamFile\n{\n    class faceList;\n}\n\n");
    for i in 0..4 {
        faces.push_str(&format!(
            "4({} {} {} {});\n",
            2 * i,
            2 * i + 2,
            2 * i + 3,
            2 * i + 1
        ));
    }
    faces.push_str("4(8 10 11 9);\n");
    std::fs::write(dir.join("constant/polyMesh/faces"), faces).unwrap();
    std::fs::write(
        dir.join("constant/polyMesh/boundary"),
        "FoamFile\n{\n    class polyBoundaryMesh;\n}\n\n(\nwall\n{\n    type wall;\n    nFaces 4;\n    startFace 0;\n}\ninlet\n{\n    type patch;\n    nFaces 1;\n    startFace 4;\n}\n)\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("system/snappyHexMeshDict"),
        "addLayersControls\n{\n    layers\n    {\n        wall\n        {\n            nSurfaceLayers 3;\n        }\n    }\n}\n",
    )
    .unwrap();
    let field = |object: &str, values: &[f64]| {
        let mut s = format!(
            "FoamFile\n{{\n    class volScalarField;\n    object {object};\n}}\n\ndimensions [0 0 0 0 0 0 0];\n\ninternalField uniform 0;\n\nboundaryField\n{{\n    wall\n    {{\n        value nonuniform List<scalar>\n"
        );
        s.push_str(&format!("{}\n        (\n", values.len()));
        for v in values {
            s.push_str(&format!("        {v}\n"));
        }
        s.push_str("        );\n    }\n    inlet\n    {\n        value uniform 0;\n    }\n}\n");
        s
    };
    std::fs::write(
        dir.join("0/nSurfaceLayers"),
        field("nSurfaceLayers", &[3., 0., 1., 0.]),
    )
    .unwrap();
    std::fs::write(
        dir.join("0/thickness"),
        field("thickness", &[0.0015, 0.0, 0.0004, 0.0]),
    )
    .unwrap();
    std::fs::write(
        dir.join("0/thicknessFraction"),
        field("thicknessFraction", &[0.5, 0.0, 0.4, 0.0]),
    )
    .unwrap();
}

#[test]
fn a_mesh_warning_for_a_wall_that_misses_the_aims_links_to_wall_layers() {
    let ctx = context();
    for size in SIZES {
        let case = crate::test_dirs::tempdir().unwrap();
        write_failing_wall_case(case.path());
        // As the run path does: the operation is set before it starts, so
        // output_finished knows a mesh ended and checks the wall layers.
        let mut app = Workspace {
            case: case.path().to_string_lossy().into_owned(),
            operation: Some(Operation::Mesh),
            ..Default::default()
        };
        app.navigate(Route::Setup(GEOMETRY));
        app.output_started(Some(Operation::Mesh));
        app.output_finished(&Ok(()));
        // The summary line ("Finished with 1 warning.") follows the warning.
        let warning = app
            .output
            .messages
            .iter()
            .rev()
            .find(|m| m.kind == Kind::Warning)
            .expect("the wall-layer warning");
        assert_eq!(warning.kind, Kind::Warning);
        assert_eq!(warning.link, Some(Link::WallLayers));
        // One warning naming each missed measure against its aim (#153).
        assert!(
            warning.text.starts_with("Wall layers on wall:"),
            "{}",
            warning.text
        );
        assert!(
            warning
                .text
                .contains("cover 50.0 % of the wall's area (aim: 95 %)"),
            "{}",
            warning.text
        );
        assert!(
            warning
                .text
                .contains("reach full depth on 25.0 % of the wall (aim: 80 %)"),
            "{}",
            warning.text
        );
        assert!(
            warning
                .text
                .contains("reach 0.40 of the requested thickness (aim: 0.75)"),
            "{}",
            warning.text
        );
        // The accessible name says where the link goes; Tab reaches it and
        // Enter opens Wall layers, as for the other Messages warnings.
        let label = format!("Warning: {} (open Wall layers)", warning.text);
        frame_at(&mut app, &ctx, size, vec![]);
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        assert!(names.iter().any(|n| n == &label), "{size:?}: {names:?}");
        let mut reached = false;
        for _ in 0..200 {
            frame_at(
                &mut app,
                &ctx,
                size,
                vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
            );
            if focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref()
                == Some(label.as_str())
            {
                reached = true;
                break;
            }
        }
        assert!(reached, "{size:?}");
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        assert_eq!(app.route(), Route::Setup(MESH), "{size:?}");
        assert_eq!(app.status, "Wall layers opened from Messages", "{size:?}");
    }
}

/// Opening another case after a run leaves none of the last case's
/// residuals, messages or plot view in the Output bar (#217): the
/// Convergence plot is empty, Messages hold nothing of the last run,
/// and the Results source line names the new case's results, not the
/// last one's.
#[test]
fn opening_another_case_after_a_run_clears_the_last_cases_plot() -> anyhow::Result<()> {
    let ctx = context();
    let size = SIZES[0];
    let place = crate::test_dirs::tempdir()?;
    // The first case, solved: residuals in the plot, messages about the
    // run, and a retained result whose source the Results line names.
    let case = place
        .path()
        .join("first-case")
        .to_string_lossy()
        .into_owned();
    std::fs::create_dir_all(&case)?;
    let mut app = Workspace {
        case: case.clone(),
        ..Default::default()
    };
    app.output.history = history(30, |i| 10f64.powf(-(i as f64) / 10.0));
    app.output.push(
        Kind::Info,
        "Solving: Water, laminar, steady, on 1 rank.",
        None,
    );
    app.output.push(
        Kind::Info,
        "Solve finished: converged by the case's own criterion.",
        None,
    );
    app.output.quantity = Some("Ux".into());
    app.output.start = 5;
    app.simulations.source = "first-case retained result".into();
    // The second case: a study's document, opened as File -> Open does.
    let (second, second_root) = fluidcraft::study::Study::create(place.path(), "Second")?;
    let case2 = second.case_folder(&second_root);
    std::fs::create_dir_all(case2)?;
    let path = second_root.join("Second.flc");
    let mut document = fluidcraft::document::Document::new("Second", Default::default())?;
    document.set_study(Some(second.located(&path, &second_root)?));
    document.save(&path)?;
    // On the Plot tab, the last case's curves are on screen: the plot's
    // description names its quantities.
    app.navigate(Route::Setup(GEOMETRY));
    app.output.tab = Tab::Plot;
    frame_at(&mut app, &ctx, size, vec![]);
    let tree = frame_at(&mut app, &ctx, size, vec![])
        .platform_output
        .accesskit_update
        .unwrap();
    let described = tree.nodes.iter().find_map(|(_, n)| {
        (n.label() == Some("Convergence plot"))
            .then(|| n.description().unwrap_or_default().to_owned())
    });
    let described = described.expect("the plot is drawn with its description");
    assert!(
        described.contains("Ux"),
        "the first case's series is not on screen: {described}"
    );
    // Opening the second case: the plot holds no series from the first.
    app.open_document(path, false)?;
    assert!(
        app.output.history.is_empty(),
        "the first case's residuals stayed: {}",
        app.output.history.len()
    );
    assert!(
        app.output.messages.is_empty(),
        "the first case's messages stayed: {:?}",
        app.output.messages
    );
    assert_eq!(app.output.quantity, None);
    assert_eq!((app.output.start, app.output.end), (0, 0));
    assert!(
        app.output.series().is_empty(),
        "the plot still holds a series: {:?}",
        app.output.series()
    );
    // Drawn: the plot says there are no residuals, and the quantity
    // combo is back to All.
    app.output.tab = Tab::Plot;
    frame_at(&mut app, &ctx, size, vec![]);
    let names = labels(frame_at(&mut app, &ctx, size, vec![]));
    assert!(
        names
            .iter()
            .any(|n| n == "No residuals yet. Solve to see them here, live."),
        "the plot is not empty: {names:?}"
    );
    assert!(
        !names.iter().any(|n| n == "Ux" || n == "p"),
        "the first case's series stayed on screen: {names:?}"
    );
    assert!(
        names.iter().any(|n| n == "Quantity: All"),
        "the plot still shows the last case's quantity: {names:?}"
    );
    // The Results source line names the new case's results, not the
    // last one's.
    assert!(
        app.results_source_label()
            .starts_with("Results source: current unsnapshotted case"),
        "{}",
        app.results_source_label()
    );
    Ok(())
}
