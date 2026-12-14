//! Animate through the Results view as the user drives it (#139): the View
//! toolbar's toggle, its dialog, reading the chosen saved times and ending.
use super::*;
use crate::documents::{finish_queued, hold_recovery_snapshot};
use crate::stage_layout_tests::{context, frame_at, key, tab_to_at, SIZES};
use crate::{Route, Workspace, GEOMETRY, RESULTS};
use egui::accesskit::{Action, ActionRequest, Node, Role, Toggled, TreeId, TreeUpdate};
use fluidcraft::section::Axis;
use fluidcraft::test_mesh::{self, Style};

/// The saved times of [`saved_case`].
pub(crate) const TIMES: [&str; 5] = ["0", "0.5", "1", "1.5", "2"];

/// |U| of cell `c` at saved time `t` in [`saved_case`].
fn speed(t: f64, c: usize) -> f64 {
    100.0 * t + c as f64
}

/// A saved case in `dir`: a 4 × 2 × 2 grid with U saved at `times`.
pub(crate) fn saved_case(dir: &std::path::Path, times: &[&str]) -> String {
    let mesh = test_mesh::grid([4, 2, 2], [0.0; 3], [2.0, 1.0, 1.0]);
    test_mesh::write_mesh(dir, &mesh, Style::Ascii, false);
    for time in times {
        let t: f64 = time.parse().unwrap();
        let u: Vec<[f64; 3]> = (0..mesh.cells).map(|c| [speed(t, c), 0.0, 0.0]).collect();
        test_mesh::write_field(dir, time, "U", Style::Ascii, false, &[], &u);
    }
    dir.to_string_lossy().into_owned()
}

/// Results of `case` with its latest saved time loaded and cut, Reduce
/// motion off (the default).
pub(crate) fn results(ctx: &egui::Context, size: egui::Vec2, case: &str) -> Workspace {
    let mut app = Workspace {
        stage: RESULTS,
        home_page: false,
        case: case.into(),
        ..Default::default()
    };
    frame_at(&mut app, ctx, size, vec![]);
    app.fields.auto_load(ctx, case);
    settle(&mut app, ctx, size);
    assert!(app.fields.data.is_some(), "{}", app.fields.status);
    app
}

/// Draws frames until no read or cut is running.
pub(crate) fn settle(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2) {
    for _ in 0..2000 {
        frame_at(app, ctx, size, vec![]);
        if !app.fields.reading() && !app.fields.cutting() {
            for _ in 0..3 {
                frame_at(app, ctx, size, vec![]);
            }
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("reading did not finish");
}

pub(crate) fn tree(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2) -> TreeUpdate {
    frame_at(app, ctx, size, vec![])
        .platform_output
        .accesskit_update
        .unwrap()
}

pub(crate) fn node<'a>(tree: &'a TreeUpdate, name: &str) -> Option<&'a Node> {
    tree.nodes
        .iter()
        .map(|(_, n)| n)
        .find(|n| n.label() == Some(name))
}

/// The toolbar's Animate.
fn animate(tree: &TreeUpdate) -> Option<&Node> {
    tree.nodes
        .iter()
        .map(|(_, n)| n)
        .find(|n| n.label() == Some(ANIMATE) && n.role() == Role::Button)
}

pub(crate) fn statuses(tree: &TreeUpdate) -> Vec<String> {
    tree.nodes
        .iter()
        .filter(|(_, n)| n.role() == Role::Status)
        .filter_map(|(_, n)| n.label().map(str::to_owned))
        .collect()
}

/// Clicks the centre of the node named `name`.
pub(crate) fn click(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2, name: &str) {
    let t = tree(app, ctx, size);
    let b = node(&t, name)
        .and_then(|n| n.bounds())
        .unwrap_or_else(|| panic!("no {name}"));
    let at = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
    crate::geometry_import::gui_tests::click_at(
        app,
        ctx,
        size,
        at,
        egui::PointerButton::Primary,
        egui::Modifiers::NONE,
    );
    frame_at(app, ctx, size, vec![]);
}

pub(crate) fn enter(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2) {
    frame_at(
        app,
        ctx,
        size,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    frame_at(app, ctx, size, vec![]);
}

/// The texts painted this frame.
pub(crate) fn painted(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2) -> Vec<String> {
    fn walk(shape: &egui::epaint::Shape, out: &mut Vec<String>) {
        match shape {
            egui::epaint::Shape::Text(t) => out.push(t.galley.text().to_owned()),
            egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in frame_at(app, ctx, size, vec![]).shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

#[test]
fn animate_sits_at_the_right_end_of_the_view_toolbar_on_results_only() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    for size in SIZES {
        let ctx = context();
        let mut app = results(&ctx, size, &case);
        let t = tree(&mut app, &ctx, size);
        let button = animate(&t).unwrap_or_else(|| panic!("{size:?}: no Animate"));
        assert!(!button.is_disabled(), "{size:?}");
        assert_eq!(button.toggled(), Some(Toggled::False));
        let (at, slice, view) = (
            button.bounds().unwrap(),
            node(&t, "Plane").unwrap().bounds().unwrap(),
            node(&t, "Field section view").unwrap().bounds().unwrap(),
        );
        // Right of the Slice tool, at the right end over the 3D view.
        assert!(at.x0 > slice.x1, "{size:?}");
        assert!(at.y1 <= view.y0 + 1.0, "{size:?}: above the view");
        assert!(
            (at.x1 - view.x1).abs() < 16.0,
            "{size:?}: {at:?} not at the right end of {view:?}"
        );
        app.navigate(Route::Setup(GEOMETRY));
        let t = tree(&mut app, &ctx, size);
        assert!(animate(&t).is_none(), "{size:?}: Animate off Results");
    }
}

/// The text painted in the next frame, each with where it is drawn.
fn painted_at(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
) -> Vec<(String, egui::Rect)> {
    fn walk(shape: &egui::epaint::Shape, out: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::epaint::Shape::Text(t) => out.push((
                t.galley.text().to_owned(),
                t.galley.rect.translate(t.pos.to_vec2()),
            )),
            egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in frame_at(app, ctx, size, vec![]).shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

#[test]
fn animate_shows_its_name_beside_the_film_strip_as_solve_does() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    for size in SIZES {
        let ctx = context();
        let mut app = results(&ctx, size, &case);
        for active in [false, true] {
            if active {
                animate_every_time(&mut app, &ctx, size, None);
            }
            let t = tree(&mut app, &ctx, size);
            let button = animate(&t).unwrap().bounds().unwrap();
            let solve = node(&t, "Solve case").unwrap().bounds().unwrap();
            // Solve's size: as tall as Solve, wide enough for its name.
            assert!(
                ((button.y1 - button.y0) - (solve.y1 - solve.y0)).abs() < 0.5,
                "{size:?} {active}: {button:?} vs Solve {solve:?}"
            );
            assert!(button.x1 - button.x0 > 2.0 * (button.y1 - button.y0));
            // "Animate" is painted inside it, right of the film strip.
            let rect = egui::Rect::from_min_max(
                egui::pos2(button.x0 as f32, button.y0 as f32),
                egui::pos2(button.x1 as f32, button.y1 as f32),
            );
            let label = painted_at(&mut app, &ctx, size)
                .into_iter()
                .find(|(text, at)| text == ANIMATE && rect.contains_rect(*at))
                .unwrap_or_else(|| panic!("{size:?} {active}: no Animate text in {rect:?}"));
            assert!(
                label.1.left() > rect.left() + 14.0,
                "{size:?}: no room for the icon"
            );
            // Pressed while active; the same accessible name either way.
            let toggled = if active {
                Toggled::True
            } else {
                Toggled::False
            };
            assert_eq!(animate(&t).unwrap().toggled(), Some(toggled), "{size:?}");
        }
    }
}

#[test]
fn animate_leads_the_animation_controls_while_active() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    for size in SIZES {
        let ctx = context();
        let mut app = animated(&ctx, size, &case);
        let t = tree(&mut app, &ctx, size);
        let bounds = |name: &str| {
            node(&t, name)
                .and_then(|n| n.bounds())
                .unwrap_or_else(|| panic!("{size:?}: no {name}"))
        };
        let order = [
            animate(&t).unwrap().bounds().unwrap(),
            bounds(crate::video_export::EXPORT_VIDEO),
            bounds(LOOP),
            bounds(STEP_BACK),
            bounds(PLAY),
            bounds(STEP_FORWARD),
        ];
        // Left to right on one row, Animate first.
        for pair in order.windows(2) {
            assert!(pair[0].x1 <= pair[1].x0, "{size:?}: {order:?}");
            assert!(
                ((pair[0].y0 + pair[0].y1) - (pair[1].y0 + pair[1].y1)).abs() < 2.0,
                "{size:?}: {order:?}"
            );
        }
        // The group stays at the right end: the controls sit right of the
        // Slice tool, or on a row below it when the slider makes them too
        // wide for the row (900 × 600); the slider, right of Step forward
        // or on the row below, ends the toolbar with its value at the
        // right end of the view.
        let (slice, view) = (bounds("Plane"), bounds("Field section view"));
        let slider = node(&t, "Frames per second")
            .and_then(|n| n.bounds())
            .unwrap_or_else(|| panic!("{size:?}: no slider"));
        assert!(
            order[0].x0 > slice.x1 || order[0].y0 >= slice.y1 - 1.0,
            "{size:?}"
        );
        assert!(
            order[5].x1 <= slider.x0 || slider.y0 >= order[5].y1 - 1.0,
            "{size:?}"
        );
        let right_end = painted_at(&mut app, &ctx, size)
            .into_iter()
            .find(|(text, _)| text.contains("FPS"))
            .map(|(_, rect)| rect.max.x)
            .unwrap_or(slider.x1 as f32);
        assert!(
            (right_end as f64 - view.x1).abs() < 16.0,
            "{size:?}: {order:?} not at the right end of {view:?}"
        );
        // Tab goes the same way: Animate, then Export video….
        assert!(tab_to_at(&mut app, &ctx, size, ANIMATE), "{size:?}");
        let next = crate::stage_layout_tests::focus_label(frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
        ));
        let next = next.or_else(|| {
            crate::stage_layout_tests::focus_label(frame_at(&mut app, &ctx, size, vec![]))
        });
        assert_eq!(
            next.as_deref(),
            Some(crate::video_export::EXPORT_VIDEO),
            "{size:?}"
        );
    }
}

#[test]
fn animate_is_greyed_out_with_a_reason_below_two_saved_times() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &["1"]);
    let ctx = context();
    let size = SIZES[0];
    let mut app = results(&ctx, size, &case);
    let t = tree(&mut app, &ctx, size);
    let button = animate(&t).expect("Animate");
    assert!(button.is_disabled());
    assert_eq!(button.description(), Some(TOO_FEW_TIMES));
    // Not a Tab stop, and the view opens no dialog for one saved time.
    assert!(!tab_to_at(&mut app, &ctx, size, ANIMATE));
    app.fields.toggle_animation();
    frame_at(&mut app, &ctx, size, vec![]);
    assert_eq!(app.fields.animation.state(), State::Inactive);
}

#[test]
fn the_dialog_shows_the_frames_and_memory_and_is_walked_by_keyboard() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    for size in SIZES {
        let ctx = context();
        let mut app = results(&ctx, size, &case);
        assert!(tab_to_at(&mut app, &ctx, size, ANIMATE), "{size:?}");
        enter(&mut app, &ctx, size);
        assert_eq!(app.fields.animation.state(), State::Configuring);
        let t = tree(&mut app, &ctx, size);
        assert_eq!(animate(&t).unwrap().toggled(), Some(Toggled::False));
        assert!(
            t.nodes
                .iter()
                .any(|(_, n)| n.role() == Role::Dialog && n.label() == Some(TITLE)),
            "{size:?}: no dialog"
        );
        // Focus starts on Resolution, at Medium.
        assert_eq!(
            crate::stage_layout_tests::focus_label(frame_at(&mut app, &ctx, size, vec![]))
                .as_deref(),
            Some("Resolution")
        );
        let resolution = node(&t, "Resolution").unwrap();
        assert_eq!(resolution.value(), Some("Medium: every 2nd saved time"));
        let (cells, mesh_bytes) = app
            .fields
            .mesh_for(&case)
            .map(|m| (m.cells, m.memory_bytes() as u64))
            .unwrap();
        let cost = |n: usize| {
            format!(
                "{n} frames, {} of memory",
                memory_text(pick::memory_needed(n, cells, mesh_bytes))
            )
        };
        let (three, five, two) = (cost(3), cost(5), cost(2));
        assert!(statuses(&t).contains(&three), "{:?}", statuses(&t));
        // Right: High, every saved time.
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::ArrowRight, egui::Modifiers::NONE)],
        );
        let t = tree(&mut app, &ctx, size);
        assert_eq!(
            app.fields.animation.dialog_mut().unwrap().resolution(),
            Resolution::High
        );
        assert!(statuses(&t).contains(&five), "{:?}", statuses(&t));
        // Left twice: Low, every 4th: 0 and 2.
        for _ in 0..2 {
            frame_at(
                &mut app,
                &ctx,
                size,
                vec![key(egui::Key::ArrowLeft, egui::Modifiers::NONE)],
            );
        }
        let t = tree(&mut app, &ctx, size);
        assert!(statuses(&t).contains(&two), "{:?}", statuses(&t));
        // Tab to Advanced, Space: its values, named, from the preset.
        let tab = key(egui::Key::Tab, egui::Modifiers::NONE);
        frame_at(&mut app, &ctx, size, vec![tab.clone()]);
        assert_eq!(
            crate::stage_layout_tests::focus_label(frame_at(&mut app, &ctx, size, vec![]))
                .as_deref(),
            Some("Advanced")
        );
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::Space, egui::Modifiers::NONE)],
        );
        let t = tree(&mut app, &ctx, size);
        assert_eq!(
            node(&t, "Advanced").and_then(|n| n.toggled()),
            Some(Toggled::True)
        );
        for name in ["Start time [s]", "End time [s]", "Time step [s]"] {
            assert!(node(&t, name).is_some(), "{size:?}: no {name}");
        }
        // The frames-per-second setting moved to the View toolbar's
        // slider: the dialog no longer carries it.
        assert!(node(&t, "Frames per second").is_none(), "{size:?}");
        assert_eq!(app.fields.animation.fps(), DEFAULT_FPS);
        let dialog = app.fields.animation.dialog_mut().unwrap();
        assert_eq!(dialog.chosen_times(), ["0", "2"]);
        // A step between saved times: the nearest ones, and which steps
        // that gives.
        dialog.set_advanced(0.0, 2.0, 0.75);
        assert_eq!(dialog.chosen_times(), ["0", "0.5", "1.5"]);
        let texts: Vec<String> = tree(&mut app, &ctx, size)
            .nodes
            .iter()
            .filter_map(|(_, n)| n.label().or(n.value()).map(str::to_owned))
            .collect();
        assert!(
            texts
                .iter()
                .any(|l| l == "Gives time steps of 0.5 s to 1 s: the nearest saved times."),
            "{texts:?}"
        );
        assert!(texts.contains(&cost(3)), "{texts:?}");
        // Tab walks every control and comes back round, within the dialog.
        let mut seen = Vec::new();
        for _ in 0..9 {
            frame_at(&mut app, &ctx, size, vec![tab.clone()]);
            seen.extend(crate::stage_layout_tests::focus_label(frame_at(
                &mut app,
                &ctx,
                size,
                vec![],
            )));
        }
        for name in [
            "Advanced",
            "Start time [s]",
            "End time [s]",
            "Time step [s]",
            "Cancel",
            "OK",
        ] {
            assert!(seen.iter().any(|s| s == name), "{size:?}: {name}: {seen:?}");
        }
        // Escape closes it; nothing is read.
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
        );
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(app.fields.animation.state(), State::Inactive);
        assert_eq!(app.fields.data.as_ref().unwrap().time, "2");
    }
}

/// OK in the open dialog, by keyboard.
pub(crate) fn ok(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2) {
    assert!(tab_to_at(app, ctx, size, "OK"));
    enter(app, ctx, size);
}

#[test]
fn ok_reads_exactly_the_chosen_saved_times_then_shows_the_first_paused() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    for size in SIZES {
        let ctx = context();
        let mut app = results(&ctx, size, &case);
        let mesh: *const Mesh = app.fields.mesh_for(&case).unwrap();
        let (release, gate) = std::sync::mpsc::channel();
        app.fields.animation.gate = Some(gate);
        click(&mut app, &ctx, size, ANIMATE);
        app.fields
            .animation
            .dialog_mut()
            .unwrap()
            .set_advanced(0.0, 2.0, 0.75);
        ok(&mut app, &ctx, size);
        // Reading on a worker: progress and Cancel on the View toolbar,
        // the result shown before still shown.
        assert_eq!(app.fields.animation.state(), State::Reading);
        let t = tree(&mut app, &ctx, size);
        assert!(node(&t, READING_PROGRESS).is_some(), "{size:?}");
        assert!(node(&t, CANCEL_READING).is_some(), "{size:?}");
        assert_eq!(animate(&t).unwrap().toggled(), Some(Toggled::True));
        assert_eq!(app.fields.data.as_ref().unwrap().time, "2");
        assert_eq!(app.fields.status, "Reading 3 frames of |U|…");
        release.send(()).unwrap();
        settle(&mut app, &ctx, size);
        assert_eq!(app.fields.animation.state(), State::Ready);
        assert_eq!(app.fields.animation.frame_times(), ["0", "0.5", "1.5"]);
        // Every frame holds every cell's value at its own time, on the
        // one mesh.
        assert_eq!(
            app.fields.mesh_for(&case).map(|m| m as *const Mesh),
            Some(mesh)
        );
        let shown = app.fields.data.clone().unwrap();
        assert_eq!(shown.time, "0");
        let expected: Vec<f64> = (0..shown.values.len()).map(|c| speed(0.0, c)).collect();
        assert_eq!(shown.values, expected);
        assert_eq!(
            app.fields.status,
            "Animation ready: 3 frames of |U| from t = 0 s to t = 1.5 s. Paused at t = 0 s, frame 1 of 3."
        );
        let t = tree(&mut app, &ctx, size);
        assert_eq!(animate(&t).unwrap().toggled(), Some(Toggled::True));
        let view = node(&t, "Field section view").unwrap();
        assert!(
            view.description()
                .unwrap()
                .starts_with("Animation paused at t = 0 s, frame 1 of 3."),
            "{:?}",
            view.description()
        );
        assert!(painted(&mut app, &ctx, size)
            .iter()
            .any(|s| s == "t = 0 s, frame 1 of 3"));
        // The slice shows the frame's values.
        assert!(
            app.fields.summary_text().contains("|U| at time 0:"),
            "{}",
            app.fields.summary_text()
        );
    }
}

#[test]
fn cancel_while_reading_leaves_the_result_shown_before() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    for size in SIZES {
        let ctx = context();
        let mut app = results(&ctx, size, &case);
        let before = app.fields.data.clone().unwrap();
        let (_release, gate) = std::sync::mpsc::channel::<()>();
        app.fields.animation.gate = Some(gate);
        click(&mut app, &ctx, size, ANIMATE);
        ok(&mut app, &ctx, size);
        assert_eq!(app.fields.animation.state(), State::Reading);
        // Cancel is reachable by keyboard.
        assert!(tab_to_at(&mut app, &ctx, size, CANCEL_READING), "{size:?}");
        enter(&mut app, &ctx, size);
        assert_eq!(app.fields.animation.state(), State::Inactive);
        assert!(Arc::ptr_eq(app.fields.data.as_ref().unwrap(), &before));
        assert_eq!(
            app.fields.status,
            "Reading frames cancelled; the result shown before stays"
        );
        let t = tree(&mut app, &ctx, size);
        assert!(node(&t, CANCEL_READING).is_none());
        assert_eq!(animate(&t).unwrap().toggled(), Some(Toggled::False));
    }
}

#[test]
fn over_a_third_of_the_available_memory_warns_with_cancel_and_continue() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    let size = SIZES[1];
    let ctx = context();
    let mut app = results(&ctx, size, &case);
    let mesh = app.fields.mesh_for(&case).unwrap();
    let needed = pick::memory_needed(3, mesh.cells, mesh.memory_bytes() as u64);
    // Exactly at the limit: no warning, it reads.
    app.fields.animation.available = Some(3 * needed);
    click(&mut app, &ctx, size, ANIMATE);
    ok(&mut app, &ctx, size);
    assert_ne!(app.fields.animation.state(), State::Configuring);
    settle(&mut app, &ctx, size);
    assert_eq!(app.fields.animation.state(), State::Ready);
    click(&mut app, &ctx, size, ANIMATE);
    assert_eq!(app.fields.animation.state(), State::Inactive);
    // One byte less: the warning names the memory needed and the limit.
    app.fields.animation.available = Some(3 * needed - 1);
    click(&mut app, &ctx, size, ANIMATE);
    ok(&mut app, &ctx, size);
    assert_eq!(app.fields.animation.state(), State::Configuring);
    let t = tree(&mut app, &ctx, size);
    let warning = statuses(&t)
        .into_iter()
        .find(|s| s.starts_with("The frames need"))
        .expect("the warning");
    assert!(
        warning.contains(&memory_text(needed))
            && warning.contains(&format!("the limit is {}", memory_text(needed - 1))),
        "{warning}"
    );
    assert!(node(&t, "Continue").is_some() && node(&t, "Cancel").is_some());
    // Cancel goes back to the settings.
    click(&mut app, &ctx, size, "Cancel");
    assert_eq!(app.fields.animation.state(), State::Configuring);
    assert!(node(&tree(&mut app, &ctx, size), "Continue").is_none());
    // Continue reads anyway.
    ok(&mut app, &ctx, size);
    click(&mut app, &ctx, size, "Continue");
    assert_ne!(app.fields.animation.state(), State::Configuring);
    settle(&mut app, &ctx, size);
    assert_eq!(app.fields.animation.state(), State::Ready);
}

#[test]
fn animate_again_frees_the_frames_and_shows_the_result_loaded_before() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    let size = SIZES[0];
    let ctx = context();
    let mut app = results(&ctx, size, &case);
    let before = app.fields.data.clone().unwrap();
    click(&mut app, &ctx, size, ANIMATE);
    ok(&mut app, &ctx, size);
    settle(&mut app, &ctx, size);
    assert_eq!(app.fields.animation.frame_times(), ["0", "1", "2"]);
    let frame = Arc::downgrade(app.fields.animation.frame().unwrap());
    assert!(tab_to_at(&mut app, &ctx, size, ANIMATE));
    enter(&mut app, &ctx, size);
    assert_eq!(app.fields.animation.state(), State::Inactive);
    assert!(Arc::ptr_eq(app.fields.data.as_ref().unwrap(), &before));
    assert!(frame.upgrade().is_none(), "the frames are freed");
    assert_eq!(
        app.fields.status,
        "Animation ended; showing |U| at time 2 again"
    );
    let t = tree(&mut app, &ctx, size);
    assert_eq!(animate(&t).unwrap().toggled(), Some(Toggled::False));
    assert!(!painted(&mut app, &ctx, size)
        .iter()
        .any(|s| s.starts_with("t = ")));
    assert!(
        app.fields.summary_text().contains("|U| at time 2:"),
        "{}",
        app.fields.summary_text()
    );
}

#[test]
fn the_animate_icon_is_the_owners_film_strip_in_the_kits_colours() {
    let _ctx = context();
    assert!(!kit::icons::resolve(ICON).placeholder);
}

/// The `d` of every `<path>` in an icon master, in order.
fn path_data(svg: &str) -> Vec<&str> {
    svg.split(" d=\"")
        .skip(1)
        .map(|rest| rest.split('"').next().unwrap())
        .collect()
}

#[test]
fn the_labelled_animate_shows_the_film_strip_with_its_holes_cut_out() {
    // The kit paints a labelled button's icon as one ink, so the film
    // strip's perforations and frames are holes in one even-odd path:
    // exactly the master's shapes, the strip first.
    let master = include_str!("icons/animate.svg");
    let ink = include_str!("icons/animate_ink.svg");
    assert_eq!(path_data(ink), [path_data(master).join(" ")]);
    assert!(ink.contains("fill-rule=\"evenodd\""));
    let _ctx = context();
    assert!(!kit::icons::resolve(INK_ICON).placeholder);
}

#[test]
fn finding_the_saved_times_again_ends_the_animation_and_says_why() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    let size = SIZES[0];
    let ctx = context();
    let mut app = results(&ctx, size, &case);
    click(&mut app, &ctx, size, ANIMATE);
    ok(&mut app, &ctx, size);
    settle(&mut app, &ctx, size);
    let frame = Arc::downgrade(app.fields.animation.frame().unwrap());
    click(&mut app, &ctx, size, "Discover saved times");
    assert_eq!(app.fields.animation.state(), State::Inactive);
    assert!(frame.upgrade().is_none(), "the frames are freed");
    // Discover loads what it found: the load's summary is the last
    // announcement, led by the ended Animation's note and the
    // discovery's outcome.
    settle(&mut app, &ctx, size);
    assert_eq!(
        app.fields.status,
        "Animation ended: the saved times were found again. Found 5 saved times; selected 2. Plane 1: Y = 500.0 mm, |U| at time 2: min 200.0 m/s, max 211.0 m/s, area-weighted mean 205.5 m/s, over 8 cells"
    );
    let t = tree(&mut app, &ctx, size);
    assert_eq!(animate(&t).unwrap().toggled(), Some(Toggled::False));
}

/// Results of `case` animated over every saved time, paused on the first.
pub(crate) fn animated(ctx: &egui::Context, size: egui::Vec2, case: &str) -> Workspace {
    let mut app = results(ctx, size, case);
    animate_every_time(&mut app, ctx, size, None);
    app
}

/// Animates every saved time of the loaded case (at `fps` if given) and
/// waits until its frames are read: paused on the first.
pub(crate) fn animate_every_time(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    fps: Option<u32>,
) {
    click(app, ctx, size, ANIMATE);
    let dialog = app.fields.animation.dialog_mut().unwrap();
    dialog.set_advanced(0.0, 2.0, 0.5);
    if let Some(fps) = fps {
        app.fields.animation.set_fps(fps);
    }
    ok(app, ctx, size);
    settle(app, ctx, size);
    assert_eq!(app.fields.animation.frame_times(), TIMES);
    assert_eq!(app.fields.animation.state(), State::Ready);
}

/// The frame shown: its time, from the shown result and the painted label.
pub(crate) fn shown_time(app: &Workspace) -> String {
    app.fields.data.as_ref().unwrap().time.clone()
}

#[test]
fn step_buttons_and_comma_period_move_one_frame_and_stop_at_the_ends() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    for size in SIZES {
        let ctx = context();
        let mut app = animated(&ctx, size, &case);
        // Step back and Step forward follow Animate, on its right.
        let t = tree(&mut app, &ctx, size);
        let bounds = |name: &str| node(&t, name).and_then(|n| n.bounds()).unwrap();
        let (back, forward, anim) = (
            bounds(STEP_BACK),
            bounds(STEP_FORWARD),
            animate(&t).unwrap().bounds().unwrap(),
        );
        assert!(anim.x1 <= back.x0 && back.x1 <= forward.x0, "{size:?}");
        assert!(
            ((back.y0 + back.y1) - (anim.y0 + anim.y1)).abs() < 2.0,
            "{size:?}"
        );
        // Step forward: one frame, the label and the announcement follow.
        click(&mut app, &ctx, size, STEP_FORWARD);
        assert_eq!(shown_time(&app), "0.5");
        assert_eq!(app.fields.status, "Frame 2 of 5, t = 0.5 s.");
        assert!(
            painted(&mut app, &ctx, size)
                .iter()
                .any(|s| s == "t = 0.5 s, frame 2 of 5"),
            "{size:?}"
        );
        let view = node(&tree(&mut app, &ctx, size), "Field section view")
            .unwrap()
            .description()
            .unwrap()
            .to_owned();
        assert!(
            view.starts_with("Animation paused at t = 0.5 s, frame 2 of 5."),
            "{view}"
        );
        assert!(
            app.fields.summary_text().contains("|U| at time 0.5:"),
            "{}",
            app.fields.summary_text()
        );
        click(&mut app, &ctx, size, STEP_BACK);
        assert_eq!(shown_time(&app), "0");
        // At the first frame Step back stays there and says so.
        click(&mut app, &ctx, size, STEP_BACK);
        assert_eq!(shown_time(&app), "0");
        assert_eq!(app.fields.status, "First frame: frame 1 of 5, t = 0 s.");
        // Comma and period with the view focused; the arrows still orbit.
        assert!(tab_to_at(&mut app, &ctx, size, "Field section view"));
        let comma = || key(egui::Key::Comma, egui::Modifiers::NONE);
        let period = || key(egui::Key::Period, egui::Modifiers::NONE);
        for _ in 0..6 {
            frame_at(&mut app, &ctx, size, vec![period()]);
        }
        assert_eq!(shown_time(&app), "2");
        assert_eq!(app.fields.status, "Last frame: frame 5 of 5, t = 2 s.");
        frame_at(&mut app, &ctx, size, vec![comma()]);
        assert_eq!(shown_time(&app), "1.5");
        let yaw = app.fields.yaw;
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::ArrowRight, egui::Modifiers::NONE)],
        );
        assert!(app.fields.yaw > yaw, "the arrows orbit");
        assert_eq!(shown_time(&app), "1.5");
    }
}

#[test]
fn toolbar_fps_slider_sits_right_of_step_forward_and_retimes_playback() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    for size in SIZES {
        let ctx = context();
        let mut app = animated(&ctx, size, &case);
        // The slider, named and valued, right of Step forward.
        let t = tree(&mut app, &ctx, size);
        let slider = node(&t, "Frames per second").expect("{size:?}: no slider");
        assert_eq!(slider.value(), Some("12 FPS"), "{size:?}");
        let bounds = |name: &str| node(&t, name).and_then(|n| n.bounds()).unwrap();
        let (forward, at) = (bounds(STEP_FORWARD), slider.bounds().unwrap());
        assert!(
            forward.x1 <= at.x0 || at.y0 >= forward.y1 - 1.0,
            "{size:?}: the slider right of Step forward, or on the row below"
        );
        // The slider's own path: a screen reader's Increment on it
        // re-times playback from the next frame on.
        let slider_id = *tree(&mut app, &ctx, size)
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some("Frames per second"))
            .map(|(id, _)| id)
            .unwrap();
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![egui::Event::AccessKitActionRequest(ActionRequest {
                action: Action::Increment,
                target_tree: TreeId::ROOT,
                target_node: slider_id,
                data: None,
            })],
        );
        assert_eq!(app.fields.animation.fps(), 13, "{size:?}");
        let t = tree(&mut app, &ctx, size);
        assert_eq!(
            node(&t, "Frames per second").unwrap().value(),
            Some("13 FPS"),
            "{size:?}"
        );
        click(&mut app, &ctx, size, PLAY);
        assert_eq!(
            app.fields.status,
            "Playing from t = 0 s at 13 frames per second."
        );
        // It stays for the next Animation of this run.
        click(&mut app, &ctx, size, ANIMATE);
        assert_eq!(app.fields.animation.fps(), 13, "{size:?}");
        assert_eq!(app.fields.animation.state(), State::Inactive);
        // And the slider goes with it: it is not shown while the
        // Animation is inactive.
        let t = tree(&mut app, &ctx, size);
        assert!(
            node(&t, "Frames per second").is_none(),
            "{size:?}: the slider outlived the Animation"
        );
    }
}

#[test]
fn the_step_icons_are_the_owners_masters_in_the_kits_colours() {
    let _ctx = context();
    for icon in [STEP_BACK_ICON, STEP_FORWARD_ICON] {
        assert!(!kit::icons::resolve(icon).placeholder, "{icon}");
    }
}

/// Cells of [`saved_case`]'s grid.
const CELLS: usize = 16;

/// Draws a frame and checks that every value drawn on a slice belongs to
/// the saved time the label names: |U| = 100 t + cell (never a mixed
/// frame). Returns that time.
fn drawn_at_one_time(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2) -> f64 {
    let label = painted(app, ctx, size)
        .into_iter()
        .find(|s| s.starts_with("t = "))
        .expect("the time label");
    let t: f64 = label[4..label.find(" s,").unwrap()].parse().unwrap();
    let values = app.fields.scene_values().expect("a scene");
    assert!(!values.is_empty(), "something is drawn");
    for v in values {
        let cell = v - 100.0 * t;
        assert!(
            cell >= -1e-9 && cell < CELLS as f64 && (cell - cell.round()).abs() < 1e-9,
            "{v} is not |U| at the labelled t = {t} ({label})"
        );
    }
    t
}

#[test]
fn a_plane_moved_while_stepping_never_draws_a_mixed_frame() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    for size in SIZES {
        let ctx = context();
        let mut app = animated(&ctx, size, &case);
        // Cuts on worker threads, as on a large mesh; the first is held.
        app.fields.cuts_on_workers = true;
        let (release, gate) = std::sync::mpsc::channel();
        app.fields.cut_gate = Some(gate);
        click(&mut app, &ctx, size, STEP_FORWARD);
        assert_eq!(drawn_at_one_time(&mut app, &ctx, size), 0.5);
        let before = app.fields.section().unwrap();
        // Move the Plane: its new cut is made on a worker, from the mesh.
        let (axis, offset) = app.fields.plane().unwrap();
        let moved = if axis == Axis::X { 1.25 } else { 0.4 };
        app.fields.set_plane(axis, moved);
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(app.fields.cutting(), "{size:?}");
        assert_ne!(offset, moved);
        assert_eq!(drawn_at_one_time(&mut app, &ctx, size), 0.5);
        // Step while the cut runs: the old cut shows the new frame.
        click(&mut app, &ctx, size, STEP_FORWARD);
        assert!(app.fields.cutting(), "{size:?}");
        assert!(Arc::ptr_eq(&app.fields.section().unwrap(), &before));
        assert_eq!(drawn_at_one_time(&mut app, &ctx, size), 1.0);
        // The cut arrives: the moved Plane shows the same frame.
        release.send(()).unwrap();
        for _ in 0..2000 {
            if !app.fields.cutting() {
                break;
            }
            assert_eq!(drawn_at_one_time(&mut app, &ctx, size), 1.0);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(!app.fields.cutting());
        assert_eq!(drawn_at_one_time(&mut app, &ctx, size), 1.0);
        assert_eq!(
            app.fields.section().unwrap().plane,
            app.fields.current_plane()
        );
        assert!(
            app.fields.summary_text().contains("|U| at time 1:"),
            "{}",
            app.fields.summary_text()
        );
        assert_eq!(app.fields.animation.state(), State::Ready);
    }
}

#[test]
fn adding_hiding_showing_and_removing_a_plane_updates_the_current_frame() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    let size = SIZES[1];
    let ctx = context();
    let mut app = animated(&ctx, size, &case);
    for _ in 0..3 {
        click(&mut app, &ctx, size, STEP_FORWARD);
    }
    let drawn = |app: &Workspace| -> Vec<u32> {
        let mut ids: Vec<u32> = app
            .fields
            .scene_polygons()
            .unwrap()
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        ids.sort();
        ids
    };
    assert_eq!(drawn_at_one_time(&mut app, &ctx, size), 1.5);
    let first = drawn(&app);
    assert_eq!(first.len(), 1);
    // Add: the Slice tool on the View toolbar.
    click(&mut app, &ctx, size, "Plane");
    settle(&mut app, &ctx, size);
    assert_eq!(drawn_at_one_time(&mut app, &ctx, size), 1.5);
    let both = drawn(&app);
    assert_eq!(both.len(), 2, "{both:?}");
    let added = *both.iter().find(|id| !first.contains(id)).unwrap();
    // Hide, show, remove.
    app.fields.set_slice_visible(added, false);
    assert_eq!(drawn_at_one_time(&mut app, &ctx, size), 1.5);
    assert_eq!(drawn(&app), first);
    app.fields.set_slice_visible(added, true);
    assert_eq!(drawn_at_one_time(&mut app, &ctx, size), 1.5);
    assert_eq!(drawn(&app), both);
    app.fields.remove_slice(first[0]);
    assert_eq!(drawn_at_one_time(&mut app, &ctx, size), 1.5);
    assert_eq!(drawn(&app), [added]);
    // Still paused on the same frame.
    assert_eq!(app.fields.animation.state(), State::Ready);
    assert_eq!(shown_time(&app), "1.5");
}

/// The colour range over every frame of `cells`: |U| is least at the first
/// saved time and greatest at the last.
fn all_frames_range(cells: impl IntoIterator<Item = u32>) -> [f64; 2] {
    let cells: Vec<usize> = cells.into_iter().map(|c| c as usize).collect();
    let (lo, hi) = (*cells.iter().min().unwrap(), *cells.iter().max().unwrap());
    [speed(0.0, lo), speed(2.0, hi)]
}

#[test]
fn one_colour_range_over_all_frames_follows_the_colour_range_choice() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    let size = SIZES[1];
    let ctx = context();
    let mut app = animated(&ctx, size, &case);
    let first = app.fields.section().unwrap();
    fn app_range(app: &Workspace) -> ([f64; 2], String) {
        app.fields.scene_range().expect("a scene")
    }
    // All visible slices: one range over every frame, the same on each.
    let expected = all_frames_range(first.cells.iter().copied());
    frame_at(&mut app, &ctx, size, vec![]);
    let computed = app.fields.animation.ranges_computed;
    for step in 0..TIMES.len() {
        frame_at(&mut app, &ctx, size, vec![]);
        let (r, label) = app_range(&app);
        assert_eq!(r, expected, "frame {}", step + 1);
        assert_eq!(label, "visible planes range over all frames");
        click(&mut app, &ctx, size, STEP_FORWARD);
    }
    // Computed once, not per frame.
    assert_eq!(app.fields.animation.ranges_computed, computed);
    // A second Plane, and Selected slice: the selected slice's cells over
    // every frame.
    click(&mut app, &ctx, size, "Plane");
    settle(&mut app, &ctx, size);
    let second = app.fields.section().unwrap();
    let both = all_frames_range(first.cells.iter().chain(&second.cells).copied());
    assert_eq!(app_range(&app).0, both);
    app.fields.slices.range = fluidcraft::slices::Range::Selected;
    frame_at(&mut app, &ctx, size, vec![]);
    let (r, label) = app_range(&app);
    assert_eq!(r, all_frames_range(second.cells.iter().copied()));
    assert!(label.ends_with("range over all frames"), "{label}");
    click(&mut app, &ctx, size, STEP_BACK);
    assert_eq!(app_range(&app).0, r);
    // Moving the Plane recomputes it, over every frame again.
    let (axis, offset) = app.fields.plane().unwrap();
    app.fields
        .set_plane(axis, if offset > 0.6 { 0.1 } else { 0.9 });
    settle(&mut app, &ctx, size);
    let moved = app.fields.section().unwrap();
    assert!(!Arc::ptr_eq(&moved, &second));
    assert_eq!(
        app_range(&app).0,
        all_frames_range(moved.cells.iter().copied())
    );
    // Boundary coloured by the field: its owner cells over every frame too.
    app.fields.slices.range = fluidcraft::slices::Range::Visible;
    app.fields.boundary_by_field = true;
    frame_at(&mut app, &ctx, size, vec![]);
    let mesh = app.fields.mesh_for(&case).unwrap();
    let owners: Vec<u32> = mesh
        .patches
        .iter()
        .flat_map(|p| (p.start..p.start + p.len).map(|f| mesh.owner[f]))
        .collect();
    let (r, label) = app_range(&app);
    let cells: Vec<u32> = first
        .cells
        .iter()
        .chain(&moved.cells)
        .copied()
        .chain(owners)
        .collect();
    assert_eq!(r, all_frames_range(cells));
    assert_eq!(label, "planes and boundary range over all frames");
}

/// Clicks the centre of `bounds`.
pub(crate) fn click_bounds(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    b: egui::accesskit::Rect,
) {
    let at = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
    crate::geometry_import::gui_tests::click_at(
        app,
        ctx,
        size,
        at,
        egui::PointerButton::Primary,
        egui::Modifiers::NONE,
    );
    frame_at(app, ctx, size, vec![]);
}

/// Chooses `item` in the Results combo labelled `combo`, by pointer.
fn choose(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2, combo: &str, item: &str) {
    let t = tree(app, ctx, size);
    let labelled = |n: &Node| {
        n.labelled_by().iter().any(|id| {
            t.nodes.iter().any(|(other, l)| {
                other == id && (l.label() == Some(combo) || l.value() == Some(combo))
            })
        })
    };
    let b = t
        .nodes
        .iter()
        .map(|(_, n)| n)
        .find(|n| n.role() == Role::ComboBox && labelled(n))
        .and_then(|n| n.bounds())
        .unwrap_or_else(|| panic!("no {combo}"));
    click_bounds(app, ctx, size, b);
    frame_at(app, ctx, size, vec![]);
    let t = tree(app, ctx, size);
    let b = t
        .nodes
        .iter()
        .map(|(_, n)| n)
        .find(|n| n.label() == Some(item) && n.role() != Role::ComboBox)
        .and_then(|n| n.bounds())
        .unwrap_or_else(|| panic!("no {item} in {combo}"));
    click_bounds(app, ctx, size, b);
}

#[test]
fn another_saved_time_or_result_ends_the_animation_with_a_note() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    // p beside U at every saved time: another result to choose.
    let cells = test_mesh::grid([4, 2, 2], [0.0; 3], [2.0, 1.0, 1.0]).cells;
    for time in TIMES {
        test_mesh::write_field(
            dir.path(),
            time,
            "p",
            Style::Ascii,
            false,
            &vec![1.0; cells],
            &[],
        );
    }
    let size = SIZES[1];
    for (combo, item, why) in [
        ("Saved time", "1.5", "another saved time was chosen"),
        ("Field", "p", "another result was chosen"),
    ] {
        let ctx = context();
        let mut app = animated(&ctx, size, &case);
        click(&mut app, &ctx, size, STEP_FORWARD);
        let frame = Arc::downgrade(app.fields.animation.frame().unwrap());
        choose(&mut app, &ctx, size, combo, item);
        assert_eq!(app.fields.animation.state(), State::Inactive, "{combo}");
        assert!(frame.upgrade().is_none(), "{combo}: the frames are freed");
        assert!(
            app.fields
                .status
                .starts_with(&format!("Animation ended: {why}.")),
            "{combo}: {}",
            app.fields.status
        );
        let t = tree(&mut app, &ctx, size);
        assert_eq!(animate(&t).unwrap().toggled(), Some(Toggled::False));
        assert!(node(&t, STEP_FORWARD).is_none(), "{combo}");
    }
}

/// Also when asked while a recovery snapshot is being written: Close and a
/// case operation then run once it is done (#270).
#[test]
fn leaving_results_closing_the_study_or_a_case_operation_ends_it_and_frees_the_frames() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    let size = SIZES[0];
    type End = fn(&mut Workspace, &egui::Context);
    let ends: [(&str, End); 3] = [
        ("leaving Results", |app, _| {
            app.navigate(Route::Setup(GEOMETRY))
        }),
        ("closing the study", |app, ctx| app.file_close(ctx)),
        ("a case operation", |app, _| {
            app.start(fluidcraft::cli::Command::Check)
        }),
    ];
    for (what, end) in ends {
        for during_snapshot in [false, true] {
            let what = format!("{what}, during a snapshot: {during_snapshot}");
            let ctx = context();
            let draw = |app: &mut Workspace| {
                frame_at(app, &ctx, size, vec![]);
            };
            let mut app = animated(&ctx, size, &case);
            let held = hold_recovery_snapshot(&mut app, draw);
            let held = during_snapshot.then_some(held);
            if !during_snapshot {
                finish_queued(&mut app, draw);
            }
            let frame = Arc::downgrade(app.fields.animation.frame().unwrap());
            end(&mut app, &ctx);
            draw(&mut app);
            drop(held);
            finish_queued(&mut app, draw);
            for _ in 0..5 {
                draw(&mut app);
            }
            assert_eq!(app.fields.animation.state(), State::Inactive, "{what}");
            assert!(frame.upgrade().is_none(), "{what}: the frames are freed");
        }
    }
}

/// Draws a frame with the app's clock at `time` seconds (egui's input time,
/// the wall clock in the app): playback is driven explicitly, never slept.
pub(crate) fn frame_at_time(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    time: f64,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            events,
            time: Some(time),
            ..Default::default()
        },
        |ui| app.render(ui),
    );
    output.textures_delta.clear();
    output
}

fn space() -> egui::Event {
    key(egui::Key::Space, egui::Modifiers::NONE)
}

/// The View toolbar button named `name`.
fn button<'a>(tree: &'a TreeUpdate, name: &str) -> Option<&'a Node> {
    tree.nodes
        .iter()
        .map(|(_, n)| n)
        .find(|n| n.label() == Some(name) && n.role() == Role::Button)
}

/// Results of `case` animated over every saved time at `fps`, playing
/// from the first frame after Play was pressed.
pub(crate) fn playing(ctx: &egui::Context, size: egui::Vec2, case: &str, fps: u32) -> Workspace {
    let mut app = results(ctx, size, case);
    animate_every_time(&mut app, ctx, size, Some(fps));
    click(&mut app, ctx, size, PLAY);
    assert_eq!(app.fields.animation.state(), State::Playing);
    app
}

#[test]
fn play_advances_at_the_chosen_frames_per_second_pause_holds_and_space_toggles() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    for size in SIZES {
        let ctx = context();
        let mut app = playing(&ctx, size, &case, 4);
        assert_eq!(app.fields.animation.state(), State::Playing, "{size:?}");
        assert_eq!(
            app.fields.status,
            "Playing from t = 0 s at 4 frames per second."
        );
        // One button, Pause while playing, between the Step buttons.
        let t = tree(&mut app, &ctx, size);
        assert!(button(&t, PLAY).is_none(), "{size:?}");
        let bounds = |name: &str| button(&t, name).and_then(|n| n.bounds()).unwrap();
        let (back, pause, forward) = (bounds(STEP_BACK), bounds(PAUSE), bounds(STEP_FORWARD));
        assert!(back.x1 <= pause.x0 && pause.x1 <= forward.x0, "{size:?}");
        let view = node(&t, "Field section view")
            .unwrap()
            .description()
            .unwrap()
            .to_owned();
        assert!(view.starts_with("Animation playing at t = "), "{view}");
        // Pause holds the frame, however long.
        click(&mut app, &ctx, size, PAUSE);
        assert_eq!(app.fields.animation.state(), State::Ready);
        let held = shown_time(&app);
        assert!(
            app.fields
                .status
                .starts_with(&format!("Paused at t = {held} s")),
            "{}",
            app.fields.status
        );
        let now = ctx.input(|i| i.time);
        frame_at_time(&mut app, &ctx, size, now + 10.0, vec![]);
        assert_eq!(shown_time(&app), held);
        let t = tree(&mut app, &ctx, size);
        assert!(
            button(&t, PAUSE).is_none() && button(&t, PLAY).is_some(),
            "{size:?}"
        );
        // Back to the first frame, then Space on the focused view plays at
        // 4 frames per second on the clock: a frame every 0.25 s.
        while app.fields.animation.can_step(-1) {
            click(&mut app, &ctx, size, STEP_BACK);
        }
        assert!(tab_to_at(&mut app, &ctx, size, "Field section view"));
        let start = ctx.input(|i| i.time) + 100.0;
        frame_at_time(&mut app, &ctx, size, start, vec![space()]);
        assert_eq!(app.fields.animation.state(), State::Playing);
        assert_eq!(
            app.fields.status,
            "Playing from t = 0 s at 4 frames per second."
        );
        for (after, time) in [
            (0.1, "0"),
            (0.24, "0"),
            (0.25, "0.5"),
            (0.4, "0.5"),
            (0.5, "1"),
            (0.76, "1.5"),
        ] {
            frame_at_time(&mut app, &ctx, size, start + after, vec![]);
            assert_eq!(shown_time(&app), time, "{after} s after Play ({size:?})");
        }
        // Playing frames are not announced one by one.
        assert_eq!(
            app.fields.status,
            "Playing from t = 0 s at 4 frames per second."
        );
        // Space again pauses on the frame shown.
        frame_at_time(&mut app, &ctx, size, start + 0.8, vec![space()]);
        assert_eq!(app.fields.animation.state(), State::Ready);
        assert_eq!(app.fields.status, "Paused at t = 1.5 s, frame 4 of 5.");
        frame_at_time(&mut app, &ctx, size, start + 5.0, vec![]);
        assert_eq!(shown_time(&app), "1.5");
    }
}

#[test]
fn stepping_while_playing_pauses_first_then_steps_one_frame() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    for size in SIZES {
        let ctx = context();
        let mut app = playing(&ctx, size, &case, 4);
        assert_eq!(app.fields.animation.state(), State::Playing);
        // The Step forward button.
        let from = shown_time(&app);
        click(&mut app, &ctx, size, STEP_FORWARD);
        assert_eq!(app.fields.animation.state(), State::Ready, "{size:?}");
        let next = TIMES[TIMES.iter().position(|t| *t == from).unwrap() + 1];
        assert_eq!(shown_time(&app), next);
        assert!(
            app.fields.status.starts_with("Paused. Frame "),
            "{}",
            app.fields.status
        );
        let now = ctx.input(|i| i.time);
        frame_at_time(&mut app, &ctx, size, now + 10.0, vec![]);
        assert_eq!(shown_time(&app), next, "it stays paused");
        // Comma on the focused view while playing.
        assert!(tab_to_at(&mut app, &ctx, size, "Field section view"));
        let now = ctx.input(|i| i.time);
        frame_at_time(&mut app, &ctx, size, now, vec![space()]);
        assert_eq!(app.fields.animation.state(), State::Playing);
        let from = shown_time(&app);
        frame_at_time(
            &mut app,
            &ctx,
            size,
            now + 0.1,
            vec![key(egui::Key::Comma, egui::Modifiers::NONE)],
        );
        assert_eq!(app.fields.animation.state(), State::Ready);
        let back = TIMES[TIMES.iter().position(|t| *t == from).unwrap() - 1];
        assert_eq!(shown_time(&app), back);
        frame_at_time(&mut app, &ctx, size, now + 10.0, vec![]);
        assert_eq!(shown_time(&app), back);
    }
}

#[test]
fn playback_stops_on_the_last_frame_and_play_starts_again_from_the_first() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    for size in SIZES {
        let ctx = context();
        let mut app = playing(&ctx, size, &case, 10);
        let start = ctx.input(|i| i.time);
        // A frame every 0.1 s: past the last frame, it stops there.
        for k in 1..=20 {
            frame_at_time(&mut app, &ctx, size, start + 0.1 * k as f64, vec![]);
        }
        assert_eq!(shown_time(&app), "2", "{size:?}");
        assert_eq!(app.fields.animation.state(), State::Ready);
        assert_eq!(
            app.fields.status,
            "Last frame: the Animation stopped at t = 2 s, frame 5 of 5. Play starts again from the first."
        );
        let t = tree(&mut app, &ctx, size);
        let play = button(&t, PLAY).expect("Play");
        assert_eq!(
            play.description(),
            Some("Play again from the first frame (Space on the view).")
        );
        // Play: from the first frame again.
        click(&mut app, &ctx, size, PLAY);
        assert_eq!(app.fields.animation.state(), State::Playing);
        assert_eq!(shown_time(&app), "0");
        assert_eq!(
            app.fields.status,
            "Playing from t = 0 s at 10 frames per second."
        );
        assert!(
            app.fields.summary_text().contains("|U| at time 0:"),
            "{}",
            app.fields.summary_text()
        );
        // The Pause button has focus, named for what it does now.
        let t = tree(&mut app, &ctx, size);
        let focused = t
            .nodes
            .iter()
            .find(|(id, _)| *id == t.focus)
            .unwrap()
            .1
            .clone();
        assert_eq!(focused.label(), Some(PAUSE), "{size:?}");
    }
}

#[test]
fn an_animation_opens_paused_on_its_first_frame_and_moves_only_on_play() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    for size in SIZES {
        let ctx = context();
        let mut app = animated(&ctx, size, &case);
        assert!(!app.prefs.reduce_motion, "Reduce motion is off");
        assert_eq!(app.fields.animation.state(), State::Ready, "{size:?}");
        assert_eq!(shown_time(&app), "0");
        assert_eq!(
            app.fields.status,
            "Animation ready: 5 frames of |U| from t = 0 s to t = 2 s. Paused at t = 0 s, frame 1 of 5."
        );
        let now = ctx.input(|i| i.time);
        for k in 1..=10 {
            frame_at_time(&mut app, &ctx, size, now + k as f64, vec![]);
        }
        assert_eq!(shown_time(&app), "0", "{size:?}");
        let t = tree(&mut app, &ctx, size);
        assert!(button(&t, PLAY).is_some() && button(&t, PAUSE).is_none());
        click(&mut app, &ctx, size, PLAY);
        assert_eq!(app.fields.animation.state(), State::Playing);
        let now = ctx.input(|i| i.time);
        frame_at_time(&mut app, &ctx, size, now + 1.0, vec![]);
        assert_eq!(shown_time(&app), "0.5", "{size:?}");
    }
}

#[test]
fn with_reduce_motion_on_nothing_moves_until_play() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    for size in SIZES {
        let ctx = context();
        let mut app = results(&ctx, size, &case);
        app.prefs.reduce_motion = true;
        animate_every_time(&mut app, &ctx, size, None);
        assert_eq!(app.fields.animation.state(), State::Ready);
        assert_eq!(
            app.fields.status,
            "Animation ready: 5 frames of |U| from t = 0 s to t = 2 s. Paused at t = 0 s, frame 1 of 5."
        );
        let now = ctx.input(|i| i.time);
        for k in 1..=10 {
            frame_at_time(&mut app, &ctx, size, now + k as f64, vec![]);
        }
        assert_eq!(shown_time(&app), "0", "{size:?}");
        let t = tree(&mut app, &ctx, size);
        assert!(button(&t, PLAY).is_some() && button(&t, PAUSE).is_none());
        // Play starts it.
        click(&mut app, &ctx, size, PLAY);
        assert_eq!(app.fields.animation.state(), State::Playing);
        let now = ctx.input(|i| i.time);
        frame_at_time(&mut app, &ctx, size, now + 1.0, vec![]);
        assert_eq!(shown_time(&app), "0.5", "{size:?}");
    }
}

#[test]
fn a_plane_moved_while_playing_keeps_playing_and_never_draws_a_mixed_frame() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    for size in SIZES {
        let ctx = context();
        let mut app = playing(&ctx, size, &case, 4);
        // A frame `dt` seconds on from the clock now (other frames drawn
        // in between move it on too).
        let after = |app: &mut Workspace, dt: f64| {
            let now = ctx.input(|i| i.time);
            frame_at_time(app, &ctx, size, now + dt, vec![]);
        };
        // Cuts on worker threads, as on a large mesh; the first is held.
        app.fields.cuts_on_workers = true;
        let (release, gate) = std::sync::mpsc::channel();
        app.fields.cut_gate = Some(gate);
        after(&mut app, 0.3);
        let held = drawn_at_one_time(&mut app, &ctx, size);
        let before = app.fields.section().unwrap();
        // Move the Plane: its cut is made on a worker and held there.
        let (axis, _) = app.fields.plane().unwrap();
        app.fields
            .set_plane(axis, if axis == Axis::X { 1.25 } else { 0.4 });
        after(&mut app, 0.01);
        assert!(app.fields.cutting(), "{size:?}");
        // Frames fall due while the cut runs: the frame holds, the old
        // cut keeps drawing it, and it is still playing.
        for _ in 0..8 {
            after(&mut app, 0.25);
            assert_eq!(drawn_at_one_time(&mut app, &ctx, size), held, "{size:?}");
            assert!(Arc::ptr_eq(&app.fields.section().unwrap(), &before));
        }
        assert_eq!(app.fields.animation.state(), State::Playing);
        // The cut arrives: the moved Plane shows the held frame, then
        // playback goes on to the next frames.
        release.send(()).unwrap();
        for _ in 0..2000 {
            if !app.fields.cutting() {
                break;
            }
            after(&mut app, 0.0);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(!app.fields.cutting());
        assert_eq!(
            app.fields.section().unwrap().plane,
            app.fields.current_plane()
        );
        let shown: f64 = shown_time(&app).parse().unwrap();
        assert!(shown == held || shown == held + 0.5, "{shown} after {held}");
        for _ in 0..4 {
            after(&mut app, 0.25);
            let t = drawn_at_one_time(&mut app, &ctx, size);
            assert_eq!(t.to_string(), shown_time(&app));
        }
        assert!(
            shown_time(&app).parse::<f64>().unwrap() > held,
            "playback carried on"
        );
        // Turning the view while playing: it carries on.
        let yaw = app.fields.yaw;
        assert!(tab_to_at(&mut app, &ctx, size, "Field section view"));
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::ArrowRight, egui::Modifiers::NONE)],
        );
        assert!(app.fields.yaw > yaw);
    }
}

#[test]
fn play_is_the_kits_play_icon_and_pause_the_owners_master() {
    let _ctx = context();
    assert!(!kit::icons::resolve(PLAY_ICON).placeholder);
    assert!(!kit::icons::resolve(PAUSE_ICON).placeholder);
    // Play is the kit's own, not a Fluidcraft master.
    assert!(solidcraft_look::icons::SET.has_master(PLAY_ICON));
    assert!(!solidcraft_look::icons::SET.has_master(PAUSE_ICON));
}

/// The Loop button's name, whether it is shown pressed, and its description.
pub(crate) fn loop_button(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
) -> (String, bool, String) {
    let t = tree(app, ctx, size);
    let b = [LOOP, BOUNCE]
        .into_iter()
        .find_map(|name| button(&t, name))
        .expect("the Loop button");
    (
        b.label().unwrap().to_owned(),
        b.toggled() == Some(Toggled::True),
        b.description().unwrap_or_default().to_owned(),
    )
}

#[test]
fn the_loop_button_cycles_loop_bounce_off_and_shows_the_mode() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    for size in SIZES {
        let ctx = context();
        let mut app = animated(&ctx, size, &case);
        // Left of Step back, on the same row; off at first: the Loop icon
        // unpressed.
        let t = tree(&mut app, &ctx, size);
        let bounds = |name: &str| button(&t, name).and_then(|n| n.bounds()).unwrap();
        let (looping, back) = (bounds(LOOP), bounds(STEP_BACK));
        assert!(looping.x1 <= back.x0, "{size:?}");
        assert!((looping.y0 - back.y0).abs() < 1.0, "{size:?}");
        let (name, pressed, description) = loop_button(&mut app, &ctx, size);
        assert_eq!((name.as_str(), pressed), (LOOP, false), "{size:?}");
        assert_eq!(description, LOOP_OFF_TEXT);
        assert_eq!(app.fields.animation.repeat(), Some(Repeat::Off));
        // Each press: Loop, Bounce, off, Loop again; the name, the pressed
        // state, the icon and the announcement follow.
        for (name, pressed, icon, repeat, said) in [
            (LOOP, true, LOOP_ICON, Repeat::Loop, LOOP_SAID),
            (BOUNCE, true, BOUNCE_ICON, Repeat::Bounce, BOUNCE_SAID),
            (LOOP, false, LOOP_ICON, Repeat::Off, LOOP_OFF_SAID),
            (LOOP, true, LOOP_ICON, Repeat::Loop, LOOP_SAID),
        ] {
            let (now, _, _) = loop_button(&mut app, &ctx, size);
            click(&mut app, &ctx, size, &now);
            assert_eq!(app.fields.animation.repeat(), Some(repeat), "{size:?}");
            let (got, is_pressed, _) = loop_button(&mut app, &ctx, size);
            assert_eq!((got.as_str(), is_pressed), (name, pressed), "{repeat:?}");
            assert_eq!(repeat_words(repeat).icon, icon);
            assert_eq!(app.fields.status, said);
        }
        // Pressing it does not play or move the frame.
        assert_eq!(app.fields.animation.state(), State::Ready);
        assert_eq!(shown_time(&app), "0");
    }
}

/// Presses the Loop button until its mode is `repeat`.
pub(crate) fn set_repeat(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    repeat: Repeat,
) {
    for _ in 0..3 {
        if app.fields.animation.repeat() == Some(repeat) {
            return;
        }
        let (name, _, _) = loop_button(app, ctx, size);
        click(app, ctx, size, &name);
    }
    assert_eq!(app.fields.animation.repeat(), Some(repeat));
}

/// The saved times shown at each of `ticks` frames due one after another,
/// at 10 frames per second from the clock now.
fn played(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2, ticks: usize) -> Vec<String> {
    let start = ctx.input(|i| i.time);
    (1..=ticks)
        .map(|k| {
            frame_at_time(app, ctx, size, start + 0.1 * k as f64, vec![]);
            shown_time(app)
        })
        .collect()
}

#[test]
fn loop_wraps_to_the_first_frame_and_bounce_turns_at_both_ends_once() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    for size in SIZES {
        // Loop: after the last frame, the first, and it keeps playing.
        let ctx = context();
        let mut app = playing(&ctx, size, &case, 10);
        set_repeat(&mut app, &ctx, size, Repeat::Loop);
        assert_eq!(app.fields.animation.state(), State::Playing);
        let from = TIMES.iter().position(|t| *t == shown_time(&app)).unwrap();
        let expected: Vec<String> = (1..=12)
            .map(|k| TIMES[(from + k) % TIMES.len()].to_owned())
            .collect();
        assert_eq!(played(&mut app, &ctx, size, 12), expected, "Loop {size:?}");
        assert_eq!(app.fields.animation.state(), State::Playing);
        assert_eq!(app.fields.status, LOOP_SAID, "no stop announced");

        // Bounce, from the first frame: each end frame shown once a turn.
        let ctx = context();
        let mut app = playing(&ctx, size, &case, 10);
        click(&mut app, &ctx, size, PAUSE);
        while app.fields.animation.can_step(-1) {
            click(&mut app, &ctx, size, STEP_BACK);
        }
        set_repeat(&mut app, &ctx, size, Repeat::Bounce);
        click(&mut app, &ctx, size, PLAY);
        assert_eq!(shown_time(&app), "0");
        assert_eq!(
            played(&mut app, &ctx, size, 12),
            ["0.5", "1", "1.5", "2", "1.5", "1", "0.5", "0", "0.5", "1", "1.5", "2"],
            "Bounce {size:?}"
        );
        assert_eq!(app.fields.animation.state(), State::Playing);

        // Off again while playing: it stops on the last frame.
        set_repeat(&mut app, &ctx, size, Repeat::Off);
        played(&mut app, &ctx, size, 12);
        assert_eq!(shown_time(&app), "2", "{size:?}");
        assert_eq!(app.fields.animation.state(), State::Ready);
        assert!(
            app.fields
                .status
                .starts_with("Last frame: the Animation stopped"),
            "{}",
            app.fields.status
        );
    }
}

#[test]
fn step_back_and_forward_keep_time_order_in_every_loop_mode() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    for size in SIZES {
        let ctx = context();
        let mut app = animated(&ctx, size, &case);
        for repeat in [Repeat::Loop, Repeat::Bounce, Repeat::Off] {
            set_repeat(&mut app, &ctx, size, repeat);
            // Forward through every frame, stopping at the last: no wrap.
            while app.fields.animation.can_step(-1) {
                click(&mut app, &ctx, size, STEP_BACK);
            }
            let mut seen = vec![shown_time(&app)];
            for _ in 0..6 {
                click(&mut app, &ctx, size, STEP_FORWARD);
                seen.push(shown_time(&app));
            }
            assert_eq!(
                seen,
                ["0", "0.5", "1", "1.5", "2", "2", "2"],
                "{repeat:?} {size:?}"
            );
            assert_eq!(app.fields.status, "Last frame: frame 5 of 5, t = 2 s.");
            // And back, stopping at the first.
            let mut seen = Vec::new();
            for _ in 0..6 {
                click(&mut app, &ctx, size, STEP_BACK);
                seen.push(shown_time(&app));
            }
            assert_eq!(
                seen,
                ["1.5", "1", "0.5", "0", "0", "0"],
                "{repeat:?} {size:?}"
            );
            assert_eq!(app.fields.status, "First frame: frame 1 of 5, t = 0 s.");
        }
        // Bounce playing backward: Step forward still goes forward in
        // time, and Play carries on backward from there.
        set_repeat(&mut app, &ctx, size, Repeat::Bounce);
        while app.fields.animation.can_step(1) {
            click(&mut app, &ctx, size, STEP_FORWARD);
        }
        click(&mut app, &ctx, size, PLAY);
        let start = ctx.input(|i| i.time);
        frame_at_time(&mut app, &ctx, size, start + 0.5, vec![]);
        frame_at_time(&mut app, &ctx, size, start + 1.0, vec![]);
        assert_eq!(shown_time(&app), "1", "bounced back from the last");
        click(&mut app, &ctx, size, STEP_FORWARD);
        assert_eq!(app.fields.animation.state(), State::Ready);
        assert_eq!(shown_time(&app), "1.5", "{size:?}");
        click(&mut app, &ctx, size, PLAY);
        let start = ctx.input(|i| i.time);
        frame_at_time(&mut app, &ctx, size, start + 0.5, vec![]);
        assert_eq!(shown_time(&app), "1", "{size:?}");
        // Focus stays on the Loop button as its name changes.
        let (name, _, _) = loop_button(&mut app, &ctx, size);
        click(&mut app, &ctx, size, &name);
        let t = tree(&mut app, &ctx, size);
        let focused = t
            .nodes
            .iter()
            .find(|(id, _)| *id == t.focus)
            .unwrap()
            .1
            .clone();
        assert_eq!(focused.label(), Some(LOOP), "{size:?}");
        assert_eq!(app.fields.animation.repeat(), Some(Repeat::Off));
    }
}

#[test]
fn the_loop_and_bounce_icons_are_the_owners_masters() {
    let _ctx = context();
    for icon in [LOOP_ICON, BOUNCE_ICON] {
        assert!(!kit::icons::resolve(icon).placeholder, "{icon}");
        assert!(!solidcraft_look::icons::SET.has_master(icon), "{icon}");
    }
}

/// #307: a case whose 0/ directory gives the turbulence fields' dimensions
/// as names (`dimensions [turbulentViscosity];`, as OpenFOAM 14's
/// tutorials and templates do): Animate reads every frame, t = 0 included,
/// and reads the named sets as their exponents.
#[test]
fn named_dimension_initial_fields_animate() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let mesh = test_mesh::grid([4, 2, 2], [0.0; 3], [2.0, 1.0, 1.0]);
    test_mesh::write_mesh(dir.path(), &mesh, Style::Ascii, false);
    // 0/nut as OpenFOAM 14 writes it: a named dimension set, uniform 0.
    std::fs::create_dir_all(dir.path().join("0")).unwrap();
    std::fs::write(
        dir.path().join("0/nut"),
        test_mesh::header(Style::Ascii, "volScalarField", "nut")
            + "dimensions [turbulentViscosity]; internalField uniform 0; boundaryField {}",
    )
    .unwrap();
    // 1/nut: solved values in the seven-exponent form.
    let v: Vec<f64> = (0..mesh.cells).map(|c| 1e-4 * (c as f64 + 1.0)).collect();
    test_mesh::write_field(dir.path(), "1", "nut", Style::Ascii, false, &v, &[]);
    let case = dir.path().to_string_lossy().into_owned();
    for size in SIZES {
        let ctx = context();
        let mut app = results(&ctx, size, &case);
        // The latest time is selected; nut is the case's only field.
        assert_eq!(app.fields.data.as_ref().unwrap().name, "nut");
        click(&mut app, &ctx, size, ANIMATE);
        ok(&mut app, &ctx, size);
        settle(&mut app, &ctx, size);
        assert_eq!(
            app.fields.animation.state(),
            State::Ready,
            "{}",
            app.fields.status
        );
        assert_eq!(app.fields.animation.frame_times(), ["0", "1"]);
        // Paused at the first frame: the named-dimension 0/nut, every value 0.
        let shown = app.fields.data.clone().unwrap();
        assert_eq!(shown.time, "0");
        assert_eq!(shown.values, vec![0.0; mesh.cells]);
        assert_eq!(shown.dimensions, [0.0, 2.0, -1.0, 0.0, 0.0, 0.0, 0.0]);
    }
}
