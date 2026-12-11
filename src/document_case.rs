//! Inert native-document case snapshots. Never invokes tools.
use crate::{
    document::{AssetKind, Document},
    reports::RunLock,
};
use anyhow::{ensure, Context, Result};
use std::{fs, path::Path};
/// Capture all regular files under the shared-engine mutation lock. During a run
/// callers save the previous frozen capture, never the live working directory.
pub fn capture(document: &mut Document, case: &Path) -> Result<()> {
    let _lock = RunLock::acquire(case)?;
    document.update_assets(|document| capture_locked(document, case, false))
}
/// [`capture`] for a recovery snapshot: under a capture lock, which lets
/// read-only inspection of the case go on, and keeping the asset of every
/// file unchanged since this session last read it (large solved fields are
/// not read, hashed and compressed again every interval).
pub fn capture_for_recovery(document: &mut Document, case: &Path) -> Result<()> {
    let _lock = RunLock::acquire_for_capture(case)?;
    document.update_assets(|document| capture_locked(document, case, true))
}
fn capture_locked(document: &mut Document, case: &Path, reuse: bool) -> Result<()> {
    let mut files = Vec::new();
    fn visit(root: &Path, dir: &Path, files: &mut Vec<(String, std::path::PathBuf)>) -> Result<()> {
        ensure!(files.len() < 100_000, "case entry limit");
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let relative = path.strip_prefix(root)?;
            // The lock, and a stale lock being cleared beside it.
            if relative
                .to_str()
                .is_some_and(|n| n.starts_with(crate::reports::LOCK_FILE))
            {
                continue;
            }
            let ty = entry.file_type()?;
            ensure!(!ty.is_symlink(), "case links cannot be retained");
            // The log of this session (#251), which grows while it is read:
            // a record of the work, not part of the case.
            if ty.is_file() && relative.to_str().is_some_and(crate::run_log::is_log_file) {
                continue;
            }
            if ty.is_dir() {
                visit(root, &path, files)?;
            } else {
                ensure!(ty.is_file(), "case contains a non-regular asset");
                files.push((
                    relative
                        .to_str()
                        .context("case asset name is not UTF-8")?
                        .to_owned(),
                    path,
                ));
            }
        }
        Ok(())
    }
    visit(case, case, &mut files)?;
    for (name, path) in &files {
        let kind = if name.contains("polyMesh/") {
            AssetKind::Mesh
        } else if name.starts_with("system/") || name.starts_with("constant/") {
            AssetKind::Setup
        } else if name.starts_with("log") {
            AssetKind::Log
        } else if name.ends_with(".json") {
            AssetKind::Diagnostic
        } else {
            AssetKind::Output
        };
        if reuse {
            document.add_file_if_changed(&format!("case/{name}"), kind, path)?;
        } else {
            document.add_file(&format!("case/{name}"), kind, path)?;
        }
    }
    let keep: std::collections::BTreeSet<_> =
        files.iter().map(|(n, _)| format!("case/{n}")).collect();
    let removed: Vec<_> = document
        .manifest()
        .assets
        .keys()
        .filter(|n| n.starts_with("case/") && !keep.contains(*n))
        .cloned()
        .collect();
    document.archive_assets(removed);
    Ok(())
}
/// Restore into a fresh private directory without evaluating dictionaries or
/// restoring executable permissions. Open never invokes a solver or converter.
pub fn materialize(document: &Document) -> Result<tempfile::TempDir> {
    // The app's own working folder, not a test folder (see clippy.toml).
    #[allow(clippy::disallowed_methods)]
    let root = tempfile::tempdir()?;
    for name in document.manifest().assets.keys() {
        let Some(relative) = name.strip_prefix("case/") else {
            continue;
        };
        ensure!(
            Path::new(relative)
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_))),
            "invalid case asset path"
        );
        let path = root.path().join(relative);
        fs::create_dir_all(path.parent().context("missing asset parent")?)?;
        document.read_asset(
            name,
            fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)?,
        )?;
    }
    Ok(root)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn removed_timesteps_are_archived_without_resurrection() -> Result<()> {
        let case = crate::test_dirs::tempdir()?;
        fs::create_dir(case.path().join("1"))?;
        let field = case.path().join("1/p");
        let mut doc = Document::new("case", Default::default())?;
        for generation in 0..2 {
            fs::write(&field, format!("field {generation}"))?;
            capture(&mut doc, case.path())?;
            fs::remove_file(&field)?;
            capture(&mut doc, case.path())?;
            assert!(!doc.manifest().assets.contains_key("case/1/p"));
        }
        let saved = crate::test_dirs::tempdir()?;
        let path = saved.path().join("removed.flc");
        doc.save(&path)?;
        drop(doc);
        let doc = Document::open(&path, Default::default())?;
        for generation in 0..2 {
            let mut bytes = Vec::new();
            doc.read_asset(&format!("attachments/{generation}/case/1/p"), &mut bytes)?;
            assert_eq!(bytes, format!("field {generation}").as_bytes());
        }
        let restored = materialize(&doc)?;
        assert!(!restored.path().join("1/p").exists());
        assert_eq!(doc.manifest().assets.len(), 2);
        Ok(())
    }
    #[test]
    fn recovery_capture_reads_only_changed_files_and_skips_an_identical_snapshot() -> Result<()> {
        use std::os::unix::fs::MetadataExt;
        let case = crate::test_dirs::tempdir()?;
        fs::create_dir_all(case.path().join("1"))?;
        let field = case.path().join("1/U");
        fs::write(&field, "first")?;
        fs::write(case.path().join("1/p"), "pressure")?;
        let mut doc = Document::new("case", Default::default())?;
        // Files just written are racy clean and always read again; this
        // checks files that were already settled when they were stamped.
        crate::document::CLOCK_OFFSET.with(|c| c.set(std::time::Duration::from_secs(10)));
        // A saved capture reads everything; a recovery capture after it
        // reads nothing that has not changed.
        capture(&mut doc, case.path())?;
        let before = doc.manifest().assets.clone();
        let read = |doc: &mut Document| -> Result<usize> {
            let mut count = 0;
            for name in ["1/U", "1/p"] {
                count += usize::from(doc.add_file_if_changed(
                    &format!("case/{name}"),
                    AssetKind::Output,
                    &case.path().join(name),
                )?);
            }
            Ok(count)
        };
        assert_eq!(read(&mut doc)?, 0);
        capture_for_recovery(&mut doc, case.path())?;
        assert_eq!(doc.manifest().assets, before);
        // New content of a different size: read again. (A same-size rewrite
        // would leave detection resting on the two writes landing in
        // different clock ticks, which coarse-granularity file systems do
        // not guarantee.)
        fs::write(&field, "again!")?;
        assert_eq!(read(&mut doc)?, 1);
        let mut bytes = Vec::new();
        doc.read_asset("case/1/U", &mut bytes)?;
        assert_eq!(bytes, b"again!");
        // The capture lock is gone afterwards and inspection was never refused.
        assert!(!case.path().join(".fluidcraft-run.lock").exists());
        // An identical snapshot is not written again; a changed one is.
        let out = crate::test_dirs::tempdir()?;
        let path = out.path().join("recovery.flc");
        capture_for_recovery(&mut doc, case.path())?;
        doc.save_snapshot(&path)?;
        let first = fs::metadata(&path)?.ino();
        capture_for_recovery(&mut doc, case.path())?;
        doc.save_snapshot(&path)?;
        assert_eq!(
            fs::metadata(&path)?.ino(),
            first,
            "identical snapshot rewritten"
        );
        doc.set_setup(serde_json::json!({"edited": true}));
        doc.save_snapshot(&path)?;
        assert_ne!(fs::metadata(&path)?.ino(), first);
        // A replaced file on disk is written again even when nothing changed.
        fs::write(&path, b"damaged")?;
        doc.save_snapshot(&path)?;
        assert!(Document::open(&path, Default::default()).is_ok());
        crate::document::CLOCK_OFFSET.with(|c| c.set(std::time::Duration::ZERO));
        Ok(())
    }
    /// The log (#251) grows while a case is captured and is no part of it;
    /// a link of its name is refused as any link is.
    #[test]
    fn the_log_is_not_captured() -> Result<()> {
        use crate::run_log::{LOG_FILE, PREVIOUS_LOG_FILE};
        let case = crate::test_dirs::tempdir()?;
        for name in [LOG_FILE, PREVIOUS_LOG_FILE, "log.foamRun"] {
            fs::write(case.path().join(name), "text")?;
        }
        let mut doc = Document::new("log", Default::default())?;
        capture(&mut doc, case.path())?;
        let names: Vec<_> = doc.manifest().assets.keys().collect();
        assert_eq!(names, ["case/log.foamRun"]);
        fs::remove_file(case.path().join(LOG_FILE))?;
        std::os::unix::fs::symlink("log.foamRun", case.path().join(LOG_FILE))?;
        assert!(capture(&mut doc, case.path()).is_err());
        Ok(())
    }
    #[test]
    fn relocation_keeps_all_times_and_refuses_live_capture() -> Result<()> {
        let case = crate::test_dirs::tempdir()?;
        for name in [
            "constant/polyMesh/points",
            "0/U",
            "1/U",
            "2/p",
            "log.solver",
            "system/controlDict",
        ] {
            let p = case.path().join(name);
            fs::create_dir_all(p.parent().unwrap())?;
            fs::write(p, name)?;
        }
        let mut d = Document::new("case", Default::default())?;
        capture(&mut d, case.path())?;
        let lock = RunLock::acquire(case.path())?;
        assert!(capture(&mut d, case.path()).is_err());
        drop(lock);
        let saved = crate::test_dirs::tempdir()?;
        let p = saved.path().join("moved.flc");
        d.save(&p)?;
        drop(case);
        drop(d);
        let reopened = Document::open(&p, Default::default())?;
        let restored = materialize(&reopened)?;
        assert_eq!(fs::read_to_string(restored.path().join("2/p"))?, "2/p");
        assert_eq!(reopened.manifest().assets.len(), 6);
        Ok(())
    }
}
