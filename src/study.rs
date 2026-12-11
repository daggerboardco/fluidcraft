//! The structure of a **Design study** (docs/adr/0006): one or more Designs,
//! each with Scenarios, and where their files live. The Study folder is
//! stored relative to the document's folder and each Case folder relative to
//! the Study folder (docs/adr/0008), so a study can be moved as a whole.
//!
//! This module only creates folders and copies plain files; it never runs
//! tools or reads case dictionaries.
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

/// The first Design's name and folder.
pub const FIRST_DESIGN: &str = "Design 1";
/// The first Scenario's name and folder.
pub const FIRST_SCENARIO: &str = "Scenario 1";
/// Longest study, Design or Scenario name, in bytes.
const NAME_BYTES: usize = 200;
/// Most Designs, and most Scenarios per Design, a document may list.
const ENTRIES: usize = 1000;
/// Most files copied when a self-contained case is moved into a new study.
const COPY_FILES: usize = 100_000;
/// The file that marks a folder as a Study folder Fluidcraft created. A
/// document is only ever used with a folder that has it, so a received
/// document cannot aim the app at any other folder.
pub const MARKER: &str = ".fluidcraft-study";
/// The marker's format version.
const MARKER_FORMAT: u32 = 1;
/// Largest marker read, in bytes.
const MARKER_BYTES: u64 = 64 * 1024;
/// Windows reserved device names, refused on every platform so a study can
/// move between systems.
const RESERVED: [&str; 30] = [
    "CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$", "COM1", "COM2", "COM3", "COM4", "COM5",
    "COM6", "COM7", "COM8", "COM9", "COM¹", "COM²", "COM³", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5",
    "LPT6", "LPT7", "LPT8", "LPT9", "LPT¹", "LPT²", "LPT³",
];

/// A Design study's structure, saved in the document.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Study {
    pub name: String,
    /// The Study folder relative to the document's folder, `/`-separated;
    /// `.` when the document is inside it. Empty until first saved.
    #[serde(default)]
    pub folder: String,
    pub designs: Vec<Design>,
}

/// One geometry in the study, with its Scenarios.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Design {
    pub name: String,
    /// Folder inside the Study folder: one path component.
    pub folder: String,
    pub scenarios: Vec<Scenario>,
    /// The Geometry row's name (#214): the imported model's display name.
    /// `None` shows "Geometry". Renaming changes only this name: it never
    /// moves a folder or changes a setting key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geometry_name: Option<String>,
}

/// One complete setup of a Design, with its own Case folder.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Scenario {
    pub name: String,
    /// Case folder inside the Design's folder: one path component.
    pub folder: String,
}

/// Why `name` cannot name a study (and its Study folder), if it cannot.
pub fn name_problem(name: &str) -> Option<&'static str> {
    let name = name.trim();
    if name.is_empty() {
        Some("Type a name for the study.")
    } else if name.len() > NAME_BYTES {
        Some("This name is too long. Use at most 200 characters.")
    } else if name == "." || name == ".." || name.ends_with('.') {
        Some("A name cannot end with a dot.")
    } else if name.chars().any(|c| {
        c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
    }) {
        Some("A name cannot contain / \\ : * ? \" < > |.")
    } else if name.chars().any(bidirectional_control) {
        Some("A name cannot contain characters that change the text direction.")
    } else if reserved(name) {
        Some("This name is reserved on Windows (such as CON, NUL, COM1 or LPT1). Choose another name.")
    } else {
        None
    }
}

/// A character that changes the direction of the text around it, so a
/// name could read differently from what it is (U+202A–U+202E and
/// U+2066–U+2069).
fn bidirectional_control(c: char) -> bool {
    matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// A Windows reserved device name, with or without an extension.
fn reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end();
    RESERVED.iter().any(|r| r.eq_ignore_ascii_case(stem))
}

/// Why a new study named `name` cannot be created in `location`, if it
/// cannot: a folder that already has files is never used.
pub fn new_study_problem(location: &Path, name: &str) -> Option<&'static str> {
    if let Some(problem) = name_problem(name) {
        return Some(problem);
    }
    if location.as_os_str().is_empty() {
        return Some("Choose a location for the study.");
    }
    if location.exists() && !location.is_dir() {
        return Some("The location is a file. Choose a folder.");
    }
    if inside_a_study(location) {
        return Some(INSIDE_A_STUDY);
    }
    let root = location.join(name.trim());
    match fs::symlink_metadata(&root) {
        Err(_) => None,
        Ok(meta) if meta.file_type().is_symlink() => {
            Some("A link with this name is already in the location. Choose another name.")
        }
        Ok(meta) if !meta.is_dir() => {
            Some("A file with this name is already in the location. Choose another name.")
        }
        Ok(_) if fs::read_dir(&root).map_or(true, |mut entries| entries.next().is_some()) => {
            Some("A folder with this name already has files. Choose another name or location.")
        }
        Ok(_) => None,
    }
}

const INSIDE_A_STUDY: &str =
    "This location is inside another study's folders, which hold only that study. Choose a location outside it.";

#[cfg(test)]
thread_local! {
    /// Run once between creating a location and rechecking it, as another
    /// program might act meanwhile.
    static BEFORE_RECHECK: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        std::cell::RefCell::new(None);
}
fn before_recheck() {
    #[cfg(test)]
    if let Some(hook) = BEFORE_RECHECK.with(|h| h.borrow_mut().take()) {
        hook();
    }
}

/// `location`, or a folder above it, holds a Study folder marker: a new
/// study there would sit inside another study's folders. A location not
/// made yet is judged by the nearest folder above it that exists; a
/// relative location is judged from the current folder.
fn inside_a_study(location: &Path) -> bool {
    match std::env::current_dir() {
        Ok(current) => inside_a_study_from(location, &current),
        Err(_) => location.is_relative() || inside_a_study_from(location, Path::new("/")),
    }
}
/// [`inside_a_study`] with `current` as the current folder.
fn inside_a_study_from(location: &Path, current: &Path) -> bool {
    let location = current.join(location);
    let Some(existing) = location
        .ancestors()
        .find(|folder| !folder.as_os_str().is_empty() && fs::symlink_metadata(folder).is_ok())
    else {
        return false;
    };
    let real = fs::canonicalize(existing).unwrap_or_else(|_| existing.to_path_buf());
    real.ancestors()
        .chain(existing.ancestors())
        .filter(|folder| !folder.as_os_str().is_empty())
        .any(|folder| exists(&folder.join(MARKER)))
}

/// The folders on the way to `location` that do not exist yet, deepest
/// first: what `create_dir_all(location)` will create.
fn missing_folders(location: &Path) -> Vec<PathBuf> {
    location
        .ancestors()
        .take_while(|folder| {
            !folder.as_os_str().is_empty() && fs::symlink_metadata(folder).is_err()
        })
        .map(Path::to_path_buf)
        .collect()
}

/// Remove `created` (deepest first), each only if still empty, after a
/// refused call: the folders it made and nothing else.
fn remove_created(created: &[PathBuf]) {
    for folder in created {
        if fs::remove_dir(folder).is_err() {
            break;
        }
    }
}

/// Why `root` cannot be used as a Study folder, if it cannot: it must be a
/// real folder (not a link) holding the marker as a regular file. Its
/// Design and Scenario folders must not be links either.
fn study_folder_problem(root: &Path, study: &Study) -> Result<()> {
    let link = || {
        anyhow::anyhow!(
            "The Study folder {} is reached through a link, so it was not used. Open the document from the study's own folder.",
            root.display()
        )
    };
    let not_study = || {
        anyhow::anyhow!(
            "The folder {} is not a Fluidcraft Study folder, so it was not used.",
            root.display()
        )
    };
    let meta = fs::symlink_metadata(root).map_err(|_| not_study())?;
    if meta.file_type().is_symlink() {
        return Err(link());
    }
    ensure!(meta.is_dir(), not_study());
    match fs::symlink_metadata(root.join(MARKER)) {
        Ok(marker) if marker.is_file() => {}
        _ => return Err(not_study()),
    }
    if let Some(design) = study.designs.first() {
        let mut path = root.join(&design.folder);
        let mut parts = vec![path.clone()];
        if let Some(scenario) = design.scenarios.first() {
            path.push(&scenario.folder);
            parts.push(path);
        }
        for part in parts {
            if fs::symlink_metadata(&part).is_ok_and(|m| m.file_type().is_symlink()) {
                return Err(link());
            }
        }
    }
    Ok(())
}

/// The Case folder a new study named `name` in `location` starts with.
pub fn first_case_folder(location: &Path, name: &str) -> PathBuf {
    location
        .join(name.trim())
        .join(FIRST_DESIGN)
        .join(FIRST_SCENARIO)
}

impl Study {
    /// The study whose first Case folder is `case`, if `case` is one:
    /// `<Study folder>/Design 1/Scenario 1`. Returns it with its Study folder.
    pub fn of_first_case_folder(case: &Path) -> Option<(Self, PathBuf)> {
        let scenario = case.file_name()?;
        let design = case.parent()?;
        let root = design.parent()?;
        if scenario != FIRST_SCENARIO || design.file_name()? != FIRST_DESIGN {
            return None;
        }
        let name = root.file_name()?.to_str()?;
        if name_problem(name).is_some() || !case.is_dir() {
            return None;
        }
        let study = Self::new(name);
        study_folder_problem(root, &study).ok()?;
        Some((study, root.to_path_buf()))
    }

    /// A study with one Design holding one Scenario.
    pub fn new(name: &str) -> Self {
        Self {
            name: name.trim().to_owned(),
            folder: String::new(),
            designs: vec![Design {
                name: FIRST_DESIGN.into(),
                folder: FIRST_DESIGN.into(),
                scenarios: vec![Scenario {
                    name: FIRST_SCENARIO.into(),
                    folder: FIRST_SCENARIO.into(),
                }],
                geometry_name: None,
            }],
        }
    }

    /// Create the Study folder `location/name` and the first Case folder
    /// inside it. Refuses a folder that already has files. Returns the
    /// study and its Study folder.
    pub fn create(location: &Path, name: &str) -> Result<(Self, PathBuf)> {
        if let Some(problem) = new_study_problem(location, name) {
            bail!("{problem}");
        }
        let study = Self::new(name);
        let root = location.join(&study.name);
        let created = missing_folders(location);
        fs::create_dir_all(location)
            .with_context(|| format!("creating the location {}", location.display()))?;
        before_recheck();
        // Another program may have made a study here meanwhile.
        if inside_a_study(location) {
            remove_created(&created);
            bail!(INSIDE_A_STUDY);
        }
        match fs::create_dir(&root) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            created => {
                created.with_context(|| format!("creating the Study folder {}", root.display()))?
            }
        }
        // Another program may have put a link or files there meanwhile.
        ensure!(
            !fs::symlink_metadata(&root)?.file_type().is_symlink(),
            "A link with this name is already in the location. Choose another name."
        );
        ensure!(
            fs::read_dir(&root)?.next().is_none(),
            "A folder with this name already has files. Choose another name or location."
        );
        study.fill(&root, &format!("{}.flc", study.name))?;
        Ok((study, root))
    }

    /// Make the first Case folder and the marker inside `root`. The marker
    /// records `document` (stored as in the marker: `<name>.flc` or
    /// `../<name>.flc`) as the study's document, not yet saved, so no other
    /// document can claim the study before its first save.
    fn fill(&self, root: &Path, document: &str) -> Result<()> {
        ensure!(
            stored_form(document).is_some(),
            "The document name {document} cannot be used: a study's document is named <name>.flc, and the name before .flc cannot be only dots."
        );
        let case = self.case_folder(root);
        fs::create_dir_all(&case)
            .with_context(|| format!("creating the Case folder {}", case.display()))?;
        let marker = serde_json::json!({
            "format": MARKER_FORMAT,
            "name": self.name,
            "document": document,
            "saved": false,
        });
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(root.join(MARKER))
            .context("writing the Study folder marker")?;
        std::io::Write::write_all(&mut file, marker.to_string().as_bytes())?;
        Ok(())
    }

    /// Create a study named `name` in `location` and copy the regular files
    /// of `case` (if it is a folder) into its first Case folder. Used when a
    /// self-contained document (an example or template copy) is first saved
    /// as `document`, a file name in `location`: the marker records it, so
    /// a retry after a failed write saves to the same place.
    /// The study is built in a hidden folder beside it and renamed into
    /// place, so a failure leaves nothing behind.
    pub fn adopt(
        case: &Path,
        location: &Path,
        name: &str,
        document: &str,
    ) -> Result<(Self, PathBuf)> {
        if let Some(problem) = new_study_problem(location, name) {
            // Inside another study: say which one.
            if problem == INSIDE_A_STUDY && location.is_dir() {
                adoption_problem(location, document)?;
            }
            bail!("{problem}");
        }
        let study = Self::new(name);
        let root = location.join(&study.name);
        let created = missing_folders(location);
        fs::create_dir_all(location)
            .with_context(|| format!("creating the location {}", location.display()))?;
        before_recheck();
        // Another program may have made a study here meanwhile.
        if let Err(problem) = adoption_problem(location, document) {
            remove_created(&created);
            return Err(problem);
        }
        if inside_a_study(location) {
            remove_created(&created);
            bail!(INSIDE_A_STUDY);
        }
        let staging = Staging::new(location)?;
        study.fill(&staging.0, &format!("../{document}"))?;
        if case.is_dir() {
            let mut copied = 0;
            copy_files(case, case, &study.case_folder(&staging.0), &mut copied)?;
        }
        // An empty folder of that name may be there already: it is replaced.
        match fs::symlink_metadata(&root) {
            Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => fs::remove_dir(&root)
                .map_err(|_| {
                    anyhow::anyhow!(
                        "A folder with this name already has files. Choose another name or location."
                    )
                })?,
            Ok(_) => bail!("A file or link with this name is already in the location. Choose another name."),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        fs::rename(&staging.0, &root)
            .with_context(|| format!("creating the Study folder {}", root.display()))?;
        std::mem::forget(staging);
        Ok((study, root))
    }

    /// Where Save writes this study's one document: the one recorded in the
    /// marker of its Study folder `root`, unless it was saved and is gone
    /// (moved or deleted) or, beside the folder, is another study's
    /// document; then, as without a record, the default
    /// `<Study folder>/<name>.flc`.
    pub fn document(&self, root: &Path) -> Result<PathBuf> {
        let recorded = marker_document(root, &read_marker(root)?)?;
        Ok(if !recorded.saved || claimed(root, &recorded) {
            recorded.path
        } else {
            root.join(format!("{}.flc", self.name))
        })
    }

    /// Record `document` as this study's one document, saved, in the marker
    /// of its Study folder `root`, relative to the folder so the study moves
    /// as a whole. Refused, naming both, when the marker names another
    /// document that exists.
    pub fn record_document(root: &Path, document: &Path) -> Result<()> {
        check_document(root, document)?;
        let mut marker = read_marker(root)?;
        let stored = stored_document(root, document)?;
        if marker.get("document").and_then(|d| d.as_str()) == Some(stored.as_str())
            && marker.get("saved") == Some(&serde_json::Value::Bool(true))
        {
            return Ok(());
        }
        let object = marker
            .as_object_mut()
            .context("the Study folder marker is not readable")?;
        object.insert("document".into(), stored.into());
        object.insert("saved".into(), true.into());
        // Written beside the marker and renamed over it, so it is never
        // left half written.
        let temporary = root.join(format!("{MARKER}.{}.tmp", std::process::id()));
        let written = (|| -> Result<()> {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)?;
            std::io::Write::write_all(&mut file, marker.to_string().as_bytes())?;
            file.sync_all()?;
            fs::rename(&temporary, root.join(MARKER))?;
            Ok(())
        })();
        if written.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        written.context("recording the document in the Study folder marker")
    }

    /// The active Scenario's Case folder: the first Design's first Scenario.
    pub fn case_folder(&self, root: &Path) -> PathBuf {
        match self.designs.first() {
            Some(design) => {
                let path = root.join(&design.folder);
                match design.scenarios.first() {
                    Some(scenario) => path.join(&scenario.folder),
                    None => path,
                }
            }
            None => root.to_path_buf(),
        }
    }

    /// The active Scenario's Case folder relative to the Study folder
    /// (`Design 1/Scenario 1`): how simulation history refers to it, by
    /// reference instead of a copy in the document.
    pub fn case_reference(&self) -> Option<String> {
        let design = self.designs.first()?;
        let scenario = design.scenarios.first()?;
        Some(format!("{}/{}", design.folder, scenario.folder))
    }

    /// The Case folder in Study folder `root` that `reference` (from
    /// `case_reference`) names, if it names the active Scenario's.
    pub fn referenced_case(&self, root: &Path, reference: &str) -> Option<PathBuf> {
        (self.case_reference()?.as_str() == reference).then(|| self.case_folder(root))
    }

    /// This study with its Study folder `root` stored relative to the
    /// folder that holds `document`.
    /// The record is checked as on open, so a document is never written
    /// with a record that could not be reopened.
    pub fn located(&self, document: &Path, root: &Path) -> Result<Self> {
        let base = document_folder(document);
        let base = fs::canonicalize(base)
            .with_context(|| format!("finding the document's folder {}", base.display()))?;
        let root = fs::canonicalize(root)
            .with_context(|| format!("finding the Study folder {}", root.display()))?;
        let folder = relative(&base, &root)?;
        let located = Self {
            folder,
            ..self.clone()
        };
        located.validate().context(
            "the path from the document to its Study folder cannot be stored; save the document inside its Study folder",
        )?;
        Ok(located)
    }

    /// The Study folder of this study saved as `document`, checked before
    /// use. A folder without the marker, or one reached through a link, is
    /// refused.
    pub fn open_root(&self, document: &Path) -> Result<StudyFolder> {
        let root = self.root(document)?;
        // Each step from the document's folder is a real folder, not a link.
        let mut path = document_folder(document).to_path_buf();
        for part in self.folder.split('/') {
            path.push(part);
            if part == "." || part == ".." {
                continue;
            }
            match fs::symlink_metadata(&path) {
                Ok(meta) if meta.file_type().is_symlink() => bail!(
                    "The Study folder {} is reached through a link, so it was not used. Open the document from the study's own folder.",
                    root.display()
                ),
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    return Ok(StudyFolder::Missing(root))
                }
                Err(e) => return Err(e.into()),
            }
        }
        let case = self.case_folder(&root);
        if fs::symlink_metadata(&case).is_err() {
            // A folder that is not a Study folder is missing, as for a
            // document copied away from its study; nothing in it is used.
            // A Study folder without its Case folder says which is gone.
            return Ok(match study_folder_problem(&root, self) {
                Ok(()) => StudyFolder::CaseMissing { root, case },
                Err(_) => StudyFolder::Missing(root),
            });
        }
        study_folder_problem(&root, self)?;
        Ok(if case.is_dir() {
            check_case_folder(&case)?;
            StudyFolder::Found(root)
        } else {
            StudyFolder::CaseMissing { root, case }
        })
    }

    /// The Study folder of this study saved as `document`, without `.`
    /// steps (`Bend`, not `Bend/.`), so messages name it plainly.
    pub fn root(&self, document: &Path) -> Result<PathBuf> {
        self.validate()?;
        ensure!(
            !self.folder.is_empty(),
            "the study has no saved Study folder"
        );
        let mut root = document_folder(document).to_path_buf();
        for part in self.folder.split('/').filter(|part| *part != ".") {
            root.push(part);
        }
        Ok(root)
    }

    /// Admission check of a saved record: names and folders are plain, and
    /// the Study folder is a relative path.
    pub fn validate(&self) -> Result<()> {
        ensure!(
            name_problem(&self.name).is_none(),
            "invalid design study name"
        );
        ensure!(
            !self.designs.is_empty() && self.designs.len() <= ENTRIES,
            "a design study needs at least one Design"
        );
        if !self.folder.is_empty() {
            ensure!(
                self.folder.len() <= 4096
                    && (self.folder == "."
                        || self
                            .folder
                            .split('/')
                            .all(|part| part == ".." || plain_component(part))),
                "invalid Study folder path"
            );
        }
        for design in &self.designs {
            ensure!(
                name_problem(&design.name).is_none() && plain_folder(&design.folder),
                "invalid Design record"
            );
            ensure!(
                !design.scenarios.is_empty() && design.scenarios.len() <= ENTRIES,
                "a Design needs at least one Scenario"
            );
            for scenario in &design.scenarios {
                ensure!(
                    name_problem(&scenario.name).is_none() && plain_folder(&scenario.folder),
                    "invalid Scenario record"
                );
            }
        }
        Ok(())
    }
}

/// The marker of Study folder `root`, a JSON object.
fn read_marker(root: &Path) -> Result<serde_json::Value> {
    let path = root.join(MARKER);
    let meta = fs::symlink_metadata(&path).context("reading the Study folder marker")?;
    ensure!(
        meta.is_file() && meta.len() <= MARKER_BYTES,
        "The folder {} is not a Fluidcraft Study folder.",
        root.display()
    );
    let marker: serde_json::Value = serde_json::from_slice(&fs::read(&path)?)
        .with_context(|| format!("the Study folder marker in {} is damaged", root.display()))?;
    ensure!(
        marker.is_object(),
        "the Study folder marker in {} is damaged",
        root.display()
    );
    Ok(marker)
}

/// Where a saved study's Study folder is, as checked by `Study::open_root`.
#[derive(Debug, PartialEq, Eq)]
pub enum StudyFolder {
    /// The Study folder, with its Case folder.
    Found(PathBuf),
    /// No Study folder there (or a folder that is not one, holding no Case
    /// folder): the document was moved away from its study.
    Missing(PathBuf),
    /// The Study folder is there, but its Case folder is not.
    CaseMissing { root: PathBuf, case: PathBuf },
}

/// The document file name and whether it is beside the Study folder, for a
/// document stored in a marker: only the forms Fluidcraft writes,
/// `<name>.flc` inside the Study folder or `../<name>.flc` beside it.
fn stored_form(stored: &str) -> Option<(bool, &str)> {
    let (beside, file) = match stored.strip_prefix("../") {
        Some(file) => (true, file),
        None => (false, stored),
    };
    document_file_name(file).then_some((beside, file))
}

/// A document file name Fluidcraft records: one plain path component
/// ending in `.flc`, with no separator of any platform.
fn document_file_name(file: &str) -> bool {
    file.strip_suffix(".flc")
        .is_some_and(|stem| !stem.chars().all(|c| c == '.'))
        && plain_component(file)
        && !file.contains(['/', '\\'])
}

/// Something is at `path` (a file, folder or link).
fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// The document a Study folder's marker records.
struct Recorded {
    path: PathBuf,
    /// Written at least once; a marker written before this flag records
    /// only saved documents.
    saved: bool,
    /// Beside the Study folder (`../<name>.flc`), not inside it.
    beside: bool,
}

/// The document `marker` of Study folder `root` records. A marker that does
/// not name it as Fluidcraft writes it, or names none, is damaged.
fn marker_document(root: &Path, marker: &serde_json::Value) -> Result<Recorded> {
    let damaged = || {
        anyhow::anyhow!(
            "The Study folder marker in {} is damaged: it does not name the study's document as <name>.flc inside the Study folder or ../<name>.flc beside it, so the study's document is not known. Nothing was opened or saved.",
            root.display()
        )
    };
    let stored = marker.get("document").ok_or_else(damaged)?;
    let (beside, file) = stored.as_str().and_then(stored_form).ok_or_else(damaged)?;
    let saved = marker
        .get("saved")
        .map_or(Some(true), serde_json::Value::as_bool)
        .ok_or_else(damaged)?;
    // From the real Study folder, so `..` steps out of the folder itself.
    let mut path = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    if beside {
        ensure!(path.pop(), damaged());
    }
    path.push(file);
    Ok(Recorded {
        path,
        saved,
        beside,
    })
}

/// The recorded document is there and is this study's: a document beside
/// the Study folder counts only if its own study record points back to
/// `root`, so a marker cannot hand another study's document to this one.
fn claimed(root: &Path, recorded: &Recorded) -> bool {
    exists(&recorded.path) && (!recorded.beside || points_back(&recorded.path, root))
}

/// `document`'s study record names the Study folder `root`.
fn points_back(document: &Path, root: &Path) -> bool {
    let Ok(Some(study)) = crate::document::Document::read_study(document, Default::default())
    else {
        return false;
    };
    let canonical = |p: &Path| fs::canonicalize(p).ok();
    study
        .root(document)
        .ok()
        .and_then(|found| canonical(&found))
        .is_some_and(|found| Some(found) == canonical(root))
}

/// The document recorded in the marker of Study folder `root`, saved or not.
pub fn recorded_document(root: &Path) -> Result<PathBuf> {
    Ok(marker_document(root, &read_marker(root)?)?.path)
}

/// The study's saved document, if it is there and is this study's (see
/// `claimed`): the document Open Recent opens for the Study folder `root`.
pub fn study_document(root: &Path) -> Result<Option<PathBuf>> {
    let recorded = marker_document(root, &read_marker(root)?)?;
    Ok((claimed(root, &recorded) && recorded.path.is_file()).then_some(recorded.path))
}

/// Refuse saving `document` for the study in `root` when its marker names
/// another document that is there and is this study's: a study has exactly
/// one document, so two documents never share a Study folder
/// (docs/adr/0008). A recorded document that is gone (renamed, moved or
/// never saved) gives way. `document` must be inside the Study folder or
/// beside it.
pub fn check_document(root: &Path, document: &Path) -> Result<()> {
    stored_document(root, document)?;
    let recorded = marker_document(root, &read_marker(root)?)?;
    if !same_document(&recorded.path, document) && claimed(root, &recorded) {
        return Err(OtherDocument {
            recorded: recorded.path,
            document: document.to_path_buf(),
        }
        .into());
    }
    Ok(())
}

/// Refuse opening `document`, whose study is named `name`, with the study
/// in `root` when the marker names another document. A document renamed
/// or moved (inside the Study folder or beside it) is accepted while the
/// recorded one is gone, if the study was saved and has the same name; its
/// next Save records it. A study never saved cannot be claimed.
pub fn check_opened(root: &Path, document: &Path, name: &str) -> Result<()> {
    let marker = read_marker(root)?;
    let recorded = marker_document(root, &marker)?;
    if same_document(&recorded.path, document) {
        return Ok(());
    }
    let renamed = recorded.saved
        && !claimed(root, &recorded)
        && marker.get("name").and_then(|n| n.as_str()) == Some(name)
        && stored_document(root, document).is_ok();
    if renamed {
        Ok(())
    } else {
        Err(OtherDocument {
            recorded: recorded.path,
            document: document.to_path_buf(),
        }
        .into())
    }
}

/// A document that is not the one its Study folder's marker records.
#[derive(Debug)]
pub struct OtherDocument {
    /// The study's own document, from the marker.
    pub recorded: PathBuf,
    /// The document that was refused.
    pub document: PathBuf,
}

impl std::fmt::Display for OtherDocument {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "This study's document is {}, not {}. A study has one document.",
            self.recorded.display(),
            self.document.display()
        )
    }
}

impl std::error::Error for OtherDocument {}

/// `a` and `b` name the same document: the same file name in the same
/// folder (the file itself may not exist yet).
pub fn same_document(a: &Path, b: &Path) -> bool {
    let folder = |p: &Path| {
        let folder = document_folder(p);
        fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf())
    };
    a.file_name() == b.file_name() && folder(a) == folder(b)
}

/// `document` as stored in the marker of `root`: `<name>.flc` inside the
/// Study folder or `../<name>.flc` beside it. Any other place is refused.
fn stored_document(root: &Path, document: &Path) -> Result<String> {
    let file = document
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| document_file_name(n))
        .with_context(|| {
            format!(
                "{} cannot be this study's document: a study's document is named <name>.flc",
                document.display()
            )
        })?;
    let root = fs::canonicalize(root)
        .with_context(|| format!("finding the Study folder {}", root.display()))?;
    let folder = document_folder(document);
    let folder = fs::canonicalize(folder)
        .with_context(|| format!("finding the document's folder {}", folder.display()))?;
    if folder == root {
        Ok(file.to_owned())
    } else if root.parent() == Some(folder.as_path()) {
        Ok(format!("../{file}"))
    } else {
        bail!(
            "{} cannot be this study's document: a study's document is saved inside its Study folder {} or beside it.",
            document.display(),
            root.display()
        )
    }
}

/// One stored path component naming a folder: not empty, not dots only,
/// with no NUL and no path separator of this platform (and no drive colon
/// on Windows). `:` and `\\` are ordinary characters elsewhere.
fn plain_component(part: &str) -> bool {
    !part.is_empty()
        && !part.chars().all(|c| c == '.')
        && !part.contains('\0')
        && !part.chars().any(std::path::is_separator)
        && !(cfg!(windows) && part.contains(':'))
}

/// A hidden folder beside a new Study folder, removed unless renamed.
struct Staging(PathBuf);

impl Staging {
    fn new(location: &Path) -> Result<Self> {
        for n in 0..1000u32 {
            let path = location.join(format!(".fluidcraft-new-study-{}-{n}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => {
                    return Err(e)
                        .with_context(|| format!("creating a folder in {}", location.display()))
                }
            }
        }
        bail!("no free name for a new folder in {}", location.display())
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// One plain path component, exactly as stored: a leading or trailing
/// space is refused, not trimmed.
fn plain_folder(folder: &str) -> bool {
    folder.trim() == folder
        && name_problem(folder).is_none()
        && matches!(
            Path::new(folder).components().collect::<Vec<_>>()[..],
            [Component::Normal(_)]
        )
}

fn document_folder(document: &Path) -> &Path {
    document
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

/// `target` relative to `base`, both absolute and canonical, `/`-separated.
fn relative(base: &Path, target: &Path) -> Result<String> {
    let base: Vec<_> = base.components().collect();
    let target: Vec<_> = target.components().collect();
    // Different roots (drives) have no relative path.
    ensure!(
        base.first() == target.first(),
        "the Study folder and the document are on different drives; save the document beside its Study folder"
    );
    let common = base.iter().zip(&target).take_while(|(a, b)| a == b).count();
    let mut parts: Vec<String> = vec!["..".into(); base.len() - common];
    for part in &target[common..] {
        let part = part.as_os_str();
        parts.push(
            part.to_str()
                .with_context(|| {
                    format!(
                        "the folder name {} on the way to the Study folder is not valid UTF-8, so the path to it cannot be stored; rename the folder or save the document inside its Study folder",
                        part.to_string_lossy()
                    )
                })?
                .to_owned(),
        );
    }
    Ok(if parts.is_empty() {
        ".".into()
    } else {
        parts.join("/")
    })
}

fn copy_files(root: &Path, dir: &Path, target: &Path, copied: &mut usize) -> Result<()> {
    walk_case(root, dir, copied, &mut |path, relative, folder| {
        let destination = target.join(relative);
        if folder {
            fs::create_dir_all(&destination)?;
        } else {
            fs::copy(path, &destination)?;
        }
        Ok(())
    })
}

/// Visit what case folder `root` holds below `dir`, each folder before its
/// contents, with its path relative to `root` and whether it is a folder.
/// The same rule for copying a case and for using one: lock files are
/// skipped, a link or a file that is not a regular file is refused (naming
/// it), and at most `COPY_FILES` files are visited.
fn walk_case(
    root: &Path,
    dir: &Path,
    files: &mut usize,
    visit: &mut dyn FnMut(&Path, &Path, bool) -> Result<()>,
) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let relative = path.strip_prefix(root)?;
        if relative
            .to_str()
            .is_some_and(|n| n.starts_with(crate::reports::LOCK_FILE))
        {
            continue;
        }
        let ty = entry.file_type()?;
        ensure!(
            !ty.is_symlink(),
            "the case holds a link, {}. Links are not used in a Case folder: replace it with the file or folder it points to.",
            relative.display()
        );
        if ty.is_dir() {
            visit(&path, relative, true)?;
            walk_case(root, &path, files, visit)?;
        } else {
            ensure!(
                ty.is_file(),
                "the case holds {}, which is not a regular file",
                relative.display()
            );
            *files += 1;
            ensure!(
                *files <= COPY_FILES,
                "the case holds more than {COPY_FILES} files"
            );
            visit(&path, relative, false)?;
        }
    }
    Ok(())
}

/// Refuse using the Case folder `case` when anything in it is a link (or
/// not a regular file or folder), naming the first one, so a study cannot
/// lead the app to files outside it. Checked on open, recovery and Open
/// Recent.
pub fn check_case_folder(case: &Path) -> Result<()> {
    let mut files = 0;
    walk_case(case, case, &mut files, &mut |_, _, _| Ok(()))
        .map_err(|e| anyhow::anyhow!("The Case folder {} was not used: {e:#}", case.display()))
}

/// Refuse the first save of a self-contained copy as `document` in
/// `location` when that would put a new study inside another study's
/// folders, or write over a document a study records.
pub fn adoption_problem(location: &Path, document: &str) -> Result<()> {
    let location = fs::canonicalize(location)
        .with_context(|| format!("finding the folder {}", location.display()))?;
    for folder in location.ancestors() {
        if exists(&folder.join(MARKER)) {
            bail!(
                "The copy was not saved: {} is inside the study in {}, whose folders hold only that study. Choose a folder outside it.",
                location.display(),
                folder.display()
            );
        }
    }
    let chosen = location.join(document);
    // A study's document beside its Study folder: one of the folders here.
    for entry in fs::read_dir(&location)?.take(ENTRIES * 10) {
        let Ok(entry) = entry else { continue };
        if !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let root = entry.path();
        let recorded = read_marker(&root).and_then(|marker| marker_document(&root, &marker));
        if let Ok(recorded) = recorded {
            if same_document(&recorded.path, &chosen) {
                bail!(
                    "The copy was not saved: {} is the document of the study in {}. Choose another file name.",
                    chosen.display(),
                    root.display()
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_study_has_one_design_with_one_case_folder() -> Result<()> {
        let location = crate::test_dirs::tempdir()?;
        let (study, root) = Study::create(location.path(), " Pipe bend ")?;
        assert_eq!(study.name, "Pipe bend");
        assert_eq!(root, location.path().join("Pipe bend"));
        assert_eq!(study.designs.len(), 1);
        assert_eq!(study.designs[0].name, "Design 1");
        assert_eq!(study.designs[0].scenarios.len(), 1);
        assert_eq!(study.designs[0].scenarios[0].name, "Scenario 1");
        let case = study.case_folder(&root);
        assert_eq!(case, root.join("Design 1").join("Scenario 1"));
        assert!(case.is_dir());
        assert_eq!(case, first_case_folder(location.path(), " Pipe bend "));
        Ok(())
    }

    #[test]
    fn a_folder_with_files_is_refused_and_an_empty_one_is_used() -> Result<()> {
        let location = crate::test_dirs::tempdir()?;
        fs::create_dir(location.path().join("Used"))?;
        fs::write(location.path().join("Used/notes.txt"), "keep")?;
        let refused = Study::create(location.path(), "Used").unwrap_err();
        assert!(
            refused.to_string().contains("already has files"),
            "{refused}"
        );
        assert_eq!(
            fs::read_to_string(location.path().join("Used/notes.txt"))?,
            "keep"
        );
        assert_eq!(fs::read_dir(location.path().join("Used"))?.count(), 1);
        fs::create_dir(location.path().join("Empty"))?;
        assert!(Study::create(location.path(), "Empty").is_ok());
        fs::write(location.path().join("File"), "x")?;
        assert!(new_study_problem(location.path(), "File")
            .unwrap()
            .contains("file"));
        // A location that does not exist yet is created.
        assert!(Study::create(&location.path().join("new/place"), "Fresh").is_ok());
        Ok(())
    }

    /// A new study is never made inside another study's folders: not in
    /// its Case folder, not beside its Designs, not anywhere below it.
    #[test]
    fn a_new_study_is_never_made_inside_another_study() -> Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let (_, outer) = Study::create(place.path(), "Outer")?;
        for (location, name) in [
            (outer.join("Design 1/Scenario 1"), "Inner"),
            (outer.clone(), "Design 2"),
            (outer.join("Design 1/not yet/made"), "Deep"),
        ] {
            let problem = new_study_problem(&location, name).expect("refused");
            assert!(problem.contains("inside another study"), "{problem}");
            let refused = Study::create(&location, name).unwrap_err().to_string();
            assert!(refused.contains("inside another study"), "{refused}");
            assert!(!location.join(name).exists());
        }
        assert!(!outer.join("Design 1/not yet").exists());
        // Beside the study is fine.
        assert_eq!(new_study_problem(place.path(), "Neighbour"), None);
        Ok(())
    }

    /// A relative location not made yet is judged against the current
    /// folder.
    #[test]
    fn a_relative_location_not_made_yet_is_judged_from_the_current_folder() -> Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let (_, outer) = Study::create(place.path(), "Outer")?;
        let current = outer.join("Design 1/Scenario 1");
        assert!(inside_a_study_from(Path::new("not yet/made"), &current));
        assert!(inside_a_study_from(Path::new("."), &current));
        assert!(!inside_a_study_from(
            Path::new("not yet/made"),
            place.path()
        ));
        Ok(())
    }

    /// Everything below `place`, to check what a refused call leaves.
    fn made(place: &Path) -> Result<Vec<PathBuf>> {
        let mut found = Vec::new();
        let mut stack = vec![place.to_path_buf()];
        while let Some(folder) = stack.pop() {
            for entry in fs::read_dir(&folder)? {
                let path = entry?.path();
                if path.is_dir() {
                    stack.push(path.clone());
                }
                found.push(path);
            }
        }
        found.sort();
        Ok(found)
    }

    /// A study made meanwhile above a new location is found by the
    /// recheck after the location is created, and the refused call
    /// removes exactly the folders it created.
    #[test]
    fn a_failed_recheck_removes_exactly_the_folders_it_created() -> Result<()> {
        let place = crate::test_dirs::tempdir()?;
        fs::create_dir(place.path().join("kept"))?;
        fs::write(place.path().join("kept/notes.txt"), "keep")?;
        let before = made(place.path())?;
        let marker = place.path().join(MARKER);
        let simulate = |marker: PathBuf| {
            BEFORE_RECHECK.with(|h| {
                *h.borrow_mut() = Some(Box::new(move || fs::write(marker, "{}").unwrap()));
            });
        };
        simulate(marker.clone());
        let refused = Study::create(&place.path().join("kept/a/b"), "New").unwrap_err();
        assert!(
            refused.to_string().contains("inside another study"),
            "{refused}"
        );
        fs::remove_file(&marker)?;
        assert_eq!(made(place.path())?, before);
        let case = crate::test_dirs::tempdir()?;
        simulate(marker.clone());
        let refused = Study::adopt(
            case.path(),
            &place.path().join("kept/a/b"),
            "New",
            "New.flc",
        )
        .unwrap_err();
        assert!(
            refused.to_string().contains("inside the study"),
            "{refused}"
        );
        fs::remove_file(&marker)?;
        assert_eq!(made(place.path())?, before);
        Ok(())
    }

    /// `adopt` rechecks with the same test as `create`: a study made
    /// meanwhile in a folder above the location as written (here reached
    /// through a link) refuses it, and nothing is left behind.
    #[cfg(unix)]
    #[test]
    fn adopt_rechecks_the_location_as_written() -> Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let elsewhere = crate::test_dirs::tempdir()?;
        let through = place.path().join("through");
        fs::create_dir(&through)?;
        std::os::unix::fs::symlink(elsewhere.path(), through.join("link"))?;
        let marker = through.join(MARKER);
        let hook = marker.clone();
        BEFORE_RECHECK.with(|h| {
            *h.borrow_mut() = Some(Box::new(move || fs::write(hook, "{}").unwrap()));
        });
        let case = crate::test_dirs::tempdir()?;
        let refused =
            Study::adopt(case.path(), &through.join("link/a"), "New", "New.flc").unwrap_err();
        assert!(
            refused.to_string().contains("inside another study"),
            "{refused}"
        );
        assert_eq!(fs::read_dir(elsewhere.path())?.count(), 0);
        Ok(())
    }

    #[test]
    fn names_that_cannot_be_folders_are_refused() {
        for name in ["", "  ", ".", "..", "a/b", r"a\b", "a:b", "end.", "ta\tb"] {
            assert!(name_problem(name).is_some(), "{name:?}");
        }
        assert!(name_problem(&"x".repeat(201)).is_some());
        for name in ["Study 1", "Pipe – bend", "Ölkühler"] {
            assert_eq!(name_problem(name), None, "{name:?}");
        }
    }

    #[test]
    fn windows_reserved_names_are_refused_everywhere() {
        for name in [
            "CON",
            "prn",
            "Aux",
            "nul.txt",
            "COM1",
            "com9.flc",
            "LPT1",
            "lpt9.tar.gz",
        ] {
            assert!(
                name_problem(name).is_some_and(|p| p.contains("reserved")),
                "{name:?}"
            );
        }
        for name in ["CONSOLE", "Comet", "COM10", "LPT", "nullable", "my CON"] {
            assert_eq!(name_problem(name), None, "{name:?}");
        }
    }

    #[test]
    fn stored_folder_paths_are_checked_by_component() {
        let with = |folder: &str| Study {
            folder: folder.into(),
            ..Study::new("Study")
        };
        for good in [".", "Study", "../Study", "../../a/Study", "a b/Study"] {
            assert!(with(good).validate().is_ok(), "{good:?}");
        }
        for bad in [
            "/abs", "a//b", "a/./b", "./a", "...", "a/.../b", "a/", "a\0b",
        ] {
            assert!(with(bad).validate().is_err(), "{bad:?}");
        }
        // `:` and `\\` are ordinary characters except on Windows.
        for name in ["a:b", r"a\b"] {
            assert_eq!(with(name).validate().is_ok(), !cfg!(windows), "{name:?}");
        }
    }

    /// `located` refuses a record that could not be reopened.
    #[cfg(unix)]
    #[test]
    fn a_record_that_could_not_be_reopened_is_never_located() -> Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let dots = place.path().join("...");
        let (study, root) = Study::create(&dots, "Study")?;
        fs::create_dir(place.path().join("docs"))?;
        let error = study
            .located(&place.path().join("docs/a.flc"), &root)
            .unwrap_err();
        assert!(
            format!("{error:#}").contains("cannot be stored"),
            "{error:#}"
        );
        // Inside its Study folder it is fine.
        assert_eq!(study.located(&root.join("a.flc"), &root)?.folder, ".");
        Ok(())
    }

    #[test]
    fn a_new_study_folder_is_marked_and_only_marked_folders_are_used() -> Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let (study, root) = Study::create(place.path(), "Marked")?;
        let marker: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(root.join(MARKER))?)?;
        assert_eq!(
            marker,
            serde_json::json!({"format": 1, "name": "Marked", "document": "Marked.flc", "saved": false})
        );
        let document = place.path().join("Marked.flc");
        let saved = study.located(&document, &root)?;
        assert_eq!(
            saved.open_root(&document)?,
            StudyFolder::Found(place.path().join("Marked"))
        );
        // Without the marker the folder is refused, naming it.
        fs::remove_file(root.join(MARKER))?;
        let error = saved.open_root(&document).unwrap_err().to_string();
        assert!(error.contains("not a Fluidcraft Study folder"), "{error}");
        assert!(error.contains("Marked"), "{error}");
        assert_eq!(Study::of_first_case_folder(&study.case_folder(&root)), None);
        // A marker that is a folder is no marker.
        fs::create_dir(root.join(MARKER))?;
        assert!(saved.open_root(&document).is_err());
        // A missing Study folder is reported as missing, not refused.
        let gone = Study {
            folder: "Gone".into(),
            ..study
        };
        assert_eq!(
            gone.open_root(&document)?,
            StudyFolder::Missing(place.path().join("Gone"))
        );
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn study_folders_reached_through_links_are_refused() -> Result<()> {
        use std::os::unix::fs::symlink;
        let place = crate::test_dirs::tempdir()?;
        let (study, root) = Study::create(place.path(), "Real")?;
        // A document whose record names a link to the real folder.
        symlink(&root, place.path().join("Link"))?;
        let linked = Study {
            folder: "Link".into(),
            ..study.clone()
        };
        let document = place.path().join("a.flc");
        let error = linked.open_root(&document).unwrap_err().to_string();
        assert!(error.contains("through a link"), "{error}");
        // A link on the way there.
        symlink(place.path(), place.path().join("Up"))?;
        let through = Study {
            folder: "Up/Real".into(),
            ..study.clone()
        };
        assert!(through.open_root(&document).is_err());
        // A linked Case folder.
        let other = crate::test_dirs::tempdir()?;
        fs::remove_dir(study.case_folder(&root))?;
        symlink(other.path(), study.case_folder(&root))?;
        let direct = Study {
            folder: "Real".into(),
            ..study
        };
        assert!(direct.open_root(&document).is_err());
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_new_study_never_follows_a_link_of_its_name() -> Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let elsewhere = crate::test_dirs::tempdir()?;
        std::os::unix::fs::symlink(elsewhere.path(), place.path().join("Linked"))?;
        let error = Study::create(place.path(), "Linked").unwrap_err();
        assert!(error.to_string().contains("link"), "{error}");
        assert_eq!(fs::read_dir(elsewhere.path())?.count(), 0);
        Ok(())
    }

    /// A first save that fails leaves no half-made study, and a retry works.
    #[cfg(unix)]
    #[test]
    fn a_failed_adoption_leaves_nothing_and_a_retry_succeeds() -> Result<()> {
        let case = crate::test_dirs::tempdir()?;
        fs::create_dir_all(case.path().join("system"))?;
        fs::write(case.path().join("system/controlDict"), "dict")?;
        let link = case.path().join("system/linked");
        std::os::unix::fs::symlink("/", &link)?;
        let place = crate::test_dirs::tempdir()?;
        let error = Study::adopt(case.path(), place.path(), "Copy", "Copy.flc").unwrap_err();
        assert!(error.to_string().contains("system/linked"), "{error}");
        assert_eq!(fs::read_dir(place.path())?.count(), 0, "left behind");
        fs::remove_file(&link)?;
        let (study, root) = Study::adopt(case.path(), place.path(), "Copy", "Copy.flc")?;
        assert_eq!(
            fs::read_to_string(study.case_folder(&root).join("system/controlDict"))?,
            "dict"
        );
        assert!(root.join(MARKER).is_file());
        assert_eq!(fs::read_dir(place.path())?.count(), 1);
        // An empty folder of that name is replaced; one with files is not.
        fs::create_dir(place.path().join("Empty"))?;
        Study::adopt(case.path(), place.path(), "Empty", "Empty.flc")?;
        assert!(place.path().join("Empty").join(MARKER).is_file());
        Ok(())
    }

    /// The marker records one document relative to the Study folder;
    /// another is refused naming both, and a record that could reach
    /// anywhere else is not used.
    #[test]
    fn the_marker_records_one_document_relative_to_the_study_folder() -> Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let (study, root) = Study::create(place.path(), "One")?;
        assert_eq!(study.document(&root)?, root.join("One.flc"));
        // Recorded, not yet saved: Save writes it; another may replace it.
        assert_eq!(
            recorded_document(&root)?,
            fs::canonicalize(&root)?.join("One.flc")
        );
        Study::record_document(&root, &place.path().join("One.flc"))?;
        // Saved: another document is refused while it exists (beside the
        // folder, while its own record points back to the study).
        let one = place.path().join("One.flc");
        let mut document = crate::document::Document::new("One", Default::default())?;
        document.set_study(Some(study.located(&one, &root)?));
        document.save(&one)?;
        let canonical = fs::canonicalize(place.path())?;
        assert_eq!(recorded_document(&root)?, canonical.join("One.flc"));
        let error = Study::record_document(&root, &root.join("Two.flc")).unwrap_err();
        let other = error.downcast_ref::<OtherDocument>().unwrap();
        assert!(same_document(
            &other.recorded,
            &place.path().join("One.flc")
        ));
        assert!(error.to_string().contains("Two.flc"), "{error}");
        // Recording the same document again changes nothing.
        Study::record_document(&root, &place.path().join(".").join("One.flc"))?;
        let marker: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(root.join(MARKER))?)?;
        assert_eq!(
            marker,
            serde_json::json!({"format": 1, "name": "One", "document": "../One.flc", "saved": true})
        );
        for bad in ["", "/abs.flc", "a//b.flc", "./a.flc", "..", "a/"] {
            let marker = serde_json::json!({"format": 1, "name": "One", "document": bad});
            fs::write(root.join(MARKER), marker.to_string())?;
            assert!(recorded_document(&root).is_err(), "{bad:?}");
        }
        Ok(())
    }

    /// The marker names the study's document only as Fluidcraft writes it:
    /// `<name>.flc` inside the Study folder or `../<name>.flc` beside it.
    #[test]
    fn markers_name_documents_only_as_fluidcraft_writes_them() -> Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let (_, root) = Study::create(place.path(), "Forms")?;
        let canonical = fs::canonicalize(place.path())?;
        for (good, expected) in [
            ("Forms.flc", canonical.join("Forms/Forms.flc")),
            ("../Forms.flc", canonical.join("Forms.flc")),
        ] {
            let marker = serde_json::json!({"format": 1, "name": "Forms", "document": good});
            fs::write(root.join(MARKER), marker.to_string())?;
            assert_eq!(recorded_document(&root)?, expected, "{good:?}");
        }
        for bad in [
            "../../../x",
            "../../../x.flc",
            "../../x.flc",
            "/abs/x.flc",
            "/abs.flc",
            "x.txt",
            "x",
            ".flc",
            "a/b.flc",
            "../a/b.flc",
            "..\\x.flc",
            "a\\b.flc",
        ] {
            let marker = serde_json::json!({"format": 1, "name": "Forms", "document": bad});
            fs::write(root.join(MARKER), marker.to_string())?;
            let error = recorded_document(&root).unwrap_err().to_string();
            assert!(error.contains("damaged"), "{bad:?}: {error}");
        }
        Ok(())
    }

    /// A new Study folder records its default document, not yet saved, so
    /// no other document can claim the study before its first save.
    #[test]
    fn a_new_study_records_its_default_document_unsaved() -> Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let (_, root) = Study::create(place.path(), "Fresh")?;
        let marker: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(root.join(MARKER))?)?;
        assert_eq!(
            marker,
            serde_json::json!({"format": 1, "name": "Fresh", "document": "Fresh.flc", "saved": false})
        );
        Ok(())
    }

    #[test]
    fn more_reserved_names_and_untrimmed_folders_are_refused() {
        for name in [
            "CONIN$",
            "conout$",
            "CONOUT$.txt",
            "COM¹",
            "com³.flc",
            "LPT²",
            "lpt¹",
        ] {
            assert!(
                name_problem(name).is_some_and(|p| p.contains("reserved")),
                "{name:?}"
            );
        }
        for name in ["CONIN", "COM⁴", "LPT0"] {
            assert_eq!(name_problem(name), None, "{name:?}");
        }
        for folder in [" Design 1", "Design 1 ", "\tDesign 1"] {
            let mut study = Study::new("Spaces");
            study.designs[0].folder = folder.into();
            assert!(study.validate().is_err(), "{folder:?}");
            let mut study = Study::new("Spaces");
            study.designs[0].scenarios[0].folder = folder.replace("Design", "Scenario");
            assert!(study.validate().is_err(), "{folder:?}");
        }
    }

    /// A path that is not UTF-8 is named as such, not as another drive.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_path_that_is_not_utf8_says_so() -> Result<()> {
        use std::os::unix::ffi::OsStrExt;
        let place = crate::test_dirs::tempdir()?;
        let odd = place.path().join(std::ffi::OsStr::from_bytes(b"odd\xff"));
        let (study, root) = Study::create(&odd, "Study")?;
        fs::create_dir(place.path().join("docs"))?;
        let error = study
            .located(&place.path().join("docs/a.flc"), &root)
            .unwrap_err();
        let error = format!("{error:#}");
        assert!(error.contains("UTF-8"), "{error}");
        assert!(!error.contains("drives"), "{error}");
        Ok(())
    }

    /// A link refusal names the Study folder without a trailing `/.`.
    #[cfg(unix)]
    #[test]
    fn link_messages_name_the_study_folder_plainly() -> Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let elsewhere = crate::test_dirs::tempdir()?;
        let (study, root) = Study::create(place.path(), "Plain")?;
        let saved = study.located(&root.join("Plain.flc"), &root)?;
        fs::remove_dir_all(root.join(FIRST_DESIGN))?;
        fs::create_dir(elsewhere.path().join(FIRST_SCENARIO))?;
        std::os::unix::fs::symlink(elsewhere.path(), root.join(FIRST_DESIGN))?;
        let error = saved
            .open_root(&root.join("Plain.flc"))
            .unwrap_err()
            .to_string();
        assert!(error.contains("through a link"), "{error}");
        assert!(error.contains(&format!("{} ", root.display())), "{error}");
        assert!(!error.contains(&format!("{}/.", root.display())), "{error}");
        Ok(())
    }

    #[test]
    fn the_study_folder_is_relative_to_the_document_and_moves_with_it() -> Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let (study, root) = Study::create(place.path(), "Moved")?;
        // Inside the Study folder.
        let inside = study.located(&root.join("Moved.flc"), &root)?;
        assert_eq!(inside.folder, ".");
        // Beside it.
        let beside = study.located(&place.path().join("Moved.flc"), &root)?;
        assert_eq!(beside.folder, "Moved");
        // Elsewhere, above.
        fs::create_dir(place.path().join("docs"))?;
        let elsewhere = study.located(&place.path().join("docs/Moved.flc"), &root)?;
        assert_eq!(elsewhere.folder, "../Moved");
        // Moving the whole study folder keeps the document inside working.
        let other = crate::test_dirs::tempdir()?;
        let moved = other.path().join("Renamed");
        fs::rename(&root, &moved)?;
        let found = inside.root(&moved.join("Moved.flc"))?;
        assert_eq!(fs::canonicalize(found.clone())?, fs::canonicalize(&moved)?);
        assert!(inside.case_folder(&found).is_dir());
        Ok(())
    }

    #[test]
    fn saved_records_are_checked_before_use() {
        let good = Study {
            folder: "Study".into(),
            ..Study::new("Study")
        };
        assert!(good.validate().is_ok());
        let mut bad = good.clone();
        bad.folder = "/absolute/Study".into();
        assert!(bad.validate().is_err());
        let mut bad = good.clone();
        bad.folder = r"C:\Study".into();
        // A drive on Windows; an ordinary (if odd) folder name elsewhere.
        assert_eq!(bad.validate().is_err(), cfg!(windows));
        let mut bad = good.clone();
        bad.designs[0].folder = "../escape".into();
        assert!(bad.validate().is_err());
        let mut bad = good.clone();
        bad.designs[0].scenarios[0].folder = "a/b".into();
        assert!(bad.validate().is_err());
        let mut bad = good.clone();
        bad.designs.clear();
        assert!(bad.validate().is_err());
        let mut bad = good;
        bad.designs[0].scenarios.clear();
        assert!(bad.validate().is_err());
        assert!(Study::new("Unsaved").root(Path::new("a.flc")).is_err());
    }

    #[test]
    fn adopting_a_case_copies_its_files_into_the_first_case_folder() -> Result<()> {
        let case = crate::test_dirs::tempdir()?;
        fs::create_dir_all(case.path().join("system"))?;
        fs::write(case.path().join("system/controlDict"), "dict")?;
        fs::write(case.path().join(crate::reports::LOCK_FILE), "")?;
        let place = crate::test_dirs::tempdir()?;
        let (study, root) = Study::adopt(
            case.path(),
            place.path(),
            "Example copy",
            "Example copy.flc",
        )?;
        assert_eq!(
            recorded_document(&root)?,
            fs::canonicalize(place.path())?.join("Example copy.flc")
        );
        let target = study.case_folder(&root);
        assert_eq!(
            fs::read_to_string(target.join("system/controlDict"))?,
            "dict"
        );
        assert!(!target.join(crate::reports::LOCK_FILE).exists());
        // Nothing to copy: the folders are still made.
        let (study, root) = Study::adopt(
            &place.path().join("none"),
            place.path(),
            "Empty",
            "Empty.flc",
        )?;
        assert!(study.case_folder(&root).is_dir());
        Ok(())
    }

    #[test]
    fn a_first_case_folder_names_its_study() -> Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let (study, root) = Study::create(place.path(), "Recent")?;
        let found = Study::of_first_case_folder(&study.case_folder(&root));
        assert_eq!(found, Some((study, root)));
        assert_eq!(Study::of_first_case_folder(place.path()), None);
        assert_eq!(
            Study::of_first_case_folder(&place.path().join("Recent/Design 1")),
            None
        );
        Ok(())
    }

    /// A marker without the study's document is damaged: nothing is opened
    /// or saved through it.
    #[test]
    fn a_marker_without_a_document_is_damaged() -> Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let (study, root) = Study::create(place.path(), "Bare")?;
        fs::write(
            root.join(MARKER),
            serde_json::json!({"format": 1, "name": "Bare"}).to_string(),
        )?;
        let document = root.join("Bare.flc");
        for error in [
            study.document(&root).map(|_| ()).unwrap_err(),
            check_document(&root, &document).unwrap_err(),
            check_opened(&root, &document, "Bare").unwrap_err(),
            recorded_document(&root).map(|_| ()).unwrap_err(),
            Study::record_document(&root, &document).unwrap_err(),
        ] {
            assert!(error.to_string().contains("damaged"), "{error:#}");
        }
        Ok(())
    }

    /// The document a study saves to is the one its marker records while
    /// that record is unsaved, even when the recorded document is not
    /// there: an unsaved record gives way only to a claim, never to
    /// absence.
    #[test]
    fn an_unsaved_record_names_its_document_even_when_it_is_not_there() -> Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let (study, root) = Study::create(place.path(), "One")?;
        fs::write(
            root.join(MARKER),
            serde_json::json!({"format": 1, "name": "One", "document": "Other.flc", "saved": false})
                .to_string(),
        )?;
        let canonical = fs::canonicalize(&root)?;
        assert_eq!(study.document(&root)?, canonical.join("Other.flc"));
        assert_ne!(study.document(&root)?, root.join("One.flc"));
        Ok(())
    }

    /// Recording a document over a record of another document rewrites the
    /// marker, saved or not: a study has one document, and the new record
    /// replaces the old one while the old document is not there.
    #[test]
    fn recording_a_document_replaces_a_record_of_another() -> Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let (_, root) = Study::create(place.path(), "Rew")?;
        // The old record names a document that is not there, and was saved.
        fs::write(
            root.join(MARKER),
            serde_json::json!({"format": 1, "name": "Rew", "document": "Old.flc", "saved": true})
                .to_string(),
        )?;
        Study::record_document(&root, &root.join("New.flc"))?;
        let marker: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(root.join(MARKER))?)?;
        assert_eq!(marker["document"], serde_json::json!("New.flc"));
        assert_eq!(marker["saved"], serde_json::json!(true));
        Ok(())
    }

    /// Recording the same document again changes nothing: the marker is not
    /// rewritten, down to its bytes.
    #[test]
    fn recording_the_same_document_again_changes_nothing() -> Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let (_, root) = Study::create(place.path(), "Same")?;
        let marker =
            serde_json::json!({"format": 1, "name": "Same", "document": "Same.flc", "saved": true});
        let pretty = format!("{}\n", serde_json::to_string_pretty(&marker)?);
        fs::write(root.join(MARKER), &pretty)?;
        Study::record_document(&root, &root.join("Same.flc"))?;
        assert_eq!(fs::read_to_string(root.join(MARKER))?, pretty);
        Ok(())
    }

    /// A save is refused when it would write over a document another
    /// study records: the check reads the marker of every folder beside
    /// the new one, so a record in a sibling folder is enough.
    #[test]
    fn a_save_over_another_studies_recorded_document_is_refused() -> Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let (_, other) = Study::create(place.path(), "Other")?;
        // The sibling study records ../Pick.flc: the document Pick.flc
        // beside its Study folder.
        fs::write(
            other.join(MARKER),
            serde_json::json!({"format": 1, "name": "Other", "document": "../Pick.flc", "saved": true})
                .to_string(),
        )?;
        let error = adoption_problem(place.path(), "Pick.flc").unwrap_err();
        assert!(
            error.to_string().contains("document of the study"),
            "{error}"
        );
        Ok(())
    }

    /// The file cap counts every file visited into a study, from wherever
    /// the count starts: one file short of the cap, the next file is
    /// refused.
    #[test]
    fn the_file_cap_counts_from_wherever_the_count_starts() -> Result<()> {
        let case = crate::test_dirs::tempdir()?;
        fs::write(case.path().join("a.txt"), "a")?;
        fs::write(case.path().join("b.txt"), "b")?;
        let target = crate::test_dirs::tempdir()?;
        let mut copied = COPY_FILES - 1;
        let error = copy_files(case.path(), case.path(), target.path(), &mut copied).unwrap_err();
        assert!(error.to_string().contains("more than"), "{error}");
        Ok(())
    }

    /// A Case folder holding a link is refused by the check Open and
    /// recovery run, and that check must not pass silently.
    #[cfg(unix)]
    #[test]
    fn a_case_folder_holding_a_link_is_refused() -> Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let case = place.path().join("case");
        fs::create_dir(&case)?;
        let target = place.path().join("target.txt");
        fs::write(&target, "x")?;
        std::os::unix::fs::symlink(&target, case.join("link"))?;
        let error = check_case_folder(&case).unwrap_err().to_string();
        assert!(error.contains("was not used"), "{error}");
        assert!(error.contains("link"), "{error}");
        Ok(())
    }

    /// Opening a document other than the one the marker records: refused
    /// while the recorded document is there and is this study's, and while
    /// the record was never saved; accepted as a rename only when the
    /// record was saved, its document is gone, and the names match.
    #[test]
    fn check_opened_refuses_unless_a_saved_record_gave_way() -> Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let (_, root) = Study::create(place.path(), "Main")?;
        let other = root.join("Other.flc");
        let marker = |saved: bool| {
            serde_json::json!({"format": 1, "name": "Main", "document": "Main.flc", "saved": saved})
                .to_string()
        };

        // The recorded document is there: another document is refused.
        fs::write(root.join("Main.flc"), "x")?;
        fs::write(root.join(MARKER), marker(true))?;
        assert!(check_opened(&root, &other, "Main").is_err());

        // The record was never saved: another document is refused even
        // when its recorded document is gone.
        fs::remove_file(root.join("Main.flc"))?;
        fs::write(root.join(MARKER), marker(false))?;
        assert!(check_opened(&root, &other, "Main").is_err());

        // Saved, recorded document gone, same name: the new document is
        // the renamed study's, accepted.
        fs::write(root.join(MARKER), marker(true))?;
        assert!(check_opened(&root, &other, "Main").is_ok());
        Ok(())
    }

    /// The document Open Recent opens for a Study folder is the recorded
    /// one only when it is there and is this study's: a document beside
    /// the folder counts only while its own record points back to the
    /// folder, and a folder recorded as the document is not a document.
    #[test]
    fn only_a_recorded_document_that_is_this_studies_own_is_opened() -> Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let (_, root) = Study::create(place.path(), "Rec")?;
        let canonical = fs::canonicalize(place.path())?;

        // Beside the folder, but its own record does not point back:
        // not opened.
        fs::write(
            root.join(MARKER),
            serde_json::json!({"format": 1, "name": "Rec", "document": "../Other.flc", "saved": true})
                .to_string(),
        )?;
        fs::write(place.path().join("Other.flc"), "not a study record")?;
        assert_eq!(study_document(&root)?, None);

        // A recorded document that is there and is this study's is
        // opened.
        fs::write(
            root.join(MARKER),
            serde_json::json!({"format": 1, "name": "Rec", "document": "Rec.flc", "saved": true})
                .to_string(),
        )?;
        fs::write(root.join("Rec.flc"), "x")?;
        assert_eq!(
            study_document(&root)?,
            Some(canonical.join("Rec").join("Rec.flc"))
        );

        // A folder recorded as the document is not a document.
        fs::write(
            root.join(MARKER),
            serde_json::json!({"format": 1, "name": "Rec", "document": "Dir.flc", "saved": true})
                .to_string(),
        )?;
        fs::create_dir(root.join("Dir.flc"))?;
        assert_eq!(study_document(&root)?, None);
        Ok(())
    }

    /// A document whose folder is a regular file cannot reach a Study
    /// folder: the walk to it either reports the folder missing or fails
    /// on the way, and a step that is only `.` or `..` is never stat'ed.
    #[test]
    fn a_document_inside_a_regular_file_never_reaches_a_study_folder() -> Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let blocker = place.path().join("notes.txt");
        fs::write(&blocker, "x")?;
        let document = blocker.join("doc.flc");
        // A `..` step is skipped, so the Study folder is reported missing
        // rather than as an error from the walk.
        let mut ghost = Study::new("Ghost");
        ghost.folder = "..".into();
        assert!(matches!(
            ghost.open_root(&document)?,
            StudyFolder::Missing(_)
        ));
        // A step that is not `.` or `..` is checked, and a path that
        // cannot be walked is an error, not a missing folder.
        let mut walker = Study::new("Walker");
        walker.folder = "Real".into();
        assert!(walker.open_root(&document).is_err());
        Ok(())
    }

    /// The active Scenario's Case folder is named by reference, and only
    /// that reference resolves: another reference names no Case folder.
    #[test]
    fn the_case_reference_names_the_active_scenario_only() -> Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let (study, root) = Study::create(place.path(), "Ref")?;
        assert_eq!(
            study.case_reference().as_deref(),
            Some("Design 1/Scenario 1")
        );
        assert_eq!(
            study.referenced_case(&root, "Design 1/Scenario 1"),
            Some(root.join(FIRST_DESIGN).join(FIRST_SCENARIO))
        );
        assert_eq!(study.referenced_case(&root, "Design 9/Scenario 9"), None);
        Ok(())
    }

    /// A document name of dots only before `.flc` is refused, and so are
    /// bidirectional control characters in study, Design and Scenario names.
    #[test]
    fn dot_only_document_names_and_bidirectional_controls_are_refused() -> Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let (_, root) = Study::create(place.path(), "Dots")?;
        let case = crate::test_dirs::tempdir()?;
        for file in ["..flc", "...flc", ".flc"] {
            assert!(
                Study::record_document(&root, &root.join(file)).is_err(),
                "{file:?}"
            );
            let location = crate::test_dirs::tempdir()?;
            assert!(
                Study::adopt(case.path(), location.path(), "Copy", file).is_err(),
                "{file:?}"
            );
            assert_eq!(fs::read_dir(location.path())?.count(), 0, "{file:?}");
        }
        for control in ('\u{202A}'..='\u{202E}').chain('\u{2066}'..='\u{2069}') {
            let name = format!("Bend{control}txt.flc");
            assert!(name_problem(&name).is_some(), "{control:?}");
            let mut study = Study::new("Plain");
            study.designs[0].name = format!("Design{control}");
            assert!(study.validate().is_err(), "{control:?}");
            let mut study = Study::new("Plain");
            study.designs[0].scenarios[0].name = format!("Scenario{control}");
            assert!(study.validate().is_err(), "{control:?}");
            assert!(Study::create(place.path(), &format!("S{control}")).is_err());
        }
        Ok(())
    }
}
