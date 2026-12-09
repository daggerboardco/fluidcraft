use super::*;
use crate::output_bar::{Kind, Tab};
use crate::stage_layout_tests::{click_named, context, focus_label, frame_at, key, labels, SIZES};

fn on_log_tab() -> Workspace {
    let mut app = Workspace::default();
    app.navigate(Route::Setup(GEOMETRY));
    app.output.tab = Tab::Log;
    app
}

fn description(output: egui::FullOutput) -> String {
    let tree = output.platform_output.accesskit_update.unwrap();
    let node = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("Log lines"));
    node.unwrap().1.description().unwrap().to_owned()
}

fn lines(app: &Workspace) -> Vec<String> {
    (app.output.log).read(|lines, _| lines.iter().map(|l| l[24..].to_owned()).collect())
}

/// Only the lines in view are drawn, the newest first to be seen; the
/// keyboard scrolls, which lets go of the newest, and Follow goes back.
#[test]
fn a_long_log_is_scrolled_by_keyboard_and_follows_the_newest_line() {
    let ctx = context();
    for size in SIZES {
        let mut app = on_log_tab();
        for i in 1..=5000 {
            app.output.log.remark(&format!("line {i}."));
        }
        for _ in 0..4 {
            frame_at(&mut app, &ctx, size, vec![]);
        }
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        for name in ["Log", "Copy", "Clear", "Follow", "Export…"] {
            assert!(names.iter().any(|n| n == name), "{size:?}: {name}");
        }
        let drawn = names.iter().filter(|n| n.contains("[app] line ")).count();
        assert!((1..100).contains(&drawn), "{size:?}: {drawn}");
        assert!(names.iter().any(|n| n.ends_with("line 5000.")), "{size:?}");

        let mut reached = false;
        for _ in 0..200 {
            let tab = key(egui::Key::Tab, egui::Modifiers::NONE);
            frame_at(&mut app, &ctx, size, vec![tab]);
            if focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref() == Some("Log lines") {
                reached = true;
                break;
            }
        }
        assert!(reached, "{size:?}");
        assert!(app.output.log_tab.follow, "{size:?}");
        let press = |app: &mut Workspace, pressed| {
            frame_at(app, &ctx, size, vec![key(pressed, egui::Modifiers::NONE)]);
            description(frame_at(app, &ctx, size, vec![]))
        };
        let at = press(&mut app, egui::Key::Home);
        assert!(at.starts_with("Lines 1 to "), "{size:?}: {at}");
        assert!(!app.output.log_tab.follow);
        press(&mut app, egui::Key::PageDown);
        let at = press(&mut app, egui::Key::ArrowDown);
        assert!(!at.starts_with("Lines 1 to "), "{size:?}: {at}");
        // New lines don't move the view.
        app.output.log.remark("newer");
        let after = description(frame_at(&mut app, &ctx, size, vec![]));
        assert_eq!(after.split(" of ").next(), at.split(" of ").next());
        assert!(click_named(&mut app, &ctx, size, "Follow"));
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        assert!(names.iter().any(|n| n.ends_with("[app] newer")), "{size:?}");
    }
}

/// The wheel scrolls up and lets go of the newest line.
#[test]
fn scrolling_up_stops_following() {
    let ctx = context();
    let size = SIZES[0];
    let mut app = on_log_tab();
    for i in 1..=500 {
        app.output.log.remark(&format!("line {i}."));
    }
    for _ in 0..4 {
        frame_at(&mut app, &ctx, size, vec![]);
    }
    let at = egui::pos2(size.x / 2.0, size.y - 40.0);
    frame_at(&mut app, &ctx, size, vec![egui::Event::PointerMoved(at)]);
    assert!(app.output.log_tab.follow);
    let wheel = egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 120.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
        source: egui::MouseWheelSource::Unknown,
    };
    frame_at(&mut app, &ctx, size, vec![wheel]);
    for _ in 0..10 {
        frame_at(&mut app, &ctx, size, vec![]);
    }
    assert!(!app.output.log_tab.follow);
}

/// What is said short elsewhere is in the log: Messages with their kind,
/// the status and errors, each once; a tab's own button press is not.
#[test]
fn messages_statuses_and_setup_changes_are_recorded() {
    let ctx = context();
    let size = SIZES[0];
    let mut app = on_log_tab();
    app.output.push(Kind::Warning, "Too coarse.", None);
    app.status = "A new status".into();
    app.detail = "Why, in full".into();
    app.change_flow_type(true);
    app.status = "A new status".into();
    for _ in 0..3 {
        frame_at(&mut app, &ctx, size, vec![]);
    }
    assert!(click_named(&mut app, &ctx, size, "Copy"));
    let lines = lines(&app);
    for line in ["Warning: Too coarse.", "A new status", "Why, in full"] {
        let count = lines
            .iter()
            .filter(|l| **l == format!("[app] {line}"))
            .count();
        assert_eq!(count, 1, "{line}: {lines:?}");
    }
    assert!(
        lines.iter().any(|l| l.starts_with("[app] Setup: ")),
        "{lines:?}"
    );
    assert!(!lines.iter().any(|l| l.contains("Log copied")), "{lines:?}");
}

/// Clear empties the view only; Export… writes every line, as the Case
/// folder's file has them, through the chooser.
#[test]
fn clear_keeps_the_file_and_export_writes_it_all() {
    let ctx = context();
    let size = SIZES[0];
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = dir.path().join("case");
    std::fs::create_dir(&case).unwrap();
    let mut app = on_log_tab();
    app.case = case.to_string_lossy().into_owned();
    // A name without an extension gets one.
    let chosen = dir.path().join("exported");
    app.files = file_chooser::Chooser::answering(move |ask| {
        assert_eq!(ask.kind, file_chooser::Kind::Save);
        assert_eq!(ask.file_name.as_deref(), Some("fluidcraft-export.log"));
        Ok(Some(chosen.clone()))
    });
    frame_at(&mut app, &ctx, size, vec![]);
    app.output.log.begin_work();
    app.output.log.remark("before clearing");
    frame_at(&mut app, &ctx, size, vec![]);
    assert!(click_named(&mut app, &ctx, size, "Clear"));
    let names = labels(frame_at(&mut app, &ctx, size, vec![]));
    assert!(!names.iter().any(|n| n.contains("before clearing")));
    let file = case.join(fluidcraft::run_log::LOG_FILE);
    let saved = std::fs::read_to_string(&file).unwrap();
    assert!(saved.contains("[app] before clearing\n"));
    let export = |app: &mut Workspace| {
        assert!(click_named(app, &ctx, size, "Export…"));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while app.output.log_tab.export.is_some() {
            assert!(std::time::Instant::now() < deadline);
            frame_at(app, &ctx, size, vec![]);
        }
        app.status.clone()
    };
    let said = export(&mut app);
    assert!(said.starts_with("Log exported to "), "{said}");
    let exported = std::fs::read_to_string(dir.path().join("exported.log")).unwrap();
    assert!(exported.starts_with(&saved), "{exported}");
    // The added extension never replaces a file the chooser didn't ask about.
    let said = export(&mut app);
    assert!(said.contains("already exists"), "{said}");
}

/// An operation started in the app writes its log to its Case folder, and
/// another study's log starts empty.
#[test]
fn an_operation_is_logged_in_its_case_and_a_new_study_starts_a_new_log() {
    let ctx = context();
    let size = SIZES[0];
    let dir = crate::test_dirs::tempdir().unwrap();
    let mut app = on_log_tab();
    app.case = dir.path().to_string_lossy().into_owned();
    app.launch_command(Command::Mesh {
        path: dir.path().join("missing"),
    });
    let mut job = app.job.take().expect("started");
    let _ = job.shutdown_and_join();
    app.output.log.begin_work();
    app.output.log.remark("a step");
    app.record_said();
    let saved = std::fs::read_to_string(dir.path().join(fluidcraft::run_log::LOG_FILE)).unwrap();
    assert!(saved.contains("[app] Meshing started.\n"), "{saved}");
    app.perform_document_action(documents::Action::New, &ctx);
    frame_at(&mut app, &ctx, size, vec![]);
    let lines = lines(&app);
    assert!(!lines.iter().any(|l| l.contains("a step")), "{lines:?}");
    let after = std::fs::read_to_string(dir.path().join(fluidcraft::run_log::LOG_FILE)).unwrap();
    assert_eq!(after, saved, "the last study's log is left as it was");
    // A status the last study ended on is said in the next one's log too.
    for _ in 0..2 {
        app.status = "The same status".into();
        app.record_said();
        let said = self::lines(&app);
        assert!(
            said.contains(&"[app] The same status".to_owned()),
            "{said:?}"
        );
        app.restart_log();
    }
}

#[test]
fn a_very_long_line_is_cut_only_where_drawn() {
    let line = "x".repeat(DRAWN + 1);
    let shown = drawn(&line);
    assert!(shown.starts_with(&"x".repeat(DRAWN)) && shown.contains("cut here"));
    assert_eq!(drawn("a\tb\u{1b}[0m"), "a b [0m");
    assert_eq!(drawn(&"x".repeat(DRAWN)), "x".repeat(DRAWN));
}

/// A short Messages leaves the panel low; the Log makes room for itself.
#[test]
fn the_log_has_room_after_a_short_messages_tab() {
    let ctx = context();
    for size in SIZES {
        let mut app = on_log_tab();
        app.output.tab = Tab::Messages;
        for i in 1..=100 {
            app.output.log.remark(&format!("line {i}."));
        }
        for _ in 0..5 {
            frame_at(&mut app, &ctx, size, vec![]);
        }
        assert!(click_named(&mut app, &ctx, size, "Log"));
        for _ in 0..5 {
            frame_at(&mut app, &ctx, size, vec![]);
        }
        let names = labels(frame_at(&mut app, &ctx, size, vec![]));
        let drawn = names.iter().filter(|n| n.contains("[app] line ")).count();
        assert!(drawn >= 8, "{size:?}: {drawn}");
        assert!(names.iter().any(|n| n.ends_with("line 100.")), "{size:?}");
    }
}

/// A view scrolled up stays on its lines while older ones are trimmed.
#[test]
fn trimming_old_lines_leaves_the_view_where_it_is() {
    let ctx = context();
    let size = SIZES[0];
    let mut app = on_log_tab();
    for i in 1..run_log::MAX_LINES {
        app.output.log.remark(&format!("line {i}."));
    }
    for _ in 0..4 {
        frame_at(&mut app, &ctx, size, vec![]);
    }
    app.output.log_tab.follow = false;
    app.output.log_tab.offset /= 2.0;
    let top = |app: &mut Workspace| {
        frame_at(app, &ctx, size, vec![]);
        let names = labels(frame_at(app, &ctx, size, vec![]));
        // The tree's order is not the screen's: the lowest number is on top.
        (names.iter())
            .filter_map(|n| {
                n.split_once("[app] line ")?
                    .1
                    .trim_end_matches('.')
                    .parse::<u32>()
                    .ok()
            })
            .min()
    };
    let before = top(&mut app);
    assert!(before.is_some());
    for i in 0..300 {
        app.output.log.remark(&format!("newer {i}"));
    }
    assert_eq!(top(&mut app), before);
}

/// Long lines are read to their end with the arrow keys.
#[test]
fn the_arrow_keys_scroll_sideways() {
    let ctx = context();
    let size = SIZES[0];
    let mut app = on_log_tab();
    app.output.log.remark(&"long ".repeat(90));
    for _ in 0..4 {
        frame_at(&mut app, &ctx, size, vec![]);
    }
    ctx.memory_mut(|m| m.request_focus(egui::Id::unique(VIEW)));
    let press = |app: &mut Workspace, pressed| {
        frame_at(app, &ctx, size, vec![key(pressed, egui::Modifiers::NONE)]);
        frame_at(app, &ctx, size, vec![]);
        app.output.log_tab.across
    };
    let right = press(&mut app, egui::Key::ArrowRight);
    assert!(right > 100.0, "{right}");
    assert_eq!(press(&mut app, egui::Key::ArrowLeft), 0.0);
}

/// What About runs is in the log, and leaves the log a
/// crash left in the Case folder alone.
#[test]
fn looking_around_is_logged_and_keeps_a_crash_s_log() {
    let ctx = context();
    let dir = crate::test_dirs::tempdir().unwrap();
    let file = dir.path().join(run_log::LOG_FILE);
    std::fs::write(&file, "the crash").unwrap();
    for _ in 0..2 {
        let mut app = on_log_tab();
        app.case = dir.path().to_string_lossy().into_owned();
        app.place_log();
        // The OpenFOAM version About asks for, whether or not there is one.
        let log = app.output.log.clone();
        let asked = run_log::scope_sync(&log, || menu_bar::probe_openfoam(None));
        let _ = asked.recv_timeout(std::time::Duration::from_secs(20));
        let lines = lines(&app);
        assert!(lines.iter().any(|l| l.contains("] $ ")), "{lines:?}");
        frame_at(&mut app, &ctx, SIZES[0], vec![]);
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "the crash");
    assert!(!dir.path().join(run_log::PREVIOUS_LOG_FILE).exists());
}

/// A failure is in the log once, not again as the status.
#[test]
fn a_failure_is_recorded_once() {
    let ctx = context();
    let mut app = on_log_tab();
    app.operation = Some(Operation::Mesh);
    frame_at(&mut app, &ctx, SIZES[0], vec![]);
    let failure = JobFailure::Operation("the reason".into());
    app.finish_terminal(&ctx, Err(failure));
    frame_at(&mut app, &ctx, SIZES[0], vec![]);
    let lines = lines(&app);
    let count = lines.iter().filter(|l| l.contains("the reason")).count();
    assert_eq!(count, 1, "{lines:?}");
}

/// File → New and File → Close leave the last study's status and errors
/// neither shown nor in the new log (#254); a status that comes again in the
/// next study is in its log.
#[test]
fn leaving_a_study_leaves_its_status_and_errors_behind() {
    let ctx = context();
    let leave: [fn(&mut Workspace, &egui::Context); 2] =
        [Workspace::file_new, Workspace::file_close];
    for leave in leave {
        let mut app = on_log_tab();
        app.geometry = "model.step".into();
        app.operation = Some(Operation::Mesh);
        app.finish_terminal(&ctx, Err(JobFailure::Operation("the old failure".into())));
        app.detail = "the old detail".into();
        app.documents.error = "the old document error".into();
        app.record_said();
        let old = app.status.clone();
        assert!(old.contains("the old failure"), "{old}");
        let before = lines(&app);
        for text in [
            "the old failure",
            "the old detail",
            "the old document error",
        ] {
            assert!(
                before.iter().any(|l| l.contains(text)),
                "{text}: {before:?}"
            );
        }
        // Said just before leaving: in the old log, not the new one.
        app.status = "the old study was saved".into();
        let old_log = app.output.log.clone();
        leave(&mut app, &ctx);
        old_log.read(|lines, _| {
            let last = lines.back().unwrap();
            assert!(last.ends_with("[app] the old study was saved"), "{last}");
        });
        assert!(app.home_page);
        for _ in 0..3 {
            let shown = labels(frame_at(&mut app, &ctx, SIZES[0], vec![]));
            assert!(!shown.iter().any(|l| l.contains("the old")), "{shown:?}");
        }
        let after = lines(&app);
        assert!(!after.iter().any(|l| l.contains("the old")), "{after:?}");
        app.status = old.clone();
        app.record_said();
        assert!(lines(&app).contains(&format!("[app] {old}")));
    }
}

/// With no study open, File → New keeps what the app said at start-up.
#[test]
fn a_notice_at_start_up_outlives_file_new() {
    let ctx = context();
    let mut app = Workspace {
        status: "A notice at start-up".into(),
        ..Default::default()
    };
    app.file_new(&ctx);
    assert_eq!(app.status, "A notice at start-up");
    app.record_said();
    assert!(lines(&app).contains(&"[app] A notice at start-up".to_owned()));
}
