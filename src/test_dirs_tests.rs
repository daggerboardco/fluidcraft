//! The test folders of `test_dirs.rs`.

#[test]
fn a_test_folder_has_a_space_and_an_apostrophe_and_is_removed_after() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let path = dir.path().to_path_buf();
    let name = path.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with(crate::test_dirs::PREFIX), "{name}");
    assert!(name.contains(' ') && name.contains('\''), "{name}");
    assert!(path.is_dir());
    let other = crate::test_dirs::tempdir().unwrap();
    assert_ne!(other.path(), path);
    drop(dir);
    assert!(!path.exists());
}
