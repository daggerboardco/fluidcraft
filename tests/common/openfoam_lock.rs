//! The machine's OpenFOAM lock. Two OpenFOAM runs at once on one machine
//! slow each other and can exhaust its memory, so every test that runs
//! OpenFOAM takes this lock first and holds it until it ends.
//!
//! The lock is an exclusive `flock` on the file named by
//! `FLUIDCRAFT_OPENFOAM_LOCK`, by default the one file for the whole machine:
//! `/tmp/fluidcraft-openfoam.lock` on Unix (not under `TMPDIR`, which can
//! differ between shells and sandboxes, so two runs would hold different
//! locks), `fluidcraft-openfoam.lock` in the temporary folder elsewhere. A
//! test waits, saying so, while another holds it. Shell commands share it
//! with `flock "${FLUIDCRAFT_OPENFOAM_LOCK:-/tmp/fluidcraft-openfoam.lock}" <command>`.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};

/// Held for as long as this value lives; dropping it releases the lock.
pub struct OpenFoamLock {
    _file: File,
}

/// The lock file: `FLUIDCRAFT_OPENFOAM_LOCK`, else [`default_lock_path`].
pub fn lock_path() -> PathBuf {
    lock_path_from(std::env::var_os("FLUIDCRAFT_OPENFOAM_LOCK"))
}

/// The lock file for a `FLUIDCRAFT_OPENFOAM_LOCK` of `named`: the file it
/// names, else (unset or empty) [`default_lock_path`].
pub fn lock_path_from(named: Option<std::ffi::OsString>) -> PathBuf {
    named
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_lock_path)
}

/// The machine's lock file when none is named: a fixed path on Unix,
/// whatever `TMPDIR` says.
pub fn default_lock_path() -> PathBuf {
    if cfg!(unix) {
        PathBuf::from("/tmp/fluidcraft-openfoam.lock")
    } else {
        // One file shared by every run on the machine, not a test's own folder.
        #[allow(clippy::disallowed_methods)]
        std::env::temp_dir().join("fluidcraft-openfoam.lock")
    }
}

/// Take the machine's OpenFOAM lock, waiting while another run holds it.
/// Call it first in every test that runs OpenFOAM.
pub fn openfoam_lock() -> OpenFoamLock {
    let path = lock_path();
    acquire(&path, |message| eprintln!("{message}"))
        .unwrap_or_else(|e| panic!("OpenFOAM lock {}: {e}", path.display()))
}

/// Take the lock on `path`, calling `waiting` once with a message when
/// another holder makes this one wait.
pub fn acquire(path: &Path, mut waiting: impl FnMut(&str)) -> std::io::Result<OpenFoamLock> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)?;
    match file.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            waiting(&format!(
                "Waiting for another OpenFOAM run to finish (lock {})",
                path.display()
            ));
            file.lock()?;
        }
        Err(TryLockError::Error(e)) => return Err(e),
    }
    Ok(OpenFoamLock { _file: file })
}
