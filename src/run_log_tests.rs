use super::*;

fn case() -> (tempfile::TempDir, PathBuf) {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = dir.path().join("case");
    std::fs::create_dir(&case).unwrap();
    (dir, case)
}

fn shown(log: &Log) -> String {
    log.read(|lines, _| lines.iter().map(|l| format!("{l}\n")).collect())
}

/// Something the app does to the case.
fn work(log: &Log, text: &str) {
    log.begin_work();
    log.remark(text);
}

/// The lines without their times.
fn texts(log: &Log) -> Vec<String> {
    log.read(|lines, _| lines.iter().map(|l| l[24..].to_owned()).collect())
}

fn file(case: &Path) -> String {
    std::fs::read_to_string(case.join(LOG_FILE)).unwrap()
}

fn sh(script: &str) -> Vec<String> {
    ["sh", "-c", script].map(String::from).to_vec()
}

/// A command is recorded with its arguments, folder, both streams, exit
/// status and duration, also when it fails, and the file holds the same.
#[tokio::test]
async fn a_command_is_recorded_in_full() {
    let (_dir, case) = case();
    let log = Log::default();
    log.set_case(Some(&case));
    let argv = sh("echo out; echo 'why it failed' >&2; printf last; exit 3");
    let output = scope(log.clone(), crate::cancellation::output(&argv, Some(&case)))
        .await
        .unwrap();
    assert_eq!(output.status.code(), Some(3));
    let texts = texts(&log);
    assert_eq!(
        texts[1],
        r"[sh] $ sh -c 'echo out; echo '\''why it failed'\'' >&2; printf last; exit 3'"
    );
    assert_eq!(texts[2], format!("[sh] in the folder {}", case.display()));
    for line in ["[sh] out", "[sh] why it failed", "[sh] last"] {
        assert!(texts.iter().any(|t| t == line), "{line}: {texts:?}");
    }
    let last = texts.last().unwrap();
    assert!(
        last.starts_with("[sh] Ended: exit status 3, after "),
        "{last}"
    );
    assert_eq!(file(&case), shown(&log));
}

/// Output reaches the file while the tool still runs, so killing the app
/// then loses no complete line.
#[tokio::test]
async fn output_is_in_the_file_while_the_tool_runs() {
    let (_dir, case) = case();
    let log = Log::default();
    log.set_case(Some(&case));
    let (cancel, receiver) = tokio::sync::watch::channel(false);
    let argv = sh("echo 'Time = 1'; exec sleep 60");
    let run = scope(
        log.clone(),
        crate::cancellation::with_receiver(
            receiver,
            crate::cancellation::output(&argv, Some(&case)),
        ),
    );
    let look = async {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !case.join(LOG_FILE).exists() || !file(&case).contains("[sh] Time = 1\n") {
            assert!(std::time::Instant::now() < deadline, "{}", shown(&log));
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        assert!(!file(&case).contains("Ended"));
        cancel.send(true).unwrap();
    };
    let (result, ()) = tokio::join!(run, look);
    assert!(result.is_err());
    assert!(file(&case).contains("[sh] Ended: stopped by signal 15"));
}

#[tokio::test]
async fn a_tool_that_cannot_start_and_hidden_output_are_said() {
    let log = Log::default();
    let missing = ["/nonexistent/tool".to_owned()];
    scope(log.clone(), crate::cancellation::output(&missing, None))
        .await
        .unwrap_err();
    assert!(texts(&log)
        .iter()
        .any(|t| t.starts_with("[tool] Ended: could not start: ")));
    let private = sh("echo fake-private-77; echo fake-private-77 >&2");
    scope(
        log.clone(),
        crate::cancellation::output_unreported(&private, None),
    )
    .await
    .unwrap();
    let texts = texts(&log);
    let output = texts.iter().filter(|t| !t.contains('$'));
    assert!(
        !output.clone().any(|t| t.contains("fake-private")),
        "{texts:?}"
    );
    assert!(output.clone().any(|t| t.contains("not shown")), "{texts:?}");
}

/// The ranks of a parallel solve are said, under the solver's name.
#[test]
fn a_parallel_solve_says_its_ranks() {
    let log = Log::default();
    let mut mpirun = Command::new("mpirun");
    mpirun.args(["-np", "4", "foamRun", "-parallel"]);
    scope_sync(&log, || command(&mpirun).finish("not run"));
    let texts = texts(&log);
    assert_eq!(texts[1], "[foamRun] $ mpirun -np 4 foamRun -parallel");
    assert!(texts.contains(&"[foamRun] on 4 ranks".into()), "{texts:?}");
}

/// Lines split between reads, and a character split between reads, are
/// whole in the log; the two streams don't mix.
#[test]
fn lines_split_between_reads_are_joined() {
    let log = Log::default();
    let mut run = scope_sync(&log, || command(&Command::new("tool")));
    let accent = "é".as_bytes();
    run.out(b"caf");
    run.out(&accent[..1]);
    run.err(b"warning\r\n");
    run.out(&accent[1..]);
    run.out(b"\nnext\npart");
    run.finish("done");
    let texts = texts(&log);
    let at = texts.iter().position(|t| t == "[tool] warning").unwrap();
    assert_eq!(
        texts[at..at + 4],
        [
            "[tool] warning",
            "[tool] café",
            "[tool] next",
            "[tool] part"
        ]
    );
}

/// Looking at a study writes nothing; the first action writes what came
/// before it too.
#[test]
fn only_an_action_makes_the_file() {
    let (_dir, case) = case();
    let log = Log::default();
    log.set_case(Some(&case));
    log.remark("Opened");
    assert_eq!(std::fs::read_dir(&case).unwrap().count(), 0);
    work(&log, "Changed the case");
    assert_eq!(file(&case), shown(&log));
    assert!(file(&case).contains("[app] Opened\n"));
}

/// A case created later takes the lines that waited for it.
#[test]
fn lines_wait_for_a_case_folder_that_does_not_exist_yet() {
    let (_dir, case) = case();
    std::fs::remove_dir(&case).unwrap();
    let log = Log::default();
    log.set_case(Some(&case));
    work(&log, "Converting the model");
    assert!(!case.exists());
    assert_eq!(log.problem(), None);
    std::fs::create_dir(&case).unwrap();
    log.remark("Created");
    assert_eq!(file(&case), shown(&log));
}

/// The export holds every line, also those trimmed from memory and those
/// written to another Scenario's Case folder.
#[test]
fn an_export_is_the_whole_log() {
    let (dir, first) = case();
    let second = dir.path().join("second");
    std::fs::create_dir(&second).unwrap();
    let log = Log::default();
    let total = MAX_LINES + 50;
    log.set_case(Some(&first));
    for i in 0..total {
        work(&log, &format!("line {i}"));
    }
    log.set_case(Some(&second));
    work(&log, "in the second");
    log.set_case(Some(&first));
    work(&log, "in the first again");
    // Not written to a file yet.
    log.set_case(None);
    log.remark("waiting");
    let out = dir.path().join("out.log");
    log.export(&out).unwrap();
    let text = std::fs::read_to_string(&out).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), total + 4);
    assert!(lines[1].ends_with("[app] line 0"));
    for (line, end) in
        lines[total + 1..]
            .iter()
            .zip(["in the second", "in the first again", "waiting"])
    {
        assert!(line.ends_with(end), "{line}");
    }
    log.read(|kept, trimmed| {
        assert_eq!(kept.len(), MAX_LINES);
        assert_eq!(trimmed as usize + kept.len(), lines.len());
        assert!(kept.iter().eq(lines[trimmed as usize..].iter()));
    });
    assert!(file(&second).contains("in the second"));
    assert!(!file(&first).contains("in the second"));
    // The same session goes on in the first case's file.
    assert!(!first.join(PREVIOUS_LOG_FILE).exists());
}

#[test]
fn memory_is_bounded_by_size_too() {
    let log = Log::default();
    let long = "x".repeat(MAX_BYTES / 4);
    for _ in 0..8 {
        log.remark(&long);
    }
    let kept = log.read(|lines, _| lines.iter().map(String::len).sum::<usize>());
    assert!(kept <= MAX_BYTES, "{kept}");
}

/// The last session's log is kept, so a crash's log is still there once
/// the study is worked on again.
#[test]
fn the_last_session_s_log_is_kept() {
    let (_dir, case) = case();
    for session in ["one", "two", "three"] {
        let log = Log::default();
        log.set_case(Some(&case));
        work(&log, session);
    }
    assert!(file(&case).contains("[app] three"));
    let previous = std::fs::read_to_string(case.join(PREVIOUS_LOG_FILE)).unwrap();
    assert!(previous.contains("[app] two"), "{previous}");
}

/// A link in the log's place, or in the kept one's, is neither followed
/// nor replaced; the log says so and goes on in memory.
#[test]
fn links_are_refused() {
    for name in [LOG_FILE, PREVIOUS_LOG_FILE] {
        let (dir, case) = case();
        let target = dir.path().join("target");
        std::fs::write(&target, "untouched").unwrap();
        std::fs::write(case.join(LOG_FILE), "old").unwrap();
        let _ = std::fs::remove_file(case.join(name));
        std::os::unix::fs::symlink(&target, case.join(name)).unwrap();
        let log = Log::default();
        log.set_case(Some(&case));
        work(&log, "first");
        assert!(log.problem().unwrap().contains("is a link"), "{name}");
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "untouched");
        assert!(case.join(name).is_symlink());
        // Moved away: everything is written.
        std::fs::remove_file(case.join(name)).unwrap();
        work(&log, "second");
        assert_eq!(log.problem(), None);
        assert_eq!(file(&case), shown(&log));
    }
}

/// A folder that can't be written leaves the operation and the log going.
#[test]
fn an_unwritable_folder_is_only_said() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, case) = case();
    let set = |mode| {
        std::fs::set_permissions(&case, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    set(0o500);
    // Root writes anywhere: nothing to check then.
    let root = std::fs::write(case.join("probe"), "").is_ok();
    let log = Log::default();
    log.set_case(Some(&case));
    work(&log, "kept");
    set(0o700);
    if !root {
        assert!(log.problem().is_some());
    }
    let out = dir.path().join("out.log");
    log.export(&out).unwrap();
    assert_eq!(std::fs::read_to_string(out).unwrap(), shown(&log));
}

/// A log file deleted while the study is open is started again, and the
/// export still has every line.
#[test]
fn a_deleted_log_file_is_started_again() {
    let (dir, case) = case();
    let log = Log::default();
    log.set_case(Some(&case));
    work(&log, "before");
    std::fs::remove_file(case.join(LOG_FILE)).unwrap();
    work(&log, "after");
    assert!(file(&case).contains("after"));
    let out = dir.path().join("out.log");
    log.export(&out).unwrap();
    assert_eq!(std::fs::read_to_string(out).unwrap(), shown(&log));
}

/// An export never goes through a link or over the log being written, and
/// a refused one leaves nothing behind.
#[test]
fn an_export_refuses_links_and_its_own_file() {
    let (dir, case) = case();
    let log = Log::default();
    log.set_case(Some(&case));
    work(&log, "line");
    let target = dir.path().join("target");
    std::fs::write(&target, "untouched").unwrap();
    let link = dir.path().join("link.log");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    assert!(log.export(&link).is_err());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "untouched");
    assert!(log.export(dir.path()).is_err());
    let own = log.export(&case.join(LOG_FILE)).unwrap_err().to_string();
    assert!(own.contains("the log being written"), "{own}");
    assert_eq!(std::fs::read_dir(&case).unwrap().count(), 1);
    // Another file is replaced whole.
    log.export(&target).unwrap();
    assert_eq!(std::fs::read_to_string(&target).unwrap(), shown(&log));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3);
}

#[test]
fn another_thread_records_only_when_told_to() {
    let log = Log::default();
    scope_sync(&log, || {
        let work = inherit(|| remark("from a worker"));
        std::thread::spawn(work).join().unwrap();
        std::thread::spawn(|| remark("lost")).join().unwrap();
    });
    assert_eq!(texts(&log)[1..], ["[app] from a worker"]);
}

/// The app this process stands in for, until it is killed (see
/// [`killing_the_app_loses_nothing_printed`]).
#[test]
#[ignore = "run by killing_the_app_loses_nothing_printed"]
fn an_app_to_kill() {
    let Some(case) = std::env::var_os("FLUIDCRAFT_TEST_KILL_CASE") else {
        return;
    };
    let log = Log::default();
    let case = Path::new(&case);
    log.set_case(Some(case));
    let argv = sh("seq 1 500; echo ready; exec sleep 30");
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _ = runtime.block_on(scope(log, crate::cancellation::output(&argv, Some(case))));
}

/// Killed with no chance to clean up (SIGKILL) during a run, the app
/// leaves every line printed until then in the Case folder's log.
#[test]
fn killing_the_app_loses_nothing_printed() {
    let (_dir, case) = case();
    let mut app = Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "run_log::tests::an_app_to_kill"])
        .env("FLUIDCRAFT_TEST_KILL_CASE", &case)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let read = || std::fs::read_to_string(case.join(LOG_FILE)).unwrap_or_default();
    while !read().contains("[sh] ready\n") {
        assert!(std::time::Instant::now() < deadline, "{}", read());
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app.kill().unwrap();
    app.wait().unwrap();
    let text = read();
    assert!(text.ends_with('\n'));
    let numbers = text
        .lines()
        .filter_map(|l| l.split_once("[sh] ")?.1.parse::<i32>().ok());
    assert!(numbers.eq(1..=500), "{text}");
}

/// A command or a file that has nothing to do with the case never makes
/// the file, however often, so a crash's log is still there; a command in
/// the case, or that names something in it, does.
#[test]
fn only_work_on_the_case_starts_its_file() {
    let (dir, case) = case();
    std::fs::write(case.join(LOG_FILE), "the crash").unwrap();
    for _ in 0..3 {
        let log = Log::default();
        log.set_case(Some(&case));
        scope_sync(&log, || {
            output(Command::new("true").current_dir(dir.path())).unwrap();
            wrote(&dir.path().join("elsewhere.stl"));
            // A sibling whose name starts the same is not in the case.
            wrote(&dir.path().join("case 2/file"));
            let _lock = crate::reports::RunLock::acquire_for_capture(&case).unwrap();
        });
        assert_eq!(texts(&log).iter().filter(|t| t.contains("lock")).count(), 2);
    }
    assert_eq!(file(&case), "the crash");
    assert!(!case.join(PREVIOUS_LOG_FILE).exists());
    type Work = fn(&Path);
    let works: [Work; 4] = [
        |case| drop(output(Command::new("true").current_dir(case))),
        |case| drop(output(Command::new("true").arg(case.join("system")))),
        |case| wrote(&case.join("0/U")),
        |case| deleted(&case.join("0.5")),
    ];
    for work in works {
        std::fs::write(case.join(LOG_FILE), "before").unwrap();
        let log = Log::default();
        log.set_case(Some(&case));
        scope_sync(&log, || work(&case));
        assert_eq!(file(&case), shown(&log));
    }
}

/// A process that outlives its study ends its record in that study's log,
/// also when the same case is opened again; the next log has none of it.
#[test]
fn a_process_that_outlives_its_study_keeps_its_log() {
    let (dir, first) = case();
    let second = dir.path().join("second");
    std::fs::create_dir(&second).unwrap();
    for next in [&second, &first] {
        let old = Log::default();
        old.set_case(Some(&first));
        work(&old, "working");
        let new = Log::default();
        let mut running = scope_sync(&old, || {
            let running = command(&Command::new("download"));
            old.retire();
            replace(&new);
            remark("in the new study");
            running
        });
        new.set_case(Some(next));
        work(&new, "other work");
        running.out(b"late\n");
        scope_sync(&old, || wrote(&first.join("late file")));
        running.finish("done");
        let saved = match next == &first {
            true => std::fs::read_to_string(first.join(PREVIOUS_LOG_FILE)).unwrap(),
            false => file(&first),
        };
        assert_eq!(saved, shown(&old));
        assert!(saved.contains("[download] Ended: done"), "{saved}");
        assert_eq!(
            texts(&new)[1..],
            ["[app] in the new study", "[app] other work"]
        );
        assert_eq!(file(next), shown(&new));
    }
    // With no file of its own, a closed log makes none.
    let log = Log::default();
    let third = dir.path().join("third");
    std::fs::create_dir(&third).unwrap();
    log.set_case(Some(&third));
    log.retire();
    scope_sync(&log, || wrote(&third.join("late")));
    assert!(!third.join(LOG_FILE).exists());
}

/// A log file emptied or cut short by something else: later lines follow
/// what is left of it, and the export still has every line.
#[test]
fn a_shortened_log_file_is_written_on_and_the_export_is_whole() {
    for left in [0, 10] {
        for after in [true, false] {
            let (dir, case) = case();
            let log = Log::default();
            log.set_case(Some(&case));
            work(&log, "before");
            let opened = std::fs::OpenOptions::new()
                .write(true)
                .open(case.join(LOG_FILE));
            opened.unwrap().set_len(left).unwrap();
            if after {
                work(&log, "after");
                assert!(file(&case).ends_with("[app] after\n"));
            }
            assert!(!file(&case).contains('\0'));
            let out = dir.path().join("out.log");
            log.export(&out).unwrap();
            assert_eq!(std::fs::read_to_string(out).unwrap(), shown(&log));
        }
    }
}

/// Lines lost from the file and no longer in memory are said to be missing.
#[test]
fn an_export_says_which_lines_are_gone() {
    let (dir, case) = case();
    let log = Log::default();
    log.set_case(Some(&case));
    for i in 0..MAX_LINES + 9 {
        work(&log, &format!("line {i}"));
    }
    std::fs::write(case.join(LOG_FILE), "").unwrap();
    let out = dir.path().join("out.log");
    log.export(&out).unwrap();
    let text = std::fs::read_to_string(&out).unwrap();
    assert_eq!(
        text,
        format!("(10 lines are missing here)\n{}", shown(&log))
    );
}

/// A Case folder swapped for a link is never written through.
#[test]
fn a_linked_case_folder_is_refused() {
    let (dir, case) = case();
    let target = dir.path().join("target");
    std::fs::create_dir(&target).unwrap();
    let log = Log::default();
    log.set_case(Some(&case));
    work(&log, "first");
    std::fs::rename(&case, dir.path().join("moved")).unwrap();
    std::os::unix::fs::symlink(&target, &case).unwrap();
    work(&log, "second");
    assert!(log.problem().unwrap().contains("is a link"));
    assert_eq!(std::fs::read_dir(&target).unwrap().count(), 0);
}

/// Lines that couldn't be saved in their case don't go to the next one's
/// file; the export has them in order. What couldn't be saved is bounded.
#[test]
fn unsaved_lines_stay_out_of_the_next_case() {
    let (dir, first) = case();
    let second = dir.path().join("second");
    std::fs::create_dir(&second).unwrap();
    std::fs::create_dir(first.join(LOG_FILE)).unwrap();
    let log = Log::default();
    log.set_case(Some(&first));
    work(&log, "about the first");
    assert!(log.problem().is_some());
    log.set_case(Some(&second));
    work(&log, "about the second");
    assert!(!file(&second).contains("about the first"));
    let out = dir.path().join("out.log");
    log.export(&out).unwrap();
    assert_eq!(std::fs::read_to_string(&out).unwrap(), shown(&log));

    let log = Log::default();
    log.set_case(Some(&first));
    for i in 0..MAX_LINES + 4 {
        work(&log, &format!("line {i}"));
    }
    std::fs::remove_dir(first.join(LOG_FILE)).unwrap();
    work(&log, "saved again");
    assert!(file(&first).starts_with("(5 lines are missing here)\n"));
    assert!(file(&first).ends_with("[app] saved again\n"));
}

/// Two windows on one case: the second says so and leaves the first's file
/// alone, until the first closes it.
#[test]
fn a_log_another_window_writes_is_left_to_it() {
    let (_dir, case) = case();
    let (first, second) = (Log::default(), Log::default());
    first.set_case(Some(&case));
    second.set_case(Some(&case));
    work(&first, "one");
    work(&second, "two");
    assert!(second
        .problem()
        .unwrap()
        .contains("another Fluidcraft window"));
    work(&first, "three");
    assert_eq!(file(&case), shown(&first));
    drop(first);
    work(&second, "four");
    assert_eq!(second.problem(), None);
    assert_eq!(file(&case), shown(&second));
}

/// With many lines waiting for a file that can't be written, tries are
/// spaced out; the end of a process and new work try at once.
#[test]
fn tries_to_write_are_spaced_out_while_many_lines_wait() {
    let (_dir, case) = case();
    let blocked = case.join(LOG_FILE);
    std::fs::create_dir(&blocked).unwrap();
    let log = Log::default();
    log.set_case(Some(&case));
    work(&log, "first");
    let running = scope_sync(&log, || command(Command::new("tool").current_dir(&case)));
    running.say(&"line\n".repeat(RETRY_LINES as usize + 1));
    assert!(log.state().retry.is_some());
    std::fs::remove_dir(&blocked).unwrap();
    log.state().retry = Some(std::time::Instant::now() + std::time::Duration::from_secs(600));
    running.say("waits");
    assert!(!blocked.exists());
    running.finish("done");
    assert_eq!(file(&case), shown(&log));
    assert_eq!(log.problem(), None);
}

/// A write cut short, in a process of its own: the limit on a file's size
/// is the whole process's.
#[test]
#[ignore = "run by a_write_cut_short_leaves_the_file_as_it_was"]
fn a_process_with_a_file_size_limit() {
    if std::env::var_os("FLUIDCRAFT_TEST_FILE_LIMIT").is_none() {
        return;
    }
    let limit = |bytes: libc::rlim_t| {
        // SAFETY: plain calls with a valid, initialized limit; the signal
        // is ignored so that a write over the limit fails instead.
        unsafe {
            libc::signal(libc::SIGXFSZ, libc::SIG_IGN);
            let mut now = std::mem::zeroed::<libc::rlimit>();
            assert_eq!(libc::getrlimit(libc::RLIMIT_FSIZE, &mut now), 0);
            now.rlim_cur = bytes.min(now.rlim_max);
            assert_eq!(libc::setrlimit(libc::RLIMIT_FSIZE, &now), 0);
        }
    };
    let (_dir, case) = case();
    let log = Log::default();
    log.set_case(Some(&case));
    work(&log, "first");
    let before = file(&case);
    limit(before.len() as libc::rlim_t + 10);
    work(&log, "second");
    let (problem, after) = (log.problem(), file(&case));
    limit(libc::RLIM_INFINITY);
    assert!(problem.is_some());
    assert_eq!(after, before, "nothing half written stays");
    work(&log, "third");
    assert_eq!(log.problem(), None);
    assert_eq!(file(&case), shown(&log));
}

/// A write that fails part-way, as on a full disk, leaves nothing half
/// written behind.
#[test]
fn a_write_cut_short_leaves_the_file_as_it_was() {
    let run = Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "run_log::tests::a_process_with_a_file_size_limit",
        ])
        .env("FLUIDCRAFT_TEST_FILE_LIMIT", "1")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&run.stdout);
    assert!(run.status.success(), "{said}");
    assert!(said.contains("1 passed"), "{said}");
}

/// A tool names the case by its real path; the study may be open through a
/// linked folder above it.
#[test]
fn a_case_reached_through_a_link_above_it_is_the_same_case() {
    let (dir, case) = case();
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(dir.path(), &link).unwrap();
    let log = Log::default();
    let open = link.join("case");
    log.set_case(Some(&open));
    let real = case.canonicalize().unwrap();
    scope_sync(&log, || wrote(&real.join("0/U")));
    assert_eq!(file(&case), shown(&log));
}
