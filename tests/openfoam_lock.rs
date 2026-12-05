//! The OpenFOAM lock the `*_openfoam` tests take (tests/common): one
//! holder at a time, the next one waits and says so. No OpenFOAM is run.
mod common;
#[path = "../src/test_dirs.rs"]
mod test_dirs;

use common::openfoam_lock::{acquire, default_lock_path, lock_path, lock_path_from};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// A second holder waits, saying so, until the first lets go; then it
/// holds the lock.
#[test]
fn a_second_run_waits_for_the_first() {
    let dir = test_dirs::tempdir().unwrap();
    let path = dir.path().join("openfoam.lock");
    let first = acquire(&path, |m| panic!("the first holder waited: {m}")).unwrap();
    let said = Arc::new(Mutex::new(Vec::<String>::new()));
    let (held, got) = mpsc::channel();
    let waiter = {
        let (path, said) = (path.clone(), said.clone());
        std::thread::spawn(move || {
            let lock = acquire(&path, |m| said.lock().unwrap().push(m.to_owned())).unwrap();
            held.send(Instant::now()).unwrap();
            drop(lock);
        })
    };
    // The second holder is still waiting while the first holds the lock.
    assert!(got.recv_timeout(Duration::from_millis(300)).is_err());
    let released = Instant::now();
    drop(first);
    let at = got.recv_timeout(Duration::from_secs(10)).unwrap();
    waiter.join().unwrap();
    assert!(at >= released, "the lock was held twice at once");
    let said = said.lock().unwrap();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].starts_with("Waiting for another OpenFOAM run"),
        "{said:?}"
    );
    assert!(said[0].contains("openfoam.lock"), "{said:?}");
}

/// A free lock is taken at once, without a message, and can be taken again
/// once released.
#[test]
fn a_free_lock_is_taken_without_waiting() {
    let dir = test_dirs::tempdir().unwrap();
    let path = dir.path().join("openfoam.lock");
    for _ in 0..2 {
        let lock = acquire(&path, |m| panic!("waited on a free lock: {m}")).unwrap();
        drop(lock);
    }
    assert!(path.exists(), "the lock file is kept for the next run");
}

/// A lock file that cannot be opened is an error, not a pass.
#[test]
fn an_unopenable_lock_is_an_error() {
    let dir = test_dirs::tempdir().unwrap();
    let path = dir.path().join("missing-folder").join("openfoam.lock");
    assert!(acquire(&path, |_| {}).is_err());
}

/// `FLUIDCRAFT_OPENFOAM_LOCK` names the file; unset or empty, it is one
/// fixed file for the whole machine: on Unix `/tmp/fluidcraft-openfoam.lock`,
/// not under `TMPDIR` (two shells with different `TMPDIR`s must still share
/// one lock). The variable's value is passed in, so no test here changes the
/// process environment while the others run.
#[test]
fn the_lock_file_comes_from_the_environment() {
    let named = std::path::PathBuf::from("named-openfoam.lock");
    assert_eq!(lock_path_from(Some(named.clone().into())), named);
    #[cfg(unix)]
    let default = std::path::PathBuf::from("/tmp/fluidcraft-openfoam.lock");
    #[cfg(not(unix))]
    let default = std::env::temp_dir().join("fluidcraft-openfoam.lock");
    assert_eq!(default_lock_path(), default);
    assert_eq!(lock_path_from(Some("".into())), default);
    assert_eq!(lock_path_from(None), default);
    assert_eq!(
        lock_path(),
        lock_path_from(std::env::var_os("FLUIDCRAFT_OPENFOAM_LOCK"))
    );
}

/// No test here changes the process environment: `set_var` while other
/// tests run races their reads of it (the temporary folder included).
#[test]
fn no_test_here_changes_the_environment() {
    let text = include_str!("openfoam_lock.rs");
    for call in ["set_var", "remove_var"] {
        let pattern = format!("env::{call}(");
        assert!(!text.contains(&pattern), "{pattern}");
    }
}

/// Every test in a `tests/*_openfoam.rs` file, and every test elsewhere
/// ignored as needing OpenFOAM, takes the lock as its first statement; a
/// new file of OpenFOAM tests is held to the same.
#[test]
fn every_openfoam_test_takes_the_lock_first() {
    fn sources(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    let mut src = Vec::new();
    sources(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut src,
    );
    let mut in_app = 0;
    let mut missing = Vec::new();
    for path in src {
        let text = std::fs::read_to_string(&path).unwrap();
        let tests = openfoam_tests(&text);
        in_app += tests.len();
        let lacking = without_lock(&text);
        missing.extend(tests.into_iter().filter(|t| lacking.contains(t)).map(|t| {
            format!(
                "{}: {t}",
                path.strip_prefix(env!("CARGO_MANIFEST_DIR"))
                    .unwrap_or(&path)
                    .display()
            )
        }));
    }
    assert!(in_app >= 1, "the app's own OpenFOAM test was not found");
    assert!(
        missing.is_empty(),
        "OpenFOAM tests that do not take the lock first: {missing:#?}"
    );
    every_openfoam_test_file_takes_the_lock_first();
}

/// The tests of `source` ignored as needing OpenFOAM.
fn openfoam_tests(source: &str) -> Vec<String> {
    let lines: Vec<&str> = source.lines().collect();
    let mut found = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if line.trim().starts_with("#[ignore") && line.contains("OpenFOAM") {
            if let Some(signature) = lines[i + 1..].iter().find(|l| l.contains("fn ")) {
                found.push(fn_name(signature));
            }
        }
    }
    found
}

fn fn_name(signature: &str) -> String {
    signature
        .split("fn ")
        .nth(1)
        .unwrap_or("")
        .split(['(', '<'])
        .next()
        .unwrap_or("")
        .to_owned()
}

fn every_openfoam_test_file_takes_the_lock_first() {
    let tests = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut files = 0;
    let mut missing = Vec::new();
    for entry in std::fs::read_dir(&tests).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !name.ends_with("_openfoam.rs") {
            continue;
        }
        files += 1;
        missing.extend(
            without_lock(&std::fs::read_to_string(&path).unwrap())
                .into_iter()
                .map(|t| format!("{name}: {t}")),
        );
    }
    assert!(files >= 3, "found {files} OpenFOAM test files");
    assert!(
        missing.is_empty(),
        "OpenFOAM tests that do not take the lock first: {missing:#?}"
    );
}

/// The test functions of `source` whose first statement does not take the
/// OpenFOAM lock.
fn without_lock(source: &str) -> Vec<String> {
    let lines: Vec<&str> = source.lines().collect();
    let mut missing = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if !is_test_attribute(line) {
            continue;
        }
        let Some(signature) = lines[i + 1..].iter().position(|l| l.contains("fn ")) else {
            continue;
        };
        let signature = i + 1 + signature;
        let name = fn_name(lines[signature]);
        let body = lines[signature..]
            .iter()
            .position(|l| l.trim_end().ends_with('{'))
            .map(|b| signature + b + 1);
        let first = body.and_then(|b| {
            lines[b..]
                .iter()
                .find(|l| !l.trim().is_empty() && !l.trim().starts_with("//"))
        });
        let locks = |l: &&str| {
            let l = l.trim();
            l.starts_with("let _lock = ") && l.ends_with("openfoam_lock::openfoam_lock();")
        };
        if !first.is_some_and(locks) {
            missing.push(name);
        }
    }
    missing
}

/// Whether `line` is an attribute that makes a test: `#[test]`,
/// `#[tokio::test]` with or without arguments, any `#[….::test]` (such as
/// `#[test_log::test]`), `#[test_case(…)]` or `#[rstest]`.
fn is_test_attribute(line: &str) -> bool {
    let Some(attribute) = line.trim().strip_prefix("#[") else {
        return false;
    };
    let path = attribute.split(['(', ']']).next().unwrap_or("").trim();
    path == "test" || path.ends_with("::test") || path == "rstest" || path == "test_case"
}

#[test]
fn every_test_attribute_is_seen() {
    let source = "#[tokio::test(flavor = \"multi_thread\")]\nasync fn threaded() {\n}\n#[test_log::test]\nfn logged() {\n}\n#[test_case(1)]\nfn cased(n: u8) {\n}\n#[rstest]\nfn rs() {\n}\n#[ignore]\nfn helper() {\n}\n#[testing]\nfn not_a_test() {\n}\n";
    assert_eq!(without_lock(source), ["threaded", "logged", "cased", "rs"]);
}

#[test]
fn a_test_that_takes_the_lock_late_or_not_at_all_is_found() {
    let source = "#[tokio::test]\n#[ignore = \"requires OpenFOAM\"]\nasync fn late() {\n    let dir = 1;\n    let _lock = common::openfoam_lock::openfoam_lock();\n}\n#[test]\nfn never() {\n}\n#[test]\nfn first() {\n    // The machine lock.\n    let _lock = common::openfoam_lock::openfoam_lock();\n}\n";
    assert_eq!(without_lock(source), ["late", "never"]);
    let app = "    #[test]\n    #[ignore = \"requires OpenFOAM 14\"]\n    fn solves() {\n        let _lock = crate::openfoam_lock::openfoam_lock();\n    }\n    #[test]\n    #[ignore = \"timing\"]\n    fn timing() {\n    }\n";
    assert_eq!(openfoam_tests(app), ["solves"]);
    assert!(without_lock(app).iter().all(|t| t != "solves"));
}
