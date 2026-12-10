//! Old recovery snapshots (#261, docs/adr/0029): deleted once they are
//! older than the user chose in Preferences → General.
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The name of a snapshot first written by process `pid`, `nanos` after
/// 1970. A session keeps one snapshot and writes it again and again.
pub fn snapshot_name(pid: u32, nanos: u128) -> String {
    format!("recovery-{pid}-{nanos}.flc")
}

/// The process that wrote the snapshot called `name`; None when the app
/// gives no snapshot such a name.
fn writer(name: &str) -> Option<libc::pid_t> {
    let (pid, nanos) = name
        .strip_prefix("recovery-")?
        .strip_suffix(".flc")?
        .split_once('-')?;
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    if !digits(pid) || !digits(nanos) {
        return None;
    }
    pid.parse().ok().filter(|pid| *pid > 0)
}

/// What [`delete_old`] did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Deleted {
    pub count: usize,
    pub bytes: u64,
    /// The snapshots that could not be deleted, and why.
    pub failed: Vec<(PathBuf, String)>,
}

/// Delete the snapshots directly in `folder` last written more than `age`
/// before `now`. Only regular files with a snapshot's name are ever
/// deleted: not a link, a folder or another file, not a snapshot whose
/// process still runs (or whose number another process has now), and not
/// one dated in the future. A missing folder has none.
pub fn delete_old(folder: &Path, age: Duration, now: SystemTime) -> std::io::Result<Deleted> {
    let mut deleted = Deleted::default();
    match std::fs::symlink_metadata(folder) {
        Ok(there) if there.is_dir() => {}
        Ok(_) => {
            return Err(std::io::Error::other(
                "it is a link or a file, not a folder",
            ))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(deleted),
        Err(e) => return Err(e),
    }
    for entry in std::fs::read_dir(folder)?.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(writer) else {
            continue;
        };
        let path = entry.path();
        let old = |path: &Path| {
            // Of the name itself: a link is not followed.
            let file = std::fs::symlink_metadata(path).ok()?;
            let written = file.modified().ok()?;
            let old = now.duration_since(written).is_ok_and(|past| past > age);
            (file.is_file() && old).then_some(file.len())
        };
        let Some(bytes) = old(&path).filter(|_| !crate::reports::process_exists(pid)) else {
            continue;
        };
        match std::fs::remove_file(&path) {
            Ok(()) => {
                deleted.count += 1;
                deleted.bytes += bytes;
            }
            // Another window's clean-up was first.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => deleted.failed.push((path, e.to_string())),
        }
    }
    Ok(deleted)
}

/// Most failures said one by one.
const FAILURES_SAID: usize = 5;

impl Deleted {
    /// What the Log says about a clean-up of snapshots older than `days`;
    /// nothing when there was nothing to delete.
    pub fn said(&self, days: u64) -> Vec<String> {
        let snapshots = |n: usize| match n {
            1 => "1 recovery snapshot".to_owned(),
            n => format!("{n} recovery snapshots"),
        };
        let days = match days {
            1 => "1 day".to_owned(),
            n => format!("{n} days"),
        };
        let mut said = Vec::new();
        if self.count > 0 {
            said.push(format!(
                "Deleted {} older than {days}, freeing {}",
                snapshots(self.count),
                crate::run_control::bytes(self.bytes as f64)
            ));
        }
        for (path, why) in self.failed.iter().take(FAILURES_SAID) {
            said.push(format!("Could not delete {}: {why}", path.display()));
        }
        let more = self.failed.len().saturating_sub(FAILURES_SAID);
        if more > 0 {
            said.push(format!("Could not delete {more} more of them"));
        }
        said
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: Duration = Duration::from_secs(24 * 60 * 60);

    /// A process number that has ended.
    fn ended() -> u32 {
        let mut child = std::process::Command::new("true").spawn().unwrap();
        child.wait().unwrap();
        child.id()
    }

    fn put(folder: &Path, name: &str, written: SystemTime) -> PathBuf {
        let path = folder.join(name);
        std::fs::write(&path, "snapshot").unwrap();
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(written).unwrap();
        path
    }

    #[test]
    fn only_snapshots_past_their_age_go() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let now = SystemTime::now();
        let pid = ended();
        let at = |n: u128, ago: Duration| put(dir.path(), &snapshot_name(pid, n), now - ago);
        let second = Duration::from_secs(1);
        let old = [at(1, 30 * DAY + second), at(2, 400 * DAY)];
        // First written long ago (its name), written again since.
        let kept = [at(3, 30 * DAY - second), at(4, Duration::ZERO)];
        let deleted = delete_old(dir.path(), 30 * DAY, now).unwrap();
        assert_eq!((deleted.count, deleted.bytes), (2, 16));
        assert_eq!(deleted.failed, []);
        assert!(old.iter().all(|p| !p.exists()));
        assert!(kept.iter().all(|p| p.exists()));
        assert_eq!(
            deleted.said(30),
            ["Deleted 2 recovery snapshots older than 30 days, freeing 16 B"]
        );
        let again = delete_old(dir.path(), 30 * DAY, now).unwrap();
        assert_eq!(again, Deleted::default());
        assert!(again.said(30).is_empty());
    }

    /// Everything made to look like an old snapshot that must be kept.
    #[test]
    fn nothing_else_is_touched() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let folder = dir.path().join("recovery");
        std::fs::create_dir(&folder).unwrap();
        let now = SystemTime::now();
        let old = now - 400 * DAY;
        let pid = ended();
        let mut kept = Vec::new();
        for name in [
            "recovery-1.flc".to_owned(),
            "study.flc".into(),
            format!("recovery-{pid}-1.flc.bak"),
            format!("recovery-{pid}-.flc"),
            format!("recovery--{pid}.flc"),
            format!("recovery-{pid}-+1.flc"),
            format!("recovery-+{pid}-1.flc"),
            format!("recovery-{pid}-1-2.flc"),
            format!("recovery-{pid}-x.flc"),
            format!("Recovery-{pid}-1.flc"),
            format!(".recovery-{pid}-1.flc"),
            // No process has these numbers.
            "recovery-0-1.flc".into(),
            "recovery-99999999999999999999-1.flc".into(),
            // This process, as another window's: it still runs.
            snapshot_name(std::process::id(), 1),
        ] {
            kept.push(put(&folder, &name, old));
        }
        kept.push(put(&folder, &snapshot_name(pid, 2), now + DAY));
        let inside = folder.join(snapshot_name(pid, 3));
        std::fs::create_dir(&inside).unwrap();
        kept.push(put(&inside, &snapshot_name(pid, 4), old));
        // Links, to a file and to nothing, whose own date is old too.
        let target = put(dir.path(), &snapshot_name(pid, 5), old);
        let links = [(6, target.as_path()), (7, Path::new("nowhere"))];
        for (n, to) in links {
            let link = folder.join(snapshot_name(pid, n));
            std::os::unix::fs::symlink(to, &link).unwrap();
            let touched = std::process::Command::new("touch")
                .args(["-h", "-d", "2001-01-01"])
                .arg(&link)
                .status();
            assert!(touched.unwrap().success());
            assert!(
                std::fs::symlink_metadata(&link)
                    .unwrap()
                    .modified()
                    .unwrap()
                    < old
            );
        }
        // The old file of an ended process beside them does go.
        let gone = put(&folder, &snapshot_name(pid, 8), old);
        let deleted = delete_old(&folder, 30 * DAY, now).unwrap();
        assert_eq!((deleted.count, &deleted.failed[..]), (1, &[][..]));
        assert!(!gone.exists());
        for path in &kept {
            assert!(path.exists(), "{}", path.display());
        }
        assert!(target.exists());
        for (n, _) in links {
            assert!(folder.join(snapshot_name(pid, n)).is_symlink());
        }
    }

    /// A process of another user, which this one may not signal, runs too.
    #[test]
    fn another_user_s_process_is_running() {
        assert!(crate::reports::process_exists(1));
        assert!(!crate::reports::process_exists(0));
        assert!(!crate::reports::process_exists(ended() as libc::pid_t));
    }

    #[test]
    fn a_linked_folder_is_refused_and_a_missing_one_has_none() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (now, old) = (SystemTime::now(), SystemTime::now() - 400 * DAY);
        let real = dir.path().join("real");
        std::fs::create_dir(&real).unwrap();
        let snapshot = put(&real, &snapshot_name(ended(), 1), old);
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(delete_old(&link, DAY, now).is_err());
        assert!(snapshot.exists());
        let missing = delete_old(&dir.path().join("missing"), DAY, now);
        assert_eq!(missing.unwrap(), Deleted::default());
    }

    /// A folder that can't be changed: each failure is told, and nothing
    /// is counted as deleted.
    #[test]
    fn what_cannot_be_deleted_is_said() {
        use std::os::unix::fs::PermissionsExt;
        let dir = crate::test_dirs::tempdir().unwrap();
        let now = SystemTime::now();
        let pid = ended();
        for n in 0..7 {
            put(dir.path(), &snapshot_name(pid, n), now - 40 * DAY);
        }
        let set = |mode| {
            let mode = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(dir.path(), mode).unwrap();
        };
        set(0o500);
        // Root changes any folder: nothing to check then.
        let root = std::fs::write(dir.path().join("probe"), "").is_ok();
        let deleted = delete_old(dir.path(), 30 * DAY, now);
        set(0o700);
        if root {
            return;
        }
        let deleted = deleted.unwrap();
        assert_eq!((deleted.count, deleted.failed.len()), (0, 7));
        let said = deleted.said(30);
        assert_eq!(said.len(), 6);
        assert!(said[0].starts_with("Could not delete "), "{said:?}");
        assert_eq!(said[5], "Could not delete 2 more of them");
    }
}
