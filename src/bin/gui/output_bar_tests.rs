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
