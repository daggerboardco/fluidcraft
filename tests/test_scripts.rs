//! The scripts tests run (`src/test_scripts.rs`, #255): the helper's
//! scripts run whatever other tests start meanwhile, and every test uses
//! it.
#[path = "../src/test_dirs.rs"]
mod test_dirs;
#[path = "../src/test_scripts.rs"]
mod test_scripts;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

/// Set when dropped, so the threads waiting for it stop on a panic too.
struct Done<'a>(&'a AtomicBool);

impl Drop for Done<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// A script runs right after it is written while other threads start
/// processes all the time, as other tests do.
#[test]
fn a_script_runs_while_other_tests_start_processes() {
    let dir = test_dirs::tempdir().unwrap();
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    Command::new("true").status().unwrap();
                }
            });
        }
        let _done = Done(&done);
        let failed: Vec<String> = (0..300)
            .filter_map(|i| {
                let script = dir.path().join(format!("tool {i}"));
                let text = format!("#!/bin/sh\necho '{i}%s \\n'\n");
                test_scripts::write(&script, &text);
                assert_eq!(std::fs::read_to_string(&script).unwrap(), text);
                let run = Command::new(&script).output();
                run.err().map(|e| format!("{i}: {e}"))
            })
            .collect();
        assert!(failed.is_empty(), "{failed:?}");
    });
}

/// Programs made executable without the helper: the file, how many, and
/// why that is safe.
const OTHERS: &[(&str, usize, &str)] = &[
    ("update.rs", 1, "the app: the AppImage an update installs"),
    ("update_tests.rs", 3, "a folder, and images never run"),
    ("output_bar_tests.rs", 1, "a folder"),
    ("update_check_tests.rs", 2, "folders"),
    (
        "tests.rs",
        1,
        "the mode of a GnuPG keyring folder, which GnuPG itself requires; no file it wrote is run",
    ),
];

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The usual ways `code` writes a program itself: a mode `0o7…` set on a
/// file, and a script's text given to a plain write. Not every way: a
/// script in a variable, or another mode, is for the reviewer to see.
fn own_programs(code: &str) -> usize {
    let code: String = code.split_whitespace().collect();
    let modes = ["from_mode(0o7", "set_mode(0o7"].map(|m| code.matches(m).count());
    let texts = code
        .split("fs::write(")
        .skip(1)
        .filter(|rest| rest.split(';').next().unwrap().contains("\"#!/"))
        .count();
    modes.iter().sum::<usize>() + texts
}

#[test]
fn tests_write_the_scripts_they_run_with_the_helper() {
    let bad = "std::fs::write(\n  &tool,\n  \"#!/bin/sh\\n\",\n).unwrap();";
    assert_eq!(own_programs(bad), 1);
    assert_eq!(own_programs("Permissions::from_mode(0o755)"), 1);
    assert_eq!(
        own_programs("test_scripts::write(&tool, \"#!/bin/sh\");"),
        0
    );

    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    sources(&root.join("src"), &mut files);
    sources(&root.join("tests"), &mut files);
    assert!(files.len() > 100, "{}", files.len());
    for path in files {
        if path.ends_with("tests/test_scripts.rs") {
            continue;
        }
        let found = own_programs(&std::fs::read_to_string(&path).unwrap());
        let name = path.file_name().unwrap().to_string_lossy();
        let known = OTHERS.iter().find(|(file, ..)| *file == name);
        assert_eq!(
            found,
            known.map_or(0, |(_, count, _)| *count),
            "{}: write a script a test runs with test_scripts::write; list a file here that needs neither",
            path.display()
        );
    }
}
