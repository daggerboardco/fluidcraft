//! Case folders whose path OpenFOAM refuses by default (docs/adr/0024).
//!
//! OpenFOAM 14 treats a file name holding a space, tab, newline, carriage
//! return or quote as invalid (`fileName::valid` and `Foam::isspace`), and its
//! installed `etc/configDict` makes that fatal (`DebugSwitches { fileName 2; }`).
//! Every **New case** lives in `<Study folder>/Design 1/Scenario 1`, and the
//! user's own folders often have spaces, so such a case is run in place with a
//! `system/configDict` that sets the level to 0, OpenFOAM's own built-in
//! default. OpenFOAM reads that file from the working folder, so every tool is
//! run with the Case folder as its working folder.
use anyhow::{bail, Context, Result};
use std::{fs, io::Write, path::Path};

/// The case's own OpenFOAM settings file, relative to the Case folder.
pub const CONFIG: &str = "system/configDict";

/// What Fluidcraft writes to [`CONFIG`].
pub const CONFIG_TEXT: &str = r#"FoamFile
{
    format      ascii;
    class       dictionary;
    location    "system";
    object      configDict;
}

// Written by Fluidcraft. The path to this case has a space, tab or quote,
// which OpenFOAM refuses unless the fileName debug switch is 0 (it is 2 in
// OpenFOAM's own etc/configDict). OpenFOAM reads this file only when a tool
// runs with the case as its working folder.

DebugSwitches
{
    fileName        0;
}
"#;

/// A character OpenFOAM 14 refuses in a file name.
pub fn refused(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '"' | '\'')
}

/// OpenFOAM refuses `path` by default: it holds a [`refused`] character.
pub fn path_refused(path: &Path) -> bool {
    path.to_string_lossy().chars().any(refused)
}

/// OpenFOAM refuses the Case folder `case` by default: its path as given, or
/// its real path, holds a [`refused`] character. OpenFOAM takes its working
/// folder from `getcwd`, which returns the real path, so a case reached
/// through a link without spaces to a folder with spaces is refused too.
pub fn case_refused(case: &Path) -> bool {
    path_refused(case) || fs::canonicalize(case).is_ok_and(|real| path_refused(&real))
}

/// Let OpenFOAM run the case in `case` where it is: when [`case_refused`],
/// write [`CONFIG`] unless a file is already there. A file already there
/// (Fluidcraft's, or the user's own) is never changed. A link where the file
/// or `system` should be is refused.
pub fn allow_case_path(case: &Path) -> Result<()> {
    if !case_refused(case) {
        return Ok(());
    }
    let system = case.join("system");
    match fs::symlink_metadata(&system) {
        Ok(meta) if meta.file_type().is_symlink() => bail!(
            "The case's system folder {} is a link, so Fluidcraft did not write to it. Replace the link with a folder.",
            system.display()
        ),
        Ok(meta) if meta.is_dir() => {}
        // Not a case yet; OpenFOAM says what is missing.
        _ => return Ok(()),
    }
    let config = case.join(CONFIG);
    match fs::symlink_metadata(&config) {
        Ok(meta) if meta.file_type().is_symlink() => bail!(
            "{} is a link, so Fluidcraft did not use it. Replace the link with a file, or remove it.",
            config.display()
        ),
        Ok(_) => return Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e).with_context(|| format!("reading {}", config.display())),
    }
    write_new(&config, CONFIG_TEXT).with_context(|| format!("writing {}", config.display()))
}

/// Write `text` to `path` unless something is there by then; a file that is
/// there is never replaced. The text is written to a temporary file with a
/// fresh random name beside `path` and moved into place without replacing
/// (`persist_noclobber`), so `path` is never seen half written and neither a
/// leftover temporary file nor another writer gets in the way. On Linux that
/// is `renameat2` with `RENAME_NOREPLACE`, else a hard link; where neither
/// works the write fails rather than replace anything.
fn write_new(path: &Path, text: &str) -> std::io::Result<()> {
    let folder = path.parent().unwrap_or(Path::new("."));
    let mut temporary = tempfile::NamedTempFile::new_in(folder)?;
    temporary.write_all(text.as_bytes())?;
    temporary.as_file().sync_all()?;
    match temporary.persist_noclobber(path) {
        Ok(_) => {
            crate::run_log::wrote(path);
            Ok(())
        }
        // Something appeared meanwhile: it is left as it is, and the
        // temporary file is removed as the error is dropped.
        Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(_) if fs::symlink_metadata(path).is_ok() => Ok(()),
        Err(e) => Err(e.error),
    }
}

/// OpenFOAM's own line when it refuses a file name (`fileName::stripInvalid`
/// in fileNameI.H); the name follows, with the refused characters taken out.
const STRIP_INVALID: &str = "fileName::stripInvalid() called for invalid fileName";

/// The plain explanation for an OpenFOAM failure in `case`, when its output
/// shows OpenFOAM refused a file name. The case's path is blamed only when it
/// or its real path holds a [`refused`] character; otherwise the name
/// OpenFOAM printed is quoted.
pub fn refusal_hint(case: &Path, output: &str) -> Option<String> {
    let name = output
        .lines()
        .find_map(|line| line.split_once(STRIP_INVALID))
        .map(|(_, name)| name.trim())?;
    if case_refused(case) {
        let real = fs::canonicalize(case).ok().filter(|real| real != case);
        let path = match real {
            Some(real) => format!("{} (a link to {})", case.display(), real.display()),
            None => case.display().to_string(),
        };
        return Some(format!(
            "OpenFOAM refused the path {path}: it has a space, tab or quote, and the case's {CONFIG} does not allow them. Add `DebugSwitches {{ fileName 0; }}` to that file, or move the study to a folder whose path has none of these characters."
        ));
    }
    let name = if name.is_empty() {
        String::from("a file name")
    } else {
        format!("the file name \"{name}\"")
    };
    Some(format!(
        "OpenFOAM refused {name} (shown with its spaces, tabs and quotes taken out): a file or folder name, or a name in one of the case's settings, has a space, tab or quote. Rename it so it has none of these characters."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openfoam_refuses_spaces_tabs_line_ends_and_quotes_only() {
        for c in [' ', '\t', '\n', '\r', '"', '\''] {
            assert!(refused(c), "{c:?}");
        }
        // Accepted by OpenFOAM 14 (checked with blockMesh): its own isspace
        // is narrower than C's, and non-ASCII spaces are other bytes.
        for c in [
            '_', '-', '.', '(', ')', '&', '$', ';', '#', '{', '}', ',', 'é', '\u{0B}', '\u{0C}',
            '\u{A0}', '\u{3000}',
        ] {
            assert!(!refused(c), "{c:?}");
        }
        assert!(path_refused(Path::new("/data/My Studies/Pump")));
        assert!(path_refused(Path::new("/x/Design 1/Scenario 1")));
        assert!(path_refused(Path::new("/x/Bob's/c")));
        assert!(!path_refused(Path::new("/data/studies/pump_1")));
    }

    fn case_in(dir: &Path, name: &str) -> std::path::PathBuf {
        let case = dir.join(name);
        fs::create_dir_all(case.join("system")).unwrap();
        case
    }

    #[test]
    fn a_case_whose_path_has_a_space_gets_the_config() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let case = case_in(dir.path(), "Design 1/Scenario 1");
        allow_case_path(&case).unwrap();
        assert_eq!(fs::read_to_string(case.join(CONFIG)).unwrap(), CONFIG_TEXT);
        // Again: unchanged, and no temporary file left.
        allow_case_path(&case).unwrap();
        let names: Vec<_> = fs::read_dir(case.join("system"))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["configDict"]);
    }

    #[test]
    fn a_case_reached_through_a_link_without_spaces_is_checked_by_its_real_path() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let case = case_in(dir.path(), "My Studies/Design 1/Scenario 1");
        let link = dir.path().join("case_link");
        std::os::unix::fs::symlink(&case, &link).unwrap();
        if path_refused(&link) {
            return; // The temporary folder itself has a space.
        }
        assert!(case_refused(&link));
        allow_case_path(&link).unwrap();
        assert_eq!(fs::read_to_string(case.join(CONFIG)).unwrap(), CONFIG_TEXT);
    }

    #[test]
    fn a_case_whose_path_openfoam_accepts_is_left_alone() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let case = case_in(dir.path(), "Design_1/Scenario_1");
        if path_refused(&case) {
            return; // The temporary folder itself has a space.
        }
        allow_case_path(&case).unwrap();
        assert!(!case.join(CONFIG).exists());
    }

    /// The temporary file of the earlier version, left by a crash, or one
    /// with any other name, does not stop the file being written.
    #[test]
    fn a_leftover_temporary_file_does_not_get_in_the_way() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let case = case_in(dir.path(), "My case");
        let leftover = case
            .join("system")
            .join(format!(".configDict.fluidcraft-{}", std::process::id()));
        fs::write(&leftover, "half").unwrap();
        allow_case_path(&case).unwrap();
        assert_eq!(fs::read_to_string(case.join(CONFIG)).unwrap(), CONFIG_TEXT);
        assert_eq!(fs::read_to_string(&leftover).unwrap(), "half");
    }

    #[test]
    fn runs_at_the_same_time_write_the_file_once_and_leave_nothing_else() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let case = case_in(dir.path(), "My case");
        let barrier = std::sync::Barrier::new(8);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    barrier.wait();
                    allow_case_path(&case).unwrap();
                });
            }
        });
        assert_eq!(fs::read_to_string(case.join(CONFIG)).unwrap(), CONFIG_TEXT);
        let names: Vec<_> = fs::read_dir(case.join("system"))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["configDict"]);
    }

    /// A file that appears after the check is never replaced.
    #[test]
    fn a_file_already_there_is_never_replaced_and_nothing_is_left() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let path = dir.path().join("configDict");
        fs::write(&path, "own").unwrap();
        write_new(&path, CONFIG_TEXT).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "own");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn the_users_own_config_is_never_changed() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let case = case_in(dir.path(), "My case");
        let own = "DebugSwitches { level 0; }\n";
        fs::write(case.join(CONFIG), own).unwrap();
        allow_case_path(&case).unwrap();
        assert_eq!(fs::read_to_string(case.join(CONFIG)).unwrap(), own);
    }

    #[test]
    fn a_link_in_place_of_the_config_or_system_is_refused() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let target = dir.path().join("elsewhere");
        fs::write(&target, "x").unwrap();
        let case = case_in(dir.path(), "My case");
        std::os::unix::fs::symlink(&target, case.join(CONFIG)).unwrap();
        let error = allow_case_path(&case).unwrap_err().to_string();
        assert!(error.contains("is a link"), "{error}");
        assert_eq!(fs::read_to_string(&target).unwrap(), "x");

        let other = dir.path().join("Other case");
        fs::create_dir(&other).unwrap();
        let real = dir.path().join("real-system");
        fs::create_dir(&real).unwrap();
        std::os::unix::fs::symlink(&real, other.join("system")).unwrap();
        let error = allow_case_path(&other).unwrap_err().to_string();
        assert!(error.contains("is a link"), "{error}");
        assert!(fs::read_dir(&real).unwrap().next().is_none());
    }

    #[test]
    fn a_folder_without_system_is_not_made_a_case() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let folder = dir.path().join("Not a case");
        fs::create_dir(&folder).unwrap();
        allow_case_path(&folder).unwrap();
        assert!(!folder.join("system").exists());
    }

    #[test]
    fn openfoams_refusal_is_explained() {
        let case = Path::new("/s/Design 1/Scenario 1");
        let output = "fileName::stripInvalid() called for invalid fileName /s/Design1/Scenario1\n";
        let hint = refusal_hint(case, output).unwrap();
        assert!(hint.contains("/s/Design 1/Scenario 1"), "{hint}");
        assert!(hint.contains("system/configDict"), "{hint}");
        assert!(refusal_hint(case, "FOAM FATAL ERROR: something else").is_none());
    }

    #[test]
    fn a_refused_name_elsewhere_is_quoted_and_the_case_path_not_blamed() {
        let case = Path::new("/s/studies/pump_1/Design_1/Scenario_1");
        let output = "Create time\n\nfileName::stripInvalid() called for invalid fileName constant/geometry/inletpart.stl\n    For debug level (= 2) > 1 this is considered fatal\n";
        let hint = refusal_hint(case, output).unwrap();
        assert!(
            hint.contains("\"constant/geometry/inletpart.stl\""),
            "{hint}"
        );
        assert!(!hint.contains("pump_1"), "{hint}");
        assert!(!hint.contains("configDict"), "{hint}");
        assert!(!hint.contains("DebugSwitches"), "{hint}");
    }

    #[test]
    fn a_case_reached_through_a_link_is_blamed_by_its_real_path() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let case = case_in(dir.path(), "My Studies/Scenario 1");
        let link = dir.path().join("case_link");
        std::os::unix::fs::symlink(&case, &link).unwrap();
        if path_refused(&link) {
            return; // The temporary folder itself has a space.
        }
        let output =
            "fileName::stripInvalid() called for invalid fileName /x/MyStudies/Scenario1\n";
        let hint = refusal_hint(&link, output).unwrap();
        let real = fs::canonicalize(&case).unwrap();
        assert!(hint.contains(&*real.to_string_lossy()), "{hint}");
        assert!(hint.contains("system/configDict"), "{hint}");
    }
}
