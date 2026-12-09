//! Scripts that tests write and then run, standing in for tools.
//!
//! Linux refuses to run a file that any process has open for writing
//! (`ETXTBSY`, "Text file busy"). Tests run side by side in one process: a
//! child another test starts while this one writes its script holds a copy
//! of the open file until it runs its own program, so running the script
//! right away fails now and then (#255). [`write`] has another process
//! write it, so this process never has it open. `tests/test_scripts.rs`
//! checks that tests write their scripts with it.
//!
//! The library includes this file as a test module; the GUI binary and the
//! integration tests include it with `#[path]`.

/// Write `text` to `path` as a program, replacing what is there.
pub fn write(path: &std::path::Path, text: impl AsRef<str>) {
    let written = std::process::Command::new("/bin/sh")
        .args([
            "-c",
            "printf '%s' \"$2\" > \"$1\" && chmod 755 \"$1\"",
            "sh",
        ])
        .arg(path)
        .arg(text.as_ref())
        .status()
        .unwrap();
    assert!(written.success(), "writing {}", path.display());
}
