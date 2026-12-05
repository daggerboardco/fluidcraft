//! Temporary folders for tests, named like a user's folder: with a space and
//! an apostrophe ("Bob's study 3fK9aZ"). A plain `tempfile::tempdir()` never
//! has either, so code that breaks on such paths (an unquoted shell word, a
//! tool that refuses spaces, #122) would still pass its tests. `clippy.toml`
//! forbids the plain call; use [`tempdir`] instead.
//!
//! The library includes this file as a test module; the GUI binary, the
//! integration tests and the examples include it with `#[path]`.

/// What every test folder's name starts with.
pub const PREFIX: &str = "Bob's study ";

/// A new, empty temporary folder whose name contains a space and an
/// apostrophe, removed when dropped. A drop-in for `tempfile::tempdir()`.
pub fn tempdir() -> std::io::Result<tempfile::TempDir> {
    tempfile::Builder::new().prefix(PREFIX).tempdir()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_test_folder_has_a_space_and_an_apostrophe_and_is_removed_after() {
        let dir = super::tempdir().unwrap();
        let path = dir.path().to_path_buf();
        let name = path.file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with(super::PREFIX), "{name}");
        assert!(name.contains(' ') && name.contains('\''), "{name}");
        assert!(path.is_dir());
        let other = super::tempdir().unwrap();
        assert_ne!(other.path(), path);
        drop(dir);
        assert!(!path.exists());
    }
}
