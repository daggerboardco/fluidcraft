//! Temporary folders for tests, named like a user's folder: with a space and
//! an apostrophe ("Bob's study 3fK9aZ"). A plain `tempfile::tempdir()` never
//! has either, so code that breaks on such paths (an unquoted shell word, a
//! tool that refuses spaces, #122) would still pass its tests. `clippy.toml`
//! forbids the plain call; use [`tempdir`] instead.
//!
//! The library includes this file as a test module; the GUI binary and the
//! integration tests include it with `#[path]`. Its own test is in
//! `test_dirs_tests.rs`, run once, by the library.

/// What every test folder's name starts with.
pub const PREFIX: &str = "Bob's study ";

/// A new, empty temporary folder whose name contains a space and an
/// apostrophe, removed when dropped. A drop-in for `tempfile::tempdir()`.
#[allow(clippy::disallowed_methods)] // this is the helper the ban points to
pub fn tempdir() -> std::io::Result<tempfile::TempDir> {
    tempfile::Builder::new().prefix(PREFIX).tempdir()
}
