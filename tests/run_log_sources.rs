//! Every process the app starts is in the Log (#251): no code starts one
//! past `run_log`, and a thread either records into the log of the thread
//! that started it or is listed here as starting no process.
use std::path::{Path, PathBuf};

/// The threads of the app that are started without `run_log::inherit`: the
/// file, how many, and why they need none.
const OTHER_THREADS: &[(&str, usize, &str)] = &[
    ("animation.rs", 1, "reads saved fields"),
    ("custom_quantity.rs", 1, "reads saved fields"),
    (
        "documents.rs",
        1,
        "reads the document being opened, with a new log",
    ),
    ("fields.rs", 3, "read saved fields"),
    ("file_chooser.rs", 1, "the platform's chooser"),
    ("geometry_dialogs.rs", 1, "reads a model's size"),
    ("home.rs", 2, "read and compare surfaces"),
    ("menu_bar.rs", 1, "ends the record of a recorded command"),
    ("output_bar.rs", 1, "the platform's chooser"),
    ("spnav.rs", 1, "reads the 3D mouse"),
    ("video_export.rs", 1, "encodes a video"),
];

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            sources(&path, out);
        } else if name.ends_with(".rs")
            && !name.contains("tests")
            && ![
                "run_log.rs",
                "screenshot_scenes.rs",
                "test_mesh.rs",
                "test_scripts.rs",
            ]
            .contains(&name.as_str())
        {
            out.push(path);
        }
    }
}

/// The app's own code in `text`: without its test modules and comments,
/// and without spaces, so a chain of calls reads the same however it is
/// laid out.
fn app_code(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut code = String::new();
    let mut at = 0;
    while at < lines.len() {
        if lines[at].starts_with("#[cfg(") && lines[at].contains("test") {
            let module = (at..lines.len()).find(|i| !lines[*i].starts_with("#["));
            if let Some(start) =
                module.filter(|i| lines[*i].contains("mod ") && lines[*i].ends_with('{'))
            {
                let end = (start..lines.len()).find(|i| lines[*i] == "}");
                at = end.expect("the module ends") + 1;
                continue;
            }
        }
        if !lines[at].trim_start().starts_with("//") {
            code.extend(lines[at].split_whitespace());
        }
        at += 1;
    }
    code
}

/// The scan sees what it is there to find, and skips tests.
#[test]
fn the_scan_finds_a_process_past_the_log() {
    let bad = "fn f() {\n    Command::new(\"x\")\n        .spawn()\n}\n";
    let tests = "#[cfg(test)]\n#[allow(x)]\nmod tests {\n    .output()\n}\n";
    let code = app_code(&format!(
        "#[cfg(test)]\nmod other;\n{tests}// .status()\n{bad}"
    ));
    assert!(code.contains("Command::new(\"x\").spawn()"), "{code}");
    assert!(!code.contains(".output()") && !code.contains(".status()"));
}

#[test]
fn every_process_is_started_through_the_log() {
    let mut files = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    assert!(files.len() > 50);
    let mut past = Vec::new();
    for path in files {
        let code = app_code(&std::fs::read_to_string(&path).unwrap());
        for call in [".spawn()", ".output()", ".status()"] {
            if code.contains("Command::new(") && code.contains(call) {
                past.push(format!("{}: {call}", path.display()));
            }
        }
    }
    assert!(
        past.is_empty(),
        "start these with run_log::spawn or run_log::output: {past:#?}"
    );
}

#[test]
fn every_thread_records_into_the_log_or_starts_no_process() {
    let gui = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/bin");
    let mut files = Vec::new();
    sources(&gui, &mut files);
    for path in files {
        let code = app_code(&std::fs::read_to_string(&path).unwrap());
        let threads =
            code.matches("thread::spawn(").count() + code.matches("thread::Builder::new()").count();
        let recorded = code.matches("spawn(fluidcraft::run_log::inherit(").count();
        let name = path.file_name().unwrap().to_string_lossy();
        let known = OTHER_THREADS.iter().find(|(file, ..)| *file == name);
        assert_eq!(
            threads - recorded,
            known.map_or(0, |(_, count, _)| *count),
            "{}: wrap a thread that may start a process in run_log::inherit; list one that does not here",
            path.display()
        );
    }
}
