//! Where recovery snapshots are kept: the user's state folder in the app,
//! and in tests a temporary folder of each workspace's own, so a test run
//! neither fills the developer's folder nor reads what is in it (#260).
use fluidcraft::run_log;
use std::path::PathBuf;

/// The app's: `$XDG_STATE_HOME/fluidcraft/recovery`, else `~/.local/state/…`.
#[derive(Default)]
pub(super) struct RecoveryFolder {
    /// Tests: made when first used, and removed with the workspace.
    #[cfg(test)]
    own: std::cell::OnceCell<tempfile::TempDir>,
}

impl RecoveryFolder {
    /// The folder, which may not exist yet; None when the environment names
    /// no place for it.
    pub(super) fn path(&self) -> Option<PathBuf> {
        #[cfg(test)]
        {
            let own = self
                .own
                .get_or_init(|| crate::test_dirs::tempdir().unwrap());
            Some(own.path().join("recovery"))
        }
        #[cfg(not(test))]
        {
            user_folder(std::env::var_os("XDG_STATE_HOME"), std::env::var_os("HOME"))
        }
    }

    /// The folder, made if it isn't there.
    pub(super) fn create(&self) -> anyhow::Result<PathBuf> {
        let folder = self
            .path()
            .ok_or_else(|| anyhow::anyhow!("no recovery state directory"))?;
        std::fs::create_dir_all(&folder)?;
        Ok(folder)
    }
}

impl super::Workspace {
    /// At start: delete the recovery snapshots older than Preferences →
    /// General says, in the background, and say in the Log what went
    /// (#261, docs/adr/0029).
    pub(super) fn delete_old_recovery_snapshots(&self) {
        if !self.prefs.recovery_delete_old {
            return;
        }
        let Some(folder) = self.recovery_folder.path() else {
            return;
        };
        let days = self.prefs.recovery_keep_days;
        let age = std::time::Duration::from_secs(days * 24 * 60 * 60);
        let work = move || {
            let now = std::time::SystemTime::now();
            match fluidcraft::recovery::delete_old(&folder, age, now) {
                Ok(deleted) => deleted.said(days).iter().for_each(run_log::remark),
                Err(error) => run_log::remark(format!(
                    "Old recovery snapshots were not deleted from {}: {error}",
                    folder.display()
                )),
            }
        };
        run_log::scope_sync(&self.output.log, || {
            let spawned = std::thread::Builder::new()
                .name("old-recovery".into())
                .spawn(fluidcraft::run_log::inherit(work));
            if let Err(error) = spawned {
                run_log::remark(format!("Old recovery snapshots were not deleted: {error}"));
            }
        });
    }
}

/// The user's recovery folder in an environment with these variables. A
/// relative path is ignored, as the XDG base-directory spec requires:
/// snapshots are deleted there.
fn user_folder(
    state: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
) -> Option<PathBuf> {
    let absolute = |path: std::ffi::OsString| Some(PathBuf::from(path)).filter(|p| p.is_absolute());
    state
        .and_then(absolute)
        .or_else(|| Some(home.and_then(absolute)?.join(".local/state")))
        .map(|base| base.join("fluidcraft/recovery"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_user_s_folder_follows_the_environment() {
        let at = |state: Option<&str>, home: Option<&str>| {
            user_folder(state.map(Into::into), home.map(Into::into))
        };
        let path = |p: &str| Some(PathBuf::from(p));
        assert_eq!(
            at(Some("/state"), Some("/srv/user")),
            path("/state/fluidcraft/recovery")
        );
        assert_eq!(
            at(None, Some("/srv/user")),
            path("/srv/user/.local/state/fluidcraft/recovery")
        );
        for relative in ["", "state", "./state"] {
            assert_eq!(
                at(Some(relative), Some("/srv/user")),
                path("/srv/user/.local/state/fluidcraft/recovery"),
                "{relative:?}"
            );
            assert_eq!(at(Some(relative), Some(relative)), None);
        }
        assert_eq!(at(None, None), None);
    }

    /// A workspace in a test has a folder of its own, never the user's, and
    /// takes it along when it goes.
    #[test]
    fn a_test_s_folder_is_its_own_and_is_removed() {
        let user = user_folder(std::env::var_os("XDG_STATE_HOME"), std::env::var_os("HOME"));
        let (one, two) = (RecoveryFolder::default(), RecoveryFolder::default());
        let folder = one.create().unwrap();
        assert!(folder.is_dir());
        assert_eq!(one.create().unwrap(), folder);
        assert_ne!(Some(&folder), user.as_ref());
        assert_ne!(two.create().unwrap(), folder);
        let root = folder.parent().unwrap().to_owned();
        drop(one);
        assert!(!root.exists());
    }

    /// A workspace whose folder holds a snapshot of an ended process,
    /// written `days` ago, and that snapshot.
    fn with_snapshot(days: u64) -> (crate::Workspace, PathBuf) {
        let app = crate::Workspace::default();
        let mut ended = std::process::Command::new("true").spawn().unwrap();
        ended.wait().unwrap();
        let name = fluidcraft::recovery::snapshot_name(ended.id(), 1);
        let path = app.recovery_folder.create().unwrap().join(name);
        std::fs::write(&path, "snapshot").unwrap();
        let written = std::time::Duration::from_secs(days * 24 * 60 * 60 + 60);
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(std::time::SystemTime::now() - written)
            .unwrap();
        (app, path)
    }

    /// Runs the clean-up and waits for it: the log is let go when it ends.
    fn clean_up(app: &crate::Workspace) -> Vec<String> {
        let alone = app.output.log.holders();
        app.delete_old_recovery_snapshots();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while app.output.log.holders() > alone {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        (app.output.log).read(|lines, _| lines.iter().skip(1).cloned().collect())
    }

    /// The clean-up at start follows Preferences → General, and says in the
    /// Log what it deleted (#261).
    #[test]
    fn old_snapshots_go_as_preferences_say() {
        let (app, old) = with_snapshot(30);
        let said = clean_up(&app);
        assert!(!old.exists());
        assert_eq!(said.len(), 1, "{said:?}");
        let text = "[app] Deleted 1 recovery snapshot older than 30 days, freeing 8.0 B";
        assert!(said[0].ends_with(text), "{said:?}");

        let (app, recent) = with_snapshot(29);
        assert!(clean_up(&app).is_empty());
        assert!(recent.exists());

        let (mut app, kept) = with_snapshot(400);
        app.prefs.recovery_delete_old = false;
        assert!(clean_up(&app).is_empty());
        assert!(kept.exists(), "deletion is off");

        app.prefs.recovery_delete_old = true;
        app.prefs.recovery_keep_days = 401;
        assert!(clean_up(&app).is_empty());
        assert!(kept.exists());
        app.prefs.recovery_keep_days = 399;
        clean_up(&app);
        assert!(!kept.exists());
    }

    /// Nothing to clean up makes no folder.
    #[test]
    fn a_clean_up_without_snapshots_makes_no_folder() {
        let app = crate::Workspace::default();
        assert!(clean_up(&app).is_empty());
        assert!(!app.recovery_folder.path().unwrap().exists());
    }
}
