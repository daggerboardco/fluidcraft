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
    document.update_assets(|document| capture_locked(document, case))
}
fn capture_locked(document: &mut Document, case: &Path) -> Result<()> {
    let mut files = Vec::new();
    fn visit(root: &Path, dir: &Path, files: &mut Vec<(String, std::path::PathBuf)>) -> Result<()> {
        ensure!(files.len() < 100_000, "case entry limit");
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let relative = path.strip_prefix(root)?;
            if relative == Path::new(".fluidcraft-run.lock") {
                continue;
            }
            let ty = entry.file_type()?;
            ensure!(!ty.is_symlink(), "case links cannot be retained");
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
        document.add_file(&format!("case/{name}"), kind, path)?;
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
        let case = tempfile::tempdir()?;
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
        let saved = tempfile::tempdir()?;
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
    fn relocation_keeps_all_times_and_refuses_live_capture() -> Result<()> {
        let case = tempfile::tempdir()?;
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
        let saved = tempfile::tempdir()?;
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
