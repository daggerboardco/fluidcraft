//! Persist execution outcomes separately from read-only inspection.
use crate::of::{self, RunResult};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

const REPORT: &str = "fluidcraft-run.json";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedRun {
    version: u32,
    state: String,
    ranks: usize,
    result: Option<RunResult>,
}

/// The OpenFOAM the case's last solve ran with ([`ran_with`]).
pub const OPENFOAM_RECORD: &str = "fluidcraft-openfoam.json";

/// Largest [`OPENFOAM_RECORD`] read, in bytes.
const OPENFOAM_RECORD_LIMIT: u64 = 64 * 1024;

#[derive(Serialize, Deserialize)]
struct SavedOpenFoam {
    format: u32,
    #[serde(flatten)]
    ran_with: of::install::RanWith,
}

/// The OpenFOAM distribution and version the case's last solve ran with, as
/// recorded when it started. `None` for a case never solved by a Fluidcraft
/// that records it, or when the record is not a readable regular file.
pub fn ran_with(case: &Path) -> Option<of::install::RanWith> {
    use std::io::Read;
    let path = case.join(OPENFOAM_RECORD);
    let meta = std::fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > OPENFOAM_RECORD_LIMIT {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(&path)
        .ok()?
        .take(OPENFOAM_RECORD_LIMIT)
        .read_to_end(&mut bytes)
        .ok()?;
    let saved: SavedOpenFoam = serde_json::from_slice(&bytes).ok()?;
    (saved.format == 1).then_some(saved.ran_with)
}

/// Record which OpenFOAM a solve runs with, or remove an older record when
/// it can't be told, so the case never names an OpenFOAM it didn't run with.
fn record_ran_with(case: &Path, ran_with: Option<&of::install::RanWith>) -> Result<()> {
    use std::io::Write;
    let path = case.join(OPENFOAM_RECORD);
    let Some(ran_with) = ran_with else {
        return match std::fs::remove_file(&path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                Err(error).context("cannot remove the case's older OpenFOAM record")
            }
            _ => Ok(()),
        };
    };
    let bytes = serde_json::to_vec_pretty(&SavedOpenFoam {
        format: 1,
        ran_with: ran_with.clone(),
    })?;
    clear_stale_temporary_records(case);
    let temp = case.join(format!(".fluidcraft-openfoam.{}.tmp", std::process::id()));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .context("cannot create the temporary OpenFOAM record")?;
    let result = (|| -> Result<()> {
        file.write_all(&bytes)?;
        file.sync_all()?;
        // Renaming replaces a link at the destination; it never follows it.
        std::fs::rename(&temp, &path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result.context("cannot record which OpenFOAM the case runs with")
}

/// Removes temporary OpenFOAM records left by a writer that is no longer
/// running (`.fluidcraft-openfoam.<process id>.tmp`), and the unnamed one
/// older versions wrote. Only plain files: a link is never followed or
/// removed. A running writer's file is kept.
fn clear_stale_temporary_records(case: &Path) {
    let Ok(entries) = std::fs::read_dir(case) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(middle) = name
            .strip_prefix(".fluidcraft-openfoam")
            .and_then(|rest| rest.strip_suffix(".tmp"))
        else {
            continue;
        };
        let stale = match middle {
            "" => true,
            _ => middle
                .strip_prefix('.')
                .and_then(|pid| pid.parse::<u32>().ok())
                .is_some_and(|pid| !process_running(pid)),
        };
        if stale && entry.file_type().is_ok_and(|t| t.is_file()) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Whether process `pid` exists (when that can't be told: yes).
fn process_running(pid: u32) -> bool {
    #[cfg(unix)]
    {
        let Ok(pid) = libc::pid_t::try_from(pid) else {
            return true;
        };
        // SAFETY: signal 0 only checks that the process exists.
        let result = unsafe { libc::kill(pid, 0) };
        result == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        true
    }
}

/// [`of::ran_with`] for a solve about to start: cancellation and uncertain
/// cleanup stop the solve; any other failure leaves the OpenFOAM unknown.
async fn record_current_openfoam(case: &Path) -> Result<()> {
    let found = match of::ran_with().await {
        Ok(found) => Some(found),
        Err(error)
            if error
                .downcast_ref::<crate::cancellation::Cancelled>()
                .is_some()
                || error
                    .downcast_ref::<crate::cancellation::CleanupIncomplete>()
                    .is_some() =>
        {
            return Err(error)
        }
        Err(_) => None,
    };
    record_ran_with(case, found.as_ref())
}

pub fn validate_threshold(value: f64) -> Result<()> {
    anyhow::ensure!(
        value.is_finite() && value >= 0.0,
        "threshold must be finite and nonnegative"
    );
    Ok(())
}

fn validate_result(run: &RunResult) -> Result<()> {
    anyhow::ensure!(
        !run.residuals.is_empty(),
        "no parsed residuals in saved output"
    );
    for r in &run.residuals {
        anyhow::ensure!(!r.field.is_empty(), "empty residual field");
        for value in [r.initial_residual, r.final_residual] {
            anyhow::ensure!(
                value.is_some_and(|v| v.is_finite() && v >= 0.0),
                "missing, negative or nonfinite residual"
            );
        }
    }
    Ok(())
}

/// The case lock's file name, in the case directory.
pub const LOCK_FILE: &str = ".fluidcraft-run.lock";

/// Why a case is locked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LockPurpose {
    /// A tool or Fluidcraft changes the case.
    Mutation,
    /// A document capture reads the case; read-only inspection may go on.
    Capture,
}

/// Who holds a case lock: the process, identified across PID reuse by its
/// start time and the boot it started in; the machine and PID namespace it
/// ran in, so a lock taken elsewhere is never judged by this machine's
/// processes; a nonce that makes every lock record unique; and why.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LockOwner {
    version: u32,
    pid: u32,
    start: Option<u64>,
    boot: Option<String>,
    purpose: LockPurpose,
    #[serde(default)]
    host: Option<String>,
    #[serde(default)]
    machine: Option<String>,
    #[serde(default)]
    pidns: Option<u64>,
    #[serde(default)]
    nonce: Option<u64>,
}

/// Whether a lock's owner still runs, as far as this process can tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Liveness {
    Alive,
    Dead,
    /// Another machine or PID namespace, an older record, or a process
    /// table this process cannot fully see: never cleared automatically.
    Unknown,
}

impl LockOwner {
    fn current(purpose: LockPurpose) -> Self {
        let pid = std::process::id();
        Self {
            version: 2,
            pid,
            start: process_start(pid).ok().flatten(),
            boot: boot_id(),
            purpose,
            host: hostname(),
            machine: machine_id(),
            pidns: pid_namespace(),
            nonce: Some(nonce()),
        }
    }

    fn liveness(&self) -> Liveness {
        let (Some(start), Some(boot), Some(host), Some(machine), Some(pidns)) = (
            self.start,
            &self.boot,
            &self.host,
            &self.machine,
            self.pidns,
        ) else {
            return Liveness::Unknown;
        };
        // A case on a shared folder may be locked by another machine.
        if machine_id().as_ref() != Some(machine) || hostname().as_ref() != Some(host) {
            return Liveness::Unknown;
        }
        match boot_id() {
            None => return Liveness::Unknown,
            Some(now) if &now != boot => return Liveness::Dead, // Restarted since.
            Some(_) => {}
        }
        // Another container on this machine sees other processes.
        if pid_namespace() != Some(pidns) {
            return Liveness::Unknown;
        }
        match process_start(self.pid) {
            Ok(Some(now)) if now == start => Liveness::Alive,
            Ok(Some(_)) => Liveness::Dead, // The PID was reused.
            Ok(None) if all_processes_visible() => Liveness::Dead,
            Ok(None) | Err(_) => Liveness::Unknown,
        }
    }
}

/// This process's lock owner record, for a lock file other than the case
/// lock (My Materials, `crate::my_materials`): unique per call (its nonce).
pub(crate) fn owner_record() -> Result<Vec<u8>> {
    Ok(serde_json::to_vec(&LockOwner::current(
        LockPurpose::Mutation,
    ))?)
}

/// Whether the process that wrote an owner record ([`owner_record`]) has
/// exited: `Some(true)` when it has, `Some(false)` while it runs, `None`
/// when that cannot be told (another machine or PID namespace, a record
/// that cannot be read).
pub(crate) fn owner_exited(record: &[u8]) -> Option<bool> {
    match serde_json::from_slice::<LockOwner>(record).ok()?.liveness() {
        Liveness::Alive => Some(false),
        Liveness::Dead => Some(true),
        Liveness::Unknown => None,
    }
}

#[cfg(test)]
#[derive(Clone, Default)]
struct TestProbe {
    fs_type: Option<u64>,
    proc_denied: bool,
    pids_hidden: bool,
}
#[cfg(test)]
thread_local! {
    static TEST_PROBE: std::cell::RefCell<TestProbe> = Default::default();
}
#[cfg(test)]
thread_local! {
    /// Tests run this as soon as the `.clearing` record exists.
    static CLEARING_APPEARED: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
}
#[cfg(test)]
fn clearing_appeared() {
    if let Some(hook) = CLEARING_APPEARED.with(|h| h.borrow_mut().take()) {
        hook();
    }
}
#[cfg(test)]
fn probe() -> TestProbe {
    TEST_PROBE.with(|p| p.borrow().clone())
}

/// The start time of a process in clock ticks since boot (Linux): `None`
/// when no such process is visible, an error when /proc cannot be read.
fn process_start(pid: u32) -> std::io::Result<Option<u64>> {
    #[cfg(test)]
    if probe().proc_denied {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    let stat = match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => stat,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    // Fields after the command name, which may hold spaces and parentheses;
    // the start time is field 22, the 20th after it.
    stat.rsplit_once(')')
        .and_then(|(_, rest)| rest.split_whitespace().nth(19)?.parse().ok())
        .map(Some)
        .ok_or_else(|| std::io::ErrorKind::InvalidData.into())
}

/// Whether /proc shows every process, so a missing PID has exited: a /proc
/// mounted with `hidepid` hides other users' processes, including init.
fn all_processes_visible() -> bool {
    #[cfg(test)]
    if probe().pids_hidden {
        return false;
    }
    std::path::Path::new("/proc/1/stat").exists() && std::path::Path::new("/proc/self").exists()
}

fn read_trimmed(path: &str) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn boot_id() -> Option<String> {
    read_trimmed("/proc/sys/kernel/random/boot_id")
}

fn hostname() -> Option<String> {
    read_trimmed("/proc/sys/kernel/hostname")
}

fn machine_id() -> Option<String> {
    read_trimmed("/etc/machine-id").or_else(|| read_trimmed("/var/lib/dbus/machine-id"))
}

/// The inode of this process's PID namespace.
fn pid_namespace() -> Option<u64> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata("/proc/self/ns/pid").ok().map(|m| m.ino())
    }
    #[cfg(not(unix))]
    None
}

fn nonce() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u32(std::process::id());
    hasher.write_u64(NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    if let Ok(now) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        hasher.write_u128(now.as_nanos());
    }
    hasher.finish()
}

/// Local file systems (statfs magic): a lock on one of them can only be
/// held by a process on this machine. A lock on any other type (NFS, SMB/CIFS,
/// FUSE, Ceph, AFS, 9P, a cluster file system, or one this version does not
/// know) may belong to another machine and is never cleared automatically.
const LOCAL_FS_MAGIC: [u64; 14] = [
    0xEF53,      // ext2, ext3, ext4
    0x5846_5342, // XFS
    0x9123_683E, // Btrfs
    0x0102_1994, // tmpfs
    0x2FC1_2FC1, // ZFS
    0xF2F5_2010, // F2FS
    0x794C_7630, // overlayfs
    0x8584_58F6, // ramfs
    0x4D44,      // vfat (msdos)
    0x2011_BAB0, // exFAT
    0x5346_544E, // NTFS (ntfs3)
    0xCA45_1A4E, // bcachefs
    0x3153_464A, // JFS
    0x5265_4973, // ReiserFS
];

/// The file system type of `path` (statfs magic), if it can be read.
fn fs_type(path: &Path) -> Option<u64> {
    #[cfg(test)]
    if let Some(magic) = probe().fs_type {
        return Some(magic);
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::ffi::OsStrExt;
        let path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
        let mut stat = std::mem::MaybeUninit::<libc::statfs>::uninit();
        // SAFETY: `path` is NUL-terminated and `stat` is written by statfs on success.
        if unsafe { libc::statfs(path.as_ptr(), stat.as_mut_ptr()) } != 0 {
            return None;
        }
        // SAFETY: statfs returned 0, so it filled `stat`.
        #[allow(clippy::unnecessary_cast)]
        Some(unsafe { stat.assume_init() }.f_type as u64 & 0xFFFF_FFFF)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = path;
        None
    }
}

/// Whether a lock in `case` may be judged by this machine's processes: it
/// lies on a known local file system ([`LOCAL_FS_MAGIC`]).
fn local_fs(case: &Path) -> bool {
    fs_type(case).is_some_and(|magic| LOCAL_FS_MAGIC.contains(&magic))
}

/// Whether any process has its working directory in `case` (Linux): an
/// OpenFOAM tool left running by a process that died. `None` when /proc
/// cannot be read.
fn case_in_use(case: &Path) -> Option<bool> {
    #[cfg(test)]
    if probe().proc_denied {
        return None;
    }
    let Ok(case) = case.canonicalize() else {
        return Some(false);
    };
    let entries = std::fs::read_dir("/proc").ok()?;
    Some(entries.filter_map(Result::ok).any(|entry| {
        entry
            .file_name()
            .to_str()
            .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
            && std::fs::read_link(entry.path().join("cwd")).is_ok_and(|cwd| cwd.starts_with(&case))
    }))
}

/// Create the lock with its owner record in one step: the record is written
/// to a private file first and then linked to the lock's name, which fails if
/// the lock exists. Nobody sees a lock without its owner.
fn create_lock(case: &Path, lock: &Path, purpose: LockPurpose) -> std::io::Result<()> {
    use std::io::Write;
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let owner = serde_json::to_vec(&LockOwner::current(purpose))?;
    let staged = case.join(format!(
        "{LOCK_FILE}.{}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&staged)?;
    let written = file.write_all(&owner);
    drop(file);
    let linked = written.and_then(|()| std::fs::hard_link(&staged, lock));
    let _ = std::fs::remove_file(&staged);
    match linked {
        Err(e)
            if e.kind() != std::io::ErrorKind::AlreadyExists
                && e.kind() != std::io::ErrorKind::NotFound =>
        {
            // A file system without hard links: create, then write.
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(lock)?;
            file.write_all(&owner)
        }
        linked => linked,
    }
}

/// Remove owner records left beside the lock by processes that exited
/// before linking them.
fn clear_stale_staging(case: &Path) {
    let Ok(entries) = std::fs::read_dir(case) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if name.starts_with(&format!("{LOCK_FILE}.")) && name.ends_with(".tmp") {
            let owner = std::fs::read(entry.path())
                .ok()
                .and_then(|text| serde_json::from_slice::<LockOwner>(&text).ok());
            if owner.is_some_and(|owner| owner.liveness() == Liveness::Dead) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

/// What [`clear_stale_lock`] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StaleLock {
    /// The case has no lock.
    Absent,
    /// A running process (or a tool working in the case) holds it, or
    /// another process is clearing it right now.
    Held,
    /// Whether its owner runs cannot be told: no owner record (an older
    /// lock), another machine or PID namespace, a network file system, or
    /// a process table this process cannot see. It is kept.
    Unknown,
    /// Its owner had exited; the lock was removed.
    Cleared,
}

/// Remove the case lock if the process that took it has exited and no
/// process works in the case, as after a crash or a kill during a write.
/// Only a lock on a local file system, written on this machine in this PID
/// namespace, is ever removed.
pub fn clear_stale_lock(case: &Path) -> Result<StaleLock> {
    clear_stale_lock_then(case, || {})
}

/// [`clear_stale_lock`], running `judged` after the lock was judged stale
/// and before it is removed (tests interleave other processes there).
fn clear_stale_lock_then(case: &Path, judged: impl FnOnce()) -> Result<StaleLock> {
    let local = local_fs(case);
    if local {
        clear_stale_staging(case);
    }
    let path = case.join(LOCK_FILE);
    let text = match std::fs::read(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(StaleLock::Absent),
        Err(e) => return Err(e).context("reading the case lock"),
    };
    let Ok(owner) = serde_json::from_slice::<LockOwner>(&text) else {
        return Ok(StaleLock::Unknown);
    };
    if !local {
        return Ok(StaleLock::Unknown);
    }
    match owner.liveness() {
        Liveness::Alive => return Ok(StaleLock::Held),
        Liveness::Unknown => return Ok(StaleLock::Unknown),
        Liveness::Dead => {}
    }
    match case_in_use(case) {
        None => return Ok(StaleLock::Unknown),
        Some(true) => return Ok(StaleLock::Held),
        Some(false) => {}
    }
    judged();
    // Only one process clears at a time: the lock of the lock. A lock can
    // be replaced only after it is removed, and only a clearer removes a
    // dead owner's lock, so the lock read again under it is the one there.
    let clearing = case.join(format!("{LOCK_FILE}.clearing"));
    // Written aside, then linked to its name (which fails if it exists), so
    // nobody sees it without its owner.
    let staged = case.join(format!(
        "{LOCK_FILE}.clearing.{}-{}.tmp",
        std::process::id(),
        nonce()
    ));
    std::fs::write(
        &staged,
        serde_json::to_vec(&LockOwner::current(LockPurpose::Mutation))?,
    )
    .context("clearing a stale case lock")?;
    let linked = match std::fs::hard_link(&staged, &clearing) {
        // A file system without hard links (vfat, exFAT): create, then write.
        Err(e)
            if e.kind() != std::io::ErrorKind::AlreadyExists
                && e.kind() != std::io::ErrorKind::NotFound =>
        {
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&clearing)
                .and_then(|mut file| {
                    use std::io::Write;
                    file.write_all(&std::fs::read(&staged)?)
                })
        }
        linked => linked,
    };
    let _ = std::fs::remove_file(&staged);
    match linked {
        Ok(()) => {
            #[cfg(test)]
            clearing_appeared();
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            // Another process is clearing it, or one died doing so.
            let left = std::fs::read(&clearing)
                .ok()
                .and_then(|text| serde_json::from_slice::<LockOwner>(&text).ok());
            // An empty or unreadable record names no owner: Unknown.
            return Ok(match left.map(|owner| owner.liveness()) {
                Some(Liveness::Alive) => StaleLock::Held,
                _ => StaleLock::Unknown,
            });
        }
        Err(e) => return Err(e).context("clearing a stale case lock"),
    }
    let cleared = match std::fs::read(&path) {
        // The nonce makes each record unique: the same bytes are the same lock.
        Ok(now) if now == text => std::fs::remove_file(&path)
            .map(|()| StaleLock::Cleared)
            .context("clearing a stale case lock"),
        Ok(_) => Ok(StaleLock::Held),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(StaleLock::Absent),
        Err(e) => Err(e).context("clearing a stale case lock"),
    };
    let _ = std::fs::remove_file(&clearing);
    cleared
}

/// Whether a live thread of this process holds the case's `.clearing` file.
fn clearing_by_this_process(case: &Path) -> bool {
    std::fs::read(case.join(format!("{LOCK_FILE}.clearing")))
        .ok()
        .and_then(|text| serde_json::from_slice::<LockOwner>(&text).ok())
        .is_some_and(|owner| owner.pid == std::process::id() && owner.liveness() == Liveness::Alive)
}

/// Whether a lock on `case` forbids reading it: any lock except a capture's.
pub fn locked_for_reading(case: &Path) -> bool {
    match std::fs::read(case.join(LOCK_FILE)) {
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
        Ok(text) => !serde_json::from_slice::<LockOwner>(&text)
            .is_ok_and(|owner| owner.purpose == LockPurpose::Capture),
    }
}

/// The exclusive case lock, held while Fluidcraft changes or captures a
/// case. It records its owner, so a lock left by a process that exited
/// (killed during a write) is recognised and cleared ([`clear_stale_lock`]).
pub struct RunLock(std::path::PathBuf, bool);
impl RunLock {
    /// Lock `case` to change it.
    pub fn acquire(case: &Path) -> Result<Self> {
        Self::acquire_as(case, LockPurpose::Mutation)
    }
    /// Lock `case` to capture it into a document: read-only inspection may
    /// go on meanwhile.
    pub fn acquire_for_capture(case: &Path) -> Result<Self> {
        Self::acquire_as(case, LockPurpose::Capture)
    }
    fn acquire_as(case: &Path, purpose: LockPurpose) -> Result<Self> {
        let lock_path = case.join(LOCK_FILE);
        let create = || create_lock(case, &lock_path, purpose);
        // Another thread of this process may be clearing a stale lock right
        // now (opening the case checks it): wait for it briefly.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
        let created = loop {
            match create() {
                Err(e)
                    if e.kind() == std::io::ErrorKind::AlreadyExists
                        && std::time::Instant::now() < deadline =>
                {
                    match clear_stale_lock(case) {
                        Ok(StaleLock::Cleared | StaleLock::Absent) => {}
                        _ if clearing_by_this_process(case) => {
                            std::thread::sleep(std::time::Duration::from_millis(5))
                        }
                        _ => break Err(e),
                    }
                }
                created => break created,
            }
        };
        created.context(
            "case is locked or unavailable; inspect interrupted work before removing its lock",
        )?;
        Ok(Self(lock_path, true))
    }
    pub fn retain_on_uncertain_cleanup<T>(&mut self, result: &Result<T>) {
        if result.as_ref().err().is_some_and(|e| {
            e.downcast_ref::<crate::cancellation::CleanupIncomplete>()
                .is_some()
        }) {
            self.1 = false;
        }
    }
}
impl Drop for RunLock {
    fn drop(&mut self) {
        if self.1 {
            let _ = std::fs::remove_file(&self.0);
        }
    }
}

fn save(case: &Path, value: &SavedRun) -> Result<()> {
    use std::io::Write;
    let bytes = serde_json::to_vec_pretty(value)?;
    let temp = case.join(".fluidcraft-run.tmp");
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .context("cannot create temporary report; inspect stale temporary file")?;
    let result = (|| -> Result<()> {
        file.write_all(&bytes)?;
        file.sync_all()?;
        std::fs::rename(&temp, case.join(REPORT))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(temp);
    }
    result.context("cannot publish run report")
}

pub async fn execute(case: &Path, solver: &str, ranks: usize) -> Result<RunResult> {
    crate::cancellation::check()?;
    anyhow::ensure!(ranks > 0, "rank count must be positive");
    let mut lock = RunLock::acquire(case).context(
        "case is locked or unavailable; inspect any interrupted run before removing its lock",
    )?;
    // A completed report must survive a rejected/no-op continuation. Keep this
    // read under the case lock and before invalidation or any solver mutation.
    if std::fs::read(case.join(REPORT))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<SavedRun>(&bytes).ok())
        .is_some_and(|saved| saved.version == 1 && saved.state == "completed")
        && case.join("system/controlDict").is_file()
    {
        let preflight = of::ensure_time_remaining(case).await;
        lock.retain_on_uncertain_cleanup(&preflight);
        preflight?;
    }
    // Invalidate the previous success before attempting any external tool.
    save(
        case,
        &SavedRun {
            version: 1,
            state: "running".into(),
            ranks,
            result: None,
        },
    )?;
    // Which OpenFOAM this solve runs with, recorded in the case (#71).
    let result = match record_current_openfoam(case).await {
        Err(error) => Err(error),
        Ok(()) if ranks == 1 => of::run_solver(case, solver).await,
        Ok(()) => of::solve_parallel(case, solver, ranks).await,
    };
    let result = result.and_then(|run| {
        crate::cancellation::check()?;
        validate_result(&run)?;
        Ok(run)
    });
    lock.1 = !result.as_ref().err().is_some_and(|e| {
        e.downcast_ref::<crate::cancellation::CleanupIncomplete>()
            .is_some()
    });
    match result {
        Ok(run) => {
            let saved = SavedRun {
                version: 1,
                state: "completed".into(),
                ranks,
                result: Some(run),
            };
            save(case, &saved)?;
            Ok(saved.result.unwrap())
        }
        Err(error) => {
            save(
                case,
                &SavedRun {
                    version: 1,
                    state: "failed".into(),
                    ranks,
                    result: None,
                },
            )?;
            Err(error)
        }
    }
}

pub fn inspect(case: &Path, log: Option<&Path>) -> Result<RunResult> {
    anyhow::ensure!(
        !case.join(".fluidcraft-run.lock").exists(),
        "case has an active or interrupted run lock"
    );
    let run = if let Some(log) = log {
        let text = std::fs::read_to_string(log).context("cannot read selected solver log")?;
        anyhow::ensure!(
            text.lines().rfind(|line| !line.trim().is_empty()).is_some_and(|line| line.trim() == "End")
                && text.lines().filter(|line| line.trim() == "End").count() == 1,
            "log must contain one completed run ending with End; appended or incomplete logs are ambiguous"
        );
        anyhow::ensure!(
            !text.contains("FOAM FATAL") && !text.contains("Floating point exception"),
            "log contains a solver failure"
        );
        anyhow::ensure!(
            !text
                .split(|c: char| !c.is_alphanumeric() && c != '-')
                .any(|v| matches!(
                    v.to_ascii_lowercase().as_str(),
                    "nan" | "-nan" | "inf" | "-inf" | "infinity" | "-infinity"
                )),
            "log contains nonfinite values"
        );
        of::validate_residual_records(&text)?;
        // Logs do not certify process exit status or reconstruction success.
        println!("External log: exit status and reconstruction are unverified.");
        RunResult {
            residuals: of::parse_residuals(&text),
        }
    } else {
        let bytes = std::fs::read(case.join(REPORT))
            .context("no readable saved run report; solve explicitly or select --log")?;
        let saved: SavedRun = serde_json::from_slice(&bytes).context("invalid saved run report")?;
        anyhow::ensure!(
            saved.version == 1 && saved.ranks > 0,
            "unsupported or invalid run report"
        );
        anyhow::ensure!(saved.state == "completed", "saved run is not completed");
        saved.result.context("saved report contains no result")?
    };
    validate_result(&run)?;
    anyhow::ensure!(
        !case.join(".fluidcraft-run.lock").exists(),
        "run started during inspection; retry after completion"
    );
    Ok(run)
}

#[cfg(test)]
mod lock_tests {
    use super::*;

    /// A lock written by a process that has exited.
    fn dead_owner(purpose: LockPurpose) -> LockOwner {
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        LockOwner {
            pid,
            start: Some(own_start() + 1),
            ..LockOwner::current(purpose)
        }
    }

    fn own_start() -> u64 {
        process_start(std::process::id()).unwrap().unwrap()
    }

    fn with_probe<T>(probe: TestProbe, f: impl FnOnce() -> T) -> T {
        TEST_PROBE.with(|p| *p.borrow_mut() = probe);
        let out = f();
        TEST_PROBE.with(|p| *p.borrow_mut() = TestProbe::default());
        out
    }

    fn write_lock(case: &Path, owner: &LockOwner) {
        std::fs::write(case.join(LOCK_FILE), serde_json::to_vec(owner).unwrap()).unwrap();
    }

    #[test]
    fn a_lock_names_its_owner_and_is_removed_with_it() {
        let case = tempfile::tempdir().unwrap();
        let lock = RunLock::acquire_for_capture(case.path()).unwrap();
        let owner: LockOwner =
            serde_json::from_slice(&std::fs::read(case.path().join(LOCK_FILE)).unwrap()).unwrap();
        assert_eq!(owner.pid, std::process::id());
        assert_eq!(owner.purpose, LockPurpose::Capture);
        assert_eq!(owner.liveness(), Liveness::Alive);
        // A live owner's lock is never cleared, and nobody else gets the case.
        assert_eq!(clear_stale_lock(case.path()).unwrap(), StaleLock::Held);
        assert!(RunLock::acquire(case.path()).is_err());
        drop(lock);
        assert_eq!(clear_stale_lock(case.path()).unwrap(), StaleLock::Absent);
    }

    #[test]
    fn a_lock_left_by_an_exited_process_is_cleared_on_the_next_acquire() {
        let case = tempfile::tempdir().unwrap();
        write_lock(case.path(), &dead_owner(LockPurpose::Capture));
        assert_eq!(dead_owner(LockPurpose::Capture).liveness(), Liveness::Dead);
        let lock = RunLock::acquire(case.path()).expect("stale lock cleared");
        drop(lock);
        assert!(!case.path().join(LOCK_FILE).exists());
        // Detected on its own, as the app does when it opens the case.
        write_lock(case.path(), &dead_owner(LockPurpose::Mutation));
        assert_eq!(clear_stale_lock(case.path()).unwrap(), StaleLock::Cleared);
        assert!(!case.path().join(LOCK_FILE).exists());
        // Nothing is left beside it, and an owner record a dead process
        // left unlinked is cleared too.
        assert_eq!(std::fs::read_dir(case.path()).unwrap().count(), 0);
        let leftover = case.path().join(format!("{LOCK_FILE}.1-0.tmp"));
        std::fs::write(
            &leftover,
            serde_json::to_vec(&dead_owner(LockPurpose::Mutation)).unwrap(),
        )
        .unwrap();
        assert_eq!(clear_stale_lock(case.path()).unwrap(), StaleLock::Absent);
        assert!(!leftover.exists());
        // A lock from before a restart is stale too.
        let mut rebooted = LockOwner::current(LockPurpose::Mutation);
        rebooted.boot = Some("an-earlier-boot".into());
        write_lock(case.path(), &rebooted);
        assert_eq!(clear_stale_lock(case.path()).unwrap(), StaleLock::Cleared);
    }

    #[test]
    fn a_lock_without_an_owner_or_with_a_tool_in_the_case_is_kept() {
        let case = tempfile::tempdir().unwrap();
        std::fs::write(case.path().join(LOCK_FILE), "").unwrap();
        assert_eq!(clear_stale_lock(case.path()).unwrap(), StaleLock::Unknown);
        assert!(RunLock::acquire(case.path()).is_err());
        assert!(case.path().join(LOCK_FILE).exists());
        // The owner exited but a tool it started still works in the case.
        write_lock(case.path(), &dead_owner(LockPurpose::Mutation));
        let mut tool = std::process::Command::new("sleep")
            .arg("30")
            .current_dir(case.path())
            .spawn()
            .unwrap();
        let found = clear_stale_lock(case.path());
        tool.kill().unwrap();
        tool.wait().unwrap();
        assert_eq!(found.unwrap(), StaleLock::Held);
        assert_eq!(clear_stale_lock(case.path()).unwrap(), StaleLock::Cleared);
    }

    /// The PID is this process's but the start time differs by one tick:
    /// the PID was reused, so the owner is gone.
    #[test]
    fn a_reused_pid_with_another_start_time_is_dead() {
        let case = tempfile::tempdir().unwrap();
        let reused = LockOwner {
            start: Some(own_start() + 1),
            ..LockOwner::current(LockPurpose::Mutation)
        };
        assert_eq!(reused.pid, std::process::id());
        assert_eq!(reused.liveness(), Liveness::Dead);
        write_lock(case.path(), &reused);
        assert_eq!(clear_stale_lock(case.path()).unwrap(), StaleLock::Cleared);
        // The same PID and start time is this process: alive.
        let own = LockOwner::current(LockPurpose::Mutation);
        assert_eq!(own.liveness(), Liveness::Alive);
    }

    /// A lock is kept, never judged, when it was taken on another machine or
    /// in another PID namespace, or names no machine (an older record).
    #[test]
    fn a_lock_from_another_machine_or_namespace_is_kept() {
        let case = tempfile::tempdir().unwrap();
        let dead = dead_owner(LockPurpose::Mutation);
        assert_eq!(dead.liveness(), Liveness::Dead);
        let elsewhere = [
            LockOwner {
                machine: Some("another-machine".into()),
                ..dead.clone()
            },
            LockOwner {
                host: Some("another-host".into()),
                ..dead.clone()
            },
            LockOwner {
                pidns: dead.pidns.map(|ns| ns + 1),
                ..dead.clone()
            },
            LockOwner {
                version: 1,
                host: None,
                machine: None,
                pidns: None,
                nonce: None,
                ..dead.clone()
            },
        ];
        for owner in elsewhere {
            write_lock(case.path(), &owner);
            assert_eq!(owner.liveness(), Liveness::Unknown, "{owner:?}");
            assert_eq!(clear_stale_lock(case.path()).unwrap(), StaleLock::Unknown);
            assert!(RunLock::acquire(case.path()).is_err());
            assert!(case.path().join(LOCK_FILE).exists());
        }
        // Another machine that also rebooted is still another machine.
        let rebooted = LockOwner {
            machine: Some("another-machine".into()),
            boot: Some("another-boot".into()),
            ..dead
        };
        assert_eq!(rebooted.liveness(), Liveness::Unknown);
    }

    /// When /proc hides other processes or cannot be read, a missing owner
    /// may still run: the lock is kept.
    #[test]
    fn a_lock_is_kept_when_processes_cannot_be_seen() {
        let case = tempfile::tempdir().unwrap();
        write_lock(case.path(), &dead_owner(LockPurpose::Mutation));
        for probe in [
            TestProbe {
                pids_hidden: true,
                ..Default::default()
            },
            TestProbe {
                proc_denied: true,
                ..Default::default()
            },
        ] {
            let dead = dead_owner(LockPurpose::Mutation);
            let judged = with_probe(probe.clone(), || dead.liveness());
            assert_eq!(judged, Liveness::Unknown);
            let found = with_probe(probe, || clear_stale_lock(case.path()).unwrap());
            assert_eq!(found, StaleLock::Unknown);
            assert!(case.path().join(LOCK_FILE).exists());
        }
        assert_eq!(clear_stale_lock(case.path()).unwrap(), StaleLock::Cleared);
    }

    /// A lock on a network file system, or on one of a type this version does
    /// not know, may belong to a process on another machine: it is never
    /// cleared automatically. One on a known local file system is judged.
    #[test]
    fn only_a_lock_on_a_known_local_file_system_is_judged() {
        let case = tempfile::tempdir().unwrap();
        // NFS, SMB2, FUSE, Ceph, 9P, and a type this version does not know.
        for magic in [
            0x6969,
            0xFE53_4D42,
            0x6573_5546,
            0x00C3_6400,
            0x0102_1997,
            0x1234_5678,
        ] {
            write_lock(case.path(), &dead_owner(LockPurpose::Mutation));
            let probe = TestProbe {
                fs_type: Some(magic),
                ..Default::default()
            };
            let found = with_probe(probe, || clear_stale_lock(case.path()).unwrap());
            assert_eq!(found, StaleLock::Unknown, "{magic:#x}");
            assert!(case.path().join(LOCK_FILE).exists());
        }
        for magic in LOCAL_FS_MAGIC {
            write_lock(case.path(), &dead_owner(LockPurpose::Mutation));
            let probe = TestProbe {
                fs_type: Some(magic),
                ..Default::default()
            };
            let found = with_probe(probe, || clear_stale_lock(case.path()).unwrap());
            assert_eq!(found, StaleLock::Cleared, "{magic:#x}");
        }
    }

    /// A `.clearing` record that is empty or unreadable says nothing about
    /// its owner: the lock is Unknown and kept.
    #[test]
    fn an_empty_or_unreadable_clearing_record_is_unknown() {
        let case = tempfile::tempdir().unwrap();
        write_lock(case.path(), &dead_owner(LockPurpose::Mutation));
        let clearing = case.path().join(format!("{LOCK_FILE}.clearing"));
        for text in [&b""[..], b"{not json"] {
            std::fs::write(&clearing, text).unwrap();
            assert_eq!(clear_stale_lock(case.path()).unwrap(), StaleLock::Unknown);
            assert!(case.path().join(LOCK_FILE).exists());
        }
    }

    /// The `.clearing` record is never seen empty: it appears with its owner.
    #[test]
    fn the_clearing_record_appears_with_its_owner() {
        let case = tempfile::tempdir().unwrap();
        write_lock(case.path(), &dead_owner(LockPurpose::Mutation));
        let clearing = case.path().join(format!("{LOCK_FILE}.clearing"));
        let seen = std::rc::Rc::new(std::cell::RefCell::new(None));
        let record = seen.clone();
        CLEARING_APPEARED.with(|hook| {
            *hook.borrow_mut() = Some(Box::new(move || {
                *record.borrow_mut() = Some(std::fs::read(&clearing).unwrap());
            }))
        });
        assert_eq!(clear_stale_lock(case.path()).unwrap(), StaleLock::Cleared);
        let seen = seen.borrow_mut().take().expect("hook ran");
        let owner: LockOwner = serde_json::from_slice(&seen).expect("a full record");
        assert_eq!(owner.pid, std::process::id());
    }

    /// While this process itself clears the lock (another thread holds
    /// `.clearing`), acquiring waits briefly for it instead of failing.
    #[test]
    fn acquire_waits_while_this_process_clears_the_lock() {
        let case = tempfile::tempdir().unwrap();
        write_lock(case.path(), &dead_owner(LockPurpose::Mutation));
        let clearing = case.path().join(format!("{LOCK_FILE}.clearing"));
        std::fs::write(
            &clearing,
            serde_json::to_vec(&LockOwner::current(LockPurpose::Mutation)).unwrap(),
        )
        .unwrap();
        let lock = case.path().join(LOCK_FILE);
        let finisher = {
            let (lock, clearing) = (lock.clone(), clearing.clone());
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(150));
                std::fs::remove_file(&lock).unwrap();
                std::fs::remove_file(&clearing).unwrap();
            })
        };
        let acquired = RunLock::acquire(case.path());
        finisher.join().unwrap();
        assert!(acquired.is_ok(), "{:?}", acquired.err());
        // Another process's clearing is not waited for.
        drop(acquired);
        write_lock(case.path(), &dead_owner(LockPurpose::Mutation));
        let other = LockOwner {
            pid: dead_owner(LockPurpose::Mutation).pid,
            ..LockOwner::current(LockPurpose::Mutation)
        };
        std::fs::write(&clearing, serde_json::to_vec(&other).unwrap()).unwrap();
        let started = std::time::Instant::now();
        assert!(RunLock::acquire(case.path()).is_err());
        assert!(started.elapsed() < std::time::Duration::from_millis(500));
    }

    /// Two clearers judge the same stale lock. The first clears it and a new
    /// owner takes the case before the second removes anything: the second
    /// must find the new lock and keep it.
    #[test]
    fn a_late_clearer_never_removes_the_lock_that_replaced_a_stale_one() {
        let case = tempfile::tempdir().unwrap();
        write_lock(case.path(), &dead_owner(LockPurpose::Mutation));
        let mut fresh = None;
        let late = clear_stale_lock_then(case.path(), || {
            assert_eq!(clear_stale_lock(case.path()).unwrap(), StaleLock::Cleared);
            fresh = Some(RunLock::acquire(case.path()).unwrap());
        })
        .unwrap();
        assert_eq!(late, StaleLock::Held);
        assert!(
            case.path().join(LOCK_FILE).exists(),
            "the new lock was removed"
        );
        assert!(RunLock::acquire(case.path()).is_err());
        drop(fresh);
        // The same, even if the new owner also died: its record differs.
        write_lock(case.path(), &dead_owner(LockPurpose::Mutation));
        let late = clear_stale_lock_then(case.path(), || {
            assert_eq!(clear_stale_lock(case.path()).unwrap(), StaleLock::Cleared);
            write_lock(case.path(), &dead_owner(LockPurpose::Mutation));
        })
        .unwrap();
        assert_eq!(late, StaleLock::Held);
        assert!(case.path().join(LOCK_FILE).exists());
    }

    /// While another process clears, nobody else does; a clearer that died
    /// mid-way leaves the lock to the user.
    #[test]
    fn only_one_process_clears_at_a_time() {
        let case = tempfile::tempdir().unwrap();
        write_lock(case.path(), &dead_owner(LockPurpose::Mutation));
        let clearing = case.path().join(format!("{LOCK_FILE}.clearing"));
        std::fs::write(
            &clearing,
            serde_json::to_vec(&LockOwner::current(LockPurpose::Mutation)).unwrap(),
        )
        .unwrap();
        assert_eq!(clear_stale_lock(case.path()).unwrap(), StaleLock::Held);
        std::fs::write(
            &clearing,
            serde_json::to_vec(&dead_owner(LockPurpose::Mutation)).unwrap(),
        )
        .unwrap();
        assert_eq!(clear_stale_lock(case.path()).unwrap(), StaleLock::Unknown);
        assert!(case.path().join(LOCK_FILE).exists());
        std::fs::remove_file(&clearing).unwrap();
        assert_eq!(clear_stale_lock(case.path()).unwrap(), StaleLock::Cleared);
        assert!(!clearing.exists());
    }

    /// Threads take the case, and some leave a stale lock behind as a killed
    /// process would; the others clear it. Never two owners at once.
    #[test]
    fn concurrent_clearers_and_owners_never_share_the_case() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let case = tempfile::tempdir().unwrap();
        let holders = AtomicUsize::new(0);
        let taken = AtomicUsize::new(0);
        let stale = serde_json::to_vec(&dead_owner(LockPurpose::Mutation)).unwrap();
        std::thread::scope(|scope| {
            for thread in 0..8 {
                let (case, holders, taken, stale) = (case.path(), &holders, &taken, &stale);
                scope.spawn(move || {
                    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
                    for round in 0..40 {
                        let lock = loop {
                            if let Ok(lock) = RunLock::acquire(case) {
                                break lock;
                            }
                            assert!(std::time::Instant::now() < deadline, "starved");
                            std::thread::yield_now();
                        };
                        assert_eq!(holders.fetch_add(1, Ordering::SeqCst), 0, "two owners");
                        taken.fetch_add(1, Ordering::SeqCst);
                        std::thread::sleep(std::time::Duration::from_micros(50));
                        holders.fetch_sub(1, Ordering::SeqCst);
                        if (thread + round) % 2 == 0 {
                            // Die holding it: the lock is left with a dead
                            // owner's record (unique by its nonce).
                            std::mem::forget(lock);
                            let mut record: LockOwner = serde_json::from_slice(stale).unwrap();
                            record.nonce = Some(nonce());
                            let lock = case.join(LOCK_FILE);
                            let staged = case.join(format!("{LOCK_FILE}.died-{thread}-{round}"));
                            std::fs::write(&staged, serde_json::to_vec(&record).unwrap()).unwrap();
                            std::fs::remove_file(&lock).unwrap();
                            let _ = std::fs::hard_link(&staged, &lock);
                            std::fs::remove_file(&staged).unwrap();
                        }
                    }
                });
            }
        });
        assert_eq!(taken.load(Ordering::SeqCst), 320);
    }

    #[test]
    fn only_a_capture_lock_lets_inspection_read_the_case() {
        let case = tempfile::tempdir().unwrap();
        assert!(!locked_for_reading(case.path()));
        let capture = RunLock::acquire_for_capture(case.path()).unwrap();
        assert!(!locked_for_reading(case.path()));
        drop(capture);
        let mutation = RunLock::acquire(case.path()).unwrap();
        assert!(locked_for_reading(case.path()));
        drop(mutation);
        std::fs::write(case.path().join(LOCK_FILE), "").unwrap();
        assert!(locked_for_reading(case.path()));
    }
}

#[cfg(test)]
mod openfoam_record_tests {
    use super::*;

    #[test]
    fn the_case_records_the_openfoam_it_ran_with() -> anyhow::Result<()> {
        use crate::of::install::{Distribution, RanWith};
        let case = tempfile::tempdir()?;
        assert_eq!(ran_with(case.path()), None, "never solved");
        let org = RanWith::new("14".into(), Some(Distribution::Foundation));
        record_ran_with(case.path(), Some(&org))?;
        assert_eq!(ran_with(case.path()), Some(org.clone()));
        assert_eq!(org.describe(), "openfoam.org OpenFOAM 14");
        let text = std::fs::read_to_string(case.path().join(OPENFOAM_RECORD))?;
        let json: serde_json::Value = serde_json::from_str(&text)?;
        assert_eq!(
            json,
            serde_json::json!({"format": 1, "version": "14", "distribution": "openfoam.org"})
        );
        assert!(!case
            .path()
            .join(format!(".fluidcraft-openfoam.{}.tmp", std::process::id()))
            .exists());
        // Replaced by the next solve's OpenFOAM.
        let unknown = RanWith::new("15".into(), None);
        record_ran_with(case.path(), Some(&unknown))?;
        assert_eq!(ran_with(case.path()), Some(unknown.clone()));
        assert_eq!(
            unknown.describe(),
            "OpenFOAM 15 (distribution not detected)"
        );
        // Not known for this solve: the older record goes, it would be wrong.
        record_ran_with(case.path(), None)?;
        assert_eq!(ran_with(case.path()), None);
        record_ran_with(case.path(), None)?; // nothing to remove: fine
        Ok(())
    }

    #[test]
    fn an_unreadable_openfoam_record_is_ignored() -> anyhow::Result<()> {
        let case = tempfile::tempdir()?;
        let path = case.path().join(OPENFOAM_RECORD);
        std::fs::write(&path, "not json")?;
        assert_eq!(ran_with(case.path()), None);
        std::fs::write(&path, r#"{"format": 2, "version": "14"}"#)?;
        assert_eq!(ran_with(case.path()), None, "a later format");
        let big = format!(
            r#"{{"format": 1, "version": "14", "pad": "{}"}}"#,
            "x".repeat(OPENFOAM_RECORD_LIMIT as usize)
        );
        std::fs::write(&path, big)?;
        assert_eq!(ran_with(case.path()), None, "too large");
        #[cfg(unix)]
        {
            std::fs::remove_file(&path)?;
            let elsewhere = tempfile::tempdir()?;
            let target = elsewhere.path().join("record.json");
            std::fs::write(&target, r#"{"format": 1, "version": "14"}"#)?;
            std::os::unix::fs::symlink(&target, &path)?;
            assert_eq!(ran_with(case.path()), None, "a link is not read");
            // Writing replaces the link itself; the file it named is untouched.
            let org = crate::of::install::RanWith::new("14".into(), None);
            record_ran_with(case.path(), Some(&org))?;
            assert!(std::fs::symlink_metadata(&path)?.is_file());
            assert_eq!(
                std::fs::read_to_string(&target)?,
                r#"{"format": 1, "version": "14"}"#
            );
        }
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_stale_temporary_record_is_cleared_once_its_writer_is_gone() -> anyhow::Result<()> {
        let case = tempfile::tempdir()?;
        // A writer that has exited, and one from before temporary records
        // named their writer: both are left over, so they are cleared.
        let mut child = std::process::Command::new("true").spawn()?;
        let gone = child.id();
        child.wait()?;
        let stale = case.path().join(format!(".fluidcraft-openfoam.{gone}.tmp"));
        let old = case.path().join(".fluidcraft-openfoam.tmp");
        std::fs::write(&stale, "left over")?;
        std::fs::write(&old, "left over")?;
        // A writer still running (process 1 always is) keeps its file, and
        // does not block this one.
        let live = case.path().join(".fluidcraft-openfoam.1.tmp");
        std::fs::write(&live, "in progress")?;
        let org = crate::of::install::RanWith::new("14".into(), None);
        record_ran_with(case.path(), Some(&org))?;
        assert_eq!(ran_with(case.path()), Some(org));
        assert!(!stale.exists() && !old.exists());
        assert_eq!(std::fs::read_to_string(&live)?, "in progress");
        // A link in a temporary record's place is never followed or removed.
        let target = case.path().join("target");
        std::fs::write(&target, "keep")?;
        let link = case.path().join(format!(".fluidcraft-openfoam.{gone}.tmp"));
        std::os::unix::fs::symlink(&target, &link)?;
        record_ran_with(
            case.path(),
            Some(&crate::of::install::RanWith::new("14".into(), None)),
        )?;
        assert!(std::fs::symlink_metadata(&link)?.file_type().is_symlink());
        assert_eq!(std::fs::read_to_string(&target)?, "keep");
        Ok(())
    }

    /// An OpenFOAM installation whose blockMesh reports `version`, with an
    /// etc/bashrc naming `website`; the environment a solve would load.
    #[cfg(unix)]
    fn fake_install(root: &Path, version: &str, website: &str) -> crate::launch::Environment {
        use std::os::unix::fs::PermissionsExt;
        let bin = root.join("platforms/bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(root.join("etc")).unwrap();
        std::fs::write(root.join("etc/bashrc"), format!("# {website}\n")).unwrap();
        let tool = bin.join("blockMesh");
        std::fs::write(
            &tool,
            format!("#!/bin/sh\necho 'foamVersion : {version}'\n"),
        )
        .unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = format!("{}:/usr/bin:/bin", bin.display());
        let dump = format!("PATH={path}\0WM_PROJECT_DIR={}\0", root.display());
        crate::launch::Environment::from_dump(dump.as_bytes(), &[])
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_solve_records_the_loaded_openfoam() -> anyhow::Result<()> {
        use crate::of::install::{Distribution, RanWith};
        let install = tempfile::tempdir()?;
        let case = tempfile::tempdir()?;
        for (website, distribution) in [
            (
                "Website:  https://openfoam.org",
                Some(Distribution::Foundation),
            ),
            ("www.openfoam.com", Some(Distribution::DotCom)),
            ("no website", None),
        ] {
            let environment = fake_install(install.path(), "14", website);
            crate::launch::with_environment(environment, record_current_openfoam(case.path()))
                .await?;
            assert_eq!(
                ran_with(case.path()),
                Some(RanWith::new("14".into(), distribution)),
                "{website}"
            );
        }
        // No OpenFOAM tool to ask: the record of an earlier solve goes.
        let empty = tempfile::tempdir()?;
        let dump = format!("PATH={}\0", empty.path().display());
        let none = crate::launch::Environment::from_dump(dump.as_bytes(), &[]);
        crate::launch::with_environment(none, record_current_openfoam(case.path())).await?;
        assert_eq!(ran_with(case.path()), None);
        Ok(())
    }
}
