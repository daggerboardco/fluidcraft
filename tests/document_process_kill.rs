//! Real SIGKILL regression, with no storage mocks or production fault hooks.
#![cfg(target_os = "linux")]
#[path = "../src/test_dirs.rs"]
mod test_dirs;
use fluidcraft::document::{AssetKind, Document, Limits};
use std::{
    fs,
    io::{Read, Write},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
struct Noise {
    remaining: usize,
    state: u64,
}
impl Read for Noise {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let n = out.len().min(self.remaining);
        for b in &mut out[..n] {
            self.state ^= self.state << 13;
            self.state ^= self.state >> 7;
            self.state ^= self.state << 17;
            *b = self.state as u8;
        }
        self.remaining -= n;
        Ok(n)
    }
}
#[test]
#[ignore = "subprocess entry point; invoked by atomic_save_survives_sigkill"]
fn killed_writer() {
    let root = std::path::PathBuf::from(std::env::var_os("DOCUMENT_KILL_ROOT").unwrap());
    let mut doc = Document::new("complete new", Limits::default()).unwrap();
    doc.add_reader(
        "result/1/U",
        AssetKind::Output,
        Noise {
            remaining: 64 << 20,
            state: 42,
        },
    )
    .unwrap();
    fs::write(root.join("ready"), b"ready").unwrap();
    while !root.join("go").exists() {
        std::thread::sleep(Duration::from_millis(1));
    }
    doc.save(&root.join("artifact.flc")).unwrap();
    fs::write(root.join("published"), b"published").unwrap();
    loop {
        std::thread::sleep(Duration::from_secs(1));
    }
}
fn wait_until(mut check: impl FnMut() -> bool, child: &mut std::process::Child) {
    let start = Instant::now();
    while !check() {
        assert!(
            child.try_wait().unwrap().is_none(),
            "writer exited prematurely"
        );
        if start.elapsed() > Duration::from_secs(120) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("writer phase timeout");
        }
        std::thread::sleep(Duration::from_micros(100));
    }
}
#[test]
fn atomic_save_survives_sigkill() {
    for phase in ["before", "copy", "published"] {
        let root = test_dirs::tempdir().unwrap();
        let staging = root.path().join("staging");
        fs::create_dir(&staging).unwrap();
        let path = root.path().join("artifact.flc");
        let mut original = Document::new("original", Limits::default()).unwrap();
        original
            .add_reader("setup/original", AssetKind::Setup, &b"original bytes"[..])
            .unwrap();
        original.save(&path).unwrap();
        drop(original);
        let original_bytes = fs::read(&path).unwrap();
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "killed_writer", "--nocapture"])
            .env("DOCUMENT_KILL_ROOT", root.path())
            .env("TMPDIR", &staging)
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        wait_until(|| root.path().join("ready").exists(), &mut child);
        if phase != "before" {
            fs::write(root.path().join("go"), b"go").unwrap();
            if phase == "copy" {
                wait_until(
                    || {
                        fs::read_dir(root.path()).unwrap().any(|e| {
                            let e = e.unwrap();
                            e.file_name().to_string_lossy().starts_with(".tmp")
                                && e.metadata().map(|m| m.len() > 0).unwrap_or(false)
                        })
                    },
                    &mut child,
                );
            } else {
                wait_until(|| root.path().join("published").exists(), &mut child);
            }
        }
        child.kill().unwrap();
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(child.wait().unwrap().signal(), Some(libc::SIGKILL));
        let reopened = Document::open(&path, Limits::default()).unwrap();
        if reopened.manifest().title == "original" {
            assert_ne!(phase, "published");
            assert_eq!(fs::read(&path).unwrap(), original_bytes);
            let mut bytes = Vec::new();
            reopened.read_asset("setup/original", &mut bytes).unwrap();
            assert_eq!(bytes, b"original bytes");
            assert_eq!(reopened.manifest().assets.len(), 1);
        } else {
            assert_ne!(phase, "before");
            assert_eq!(reopened.manifest().title, "complete new");
            assert_eq!(reopened.manifest().assets.len(), 1);
            struct Verify(Noise);
            impl Write for Verify {
                fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                    let mut expected = vec![0; bytes.len()];
                    assert_eq!(self.0.read(&mut expected)?, bytes.len());
                    assert_eq!(bytes, expected);
                    Ok(bytes.len())
                }
                fn flush(&mut self) -> std::io::Result<()> {
                    Ok(())
                }
            }
            let mut verifier = Verify(Noise {
                remaining: 64 << 20,
                state: 42,
            });
            reopened.read_asset("result/1/U", &mut verifier).unwrap();
            assert_eq!(verifier.0.remaining, 0);
        }
        println!(
            "phase={phase} signal=SIGKILL valid_generation={}",
            reopened.manifest().title
        );
    }
}
#[test]
#[ignore = "subprocess entry point; invoked by killed_capture_leaves_no_stale_lock"]
fn killed_capture() {
    let root = std::path::PathBuf::from(std::env::var_os("DOCUMENT_KILL_ROOT").unwrap());
    let mut doc = Document::new("capture", Limits::default()).unwrap();
    fs::write(root.join("ready"), b"ready").unwrap();
    loop {
        // Capture again and again until killed, as recovery snapshots do.
        fluidcraft::document_case::capture_for_recovery(&mut doc, &root.join("case")).unwrap();
        doc.set_setup(serde_json::json!({ "again": true }));
        fs::remove_file(root.join("case/1/U")).unwrap();
        fs::write(root.join("case/1/U"), vec![3_u8; 64 << 20]).unwrap();
    }
}
/// A process killed while a recovery capture holds the case lock leaves the
/// lock behind; the next acquire (or the app on start) sees that its owner
/// is gone and clears it. No lock is cleared while its owner runs.
#[test]
fn killed_capture_leaves_no_stale_lock() {
    let root = test_dirs::tempdir().unwrap();
    let case = root.path().join("case");
    fs::create_dir_all(case.join("1")).unwrap();
    std::io::copy(
        &mut Noise {
            remaining: 64 << 20,
            state: 7,
        },
        &mut fs::File::create(case.join("1/U")).unwrap(),
    )
    .unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "killed_capture", "--nocapture"])
        .env("DOCUMENT_KILL_ROOT", root.path())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let lock = case.join(fluidcraft::reports::LOCK_FILE);
    wait_until(|| lock.exists(), &mut child);
    // Held by a live owner: never cleared (it may have just been released).
    let found = fluidcraft::reports::clear_stale_lock(&case).unwrap();
    assert_ne!(found, fluidcraft::reports::StaleLock::Cleared);
    assert_ne!(found, fluidcraft::reports::StaleLock::Unknown);
    wait_until(|| lock.exists(), &mut child);
    child.kill().unwrap();
    child.wait().unwrap();
    if !lock.exists() {
        // Killed between captures; the lock was released. Nothing to clear.
        println!("killed between captures");
        return;
    }
    let lock = fluidcraft::reports::RunLock::acquire(&case).expect("stale lock cleared");
    drop(lock);
    assert!(!case.join(fluidcraft::reports::LOCK_FILE).exists());
    println!("killed mid-capture; stale lock cleared");
}
