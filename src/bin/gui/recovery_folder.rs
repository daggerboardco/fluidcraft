//! Where recovery snapshots are kept: the user's state folder in the app,
//! and in tests a temporary folder of each workspace's own, so a test run
//! neither fills the developer's folder nor reads what is in it (#260).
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
    fn path(&self) -> Option<PathBuf> {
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

/// The user's recovery folder in an environment with these variables.
fn user_folder(
    state: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
) -> Option<PathBuf> {
    state
        .map(PathBuf::from)
        .or_else(|| home.map(|home| PathBuf::from(home).join(".local/state")))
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
}
