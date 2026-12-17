use super::*;
use fluidcraft::{
    document::{AssetKind, Document},
    document_case,
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
#[derive(Clone)]
pub(super) enum Action {
    Open,
    Close,
    New,
    // File → Close: reset to an empty document on the start page.
    CloseDocument,
    Selection,
    Recover(PathBuf),
    /// A downloaded example's document, opened as an unsaved copy.
    OpenExample(PathBuf),
    /// Open Recent on a study's Case folder: its document, or a fresh
    /// document for a study without one.
    Recent(String),
}
struct PersistenceWorker {
    handle: Option<std::thread::JoinHandle<(Document, Result<(), String>)>>,
    path: PathBuf,
    snapshot: bool,
    // An automatic recovery snapshot: it writes in the background and locks
    // nothing but the document itself.
    background: bool,
    // The Study folder a first save created, with its study.
    adopted: Option<std::sync::mpsc::Receiver<(fluidcraft::study::Study, PathBuf)>>,
}
impl PersistenceWorker {
    fn spawn(
        mut document: Document,
        path: PathBuf,
        snapshot: bool,
        work: impl FnOnce(&mut Document) -> anyhow::Result<()> + Send + 'static,
    ) -> Self {
        #[cfg(test)]
        let hold = HOLD_NEXT_WORKER.with(|h| h.borrow_mut().take());
        let handle = std::thread::spawn(fluidcraft::run_log::inherit(move || {
            #[cfg(test)]
            if let Some(hold) = hold {
                // Released when the test drops its `HeldWorker`.
                let _ = hold.recv();
            }
            let result =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&mut document)))
                    .map_err(|_| "Document worker panicked; document retained".to_owned())
                    .and_then(|r| r.map_err(|e| format!("{e:#}")));
            (document, result)
        }));
        Self {
            handle: Some(handle),
            path,
            snapshot,
            background: false,
            adopted: None,
        }
    }
}
#[cfg(test)]
thread_local! {
    static HOLD_NEXT_WORKER: std::cell::RefCell<Option<std::sync::mpsc::Receiver<()>>> =
        const { std::cell::RefCell::new(None) };
}
/// Tests: the next document worker this thread starts waits before its work
/// until this is dropped, so a test sees it running for as long as it needs
/// to, however fast or slow the machine is.
#[cfg(all(test, feature = "gui-tests"))]
pub(super) struct HeldWorker(#[allow(dead_code)] std::sync::mpsc::Sender<()>);
#[cfg(all(test, feature = "gui-tests"))]
pub(super) fn hold_next_worker() -> HeldWorker {
    let (tx, rx) = std::sync::mpsc::channel();
    HOLD_NEXT_WORKER.with(|h| *h.borrow_mut() = Some(rx));
    HeldWorker(tx)
}
/// Tests: draws frames with `frame` until a recovery snapshot has started,
/// and holds it there until the result is dropped. What is asked of the app
/// meanwhile (Save, Close, a case operation) waits in the queue; after the
/// drop, [`finish_queued`] runs it (#270).
#[cfg(all(test, feature = "gui-tests"))]
pub(super) fn hold_recovery_snapshot(
    app: &mut Workspace,
    mut frame: impl FnMut(&mut Workspace),
) -> HeldWorker {
    finish_queued(app, &mut frame);
    // Due now, with something to write, and past the grace given to the
    // keyboard: a key a test pressed counts as still down.
    app.sync_document(false).unwrap();
    let document = app.documents.document.as_mut().unwrap();
    document.set_view(document.manifest().view.clone());
    app.documents.last_recovery = None;
    app.documents.recovery_keyboard_deferred = Instant::now().checked_sub(Duration::from_secs(5));
    let held = hold_next_worker();
    frame(app);
    assert!(app.documents.recovering(), "the snapshot started");
    held
}
/// Tests: draws frames with `frame` until no document is being written and
/// nothing waits for a recovery snapshot any more, or an unsaved-changes
/// prompt does. A request made during a snapshot runs in a frame after it,
/// so a fixed number of frames, or waiting without any, misses it on a slow
/// machine (#270). Returns whether a job ever ran meanwhile.
#[cfg(all(test, feature = "gui-tests"))]
pub(super) fn finish_queued(app: &mut Workspace, mut frame: impl FnMut(&mut Workspace)) -> bool {
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut job = false;
    while (!app.documents.after_recovery.is_empty() && !app.documents.action_pending())
        || app.documents.persisting()
    {
        frame(app);
        job |= app.job.is_some();
        assert!(Instant::now() < deadline, "queue never drained");
        std::thread::sleep(Duration::from_millis(2));
    }
    job
}
impl Drop for PersistenceWorker {
    fn drop(&mut self) {
        // Never detach a writer or delete its materialized inputs while it runs.
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}
/// Most operations and actions waiting for a recovery snapshot. Save, Save
/// As and a case switch are always accepted.
const AFTER_RECOVERY_LIMIT: usize = 8;
/// What the user asked for while a recovery snapshot was being written; it
/// runs as soon as the snapshot is done, so nothing waits on the user's side.
pub(super) enum AfterRecovery {
    Command(Command),
    Action(Action),
    Save,
    SaveAs,
    /// Open Recent, by the path chosen (the list may change meanwhile).
    Recent(String),
    /// Switch to this case, and to its study, once the snapshot's document
    /// is back, so the captured case is archived.
    SetCase(String, Option<(fluidcraft::study::Study, PathBuf)>),
    /// Start the new study accepted in the New case dialog, whose first
    /// Case folder is the case named: its setup, route and status change
    /// together with the case.
    Accept(String, super::home::NewStudy),
}
impl AfterRecovery {
    /// Kept across a case switch: a Save writes the document, not a case.
    fn document_wide(&self) -> bool {
        matches!(self, Self::Save | Self::SaveAs) || self.switch().is_some()
    }
    /// The case a switch request (case switch or new case) changes to.
    fn switch(&self) -> Option<&str> {
        match self {
            Self::SetCase(case, _) | Self::Accept(case, _) => Some(case),
            _ => None,
        }
    }
}
/// A waiting request and the case it was asked for.
pub(super) struct Queued {
    case: String,
    // Said again when a switch runs: what it dropped.
    notice: Option<String>,
    pub(super) next: AfterRecovery,
}
pub(super) enum CaptureNext {
    Dispatch(Command),
    Terminal(Result<(), JobFailure>),
}

/// Source geometry is stored as `<prefix>geometry.<ext>`. The extension keeps
/// its kind (STEP or STL), which restoring needs: an STL must not reach the
/// STEP converter. Documents from before STL import only have `.step`.
const SOURCE_EXTENSIONS: [&str; 2] = ["step", "stl"];
pub(super) fn source_asset_name(prefix: &str, geometry: &str) -> String {
    let extension = match fluidcraft::geometry::SourceKind::of(std::path::Path::new(geometry)) {
        Ok(fluidcraft::geometry::SourceKind::Stl) => "stl",
        _ => "step",
    };
    format!("{prefix}geometry.{extension}")
}
/// Replace the source stored under `prefix` with `geometry` (none if empty).
pub(super) fn replace_source(
    doc: &mut Document,
    prefix: &str,
    geometry: &str,
) -> anyhow::Result<()> {
    for extension in SOURCE_EXTENSIONS {
        doc.delete_asset(&format!("{prefix}geometry.{extension}"));
    }
    if !geometry.is_empty() {
        doc.add_file(
            &source_asset_name(prefix, geometry),
            AssetKind::SourceGeometry,
            std::path::Path::new(geometry),
        )?;
    }
    Ok(())
}
/// Keep the STEP model's face-tagged preview in the document (#147), or
/// remove the one kept when there is none.
/// It goes in only with the source it was made from: the source asset
/// just written must hash to its record, else (the model file was changed
/// in place since its preview) neither the preview nor its record is kept.
/// Runs on the persistence worker: it hashes the source.
pub(super) fn replace_preview(
    doc: &mut Document,
    preview: Option<&super::home::StoredPreview>,
) -> anyhow::Result<()> {
    use fluidcraft::geometry_preview::{ASSET, VIEW_KEY};
    let preview =
        preview.filter(|stored| source_digest(doc).is_some_and(|d| d == stored.record.source));
    match preview {
        Some(stored) => doc.add_reader(ASSET, AssetKind::View, &stored.bytes[..]),
        None => {
            doc.delete_asset(ASSET);
            if !doc.manifest().view[VIEW_KEY].is_null() {
                let mut view = doc.manifest().view.clone();
                if let Some(view) = view.as_object_mut() {
                    view.remove(VIEW_KEY);
                }
                doc.set_view(view);
            }
            Ok(())
        }
    }
}
/// The digest of the source asset `doc` holds, as a preview record keeps it.
fn source_digest(doc: &Document) -> Option<String> {
    let (name, _) = stored_source(&doc.manifest().assets, "source/")?;
    let mut hasher = fluidcraft::geometry_preview::Hasher::default();
    doc.read_asset(&name, &mut hasher).ok()?;
    Some(hasher.finish())
}
/// The face-tagged preview kept in `doc` for the source file `source`, if
/// its record says it was made from that file and it is unchanged (#147).
/// Read on the open worker, never on the UI thread: it hashes the source.
fn stored_preview(doc: &Document, source: &std::path::Path) -> Option<super::home::StoredPreview> {
    stored_preview_within(doc, source, fluidcraft::step_faces::FACE_FILE_LIMIT)
}
/// As [`stored_preview`], with a preview asset over `limit` bytes not read.
pub(super) fn stored_preview_within(
    doc: &Document,
    source: &std::path::Path,
    limit: u64,
) -> Option<super::home::StoredPreview> {
    use fluidcraft::geometry_preview::{Record, ASSET, VIEW_KEY};
    let step = fluidcraft::geometry::SourceKind::of(source)
        .is_ok_and(|kind| kind == fluidcraft::geometry::SourceKind::Step);
    let record = Record::from_value(&doc.manifest().view[VIEW_KEY])?;
    let asset = doc.manifest().assets.get(ASSET)?;
    if !step || asset.bytes > limit {
        return None;
    }
    let mut preview = Vec::new();
    doc.read_asset(ASSET, &mut preview).ok()?;
    let source = std::fs::read(source).ok()?;
    record
        .matches(&source, &preview)
        .then(|| super::home::StoredPreview {
            record,
            bytes: std::sync::Arc::from(preview),
        })
}
/// The source file an opened document's stored source was read to.
fn opened_source(directory: &std::path::Path) -> Option<PathBuf> {
    SOURCE_EXTENSIONS
        .map(|extension| directory.join(format!("source.{extension}")))
        .into_iter()
        .find(|path| path.is_file())
}
/// The source stored under `prefix`: its asset name and file extension.
pub(super) fn stored_source<V>(
    assets: &std::collections::BTreeMap<String, V>,
    prefix: &str,
) -> Option<(String, &'static str)> {
    SOURCE_EXTENSIONS.into_iter().find_map(|extension| {
        let name = format!("{prefix}geometry.{extension}");
        assets.contains_key(&name).then_some((name, extension))
    })
}

/// Why a saved document from before design studies is not opened.
pub(super) const OLDER_DOCUMENT: &str = "This document was saved by an earlier version of Fluidcraft, before design studies, and cannot be opened. Start a new case with File → New.";

struct OpenedDocument {
    simulations: simulations::Simulations,
    case: String,
    document: Document,
    working: tempfile::TempDir,
    source_directory: tempfile::TempDir,
    study: Option<(fluidcraft::study::Study, PathBuf)>,
    /// Said in the status once opened: a recovery without its Study folder.
    notice: Option<String>,
    /// The model file the document opens on, and the face-tagged preview
    /// it keeps for that file, read and checked here, off the UI thread.
    model: String,
    preview: Option<super::home::StoredPreview>,
}
impl OpenedDocument {
    /// `self_contained`: a downloaded example, opened as an unsaved copy
    /// with its case inside the document. Templates and recovery snapshots
    /// may be self-contained too; other documents need their Study folder.
    fn load(path: &std::path::Path, recovery: bool, self_contained: bool) -> anyhow::Result<Self> {
        let document = Document::open(path, Default::default())?;
        for metadata in [&document.manifest().setup, &document.manifest().view] {
            anyhow::ensure!(
                metadata.is_null() || metadata.is_object(),
                "unsupported editor metadata shape"
            );
        }
        super::domain_editor::Editor::from_metadata(&document.manifest().setup)?;
        let template =
            document.manifest().view.get("fluidcraft_template") == Some(&serde_json::json!(1));
        // The Case folder lives in the Study folder beside the document; it
        // is used in place, never copied out of the document.
        // Only a folder Fluidcraft marked as a Study folder, reached without
        // links, is used (Study::open_root).
        let mut notice = None;
        use fluidcraft::study::StudyFolder;
        let study = match &document.manifest().study {
            Some(study) => match study.open_root(path)? {
                StudyFolder::Found(root) => {
                    let root = std::fs::canonicalize(&root).unwrap_or(root);
                    // A study has one document, recorded in its Study
                    // folder; a copy of it is not opened (docs/adr/0008).
                    // A renamed document is, while the recorded one is gone.
                    // A recovery snapshot restores to the recorded one.
                    if !recovery {
                        fluidcraft::study::check_opened(&root, path, &study.name).map_err(|e| {
                            match e.downcast_ref::<fluidcraft::study::OtherDocument>() {
                                Some(other) => anyhow::anyhow!(
                                    "{} was not opened: the study in {} has one document, {}. Open that document instead.",
                                    other.document.display(),
                                    root.display(),
                                    other.recorded.display()
                                ),
                                None => e,
                            }
                        })?;
                    }
                    Some((study.clone(), root))
                }
                StudyFolder::Missing(root) if recovery => {
                    // The snapshot's own copy, if it has one, and say so.
                    notice = Some(format!(
                        "The Study folder of this snapshot was not found at {}. It was recovered with only the case files the snapshot holds, which may be older; Save creates a new Study folder beside the document.",
                        root.display()
                    ));
                    None
                }
                StudyFolder::CaseMissing { case, .. } if recovery => {
                    notice = Some(format!(
                        "The Case folder {} of this snapshot's study is missing. It was recovered with only the case files the snapshot holds, which may be older; Save creates a new Study folder beside the document.",
                        case.display()
                    ));
                    None
                }
                StudyFolder::Missing(root) => anyhow::bail!(
                    "The Study folder of this document was not found at {}. Keep the document and its Study folder together when moving them.",
                    root.display()
                ),
                StudyFolder::CaseMissing { root, case } => anyhow::bail!(
                    "The Case folder {} is missing from the Study folder {}, so the document was not opened. Put the Case folder back, or open another study.",
                    case.display(),
                    root.display()
                ),
            },
            None => {
                anyhow::ensure!(recovery || template || self_contained, OLDER_DOCUMENT);
                None
            }
        };
        let working = match &study {
            // The app's own working folder, not a test folder (see clippy.toml).
            #[allow(clippy::disallowed_methods)]
            Some(_) => tempfile::tempdir()?,
            None => document_case::materialize(&document)?,
        };
        let mut case = match &study {
            Some((study, root)) => study.case_folder(root).to_string_lossy().into_owned(),
            None => working.path().to_string_lossy().into_owned(),
        };
        let simulations = Workspace::prepare_history(
            &document,
            &mut case,
            study.as_ref().map(|(study, root)| (study, root.as_path())),
        )?;
        // The app's own working folder, not a test folder (see clippy.toml).
        #[allow(clippy::disallowed_methods)]
        let source_directory = tempfile::tempdir()?;
        if let Some((name, extension)) = stored_source(&document.manifest().assets, "source/") {
            document.read_asset(
                &name,
                std::fs::File::create(source_directory.path().join(format!("source.{extension}")))?,
            )?;
        }
        // The model is the selected Scenario's, else the stored source.
        let model = match simulations.selected_geometry() {
            Some(geometry) => geometry.to_owned(),
            None => opened_source(source_directory.path())
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
        };
        let preview = stored_preview(&document, std::path::Path::new(&model));
        Ok(Self {
            case,
            simulations,
            document,
            working,
            source_directory,
            study,
            notice,
            model,
            preview,
        })
    }
}
struct OpenWorker {
    handle: Option<std::thread::JoinHandle<Result<OpenedDocument, String>>>,
    path: PathBuf,
    recovery: bool,
}
impl Drop for OpenWorker {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}
#[derive(Default)]
pub(super) struct Documents {
    pub(super) document: Option<Document>,
    /// The loaded setup predates the Unit system (#148): it is settled from
    /// the model once the model is known.
    pub(super) legacy_units: bool,
    worker: Option<PersistenceWorker>,
    capture_next: Option<CaptureNext>,
    pub(super) validating_dispatch: bool,
    history_completion: Option<std::sync::mpsc::Receiver<simulations::HistoryCompletion>>,
    opening: Option<OpenWorker>,
    pub(super) path: Option<PathBuf>,
    /// The Design study and its Study folder; none for a self-contained
    /// document (an example or template copy) until it is first saved.
    pub(super) study: Option<(fluidcraft::study::Study, PathBuf)>,
    pub(super) working: Option<tempfile::TempDir>,
    source_directory: Option<tempfile::TempDir>,
    observed_inputs: Option<(String, String)>,
    setup_metadata: serde_json::Value,
    /// The setup exactly as the document saved it, when opening read it
    /// in a newer form (kinematic outlet pressures in Pa, #171): saved
    /// unchanged while nothing changes, so opening alone changes nothing.
    setup_as_saved: Option<serde_json::Value>,
    setup_baseline: serde_json::Value,
    domain_baseline: serde_json::Value,
    view_baseline: serde_json::Value,
    view_metadata: serde_json::Value,
    pub(super) pending: Option<Action>,
    // Requests made during a recovery snapshot, in the order they were made.
    pub(super) after_recovery: std::collections::VecDeque<Queued>,
    prompt_focused: bool,
    pub(super) selection_prompt_focused: bool,
    pub(super) picker: Option<std::sync::mpsc::Receiver<(bool, crate::file_chooser::Answer)>>,
    pub(super) last_recovery: Option<Instant>,
    // The document's revision when the last recovery snapshot started.
    // A snapshot fires only when the revision has moved since (#308);
    // None means "not yet written", which always counts as changed.
    recovery_revision: Option<u64>,
    recovery_keyboard_activity: Option<Instant>,
    recovery_keyboard_deferred: Option<Instant>,
    // Folder the last document picker started in.
    pub(super) picker_start: Option<String>,
    pub(super) recovery_path: Option<PathBuf>,
    recovery_candidates: Vec<PathBuf>,
    // Keyboard focus moves into the recovery list once when it opens.
    recovery_list_focused: bool,
    pub(super) error: String,
    allow_close: bool,
    pub(super) capture_failed: bool,
}
impl Documents {
    /// The open document's private folder, removed when the document is
    /// closed or replaced: its stored source, and models Undo put back.
    /// Whether `folder` is the open document's private folder.
    pub(super) fn is_private_folder(&self, folder: Option<&std::path::Path>) -> bool {
        let own = self.source_directory.as_ref().map(|d| d.path());
        folder.is_some() && folder == own
    }
    pub(super) fn private_folder(&mut self) -> anyhow::Result<std::path::PathBuf> {
        if self.source_directory.is_none() {
            // The app's own working folder, not a test folder (see clippy.toml).
            #[allow(clippy::disallowed_methods)]
            let folder = tempfile::tempdir()?;
            self.source_directory = Some(folder);
        }
        Ok(self.source_directory.as_ref().unwrap().path().to_owned())
    }
    pub(super) fn action_pending(&self) -> bool {
        self.pending.is_some()
    }
    pub(super) fn persisting(&self) -> bool {
        self.worker.is_some() || self.opening.is_some()
    }
    /// An automatic recovery snapshot is being written in the background.
    /// It holds the document, not the workspace: setup, navigation and
    /// read-only Results stay available, and operations wait for it.
    pub(super) fn recovering(&self) -> bool {
        self.worker.as_ref().is_some_and(|w| w.background)
    }
    // A document write only reads the case; opening replaces it.
    pub(super) fn writing(&self) -> bool {
        self.worker.is_some() && self.opening.is_none()
    }
    // Picker or modal prompt owns keyboard focus.
    pub(super) fn prompting(&self) -> bool {
        self.picker.is_some() || self.pending.is_some() || !self.recovery_candidates.is_empty()
    }
    pub(super) fn busy(&self) -> bool {
        (self.worker.is_some() && !self.recovering())
            || self.opening.is_some()
            || self.picker.is_some()
            || self.pending.is_some()
            || !self.recovery_candidates.is_empty()
    }
}
// Patch only fields understood by this editor; unknown values are never executed.
fn merge_metadata(
    original: &serde_json::Value,
    baseline: &serde_json::Value,
    known: serde_json::Value,
) -> serde_json::Value {
    let mut merged = original.clone();
    for (key, value) in known.as_object().unwrap() {
        if baseline.get(key) == Some(value) {
            continue;
        }
        if !merged.is_object() {
            merged = serde_json::json!({});
        }
        merged
            .as_object_mut()
            .unwrap()
            .insert(key.clone(), value.clone());
    }
    merged
}
/// [`merge_metadata`] for an object the editor writes all of (`baseline`
/// is its own value when opened): a key it wrote then and no longer writes
/// (an `outer_faces` set back to Slip, the last refinement region removed)
/// is removed, so the saved value no longer overrides the default. Keys it
/// never wrote are kept.
fn merge_owned_metadata(
    original: &serde_json::Value,
    baseline: &serde_json::Value,
    known: serde_json::Value,
) -> serde_json::Value {
    let dropped: Vec<String> = (baseline.as_object().into_iter().flatten())
        .map(|(key, _)| key)
        .filter(|key| known.get(key.as_str()).is_none())
        .cloned()
        .collect();
    let mut merged = merge_metadata(original, baseline, known);
    if let Some(object) = merged.as_object_mut() {
        for key in dropped {
            object.remove(&key);
        }
    }
    merged
}
/// Stage indices before the study order (#100): Geometry, Domain, Mesh,
/// Materials, Boundaries, Solve, Results. Domain and Materials became
/// Physics; Boundaries became Boundary conditions.
const LEGACY_STAGES: [usize; 7] = [
    super::GEOMETRY,
    super::PHYSICS,
    super::MESH,
    super::PHYSICS,
    super::BOUNDARY_CONDITIONS,
    super::SOLVE,
    super::RESULTS,
];
/// The stage a saved view opens on: `study_stage`, else the older `stage`
/// mapped to the stage that took over its settings.
pub(super) fn stage_from_view(view: &serde_json::Value) -> usize {
    match view["study_stage"].as_u64() {
        Some(stage) => (stage as usize).min(super::RESULTS),
        None => LEGACY_STAGES[(view["stage"].as_u64().unwrap_or(0) as usize).min(6)],
    }
}
/// The older index of a stage, still saved as `stage` so earlier versions
/// open on the stage holding the same settings (Physics opens Materials).
pub(super) fn legacy_stage(stage: usize) -> usize {
    [0, 3, 4, 2, 5, 6][stage.min(super::RESULTS)]
}
impl Workspace {
    pub(super) fn setup_value(&self) -> serde_json::Value {
        let merged = self.merged_setup_value();
        match &self.documents.setup_as_saved {
            // Nothing changed since opening: the setup as it was saved.
            Some(saved) if merged == self.documents.setup_metadata => saved.clone(),
            _ => merged,
        }
    }
    fn merged_setup_value(&self) -> serde_json::Value {
        merge_metadata(
            &self.documents.setup_metadata,
            &self.documents.setup_baseline,
            // "fluid" and "temperature" are the Scenario fluid and the
            // Environment temperature as older versions read them.
            serde_json::json!({"scale":self.scale,"layers":self.layers,
                "fluid":self.materials.legacy_fluid_id(),
                "temperature":self.materials.environment.temperature_k,
                "materials": self.materials.value(),
                "initial_conditions": super::initial_conditions::value(&self.initial_conditions),
                "solve_settings": self.solve_settings.value(),
                "ranks":self.ranks,
                "unit_system": self.unit_system,
                "temperature_unit": self.temperature,
                "field_units": self.field_units,
                "domain_enabled": self.domain.enabled,
                "unplaced_conditions": self.domain.unplaced,
                "flow_box_fits_model": self.domain.fit_to_model,
                "face_names": self.face_names,
                "face_name_choices": self.face_name_choices,
                "face_fingerprints": self.face_fingerprints,
                "body_fingerprints": self.body_fingerprints,
                "domain_setup": merge_owned_metadata(
                    &self.documents.setup_metadata["domain_setup"],
                    &self.documents.domain_baseline,
                    self.domain.metadata_value())}),
        )
    }
    /// The hidden set and the renamed bodies as saved, with how its
    /// bodies are numbered (#39) and each body's name (#165).
    pub(super) fn hidden_value(&self) -> serde_json::Value {
        let mut value = self.geometry_tree.hidden.value();
        if self.bodies_from_file {
            value["bodies"] = serde_json::json!("file");
        }
        if !self.geometry_tree.names.is_empty() {
            value["names"] = self.geometry_tree.names.value();
        }
        value
    }
    pub(super) fn view_value(&self) -> serde_json::Value {
        let mut view = merge_metadata(
            &self.documents.view_metadata,
            &self.documents.view_baseline,
            serde_json::json!({"yaw":self.yaw,"pitch":self.pitch,"roll":self.roll,"zoom":self.zoom,"pan":[self.pan.x,self.pan.y],"visible":self.visible,
                "stage": legacy_stage(self.stage), "study_stage": self.stage, "stage_marks": self.marks.value(),
                "slices": self.fields.slices.value(),
                "result_units": self.fields.legend_units,
                "vector_display": self.fields.vector_settings_value(),
                "custom_quantities": self.fields.custom_value(),
                "geometry": self.hidden_value()}),
        );
        // The record goes with the preview it describes, and only with it:
        // an opened record that is not used is dropped with its asset.
        if let Some(view) = view.as_object_mut() {
            match self.kept_store() {
                Some(stored) => {
                    view.insert(
                        fluidcraft::geometry_preview::VIEW_KEY.into(),
                        stored.record.value(),
                    );
                }
                None => {
                    view.remove(fluidcraft::geometry_preview::VIEW_KEY);
                }
            }
        }
        view
    }
    /// `new_case`: an empty setup for a new or closed document starts from the
    /// app-wide rank default; a stored setup without ranks starts from it too
    /// (#289: the computer's cores, not 1).
    pub(super) fn apply_setup_value(&mut self, setup: &serde_json::Value, new_case: bool) {
        // A setup saved before #171 has kinematic outlet pressures: they are
        // read in Pa, with the density of the fluid they were written for,
        // and saved that way (the older keys are gone from what is kept).
        let mut migrated = setup.clone();
        // An older pressure that cannot be converted was refused when the
        // document was admitted ([`super::domain_editor::Editor::from_metadata`]).
        self.documents.setup_as_saved = fluidcraft::pressure::migrate_document_setup(&mut migrated)
            .expect("setup admitted before workspace replacement")
            .then(|| setup.clone());
        let setup = &migrated;
        self.documents.setup_baseline = serde_json::Value::Null;
        self.documents.setup_metadata = setup.clone();
        // Open, recovery, New, Close and a scenario switch replace the
        // setup: the commands recorded against the old one no longer apply.
        // Save keeps them.
        self.history.clear();
        // Another setup: a new study's unit is not said for it.
        self.after_preview = None;
        self.domain = super::domain_editor::Editor::from_metadata(setup)
            .expect("setup admitted before workspace replacement");
        // A box saved without its size is settled as the document loads
        // (#169, `settle_legacy_box`).
        self.legacy_box_pending = true;
        // A new External flow study's box is fitted around its first model
        // with #17's clearances, by its Import geometry (#169).
        if new_case
            && !self.domain.internal()
            && setup
                .get(fluidcraft::template::FLOW_BOX_FITS_MODEL)
                .is_none()
        {
            self.domain.fit_to_model = true;
        }
        self.scale = setup["scale"].as_f64().unwrap_or(1.0) as f32;
        // The study's Unit system (#148): a new study's is the Startup
        // length units; one saved before #148 is in its model's unit, once
        // the model is known (see `settle_legacy_units`).
        let saved_system = serde_json::from_value(setup["unit_system"].clone()).ok();
        let stored_system = match saved_system {
            Some(system) => system,
            None if new_case => self.prefs.startup_length_units,
            None => fluidcraft::units::UnitSystem::from_length(
                super::geometry_import::length_unit_for(&self.geometry, self.scale),
            ),
        };
        self.unit_system = stored_system;
        // The study's temperature unit (#315): saved with the study, apart
        // from the length. A file without it takes the temperature the old
        // "in_f"/"in_c"/"us" value bundled with the length, else the Startup
        // temperature for the study's system.
        let saved_temperature = serde_json::from_value(setup["temperature_unit"].clone()).ok();
        let bundled_temperature = setup["unit_system"].as_str().and_then(|name| match name {
            "in_c" => Some(fluidcraft::units::TemperatureUnit::Celsius),
            "in_f" | "us" => Some(fluidcraft::units::TemperatureUnit::Fahrenheit),
            _ => None,
        });
        self.temperature = saved_temperature
            .or(bundled_temperature)
            .unwrap_or_else(|| self.prefs.startup_temperature(stored_system));
        self.documents.legacy_units = saved_system.is_none() && !new_case;
        let stored_units = serde_json::from_value(setup["field_units"].clone()).unwrap_or_default();
        self.field_units = stored_units;
        self.layers = setup["layers"].as_bool().unwrap_or(false);
        // The Scenario's materials (#149). A setup saved before them has a
        // `fluid` and a `temperature`: the fluid goes to the body that holds
        // it (the fluid region, or the flow box in External flow) from the
        // Default library, and the temperature is the Environment's. An
        // empty setup (a new study) has every body Unassigned.
        let stored_materials = if setup.get("materials").is_some() {
            fluidcraft::material_library::StudyMaterials::from_value(&setup["materials"])
        } else if setup.get("fluid").is_some() || setup.get("temperature").is_some() {
            let holder = if self.domain.internal() {
                fluidcraft::geometry_tree::Key::Body
            } else {
                fluidcraft::geometry_tree::Key::FlowBox
            };
            fluidcraft::material_library::StudyMaterials::from_legacy(
                setup["fluid"].as_str(),
                setup["temperature"].as_f64(),
                &[holder.text()],
            )
        } else {
            Default::default()
        };
        self.materials = stored_materials;
        self.material_dialog = None;
        self.material_editor = None;
        self.environment_dialog = None;
        // Each fluid body's starting values (#151); none saved: the defaults.
        let stored_initial = super::initial_conditions::load(&setup["initial_conditions"]);
        self.initial_conditions = stored_initial;
        self.initial_dialog = None;
        // The Scenario's Solve settings (#157); none saved: the defaults
        // (docs/adr/0026).
        let stored_solve =
            super::solve_settings::SavedSolveSettings::load(&setup["solve_settings"]);
        self.solve_settings = stored_solve;
        self.solve_dialog = None;
        // A saved count seeds the Solve stage (#289: before the key was
        // written the app-wide default, the computer's cores, stands in).
        // It is not yet an edit of this session (#296): the next mesh
        // re-resolves it against the case's domain size unless the user
        // edits it.
        self.ranks_chosen = false;
        self.ranks = match setup["ranks"].as_u64() {
            Some(saved) => saved.max(1) as usize,
            None => self.prefs.solver_cores().max(1),
        };
        // A STEP model's face names; they apply when its preview has as many faces.
        self.face_names = setup["face_names"]
            .as_array()
            .map(|names| {
                names
                    .iter()
                    .filter_map(|n| n.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        // Region names added on the Geometry stage, in order: their colours.
        // An older setup has none: the custom names in use, in face order,
        // so their colours stay when a name is added.
        self.face_name_choices = match setup["face_name_choices"].as_array() {
            Some(names) => names
                .iter()
                .filter_map(|n| n.as_str().map(String::from))
                .collect(),
            None => {
                self.face_name_choices.clear();
                self.custom_region_order()
            }
        };
        self.face_fingerprints = setup["face_fingerprints"]
            .as_array()
            .map(|faces| {
                faces
                    .iter()
                    .filter_map(|f| {
                        let f = f.as_array()?;
                        let mut out = [0.; 4];
                        for (i, v) in f.iter().enumerate() {
                            *out.get_mut(i)? = v.as_f64()?;
                        }
                        (f.len() == 4).then_some(out)
                    })
                    .collect()
            })
            .unwrap_or_default();
        // Each body's faces' fingerprints (#165): a body's saved name
        // applies only while its faces still match.
        let fingerprint = |f: &serde_json::Value| {
            let f = f.as_array()?;
            let mut out = [0.; 4];
            for (i, v) in f.iter().enumerate() {
                *out.get_mut(i)? = v.as_f64()?;
            }
            (f.len() == 4).then_some(out)
        };
        self.body_fingerprints = setup["body_fingerprints"]
            .as_array()
            .map(|bodies| {
                bodies
                    .iter()
                    .filter_map(|body| {
                        body.as_array()
                            .map(|faces| faces.iter().filter_map(fingerprint).collect())
                    })
                    .collect()
            })
            .unwrap_or_default();
        self.documents.domain_baseline = self.domain.metadata_value();
        self.documents.setup_baseline = self.merged_setup_value();
        if new_case && saved_system.is_none() {
            // A new study writes its Unit system and temperature with its
            // first save.
            if let Some(baseline) = self.documents.setup_baseline.as_object_mut() {
                baseline.remove("unit_system");
                baseline.remove("temperature_unit");
            }
        }
        // The loaded setup is what the case files were written with.
        self.settle_case_files();
    }
    /// A study saved before #148 has no Unit system: once its model is
    /// known it is the model's length unit, as lengths were shown then. The
    /// document is not changed by it.
    pub(super) fn settle_legacy_units(&mut self) {
        if !std::mem::take(&mut self.documents.legacy_units) {
            return;
        }
        let stored_system = fluidcraft::units::UnitSystem::from_length(
            super::geometry_import::length_unit_for(&self.geometry, self.scale),
        );
        self.unit_system = stored_system;
        // A study saved before #148 has no temperature unit either: it takes
        // the Startup temperature for the system it settles in (#315).
        self.temperature = self.prefs.startup_temperature(stored_system);
        if let Some(baseline) = self.documents.setup_baseline.as_object_mut() {
            baseline.insert("unit_system".into(), serde_json::json!(stored_system));
        }
    }
    /// The face-tagged preview the document keeps (#147): the current
    /// model's, or the opened document's own while it is not shown yet.
    /// None unless its record names the source last read from the current
    /// model file: a preview never outlives its model into another
    /// document, whichever path replaced the model. None as well once the
    /// file is found to hold other bytes than those last read from it (it
    /// was changed in place); a save also checks the source it writes
    /// against the record ([`replace_preview`]).
    pub(super) fn kept_store(&self) -> Option<&super::home::StoredPreview> {
        let stored = self
            .preview_store
            .as_ref()
            .or(self.opened_preview.as_ref())?;
        let (file, digest) = self.source_digest.as_ref()?;
        let changed = self.preview_source_changed();
        (*file == self.geometry && !file.is_empty() && *digest == stored.record.source && !changed)
            .then_some(stored)
    }
    pub(super) fn kept_preview(&self) -> Option<super::home::StoredPreview> {
        self.kept_store().cloned()
    }
    /// Forget the model's preview and all read from it: its snapshot, mesh,
    /// faces, regions and the stored preview with its source digest. Every
    /// path that clears or replaces the model calls it (#147).
    pub(super) fn forget_model_preview(&mut self) {
        self.preview_source = None;
        self.preview_mesh = None;
        self.stl_shells.clear();
        self.step_faces = None;
        self.regions = None;
        self.preview_store = None;
        self.opened_preview = None;
        self.opened_view_of = None;
        self.source_digest = None;
    }
    /// Whether a study is open: a document, a Case folder or a model. New
    /// and Close leave none (the Start page), and so does a fresh start.
    pub(super) fn study_open(&self) -> bool {
        self.documents.document.is_some() || !self.case.is_empty() || !self.geometry.is_empty()
    }

    pub(super) fn sync_document(&mut self, capture: bool) -> anyhow::Result<()> {
        anyhow::ensure!(!self.documents.persisting(), "Document persistence is busy");
        if self.documents.document.is_none() {
            self.documents.document = Some(Document::new("Untitled", Default::default())?);
        }
        let setup = self.setup_value();
        let view = self.view_value();
        let kept = self.kept_preview();
        let inputs = (self.case.clone(), self.geometry.clone());
        let changed = self.documents.observed_inputs.as_ref() != Some(&inputs);
        self.documents.observed_inputs = Some(inputs);
        let doc = self.documents.document.as_mut().unwrap();
        if changed || doc.manifest().setup != setup {
            doc.set_setup(setup);
        }
        if doc.manifest().view != view {
            doc.set_view(view);
        }
        // The Design's, Geometry's and Scenario's names live in the Study
        // (#214): keep the document's record in step, so a rename is saved,
        // counts as unsaved, and reaches a recovery snapshot. A saved
        // document's record is the located Study, as Save writes it; one
        // with no path yet and no record (a new study) keeps the Study as it
        // is in memory until its first save locates it. A record that cannot
        // be located keeps its last one.
        if let Some((study, root)) = &self.documents.study {
            let located = match &self.documents.path {
                Some(path) => study.located(path, root).ok(),
                // A record already on the document is the located Study of
                // its last save (a recovery, template or example copy opens
                // with no path yet): keep the folder it holds, but let the
                // names it shows follow the in-memory Study, so a rename
                // counts as unsaved work without losing where the Study
                // folder is.
                None if doc.manifest().study.is_some() => {
                    doc.manifest().study.as_ref().map(|record| {
                        let mut named = record.clone();
                        named.designs = study.designs.clone();
                        named
                    })
                }
                None => Some(study.clone()),
            };
            if let Some(located) = located {
                if doc.manifest().study.as_ref() != Some(&located) {
                    doc.set_study(Some(located));
                }
            }
        }
        if capture {
            doc.update_assets(|doc| {
                if std::path::Path::new(&self.case).is_dir() {
                    document_case::capture(doc, std::path::Path::new(&self.case))?;
                }
                replace_source(doc, "source/", &self.geometry)?;
                replace_preview(doc, kept.as_ref())?;
                Ok(())
            })?;
        }
        if capture {
            self.documents.capture_failed = false;
        }
        if self.job.is_some() && !doc.manifest().interrupted {
            doc.set_interrupted(true);
        }
        Ok(())
    }
    pub(super) fn start_capture(&mut self, next: CaptureNext) -> anyhow::Result<()> {
        self.sync_document(false)?;
        let case = self.case.clone();
        // Capture the actual selected geometry, not a stale preview snapshot.
        let geometry = self.geometry.clone();
        let preview = self.kept_preview();
        let document = self.documents.document.take().unwrap();
        self.documents.worker = Some(PersistenceWorker::spawn(
            document,
            PathBuf::new(),
            true,
            move |doc| {
                doc.update_assets(|doc| {
                    if std::path::Path::new(&case).is_dir() {
                        document_case::capture(doc, std::path::Path::new(&case))?;
                    }
                    replace_source(doc, "source/", &geometry)?;
                    replace_preview(doc, preview.as_ref())?;
                    Ok(())
                })
            },
        ));
        self.documents.capture_next = Some(next);
        self.status = "Capturing document…".into();
        Ok(())
    }
    /// The operation a document capture will dispatch, if one is pending.
    /// Solve reads it to tell a queued mesh from a refused start (#48).
    pub(super) fn capture_dispatch(&self) -> Option<&Command> {
        match &self.documents.capture_next {
            Some(CaptureNext::Dispatch(command)) => Some(command),
            _ => None,
        }
    }
    pub(super) fn start_history_work(
        &mut self,
        work: impl FnOnce(&mut Document) -> anyhow::Result<simulations::HistoryCompletion>
            + Send
            + 'static,
    ) -> anyhow::Result<()> {
        self.sync_document(false)?;
        let (tx, rx) = std::sync::mpsc::channel();
        let document = self.documents.document.take().unwrap();
        self.documents.worker = Some(PersistenceWorker::spawn(
            document,
            PathBuf::new(),
            true,
            move |doc| {
                let completion = work(doc)?;
                tx.send(completion)
                    .map_err(|_| anyhow::anyhow!("History receiver closed"))
            },
        ));
        self.documents.history_completion = Some(rx);
        Ok(())
    }
    pub(super) fn cancel_pending_dispatch(&mut self) {
        if self.documents.validating_dispatch
            || matches!(self.documents.capture_next, Some(CaptureNext::Dispatch(_)))
        {
            self.documents.validating_dispatch = false;
            self.simulations.captured = None;
            self.documents.capture_next = None;
            self.status = "Operation cancelled before dispatch; waiting for capture".into();
        }
    }
    pub(super) fn start_open(&mut self, path: PathBuf, recovery: bool) -> anyhow::Result<()> {
        anyhow::ensure!(
            !self.documents.persisting()
                && self.job.is_none()
                && self.preview_read.is_none()
                && self.folder_pick.is_none()
                && self.recovery.is_none(),
            "Workspace is not quiescent"
        );
        let input = path.clone();
        let example = self.opening_example.as_ref() == Some(&path);
        let handle = std::thread::spawn(move || {
            std::panic::catch_unwind(|| OpenedDocument::load(&input, recovery, example))
                .map_err(|_| "Document open worker panicked".to_owned())
                .and_then(|r| r.map_err(|e| format!("{e:#}")))
        });
        self.documents.opening = Some(OpenWorker {
            handle: Some(handle),
            path,
            recovery,
        });
        Ok(())
    }
    fn poll_open(&mut self) {
        if !self
            .documents
            .opening
            .as_ref()
            .is_some_and(|w| w.handle.as_ref().unwrap().is_finished())
        {
            return;
        }
        let mut worker = self.documents.opening.take().unwrap();
        match worker.handle.take().unwrap().join() {
            Ok(Ok(opened)) => {
                self.install_opened(opened, worker.path.clone(), worker.recovery);
                self.documents.error.clear();
            }
            Ok(Err(error)) => {
                self.opening_example = None;
                self.documents.error = error;
            }
            Err(_) => self.documents.error = "Document open worker terminated unexpectedly".into(),
        }
    }
    pub(super) fn document_picker(&mut self, save: bool, ctx: &egui::Context) {
        if self.documents.picker.is_some() || self.documents.persisting() {
            return;
        }
        use crate::file_chooser::{Ask, Kind};
        // A study never asks where to save: it has one document (save_target).
        self.documents.picker_start = self.browse_start().map(str::to_owned);
        let ask = if save {
            Ask::new(Kind::Save).file_name("Untitled.flc")
        } else {
            Ask::new(Kind::Open)
        }
        .filter("Fluidcraft document", &["flc"])
        .directory(self.documents.picker_start.clone());
        let picker = self
            .files
            .ask(ask, "document-picker", ctx, move |answer| (save, answer));
        self.documents.picker = Some(picker);
    }
    pub(super) fn save_document(&mut self, path: PathBuf) -> anyhow::Result<()> {
        self.start_persistence(path, false)
    }
    fn start_persistence(&mut self, path: PathBuf, snapshot: bool) -> anyhow::Result<()> {
        self.start_persistence_as(path, snapshot, false)
    }
    /// `recovery`: an automatic recovery snapshot, written in the background
    /// under a capture lock that leaves the case readable, reading only the
    /// case files changed since this session last read them.
    fn start_persistence_as(
        &mut self,
        path: PathBuf,
        snapshot: bool,
        recovery: bool,
    ) -> anyhow::Result<()> {
        anyhow::ensure!(!self.documents.persisting(), "Document persistence is busy");
        // A case-file update holds the case lock the capture needs: let it finish.
        self.wait_for_case_update();
        anyhow::ensure!(
            self.preview_read.is_none() && self.folder_pick.is_none() && self.recovery.is_none(),
            "Workspace is not quiescent"
        );
        anyhow::ensure!(
            !self.documents.capture_failed || self.job.is_none(),
            "Last capture failed; cannot save a running snapshot"
        );
        // Two documents never share a Study folder (docs/adr/0008): until
        // Save As copies the whole study, a saved study is only saved again
        // to its own document.
        // A study has exactly one document, recorded in its Study folder's
        // marker: saving to any other is refused, even without a path.
        // A refusal says what to do instead.
        if let (false, Some((study, root))) = (snapshot, &self.documents.study) {
            if let Some(current) = &self.documents.path {
                anyhow::ensure!(same_file(current, &path), SAVE_AS_STUDY);
            }
            fluidcraft::study::check_document(root, &path).map_err(|e| {
                let own = self
                    .documents
                    .path
                    .clone()
                    .or_else(|| study.document(root).ok());
                match (e.downcast_ref::<fluidcraft::study::OtherDocument>(), own) {
                    (Some(other), _) => anyhow::anyhow!(
                        "{SAVE_AS_STUDY} {other} To work on that document, close this study and open {}.",
                        other.recorded.display()
                    ),
                    (None, Some(own)) => anyhow::anyhow!(
                        "{e:#} Use Save, which writes this study's document {}, or close this study and open {}.",
                        own.display(),
                        own.display()
                    ),
                    (None, None) => e,
                }
            })?;
        }
        // The Study folder whose marker records the document once written.
        let record = match &self.documents.study {
            Some((_, root)) if !snapshot => Some(root.clone()),
            _ => None,
        };
        // A document without a Study folder (an example or template copy)
        // gets one beside it when first saved: its case is copied there.
        let adopt = self.documents.study.is_none() && !snapshot;
        anyhow::ensure!(
            !adopt || self.job.is_none(),
            "Wait for the operation to finish before saving: the first save creates the Study folder."
        );
        // The Study folder relative to the file written.
        let located = match &self.documents.study {
            Some((study, root)) if snapshot => study.located(&path, root).ok(),
            Some((study, root)) => Some(study.located(&path, root)?),
            None => None,
        };
        let in_study = located.is_some();
        self.sync_document(false)?;
        let (history, selection) = self.history_snapshot()?;
        // Scenarios whose working case is the study's Case folder: kept by
        // reference, never copied into the document.
        let mut case_folders = self.case_folder_references();
        let capture = self.job.is_none();
        let case = self.case.clone();
        let geometry = self.geometry.clone();
        let preview = self.kept_preview();
        let scenario_paths = self.simulations.case_paths.clone();
        let geometry_paths = self.simulations.geometry_paths.clone();
        let destination = path.clone();
        let (adopted_tx, adopted_rx) = std::sync::mpsc::channel();
        let document = self.documents.document.take().unwrap();
        self.documents.worker = Some(PersistenceWorker::spawn(
            document,
            path,
            snapshot,
            move |doc| {
                let mut located = located;
                let mut record = record;
                if adopt {
                    let name = destination
                        .file_stem()
                        .and_then(|n| n.to_str())
                        .filter(|n| fluidcraft::study::name_problem(n).is_none())
                        .unwrap_or("Study")
                        .to_owned();
                    // The marker records the chosen document from the start,
                    // so a retry after a failed write saves there too.
                    let file = destination
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or_default()
                        .to_owned();
                    let folder = destination
                        .parent()
                        .filter(|p| !p.as_os_str().is_empty())
                        .unwrap_or(std::path::Path::new("."));
                    anyhow::ensure!(
                        folder.is_dir(),
                        "The folder for the document does not exist: {}",
                        folder.display()
                    );
                    let (study, root) = fluidcraft::study::Study::adopt(
                        std::path::Path::new(&case),
                        folder,
                        &name,
                        &file,
                    )
                    .map_err(|e| anyhow::anyhow!("The Study folder was not created: {e:#}"))?;
                    located = Some(study.located(&destination, &root)?);
                    record = Some(root.clone());
                    // The copied case is now the Case folder of its Scenario.
                    if let Some(reference) = study.case_reference() {
                        for (id, path) in &scenario_paths {
                            if *path == case {
                                case_folders.insert(*id, reference.clone());
                            }
                        }
                    }
                    let _ = adopted_tx.send((study, root));
                }
                if capture {
                    doc.update_assets(|doc| {
                        simulations::capture_scenarios(doc, &scenario_paths, &case_folders)?;
                        simulations::capture_geometry(doc, &geometry_paths)?;
                        if in_study || adopt {
                            // The case lives in its Case folder: a save writes
                            // the document only, without copies of the case.
                            if !snapshot {
                                drop_case_copies(doc);
                            }
                        } else if std::path::Path::new(&case).is_dir() {
                            let case = std::path::Path::new(&case);
                            if recovery {
                                document_case::capture_for_recovery(doc, case)?;
                            } else {
                                document_case::capture(doc, case)?;
                            }
                        }
                        replace_source(doc, "source/", &geometry)?;
                        replace_preview(doc, preview.as_ref())?;
                        Ok(())
                    })?;
                } else if in_study && !snapshot {
                    // During a run the document still holds the case copied
                    // when the run started. A study's case lives in its Case
                    // folder, and the run's evidence is captured by its
                    // history record when the run ends: drop the copy.
                    doc.update_assets(|doc| {
                        drop_case_copies(doc);
                        Ok(())
                    })?;
                }
                simulations::persist(doc, &history, selection, &case_folders)?;
                if snapshot {
                    doc.save_snapshot_with_study(&destination, located)
                } else {
                    if located.is_some() {
                        doc.set_study(located);
                    }
                    doc.save(&destination)?;
                    match record {
                        Some(root) => {
                            fluidcraft::study::Study::record_document(&root, &destination)
                        }
                        None => Ok(()),
                    }
                }
            },
        ));
        if adopt {
            if let Some(worker) = &mut self.documents.worker {
                worker.adopted = Some(adopted_rx);
            }
        }
        if let Some(worker) = &mut self.documents.worker {
            worker.background = recovery;
        }
        Ok(())
    }
    /// The case the next queued request would run on: the target of a
    /// waiting case switch, else the current case.
    pub(super) fn queued_case(&self) -> String {
        self.documents
            .after_recovery
            .iter()
            .rev()
            .find_map(|q| match &q.next {
                AfterRecovery::Recent(case) => Some(case.clone()),
                next => next.switch().map(String::from),
            })
            .unwrap_or_else(|| self.case.clone())
    }
    /// Defer `next` until the recovery snapshot is written; says so.
    /// Requests are kept in order, so a Save asked for before an operation is
    /// written first. Save and Save As are always accepted, and a repeat
    /// merges into the one waiting; past the limit any other request is
    /// refused and the status says so. A case switch drops the operations
    /// and actions waiting for the case it leaves, and says so.
    pub(super) fn after_recovery(&mut self, next: AfterRecovery) {
        const WAITING: &str = "Waiting a moment for the recovery snapshot…";
        let queue = &self.documents.after_recovery;
        match &next {
            AfterRecovery::Save | AfterRecovery::SaveAs => {
                let same = std::mem::discriminant(&next);
                if queue
                    .iter()
                    .any(|q| std::mem::discriminant(&q.next) == same)
                {
                    self.status = format!("{WAITING} Already waiting to save.");
                    return;
                }
            }
            AfterRecovery::SetCase(..) | AfterRecovery::Accept(..) => {}
            _ => {
                if queue.iter().filter(|q| !q.next.document_wide()).count() >= AFTER_RECOVERY_LIMIT
                {
                    self.status = "Still waiting for the recovery snapshot; this request was not queued. Try again in a moment.".into();
                    return;
                }
            }
        }
        let mut status = WAITING.to_owned();
        let mut notice = None;
        if let Some(case) = next.switch() {
            // Only the last switch is kept; what waited for the cases it
            // leaves is dropped, and said so now and when the switch runs.
            let mut operations = 0;
            self.documents.after_recovery.retain(|q| {
                let switch = q.next.switch().is_some();
                let keep = !switch && (q.next.document_wide() || q.case == case);
                operations += usize::from(!keep && !switch);
                keep
            });
            if operations > 0 {
                let dropped = format!(
                    "{operations} waiting request{} for the previous case",
                    if operations == 1 { "" } else { "s" }
                );
                status = format!("{WAITING} The case changes: {dropped} will not run.");
                notice = Some(format!("{dropped} did not run."));
            }
        }
        let case = self.queued_case();
        self.status = status;
        self.documents
            .after_recovery
            .push_back(Queued { case, notice, next });
    }
    /// Run the requests that waited for a recovery snapshot, oldest first.
    /// Each waits until the work started by the one before it lets it run:
    /// a document write for every request, and a running job for anything
    /// but Save and Save As. A request asked for another case than the
    /// current one is never run.
    pub(super) fn run_after_recovery(&mut self, ctx: &egui::Context) {
        while let Some(next) = self.documents.after_recovery.front() {
            let saving = matches!(next.next, AfterRecovery::Save | AfterRecovery::SaveAs);
            // An unsaved-changes prompt (from a queued Open Recent or
            // action) is answered before anything after it runs.
            if self.documents.persisting()
                || self.documents.picker.is_some()
                || self.documents.pending.is_some()
                || (self.job.is_some() && !saving)
            {
                return;
            }
            let Queued { case, notice, next } = self.documents.after_recovery.pop_front().unwrap();
            if self
                .status
                .starts_with("Waiting a moment for the recovery snapshot…")
            {
                self.status.clear();
            }
            if !next.document_wide() && case != self.case {
                self.status = "A request made for the previous case was not run.".into();
                continue;
            }
            match next {
                AfterRecovery::Command(command) => self.start(command),
                AfterRecovery::Action(action) => self.request_document_action(action, ctx),
                AfterRecovery::Save => self.file_save(ctx),
                AfterRecovery::SaveAs => self.file_save_as(ctx),
                AfterRecovery::Recent(path) => self.open_recent(path),
                AfterRecovery::SetCase(case, study) => self.set_case(case, study),
                AfterRecovery::Accept(_, new) => self.start_new_study(new),
            }
            if let Some(notice) = notice {
                self.status = format!("{} {notice}", self.status);
            }
        }
    }
    pub(super) fn poll_persistence(&mut self, ctx: &egui::Context) {
        if !self
            .documents
            .worker
            .as_ref()
            .is_some_and(|w| w.handle.as_ref().unwrap().is_finished())
        {
            return;
        }
        let mut worker = self.documents.worker.take().unwrap();
        let next = self.documents.capture_next.take();
        let history_completion = self.documents.history_completion.take();
        match worker.handle.take().unwrap().join() {
            Ok((document, result)) => {
                self.documents.document = Some(document);
                // A first save created the Study folder and copied the case
                // there (even if writing the document then failed): work goes
                // on in its Case folder.
                if let Some((study, root)) = worker.adopted.take().and_then(|rx| rx.try_recv().ok())
                {
                    let case = study.case_folder(&root).to_string_lossy().into_owned();
                    if let Some(id) = self.simulations.scenario {
                        if self.simulations.case_paths.get(&id) == Some(&self.case) {
                            self.simulations.case_paths.insert(id, case.clone());
                        }
                    }
                    self.case = case;
                    self.documents.observed_inputs =
                        Some((self.case.clone(), self.geometry.clone()));
                    self.documents.study = Some((study, root));
                    self.settle_case_files();
                }
                // The view stays interactive while the worker owns its snapshot.
                // Reconcile current metadata before a successful save can consume
                // a pending destructive action; newer edits need another decision.
                let metadata_synced = match self.sync_document(false) {
                    Ok(()) => true,
                    Err(error) => {
                        self.documents.error = error.to_string();
                        false
                    }
                };
                // #308: a completed write captures the document as it is
                // now (metadata included); changes after this point trigger
                // the next recovery snapshot, and an idle document is not
                // rewritten while the interval above passes.
                if result.is_ok() {
                    self.documents.recovery_revision =
                        self.documents.document.as_ref().map(Document::revision);
                }
                match result {
                    Ok(()) => {
                        self.documents.capture_failed = false;
                        if metadata_synced {
                            self.documents.error.clear();
                        }
                        if let Some(rx) = history_completion {
                            match rx.recv() {
                                Ok(completion) => self.finish_history_work(completion),
                                Err(_) => {
                                    self.documents.validating_dispatch = false;
                                    self.simulations.captured = None;
                                    self.documents.error =
                                        "History worker returned no result".into()
                                }
                            }
                        }
                        if let Some(next) = next {
                            match next {
                                CaptureNext::Dispatch(command)
                                    if !self.closing && self.documents.pending.is_none() =>
                                {
                                    self.dispatch_command(command)
                                }
                                CaptureNext::Dispatch(_) => {}
                                CaptureNext::Terminal(result) => {
                                    // Captured failures/cancellations remain partial evidence.
                                    self.documents
                                        .document
                                        .as_mut()
                                        .unwrap()
                                        .set_interrupted(result.is_err());
                                    self.finish_terminal(ctx, result);
                                }
                            }
                        } else if !worker.snapshot {
                            self.documents.path = Some(worker.path.clone());
                            self.status = "Native document saved with all retained assets".into();
                            // Preferences → Security → Sign cases when saving (#120).
                            self.sign_after_save();
                            // Running saves contain only the pre-run snapshot. Ask again
                            // after cleanup and capture make terminal evidence dirty.
                            if self.job.is_none()
                                && metadata_synced
                                && self
                                    .documents
                                    .document
                                    .as_ref()
                                    .is_some_and(|doc| !doc.dirty())
                            {
                                if let Some(action) = self.documents.pending.take() {
                                    self.perform_document_action(action, ctx);
                                }
                            }
                        }
                    }
                    Err(error) => {
                        if self.documents.validating_dispatch {
                            self.documents.validating_dispatch = false;
                            self.simulations.captured = None;
                        }
                        self.documents.capture_failed = true;
                        self.documents.error = error.clone();
                        self.detail = format!("Document capture failed: {error}");
                        if let Some(CaptureNext::Terminal(result)) = next {
                            self.finish_terminal(ctx, result);
                        }
                    }
                }
            }
            Err(_) => {
                self.documents.validating_dispatch = false;
                self.simulations.captured = None;
                self.documents.error =
                    "Document worker terminated unexpectedly; preserve working files".into();
                self.recovery = Some(self.documents.error.clone());
            }
        }
    }
    #[cfg(test)]
    pub(super) fn open_document(&mut self, path: PathBuf, recovery: bool) -> anyhow::Result<()> {
        anyhow::ensure!(!self.documents.persisting(), "Document persistence is busy");
        let example = self.opening_example.as_ref() == Some(&path);
        let opened = OpenedDocument::load(&path, recovery, example)?;
        self.install_opened(opened, path, recovery);
        Ok(())
    }
    fn install_opened(&mut self, opened: OpenedDocument, path: PathBuf, recovery: bool) {
        let OpenedDocument {
            case,
            simulations,
            document: mut doc,
            working,
            source_directory,
            study,
            notice,
            model,
            preview,
        } = opened;
        // Consume the template marker in private staging, never in the original.
        let template =
            doc.manifest().view.get("fluidcraft_template") == Some(&serde_json::json!(1));
        if template {
            let mut view = doc.manifest().view.clone();
            view.as_object_mut().unwrap().remove("fluidcraft_template");
            doc.set_view(view);
        }
        // A downloaded example stays pristine: it opens as an unsaved copy.
        let example = self.opening_example.take().is_some_and(|p| p == path);
        let setup = doc.manifest().setup.clone();
        let view = doc.manifest().view.clone();
        self.documents.view_metadata = view.clone();
        self.restart_document_view();
        (self.output.log).remark(&format!("Opening {}", path.display()));
        // Another document: nothing read from the last model stays. The
        // model is set before the setup, as an older setup's unit needs it.
        self.forget_model_preview();
        self.geometry = model;
        self.opened_view_of = Some(self.geometry.clone());
        // A STEP model's faces come back from the preview kept with it; an
        // STL is read again. Neither runs a tool (#147).
        if let Some(stored) = preview {
            self.source_digest = Some((self.geometry.clone(), stored.record.source.clone()));
            self.opened_preview = Some(stored);
        }
        self.apply_setup_value(&setup, false);
        self.yaw = view["yaw"].as_f64().unwrap_or(super::HOME_YAW);
        self.pitch = view["pitch"].as_f64().unwrap_or(super::HOME_PITCH);
        // A study from before the view could roll (#258) opens level.
        self.roll = view["roll"].as_f64().unwrap_or(0.0);
        self.zoom = view["zoom"].as_f64().unwrap_or(1.0) as f32;
        self.pan = vec2(
            view["pan"][0].as_f64().unwrap_or(0.0) as f32,
            view["pan"][1].as_f64().unwrap_or(0.0) as f32,
        );
        self.visible = view["visible"].as_bool().unwrap_or(true);
        self.study_tree = Default::default();
        self.set_stage(stage_from_view(&view));
        self.marks = super::stages::Marks::from_value(&view["stage_marks"]);
        // A document from before slices has none: its field load adds the
        // one default slice it used to show.
        self.fields = Default::default();
        self.fields.slices = fluidcraft::slices::Slices::from_value(&view["slices"]);
        self.fields.legend_units =
            serde_json::from_value(view["result_units"].clone()).unwrap_or_default();
        // A document from before the vector display settings (#349) holds
        // no `vector_display` entry: the arrows take the readable
        // defaults. The settings round-trip as the document saved them.
        self.fields.restore_vector_settings(&view["vector_display"]);
        // #336: the custom result quantities round-trip as the document
        // saved them; a document from before #336 holds none, and an entry
        // this build cannot read is dropped.
        self.fields.restore_custom(&view["custom_quantities"]);
        // A document from before the geometry tree hides nothing, and from
        // before bodies could be renamed holds no names.
        self.geometry_tree = super::geometry_tree::GeometryTree {
            hidden: fluidcraft::geometry_tree::Hidden::from_value(&view["geometry"]),
            names: fluidcraft::geometry_tree::Names::from_value(&view["geometry"]),
            ..Default::default()
        };
        // How the saved hidden bodies are numbered (#39).
        self.bodies_from_file = view["geometry"]["bodies"].as_str() == Some("file");
        self.body_note = None;
        self.documents.view_baseline = serde_json::Value::Null;
        self.documents.view_baseline = self.view_value();
        self.case = case;
        self.place_log();
        let stl = fluidcraft::geometry::SourceKind::of(std::path::Path::new(&self.geometry))
            .is_ok_and(|kind| kind == fluidcraft::geometry::SourceKind::Stl);
        self.mesh = None;
        self.detail.clear();
        self.documents.capture_failed = false;
        self.documents.document = Some(doc);
        self.documents.working = Some(working);
        self.documents.study = study;
        self.documents.source_directory = Some(source_directory);
        self.simulations = simulations;
        self.documents.observed_inputs = Some((self.case.clone(), self.geometry.clone()));
        self.settle_legacy_units();
        self.documents.path = if recovery || template || example {
            None
        } else {
            Some(path)
        };
        if recovery {
            self.documents.document.as_mut().unwrap().set_setup(setup);
        }
        self.home_page = false;
        self.auto_results = example && self.stage == super::RESULTS;
        self.auto_preview = example || self.opened_preview.is_some() || stl;
        self.status = if example {
            "Opened the example as an unsaved copy at Results; loading the base run's saved field. Save chooses a new destination"
        } else if template {
            "Created unsaved template copy; Save chooses a new destination"
        } else {
            "Opened inert native document; no tools executed"
        }
        .into();
        if let Some(notice) = notice {
            self.status = format!("{} {notice}", self.status);
        }
        // Saved initial conditions that could not be read are kept (#151).
        if let Some(notice) = self.initial_unreadable_notice() {
            self.status = format!("{} {notice}", self.status);
        }
    }
    pub(super) fn request_document_open(&mut self, ctx: &egui::Context) {
        self.request_document_action(Action::Open, ctx);
    }
    pub(super) fn request_document_action(&mut self, action: Action, ctx: &egui::Context) {
        // A value being typed counts as a change before the document goes.
        self.commit_drafts();
        if self.documents.recovering() && self.job.is_none() && self.documents.picker.is_none() {
            self.after_recovery(AfterRecovery::Action(action));
            return;
        }
        if self.job.is_some() || self.documents.picker.is_some() || self.documents.persisting() {
            return;
        }
        if self
            .documents
            .document
            .as_ref()
            .is_some_and(Document::dirty)
        {
            self.documents.pending = Some(action);
        } else {
            self.perform_document_action(action, ctx);
        }
    }
    fn cancel_document_action(&mut self) {
        if matches!(self.documents.pending.take(), Some(Action::Selection)) {
            self.cancel_selection();
            self.documents.selection_prompt_focused = false;
        }
        self.documents.prompt_focused = false;
        self.restore_commands_focus = 2;
        // Cancelling the prompt cancels a close, and so a Restart now; the
        // restart offer then shows again and keeps focus.
        if self.update_check.restart_cancelled() {
            self.restore_commands_focus = 0;
        }
    }
    pub(super) fn request_setup_selection(&mut self, ctx: &egui::Context) {
        // Start needs the case directory the New case dialog asks for.
        if self.selection_ready() {
            self.request_document_action(Action::Selection, ctx);
        }
    }
    pub(super) fn perform_document_action(&mut self, action: Action, ctx: &egui::Context) {
        self.documents.prompt_focused = false;
        self.restore_commands_focus = 2;
        match action {
            Action::Selection => {
                // Reset the document view here as well as in start_new_study
                // (#217): accept_selection can return early when the selection
                // is no longer ready, and a reset document must not sit beside
                // the previous case's plot view.
                self.restart_document_view();
                self.documents = Documents::default();
                self.fields = Default::default();
                self.geometry_tree = Default::default();
                self.study_tree = Default::default();
                self.simulations = Default::default();
                self.accept_selection();
            }
            Action::Recover(path) => {
                if let Err(e) = self.start_open(path, true) {
                    self.documents.error = e.to_string();
                }
            }
            Action::Open => self.document_picker(false, ctx),
            Action::Recent(case) => self.open_recent_study(case),
            Action::OpenExample(path) => {
                self.opening_example = Some(path.clone());
                if let Err(e) = self.start_open(path, false) {
                    self.opening_example = None;
                    self.documents.error = e.to_string();
                }
            }
            Action::Close => {
                if self.job.is_some() || self.documents.persisting() || self.preview_read.is_some()
                {
                    self.documents.pending = Some(Action::Close);
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    return;
                }
                self.documents.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Action::New | Action::CloseDocument => {
                let open = self.study_open();
                self.restart_document_view();
                self.fields = Default::default();
                self.geometry_tree = Default::default();
                self.study_tree = Default::default();
                self.simulations = Default::default();
                self.documents = Documents::default();
                // What was said of the last study goes with it, from the
                // status line and so from the new log (#254); what was said
                // with none open, such as a notice at start-up, stays.
                if open {
                    self.status = super::NO_STUDY_STATUS.into();
                    self.detail.clear();
                }
                self.case.clear();
                self.geometry.clear();
                self.mesh = None;
                self.forget_model_preview();
                self.apply_setup_value(&serde_json::Value::Null, true);
                self.home_page = true;
                self.home_section = if matches!(action, Action::New) {
                    HomeAction::New
                } else {
                    HomeAction::Start
                };
            }
        }
    }
    // Shared by the document bar, the File menu and its shortcuts.
    pub(super) fn file_new_enabled(&self) -> bool {
        self.case_editable()
    }
    pub(super) fn file_save_enabled(&self) -> bool {
        (!self.documents.persisting() || self.documents.recovering())
            && self.documents.picker.is_none()
    }
    pub(super) fn file_save_as_enabled(&self) -> bool {
        !self.documents.busy()
    }
    pub(super) fn file_new(&mut self, ctx: &egui::Context) {
        if self.file_new_enabled() {
            self.request_document_action(Action::New, ctx);
        } else {
            self.announce_unavailable("New");
        }
    }
    pub(super) fn file_open(&mut self, ctx: &egui::Context) {
        if self.file_new_enabled() {
            self.request_document_open(ctx);
        } else {
            self.announce_unavailable("Open");
        }
    }
    pub(super) fn file_close(&mut self, ctx: &egui::Context) {
        if self.file_new_enabled() {
            self.request_document_action(Action::CloseDocument, ctx);
        } else {
            self.announce_unavailable("Close");
        }
    }
    // A refused shortcut or menu item says why in the polite status region.
    pub(super) fn announce_unavailable(&mut self, action: &str) {
        self.status = format!("{action} unavailable while an operation runs");
    }
    pub(super) fn file_save(&mut self, ctx: &egui::Context) {
        if !self.file_save_enabled() {
            return;
        }
        // A value being typed is saved, as its command.
        self.commit_drafts();
        if self.documents.recovering() {
            self.after_recovery(AfterRecovery::Save);
            return;
        }
        self.save_or_ask(ctx);
    }
    /// Save to the document's path; a study without one saves to its
    /// recorded (or default) document. Only a document outside any study
    /// asks where.
    fn save_or_ask(&mut self, ctx: &egui::Context) {
        match self.save_target() {
            Ok(Some(path)) => {
                if let Err(e) = self.save_document(path) {
                    self.documents.error = format!("{e:#}");
                }
            }
            Ok(None) => self.document_picker(true, ctx),
            Err(e) => self.documents.error = format!("{e:#}"),
        }
    }
    /// Where Save writes without asking: the document's path, else the
    /// study's one document (docs/adr/0008). None outside a study.
    fn save_target(&self) -> anyhow::Result<Option<PathBuf>> {
        if let Some(path) = &self.documents.path {
            return Ok(Some(path.clone()));
        }
        match &self.documents.study {
            Some((study, root)) => Ok(Some(study.document(root)?)),
            None => Ok(None),
        }
    }
    pub(super) fn file_save_as(&mut self, ctx: &egui::Context) {
        self.commit_drafts();
        if self.documents.recovering() && self.documents.picker.is_none() {
            self.after_recovery(AfterRecovery::SaveAs);
        } else if self.file_save_as_enabled() {
            // A study has one document: the save dialog never picks another
            // place for it. Until Save As copies the whole study (#158), a
            // saved study is refused and an unsaved one saves to its own.
            match (&self.documents.study, &self.documents.path) {
                (Some(_), Some(_)) => self.documents.error = SAVE_AS_STUDY.into(),
                (Some(_), None) => self.save_or_ask(ctx),
                (None, _) => self.document_picker(true, ctx),
            }
        }
    }
    pub(super) fn file_recover(&mut self) {
        if !self.file_new_enabled() {
            return;
        }
        self.documents.recovery_candidates = self
            .recovery_folder
            .create()
            .ok()
            .and_then(|p| std::fs::read_dir(p).ok())
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "flc"))
            .collect();
        self.documents.recovery_list_focused = false;
        if self.documents.recovery_candidates.is_empty() {
            self.status = "No recovery snapshots found".into();
        }
    }
    pub(super) fn document_frame(&mut self, ctx: &egui::Context) {
        // Closing the window: a value being typed counts as a change.
        if ctx.input(|i| i.viewport().close_requested()) || self.closing {
            self.commit_drafts();
        }
        // Observe close before polling: a ready capture must not dispatch in the
        // same frame that the user asks to leave.
        if self.documents.persisting()
            && (ctx.input(|i| i.viewport().close_requested()) || self.closing)
        {
            self.cancel_pending_dispatch();
            self.documents.pending = Some(Action::Close);
            self.closing = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        self.poll_open();
        self.poll_persistence(ctx);
        self.run_after_recovery(ctx);
        if self.recovery.is_some() {
            return;
        }
        if self.documents.persisting() {
            if ctx.input(|i| i.viewport().close_requested()) || self.closing {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.cancel_pending_dispatch();
                self.closing = false;
                self.documents.pending = Some(Action::Close);
            }
            ctx.request_repaint_after(Duration::from_millis(50));
            return;
        }
        if self.study_open() {
            if let Err(e) = self.sync_document(false) {
                self.documents.error = e.to_string();
            }
        }
        if (ctx.input(|i| i.viewport().close_requested()) || self.closing)
            && !self.documents.allow_close
            && self.job.is_none()
            && self
                .documents
                .document
                .as_ref()
                .is_some_and(Document::dirty)
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.closing = false;
            self.documents.pending = Some(Action::Close);
        }
        let picked = match self.documents.picker.as_ref().map(|rx| rx.try_recv()) {
            Some(Ok(value)) => Some(value),
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.documents.picker = None;
                self.documents.error = "Document picker disconnected".into();
                self.documents.prompt_focused = false;
                if self.documents.pending.is_none() {
                    self.restore_commands_focus = 2;
                }
                None
            }
            _ => None,
        };
        if let Some((save, answer)) = picked {
            self.documents.picker = None;
            self.documents.prompt_focused = false;
            if self.documents.pending.is_none() {
                self.restore_commands_focus = 2;
            }
            match answer {
                Ok(Some(path)) => {
                    let result = if save {
                        self.save_document(path)
                    } else {
                        self.start_open(path, false)
                    };
                    if let Err(e) = result {
                        self.documents.error = format!("{e:#}");
                    }
                }
                Ok(None) => {}
                Err(e) => self.documents.error = format!("File chooser unavailable: {e}."),
            }
        }
        if self.documents.pending.is_some()
            && self.job.is_none()
            && self.preview_read.is_none()
            && self.documents.picker.is_none()
            && !self.documents.persisting()
        {
            let reverse = ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab));
            let tab =
                reverse || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab));
            if tab {
                ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
            }
            let first_frame = !self.documents.prompt_focused;
            self.documents.prompt_focused = true;
            let modal = egui::Modal::new(egui::Id::unique("unsaved-changes")).show(ctx, |ui| {
                ui.heading("Unsaved changes");
                ui.ctx().accesskit_node_builder(ui.scope_id(), |node| {
                    node.set_role(egui::accesskit::Role::Dialog);
                    node.set_label("Unsaved changes");
                });
                ui.label("Save changes before continuing?");
                ui.horizontal(|ui| {
                    let save = ui.button("Save");
                    if save.clicked() {
                        self.save_or_ask(ctx);
                    }
                    let discard = ui.button("Discard");
                    if discard.clicked() {
                        let a = self.documents.pending.take().unwrap();
                        self.perform_document_action(a, ctx);
                    }
                    let cancel = ui.button("Cancel");
                    if first_frame {
                        cancel.request_focus();
                    }
                    if cancel.clicked() {
                        self.cancel_document_action();
                    }
                    if tab {
                        let controls = [&save, &discard, &cancel];
                        let current = controls.iter().position(|r| r.has_focus()).unwrap_or(2);
                        controls[(current + if reverse { 2 } else { 1 }) % 3].request_focus();
                    }
                });
            });
            if modal.should_close() {
                self.cancel_document_action();
            }
        } else {
            self.documents.prompt_focused = false;
        }
        // Let keyboard traversal/activation finish before locking controls.
        // Focus alone is not activity. Cap this additional grace at five seconds
        // so continuous navigation cannot starve recovery. Existing text-edit,
        // pointer and worker safety exclusions remain in force.
        let now = Instant::now();
        let keyboard_active = ctx.input(|i| {
            !i.keys_down.is_empty()
                || i.raw.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::Key { .. }
                            | egui::Event::Text(_)
                            | egui::Event::Paste(_)
                            | egui::Event::Ime(_)
                            | egui::Event::AccessKitActionRequest(_)
                    )
                })
        });
        if keyboard_active {
            self.documents.recovery_keyboard_activity = Some(now);
        }
        let recovery_due = self
            .documents
            .last_recovery
            .is_none_or(|t| now.duration_since(t) > self.prefs.recovery_interval());
        let keyboard_recent = self
            .documents
            .recovery_keyboard_activity
            .is_some_and(|t| now.duration_since(t) < Duration::from_millis(500));
        if recovery_due && keyboard_recent {
            self.documents.recovery_keyboard_deferred.get_or_insert(now);
        }
        let keyboard_grace = keyboard_recent
            && self
                .documents
                .recovery_keyboard_deferred
                .is_none_or(|t| now.duration_since(t) < Duration::from_secs(5));
        if self.case_editable()
            && !self.documents.persisting()
            && recovery_due
            && !keyboard_grace
            && !self.documents.allow_close
            && !self.simulations.interacting()
            && !self.fields.reading()
            && !ctx.text_edit_focused()
            && !ctx.input(|i| {
                i.pointer.any_down() || i.pointer.any_pressed() || i.pointer.any_released()
            })
            && self
                .documents
                .document
                .as_ref()
                .is_some_and(Document::dirty)
            && self.documents.document.as_ref().is_some_and(|doc| {
                // #308: the interval above is the cadence and upper
                // bound of the check; the snapshot itself waits for a
                // real change, so an idle document is never rewritten.
                doc.revision() != self.documents.recovery_revision.unwrap_or(u64::MAX)
            })
        {
            let result = (|| -> anyhow::Result<()> {
                let dir = self.recovery_folder.create()?;
                let path = self
                    .documents
                    .recovery_path
                    .get_or_insert_with(|| {
                        let nanos = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_nanos();
                        dir.join(fluidcraft::recovery::snapshot_name(
                            std::process::id(),
                            nanos,
                        ))
                    })
                    .clone();
                self.start_persistence_as(path, true, true)?;
                Ok(())
            })();
            self.documents.last_recovery = Some(now);
            self.documents.recovery_keyboard_deferred = None;
            if let Err(e) = result {
                self.documents.error = format!("Recovery snapshot failed: {e}");
            }
        }
        ctx.request_repaint_after(Duration::from_secs(1));
    }
    /// Whether the document status row has anything to say. New, Open,
    /// Save, Save As and Recover are File menu items, not buttons here.
    pub(super) fn document_status_visible(&self) -> bool {
        self.documents.persisting()
            || self.documents.document.is_some()
            || self.job.is_some()
            || !self.documents.error.is_empty()
            || !self.simulations.error().is_empty()
    }
    pub(super) fn document_status(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if self.documents.persisting() {
                ui.spinner();
                ui.label("Processing document…");
                if (self.documents.validating_dispatch
                    || matches!(self.documents.capture_next, Some(CaptureNext::Dispatch(_))))
                    && ui.button("Cancel operation").clicked()
                {
                    self.cancel_pending_dispatch();
                }
                if self.documents.pending.is_some() && ui.button("Cancel pending action").clicked()
                {
                    self.cancel_document_action();
                }
            }
            if let Some(doc) = &self.documents.document {
                ui.label(format!(
                    "{} · retained {} bytes · stored {} bytes",
                    if doc.dirty() { "Unsaved" } else { "Saved" },
                    doc.retained_bytes(),
                    doc.stored_bytes().unwrap_or(0)
                ));
            }
            if self.job.is_some() {
                ui.label(
                    "Running save: last quiescent snapshot; marked interrupted, not restartable.",
                );
            }
        });
        if !self.documents.error.is_empty() {
            ui.colored_label(Color32::LIGHT_RED, &self.documents.error);
        }
        if !self.simulations.error().is_empty() {
            ui.colored_label(Color32::LIGHT_RED, self.simulations.error());
        }
    }
    /// File → Recover… lists snapshots in this window.
    pub(super) fn recovery_window(&mut self, ctx: &egui::Context) {
        if !self.documents.recovery_candidates.is_empty() {
            let mut selected = None;
            let focus_list = !std::mem::replace(&mut self.documents.recovery_list_focused, true);
            egui::Window::new("Recovery snapshots").show(ctx,|ui|{
                ui.label("Recover into a new unsaved document. Save or discard the active document first.");
                for path in &self.documents.recovery_candidates {
                    if ui.add_enabled(self.job.is_none() && self.preview_read.is_none() && self.folder_pick.is_none(),egui::Button::new(path.file_name().unwrap_or_default().to_string_lossy())).clicked(){selected=Some(path.clone());}
                }
                let cancel = ui.button("Cancel recovery");
                // Start on the safe action, as the other confirmations do.
                if focus_list {
                    cancel.request_focus();
                }
                if cancel.clicked() || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                    selected=Some(PathBuf::new());
                }
            });
            if let Some(path) = selected {
                self.documents.recovery_candidates.clear();
                if path.as_os_str().is_empty() {
                    self.restore_commands_focus = 2;
                }
                if !path.as_os_str().is_empty() {
                    self.request_document_action(Action::Recover(path), ctx);
                }
            }
        }
    }
}
/// Save As of a saved study to another document, refused until Save As
/// copies the whole study (#158).
pub(super) const SAVE_AS_STUDY: &str =
    "Save As for a study comes later: it will copy the whole study. Use Save.";
use fluidcraft::study::same_document as same_file;
/// Remove the `case/...` copies from `doc`.
fn drop_case_copies(doc: &mut Document) {
    let copies: Vec<_> = doc
        .manifest()
        .assets
        .keys()
        .filter(|n| n.starts_with("case/"))
        .cloned()
        .collect();
    for name in copies {
        doc.delete_asset(&name);
    }
}
/// Give `app` a Design study in `location`, leaving its case where it is:
/// a Save then writes the document only, as for any study.
#[cfg(test)]
pub(super) fn give_study(
    app: &mut Workspace,
    location: &std::path::Path,
) -> anyhow::Result<String> {
    let (study, root) = fluidcraft::study::Study::create(location, "Study")?;
    let case = study.case_folder(&root).to_string_lossy().into_owned();
    app.documents.study = Some((study, root));
    Ok(case)
}
#[cfg(test)]
mod tests {
    use super::*;

    /// #296: the automatic rank count follows the case's domain size once
    /// it is known (a new mesh re-resolves it), and a count the user
    /// edited stays fixed.
    #[test]
    fn the_auto_rank_count_follows_the_case_mesh() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let mut app = Workspace::default();
        // A setup saved before the "ranks" key: the app-wide default seeds
        // the Solve stage, and nothing is marked chosen.
        app.apply_setup_value(&serde_json::json!({}), false);
        assert!(!app.ranks_chosen);
        // The document's own case: a 50,000-cell mesh supports at most 5
        // ranks at the 10,000-cell floor.
        let case = dir.path().join("case");
        let mesh = case.join("constant").join("polyMesh");
        std::fs::create_dir_all(&mesh).unwrap();
        std::fs::write(
            mesh.join("owner"),
            "FoamFile\n{\n    note \"nCells:50000\";\n}\n",
        )
        .unwrap();
        app.case = case.to_string_lossy().into_owned();
        app.refresh_auto_ranks();
        assert_eq!(app.ranks, app.prefs.solver_cores().min(5));
        // A count the user edited stays fixed through the next re-resolution.
        app.execute(
            super::super::commands::EDIT_SOLVE_SETTINGS,
            super::super::commands::Change::Ranks(2),
        );
        app.refresh_auto_ranks();
        assert_eq!(app.ranks, 2);
    }

    #[test]
    fn stage_indices_map_both_ways_between_the_old_and_the_study_order() {
        use serde_json::json;
        // Old order: Geometry, Domain, Mesh, Materials, Boundaries, Solve, Results.
        let old_to_new = [
            GEOMETRY,
            PHYSICS,
            MESH,
            PHYSICS,
            BOUNDARY_CONDITIONS,
            SOLVE,
            RESULTS,
        ];
        for (old, new) in old_to_new.into_iter().enumerate() {
            assert_eq!(stage_from_view(&json!({"stage": old})), new, "old {old}");
        }
        // Each study stage is saved with the older index holding its settings.
        let new_to_old = [
            (GEOMETRY, 0),
            (PHYSICS, 3),
            (BOUNDARY_CONDITIONS, 4),
            (MESH, 2),
            (SOLVE, 5),
            (RESULTS, 6),
        ];
        for (new, old) in new_to_old {
            assert_eq!(legacy_stage(new), old, "{}", STAGES[new]);
            // …which an older index maps back to the same stage.
            assert_eq!(
                stage_from_view(&json!({"stage": old})),
                new,
                "{}",
                STAGES[new]
            );
            // The study index wins over the older one, and round-trips.
            assert_eq!(
                stage_from_view(&json!({"stage": legacy_stage(new), "study_stage": new})),
                new
            );
            assert_eq!(
                stage_from_view(&json!({"stage": 0, "study_stage": new})),
                new
            );
        }
        // Out of range clamps to the last stage; nothing saved opens Geometry.
        assert_eq!(stage_from_view(&json!({"stage": 99})), RESULTS);
        assert_eq!(stage_from_view(&json!({"study_stage": 99})), RESULTS);
        assert_eq!(stage_from_view(&json!({})), GEOMETRY);
        assert_eq!(legacy_stage(99), 6);
    }
    #[test]
    fn opening_exported_template_instantiates_unsaved_copy() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let source = root.path().join("template.flc");
        let saved_copy = root.path().join("copy.flc");
        let mut app = Workspace {
            materials: fluidcraft::material_library::StudyMaterials::at(320.0),
            ..Default::default()
        };
        app.sync_document(false)?;
        app.export_template(source.clone())?;
        finish(&mut app);
        let original = std::fs::read(&source)?;
        app.open_document(source.clone(), false)?;
        assert!(app.documents.path.is_none());
        assert!(app.documents.document.as_ref().unwrap().dirty());
        assert!(app
            .documents
            .document
            .as_ref()
            .unwrap()
            .manifest()
            .view
            .get("fluidcraft_template")
            .is_none());
        assert_eq!(app.materials.environment.temperature_k, 320.0);
        assert!(
            fluidcraft::history::History::load_from(app.documents.document.as_ref().unwrap())?
                .simulations()
                .is_empty()
        );
        assert!(app.job.is_none());
        app.materials.environment.temperature_k = 330.0;
        app.save_document(saved_copy.clone())?;
        finish(&mut app);
        assert_eq!(std::fs::read(&source)?, original);
        app.open_document(saved_copy.clone(), false)?;
        assert_eq!(app.documents.path, Some(saved_copy));
        assert!(!app.documents.document.as_ref().unwrap().dirty());
        assert_eq!(app.materials.environment.temperature_k, 330.0);
        Ok(())
    }
    fn finish(app: &mut Workspace) {
        while app.documents.worker.is_some() {
            app.poll_persistence(&egui::Context::default());
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    #[cfg(feature = "gui-tests")]
    fn gui_frame(
        app: &mut Workspace,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
    ) -> egui::accesskit::TreeUpdate {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1280.0, 800.0))),
                events,
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        output.textures_delta.clear();
        output.platform_output.accesskit_update.unwrap()
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn recovery_waits_for_text_and_pointer_then_resumes_dirty() -> anyhow::Result<()> {
        let ctx = crate::text::test_context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.sync_document(false)?;
        let root = crate::test_dirs::tempdir()?;
        app.documents.recovery_path = Some(root.path().join("recovery.flc"));
        let mut text = String::new();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            ui.text_edit_singleline(&mut text).request_focus();
        });
        output.textures_delta.clear();
        assert!(ctx.text_edit_focused());
        gui_frame(&mut app, &ctx, vec![egui::Event::Text("editing".into())]);
        assert!(!app.documents.persisting());
        assert!(app.documents.last_recovery.is_none());
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        let pos = egui::pos2(1270.0, 790.0);
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        for events in [
            vec![egui::Event::PointerMoved(pos), button(true)],
            vec![], // held across frames
            vec![button(false)],
            vec![button(true), button(false)], // a complete same-frame click
        ] {
            gui_frame(&mut app, &ctx, events);
            assert!(!app.documents.persisting());
            assert!(app.documents.last_recovery.is_none());
        }
        app.documents.recovery_keyboard_activity = Some(Instant::now() - Duration::from_secs(1));
        gui_frame(&mut app, &ctx, vec![]);
        assert!(app.documents.persisting());
        finish(&mut app);
        assert!(app.documents.document.as_ref().unwrap().dirty());
        assert!(root.path().join("recovery.flc").exists());
        Ok(())
    }
    /// #308: an idle document is not rewritten; a real change is
    /// snapshotted again. The interval stays the cadence and upper bound
    /// of the check (the debounce), the revision is the trigger.
    #[cfg(feature = "gui-tests")]
    #[test]
    fn recovery_snapshots_only_when_the_document_changed() -> anyhow::Result<()> {
        let ctx = crate::text::test_context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.sync_document(false)?;
        let root = crate::test_dirs::tempdir()?;
        app.documents.recovery_path = Some(root.path().join("changed.flc"));
        // The first snapshot: the document is dirty from birth.
        app.documents
            .last_recovery
            .replace(Instant::now() - Duration::from_secs(31));
        gui_frame(&mut app, &ctx, vec![]);
        assert!(app.documents.persisting(), "the first snapshot started");
        finish(&mut app);
        assert!(root.path().join("changed.flc").exists());

        // Idle: the interval has passed again, but nothing changed.
        app.documents
            .last_recovery
            .replace(Instant::now() - Duration::from_secs(31));
        gui_frame(&mut app, &ctx, vec![]);
        assert!(
            !app.documents.persisting(),
            "an idle document was rewritten"
        );
        // A real change snapshots again.
        app.documents
            .document
            .as_mut()
            .unwrap()
            .set_setup(serde_json::json!({ "changed": true }));
        gui_frame(&mut app, &ctx, vec![]);
        assert!(app.documents.persisting(), "the change was not snapshotted");
        finish(&mut app);
        Ok(())
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn recovery_keyboard_boundary_preserves_traversal() -> anyhow::Result<()> {
        let ctx = crate::text::test_context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.sync_document(false)?;
        let root = crate::test_dirs::tempdir()?;
        app.documents.recovery_path = Some(root.path().join("keyboard.flc"));
        app.documents.last_recovery = Some(Instant::now());
        gui_frame(&mut app, &ctx, vec![]);
        gui_frame(&mut app, &ctx, vec![]);
        let mut found = false;
        for _ in 0..20 {
            let tree = tap(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::NONE);
            if focused(&tree) == Some("Home") {
                found = true;
                break;
            }
        }
        assert!(found);
        app.documents.last_recovery = Some(Instant::now() - Duration::from_secs(31));
        let tree = gui_frame(
            &mut app,
            &ctx,
            vec![egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(!app.documents.persisting(), "recovery stole the Tab frame");
        assert_eq!(focused(&tree), Some("File"));
        // Held key, release and the following idle repaint all keep the grace.
        gui_frame(&mut app, &ctx, vec![]);
        assert!(!app.documents.persisting());
        gui_frame(
            &mut app,
            &ctx,
            vec![egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        gui_frame(&mut app, &ctx, vec![]);
        assert!(!app.documents.persisting());
        app.documents.recovery_keyboard_activity = Some(Instant::now() - Duration::from_secs(1));
        let tree = gui_frame(&mut app, &ctx, vec![]);
        assert!(app.documents.persisting());
        // The snapshot writes in the background: nothing is locked and focus stays.
        assert!(
            app.case_editable(),
            "a recovery snapshot locks the workspace"
        );
        assert_eq!(focused(&tree), Some("File"));
        let id = ctx.memory(|m| m.focused()).expect("focus kept");
        // Wait without polling so the next real render observes completion.
        while !app
            .documents
            .worker
            .as_ref()
            .unwrap()
            .handle
            .as_ref()
            .unwrap()
            .is_finished()
        {
            std::thread::sleep(Duration::from_millis(1));
        }
        let tree = gui_frame(&mut app, &ctx, vec![]);
        assert!(!app.documents.persisting());
        assert_eq!(ctx.memory(|m| m.focused()), Some(id));
        assert_eq!(focused(&tree), Some("File"));
        assert!(app.documents.document.as_ref().unwrap().dirty());
        assert!(root.path().join("keyboard.flc").exists());
        assert_eq!(
            focused(&tap(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::NONE)),
            Some("Edit")
        );
        Ok(())
    }
    /// A recovery snapshot of a solved case writes in the background (#93):
    /// no control is disabled while it runs, navigation and setup edits go
    /// on, and an operation or Save asked for meanwhile runs as soon as it is
    /// written, so nothing the user does is dropped.
    #[cfg(feature = "gui-tests")]
    #[test]
    fn recovery_snapshot_disables_nothing_and_defers_operations() -> anyhow::Result<()> {
        let ctx = crate::text::test_context();
        ctx.enable_accesskit();
        let root = crate::test_dirs::tempdir()?;
        let case = root.path().join("case");
        std::fs::create_dir_all(case.join("1"))?;
        std::fs::write(case.join("1/U"), vec![7_u8; 3 << 20])?;
        std::fs::write(case.join("system"), "controlDict")?;
        let mut app = Workspace {
            case: case.to_string_lossy().into_owned(),
            ..Default::default()
        };
        app.sync_document(false)?;
        app.documents.recovery_path = Some(root.path().join("background.flc"));
        app.documents.last_recovery = Some(Instant::now());
        app.navigate(Route::Setup(5));
        let disabled = |tree: &egui::accesskit::TreeUpdate| -> Vec<String> {
            tree.nodes
                .iter()
                .filter(|(_, n)| n.is_disabled())
                .filter_map(|(_, n)| n.label().map(String::from))
                .collect()
        };
        gui_frame(&mut app, &ctx, vec![]);
        let before = disabled(&gui_frame(&mut app, &ctx, vec![]));
        app.documents.last_recovery = Some(Instant::now() - Duration::from_secs(31));
        let during = disabled(&gui_frame(&mut app, &ctx, vec![]));
        assert!(app.documents.recovering(), "the snapshot started");
        assert_eq!(during, before, "controls disabled by the snapshot");
        let during = disabled(&gui_frame(&mut app, &ctx, vec![]));
        assert!(app.documents.persisting());
        assert_eq!(during, before, "controls disabled by the snapshot");
        // Navigation and setup edits go on meanwhile.
        assert!(app.case_editable() && app.navigation_enabled());
        app.navigate(Route::Setup(1));
        assert_eq!(app.route(), Route::Setup(1));
        app.materials.environment.temperature_k = 300.0;
        // An operation asked for now waits for the snapshot, then starts.
        app.start(Command::Check);
        assert!(app.job.is_none());
        assert!(app.status.contains("recovery snapshot"), "{}", app.status);
        while !app
            .documents
            .worker
            .as_ref()
            .unwrap()
            .handle
            .as_ref()
            .unwrap()
            .is_finished()
        {
            std::thread::sleep(Duration::from_millis(1));
        }
        gui_frame(&mut app, &ctx, vec![]);
        assert!(
            app.job.is_some(),
            "deferred operation started: {}",
            app.status
        );
        if let Some(job) = &app.job {
            job.cancel();
        }
        super::super::home::tests::drain(&mut app);
        assert!(root.path().join("background.flc").exists());
        // The edit made during the write is in the document.
        assert_eq!(
            app.documents.document.as_ref().unwrap().manifest().setup["temperature"],
            300.0
        );
        assert!(!case.join(".fluidcraft-run.lock").exists());
        Ok(())
    }
    /// A workspace whose recovery snapshot of a 3 MiB case is being written.
    #[cfg(feature = "gui-tests")]
    fn writing_recovery_snapshot(
        ctx: &egui::Context,
        root: &std::path::Path,
    ) -> anyhow::Result<Workspace> {
        let case = root.join("case");
        std::fs::create_dir_all(case.join("1"))?;
        std::fs::write(case.join("1/U"), vec![7_u8; 3 << 20])?;
        std::fs::write(case.join("system"), "controlDict")?;
        let mut app = Workspace {
            case: case.to_string_lossy().into_owned(),
            ..Default::default()
        };
        app.sync_document(false)?;
        app.documents.recovery_path = Some(root.join("background.flc"));
        app.documents.last_recovery = Some(Instant::now());
        app.navigate(Route::Setup(5));
        gui_frame(&mut app, ctx, vec![]);
        app.documents.last_recovery = Some(Instant::now() - Duration::from_secs(31));
        gui_frame(&mut app, ctx, vec![]);
        anyhow::ensure!(app.documents.recovering(), "the snapshot started");
        Ok(app)
    }
    /// Review of #147 (round 2): a recovery snapshot written after the
    /// model file was overwritten in place keeps the new bytes as the
    /// source, and no face-tagged preview or record of the old file.
    #[cfg(feature = "gui-tests")]
    #[test]
    fn a_recovery_snapshot_keeps_no_preview_of_a_model_changed_in_place() -> anyhow::Result<()> {
        use fluidcraft::geometry_preview::{ASSET, VIEW_KEY};
        let ctx = crate::text::test_context();
        ctx.enable_accesskit();
        let dir = crate::test_dirs::tempdir()?;
        let (mut app, _root) =
            crate::geometry_import::gui_tests::step_pipe_in(dir.path(), "recovery-in-place");
        app.sync_document(false)?;
        std::fs::write(&app.geometry, b"another model, same path")?;
        let snapshot = dir.path().join("background.flc");
        app.documents.recovery_path = Some(snapshot.clone());
        app.documents.last_recovery = Some(Instant::now());
        app.navigate(Route::Setup(5));
        gui_frame(&mut app, &ctx, vec![]);
        app.documents.last_recovery = Some(Instant::now() - Duration::from_secs(31));
        gui_frame(&mut app, &ctx, vec![]);
        anyhow::ensure!(app.documents.recovering(), "the snapshot started");
        crate::home::tests::drain(&mut app);
        let saved = Document::open(&snapshot, Default::default())?;
        assert!(!saved.manifest().assets.contains_key(ASSET));
        assert!(saved.manifest().view[VIEW_KEY].is_null());
        let name = stored_source(&saved.manifest().assets, "source/")
            .unwrap()
            .0;
        let mut bytes = Vec::new();
        saved.read_asset(&name, &mut bytes)?;
        assert_eq!(bytes, b"another model, same path");
        Ok(())
    }
    #[cfg(feature = "gui-tests")]
    fn wait_for_worker(app: &Workspace) {
        while app
            .documents
            .worker
            .as_ref()
            .is_some_and(|w| !w.handle.as_ref().unwrap().is_finished())
        {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    /// Ctrl+S and then Check during a recovery snapshot: both run, Save first.
    /// A second deferred request must never replace the first.
    #[cfg(feature = "gui-tests")]
    #[test]
    fn requests_during_a_recovery_snapshot_all_run_in_order() -> anyhow::Result<()> {
        let ctx = crate::text::test_context();
        ctx.enable_accesskit();
        let root = crate::test_dirs::tempdir()?;
        let mut app = writing_recovery_snapshot(&ctx, root.path())?;
        // A study's Save writes the document and leaves the case where it is.
        app.documents.study = Some(fluidcraft::study::Study::create(root.path(), "Study")?);
        let saved = root.path().join("saved.flc");
        app.documents.path = Some(saved.clone());
        app.materials.environment.temperature_k = 301.0;
        let ctrl_s = egui::Event::Key {
            key: egui::Key::S,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        };
        gui_frame(&mut app, &ctx, vec![ctrl_s]);
        app.start(Command::Check);
        assert!(app.job.is_none(), "Check waits for the snapshot");
        assert_eq!(app.documents.after_recovery.len(), 2, "{}", app.status);
        wait_for_worker(&app);
        gui_frame(&mut app, &ctx, vec![]);
        // Save runs first; Check waits for the Save to be written.
        assert!(app.job.is_none(), "Check started before Save was written");
        assert!(app.documents.writing() && !app.documents.recovering());
        wait_for_worker(&app);
        gui_frame(&mut app, &ctx, vec![]);
        assert!(saved.exists(), "the Save was dropped");
        assert!(app.job.is_some(), "the Check was dropped: {}", app.status);
        if let Some(job) = &app.job {
            job.cancel();
        }
        super::super::home::tests::drain(&mut app);
        let saved = Document::open(&saved, Default::default())?;
        assert_eq!(saved.manifest().setup["temperature"], 301.0);
        Ok(())
    }
    /// Render frames until the queue is empty and nothing persists; returns
    /// whether a job ever ran meanwhile.
    #[cfg(feature = "gui-tests")]
    fn settle(app: &mut Workspace, ctx: &egui::Context) -> bool {
        finish_queued(app, |app| {
            gui_frame(app, ctx, vec![]);
        })
    }
    /// Answer an unsaved-changes prompt with Discard, then settle.
    #[cfg(feature = "gui-tests")]
    fn discard(app: &mut Workspace, ctx: &egui::Context) -> bool {
        let action = app
            .documents
            .pending
            .take()
            .expect("an unsaved-changes prompt");
        app.perform_document_action(action, ctx);
        settle(app, ctx)
    }
    /// Past the limit, operations and actions are refused out loud; Save and
    /// Save As are always accepted, and a repeat merges into the waiting one.
    #[cfg(feature = "gui-tests")]
    #[test]
    fn a_full_recovery_queue_refuses_operations_but_never_a_save() -> anyhow::Result<()> {
        let ctx = crate::text::test_context();
        ctx.enable_accesskit();
        let root = crate::test_dirs::tempdir()?;
        let mut app = writing_recovery_snapshot(&ctx, root.path())?;
        for _ in 0..super::AFTER_RECOVERY_LIMIT {
            app.after_recovery(AfterRecovery::Command(Command::Check));
        }
        app.after_recovery(AfterRecovery::Command(Command::Check));
        assert!(app.status.contains("not queued"), "{}", app.status);
        let limit = super::AFTER_RECOVERY_LIMIT;
        assert_eq!(app.documents.after_recovery.len(), limit);
        app.file_save(&ctx);
        app.file_save(&ctx);
        app.file_save_as(&ctx);
        app.file_save_as(&ctx);
        let kinds = |app: &Workspace, save: bool| {
            app.documents
                .after_recovery
                .iter()
                .filter(|q| {
                    if save {
                        matches!(q.next, AfterRecovery::Save)
                    } else {
                        matches!(q.next, AfterRecovery::SaveAs)
                    }
                })
                .count()
        };
        assert_eq!(
            (kinds(&app, true), kinds(&app, false)),
            (1, 1),
            "{}",
            app.status
        );
        assert_eq!(app.documents.after_recovery.len(), limit + 2);
        // A case switch is accepted too, and the full queue's operations for
        // the case it leaves are dropped.
        let other = root.path().join("other");
        std::fs::create_dir_all(&other)?;
        app.set_case(other.to_string_lossy().into_owned(), None);
        assert!(
            app.documents
                .after_recovery
                .iter()
                .any(|q| matches!(q.next, AfterRecovery::SetCase(..))),
            "{}",
            app.status
        );
        assert_eq!(app.documents.after_recovery.len(), 3);
        app.documents.after_recovery.clear();
        super::super::home::tests::drain(&mut app);
        Ok(())
    }
    /// An operation queued for one case never runs on the case switched to
    /// meanwhile: it is dropped, and the status says so. A Save is kept.
    #[cfg(feature = "gui-tests")]
    #[test]
    fn queued_operations_never_run_on_the_case_switched_to() -> anyhow::Result<()> {
        let ctx = crate::text::test_context();
        ctx.enable_accesskit();
        let root = crate::test_dirs::tempdir()?;
        let mut app = writing_recovery_snapshot(&ctx, root.path())?;
        let saved = root.path().join("saved.flc");
        app.documents.path = Some(saved.clone());
        app.start(Command::Check);
        app.file_save(&ctx);
        let other = root.path().join("other");
        std::fs::create_dir_all(&other)?;
        app.set_case(other.to_string_lossy().into_owned(), None);
        assert!(app.status.contains("not run"), "{}", app.status);
        let ran = settle(&mut app, &ctx);
        assert_eq!(app.case, other.to_string_lossy());
        assert!(
            !ran,
            "the Check queued for the old case ran on {}",
            app.case
        );
        assert!(saved.exists(), "the Save was dropped");
        // A case replaced without set_case (opening a document) is caught
        // when the request would run.
        let root = crate::test_dirs::tempdir()?;
        let mut app = writing_recovery_snapshot(&ctx, root.path())?;
        app.start(Command::Check);
        app.case = other.to_string_lossy().into_owned();
        let ran = settle(&mut app, &ctx);
        assert!(!ran, "a Check queued for another case ran");
        assert!(app.status.contains("was not run"), "{}", app.status);
        Ok(())
    }
    /// A case switch during a recovery snapshot does not wait for it: the UI
    /// keeps rendering, and the switch, with the archive of the captured case,
    /// happens when the snapshot is written.
    #[cfg(feature = "gui-tests")]
    #[test]
    fn a_case_switch_during_a_recovery_snapshot_waits_without_blocking() -> anyhow::Result<()> {
        let ctx = crate::text::test_context();
        ctx.enable_accesskit();
        let root = crate::test_dirs::tempdir()?;
        let mut app = writing_recovery_snapshot(&ctx, root.path())?;
        let old = app.case.clone();
        let other = root.path().join("other");
        std::fs::create_dir_all(&other)?;
        app.set_case(other.to_string_lossy().into_owned(), None);
        assert!(app.documents.recovering(), "set_case waited for the write");
        assert_eq!(app.case, old, "switched before the archive");
        gui_frame(&mut app, &ctx, vec![]);
        settle(&mut app, &ctx);
        assert_eq!(app.case, other.to_string_lossy());
        let assets: Vec<String> = app
            .documents
            .document
            .as_ref()
            .expect("document back")
            .manifest()
            .assets
            .keys()
            .cloned()
            .collect();
        assert!(
            assets
                .iter()
                .any(|n| n.starts_with("attachments/") && n.ends_with("case/1/U")),
            "old case evidence lost: {assets:?}"
        );
        assert!(
            !assets.iter().any(|n| n.starts_with("case/1/")),
            "{assets:?}"
        );
        Ok(())
    }
    /// An operation asked for after a queued switch is for the case switched
    /// to, and runs there; asking for the same switch twice queues it once.
    /// A queued Open Recent counts as a switch too.
    #[cfg(feature = "gui-tests")]
    #[test]
    fn requests_after_a_queued_switch_run_on_the_new_case() -> anyhow::Result<()> {
        let ctx = crate::text::test_context();
        ctx.enable_accesskit();
        let root = crate::test_dirs::tempdir()?;
        let mut app = writing_recovery_snapshot(&ctx, root.path())?;
        // A study's Case folder, so Open Recent opens it below.
        let place = crate::test_dirs::tempdir()?;
        let (study, study_root) = fluidcraft::study::Study::create(place.path(), "B")?;
        let b = study
            .case_folder(&study_root)
            .to_string_lossy()
            .into_owned();
        let with_study = Some((study, study_root));
        app.set_case(b.clone(), with_study.clone());
        app.set_case(b.clone(), with_study);
        let switches = |app: &Workspace| {
            app.documents
                .after_recovery
                .iter()
                .filter(|q| matches!(q.next, AfterRecovery::SetCase(..)))
                .count()
        };
        assert_eq!(switches(&app), 1);
        app.start(Command::Check);
        let ran = settle(&mut app, &ctx);
        assert_eq!(app.case, b);
        assert!(
            ran,
            "the Check asked for after the switch never ran: {}",
            app.status
        );
        if let Some(job) = &app.job {
            job.cancel();
        }
        super::super::home::tests::drain(&mut app);
        // Open Recent, queued, is a switch target as well.
        let root = crate::test_dirs::tempdir()?;
        let mut app = writing_recovery_snapshot(&ctx, root.path())?;
        app.recent = vec![b.clone()];
        app.choose_home(HomeAction::Recent(0), &ctx);
        assert_eq!(app.queued_case(), b);
        app.start(Command::Check);
        // The open document has unsaved changes: Open Recent asks first,
        // and the Check waits for the answer.
        let ran = settle(&mut app, &ctx);
        assert!(!ran, "the Check ran before Open Recent");
        assert!(matches!(app.documents.pending, Some(Action::Recent(_))));
        let ran = discard(&mut app, &ctx);
        assert_eq!(app.case, b);
        assert!(ran, "the Check after Open Recent never ran: {}", app.status);
        if let Some(job) = &app.job {
            job.cancel();
        }
        super::super::home::tests::drain(&mut app);
        Ok(())
    }
    /// Starting a new case during a snapshot waits as one request: nothing of
    /// the new case shows while the old one is still current; then its setup,
    /// route and the dropped-requests announcement all appear.
    #[cfg(feature = "gui-tests")]
    #[test]
    fn a_new_case_accepted_during_a_snapshot_switches_as_one_step() -> anyhow::Result<()> {
        let ctx = crate::text::test_context();
        ctx.enable_accesskit();
        let root = crate::test_dirs::tempdir()?;
        let mut app = writing_recovery_snapshot(&ctx, root.path())?;
        app.materials.environment.temperature_k = 333.0;
        app.start(Command::Check);
        let route = app.route();
        app.choose_home(HomeAction::Blank, &ctx);
        app.pending_location = root.path().join("new").to_string_lossy().into_owned();
        assert!(app.selection_pending() && app.documents.recovering());
        // selection_ready needs an editable case; a snapshot leaves it so.
        app.accept_selection();
        assert_eq!(
            app.materials.environment.temperature_k, 333.0,
            "the new setup showed early"
        );
        assert_eq!(app.route(), route, "the new case's route showed early");
        assert!(!app.status.contains("Set up each branch"), "{}", app.status);
        assert!(app.status.contains("will not run"), "{}", app.status);
        let ran = settle(&mut app, &ctx);
        assert!(!ran);
        assert!(
            app.case.ends_with("Scenario 1") && app.case.contains("new"),
            "{}",
            app.case
        );
        assert_ne!(app.materials.environment.temperature_k, 333.0);
        assert_eq!(app.route(), Route::Setup(0));
        assert!(app.status.contains("Set up each branch"), "{}", app.status);
        assert!(app.status.contains("not run"), "{}", app.status);
        Ok(())
    }
    /// Open Recent asked for during a snapshot opens the case chosen, even if
    /// the recent list changes before it runs.
    #[cfg(feature = "gui-tests")]
    #[test]
    fn a_queued_open_recent_opens_the_case_chosen() -> anyhow::Result<()> {
        let ctx = crate::text::test_context();
        ctx.enable_accesskit();
        let root = crate::test_dirs::tempdir()?;
        let mut app = writing_recovery_snapshot(&ctx, root.path())?;
        let place = crate::test_dirs::tempdir()?;
        let case_of = |name: &str| -> anyhow::Result<PathBuf> {
            let (study, root) = fluidcraft::study::Study::create(place.path(), name)?;
            Ok(study.case_folder(&root))
        };
        let (a, b) = (case_of("a")?, case_of("b")?);
        app.recent = vec![a.to_string_lossy().into_owned()];
        app.choose_home(HomeAction::Recent(0), &ctx);
        app.recent.insert(0, b.to_string_lossy().into_owned());
        settle(&mut app, &ctx);
        discard(&mut app, &ctx);
        assert_eq!(app.case, a.to_string_lossy());
        Ok(())
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn recovery_keyboard_grace_is_bounded_and_does_not_steal_new_focus() -> anyhow::Result<()> {
        let ctx = crate::text::test_context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.sync_document(false)?;
        let root = crate::test_dirs::tempdir()?;
        app.documents.recovery_path = Some(root.path().join("bounded.flc"));
        app.documents.last_recovery = Some(Instant::now());
        gui_frame(&mut app, &ctx, vec![]);
        gui_frame(&mut app, &ctx, vec![]);
        let old_focus = egui::Id::unique("previous-control");
        ctx.memory_mut(|m| m.request_focus(old_focus));
        app.documents.last_recovery = Some(Instant::now() - Duration::from_secs(31));
        app.documents.recovery_keyboard_deferred = Some(Instant::now() - Duration::from_secs(6));
        gui_frame(
            &mut app,
            &ctx,
            vec![egui::Event::Key {
                key: egui::Key::ArrowRight,
                physical_key: None,
                pressed: true,
                repeat: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(
            app.documents.persisting(),
            "continuous keys must not starve recovery"
        );
        while !app
            .documents
            .worker
            .as_ref()
            .unwrap()
            .handle
            .as_ref()
            .unwrap()
            .is_finished()
        {
            std::thread::sleep(Duration::from_millis(1));
        }
        let new_focus = app.commands_focus.unwrap();
        ctx.memory_mut(|m| m.request_focus(new_focus));
        gui_frame(&mut app, &ctx, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(new_focus));
        assert!(root.path().join("bounded.flc").exists());
        Ok(())
    }
    /// A recovery write captures the case under its run lock; started during
    /// a saved-field read it would make that read fail ("case changed during
    /// inspection"), so it waits for the read to finish.
    #[cfg(feature = "gui-tests")]
    #[test]
    fn recovery_waits_for_a_saved_field_read() -> anyhow::Result<()> {
        let ctx = crate::text::test_context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.sync_document(false)?;
        let root = crate::test_dirs::tempdir()?;
        app.documents.recovery_path = Some(root.path().join("reading.flc"));
        app.documents.last_recovery = Some(Instant::now() - Duration::from_secs(31));
        let reading = app.fields.start_test_reading();
        gui_frame(&mut app, &ctx, vec![]);
        assert!(app.fields.reading());
        assert!(
            !app.documents.persisting(),
            "no case capture during a saved-field read"
        );
        drop(reading);
        app.fields.cancel_loading();
        gui_frame(&mut app, &ctx, vec![]);
        assert!(
            app.documents.persisting(),
            "recovery runs once the read ends"
        );
        finish(&mut app);
        Ok(())
    }
    /// A read that finishes while the user is on another stage is collected
    /// there: it must not keep recovery waiting until Results is shown.
    #[cfg(feature = "gui-tests")]
    #[test]
    fn a_read_finished_off_results_does_not_block_recovery() -> anyhow::Result<()> {
        let ctx = crate::text::test_context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(0));
        app.sync_document(false)?;
        let root = crate::test_dirs::tempdir()?;
        app.documents.recovery_path = Some(root.path().join("off-results.flc"));
        app.documents.last_recovery = Some(Instant::now() - Duration::from_secs(31));
        let reading = app.fields.start_test_reading();
        gui_frame(&mut app, &ctx, vec![]);
        assert!(!app.documents.persisting(), "waits while reading");
        // Held, so a fast write cannot finish and be collected unseen.
        let held = hold_next_worker();
        reading.send(Err(anyhow::anyhow!("saved field unavailable")))?;
        for _ in 0..3 {
            gui_frame(&mut app, &ctx, vec![]);
        }
        assert_eq!(app.route(), Route::Setup(0));
        assert!(!app.fields.reading(), "the finished read was collected");
        assert!(app.documents.persisting(), "recovery is no longer blocked");
        drop(held);
        finish(&mut app);
        Ok(())
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn keyboard_file_save_returns_focus_to_file_after_writer_finishes() -> anyhow::Result<()> {
        let ctx = crate::text::test_context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.sync_document(false)?;
        let root = crate::test_dirs::tempdir()?;
        app.documents.path = Some(root.path().join("saved.flc"));
        app.documents.last_recovery = Some(Instant::now());
        gui_frame(&mut app, &ctx, vec![]);
        gui_frame(&mut app, &ctx, vec![]);
        let tab_to = |app: &mut Workspace, target: &str| {
            (0..40).any(|_| {
                focused(&tap(app, &ctx, egui::Key::Tab, egui::Modifiers::NONE)) == Some(target)
            })
        };
        assert!(tab_to(&mut app, "File"));
        tap(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        assert!(app.commands_open, "File opened from the keyboard");
        assert!(tab_to(&mut app, "Save"));
        // Held, so a fast write is still running when it is checked.
        let held = hold_next_worker();
        tap(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        assert!(
            app.documents.persisting(),
            "File → Save started the in-place save"
        );
        gui_frame(&mut app, &ctx, vec![]);
        drop(held);
        while app.documents.persisting() {
            std::thread::sleep(Duration::from_millis(1));
            gui_frame(&mut app, &ctx, vec![]);
        }
        let tree = gui_frame(&mut app, &ctx, vec![]);
        assert!(root.path().join("saved.flc").exists());
        assert!(!app.commands_open);
        assert_eq!(focused(&tree), Some("File"));
        assert_eq!(
            focused(&tap(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::NONE)),
            Some("Edit")
        );
        Ok(())
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn background_write_keeps_focus_on_disabled_control_and_tab_moves_on() -> anyhow::Result<()> {
        for tab in [false, true] {
            let ctx = crate::text::test_context();
            ctx.enable_accesskit();
            let mut app = Workspace::default();
            app.sync_document(false)?;
            let root = crate::test_dirs::tempdir()?;
            app.documents.last_recovery = Some(Instant::now());
            gui_frame(&mut app, &ctx, vec![]);
            let mut found = false;
            for _ in 0..30 {
                if focused(&tap(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::NONE))
                    == Some("Home")
                {
                    found = true;
                    break;
                }
            }
            assert!(found);
            // An automatic write disables Home while it owns the document.
            app.save_document(root.path().join("held.flc"))?;
            home_disabled(&mut app, &ctx);
            assert!(app.documents.persisting());
            let tree = gui_frame(&mut app, &ctx, vec![]);
            assert_eq!(
                focused(&tree),
                Some("Home"),
                "focus held on the disabled control"
            );
            if tab {
                let tree = tap(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::NONE);
                let label = focused(&tree).map(str::to_owned);
                // Restarting from the top would land on Home again.
                assert_eq!(
                    label.as_deref(),
                    Some("File"),
                    "Tab continues after Home, not from the top"
                );
            }
            let expected = focused(&gui_frame(&mut app, &ctx, vec![])).map(str::to_owned);
            while app.documents.persisting() {
                std::thread::sleep(Duration::from_millis(1));
                gui_frame(&mut app, &ctx, vec![]);
            }
            let tree = gui_frame(&mut app, &ctx, vec![]);
            assert_eq!(focused(&tree).map(str::to_owned), expected, "tab={tab}");
        }
        Ok(())
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn escape_or_pointer_press_releases_the_focus_hold() -> anyhow::Result<()> {
        for pointer in [false, true] {
            let ctx = crate::text::test_context();
            ctx.enable_accesskit();
            let mut app = Workspace::default();
            app.sync_document(false)?;
            let root = crate::test_dirs::tempdir()?;
            app.documents.last_recovery = Some(Instant::now());
            gui_frame(&mut app, &ctx, vec![]);
            let mut found = false;
            for _ in 0..30 {
                if focused(&tap(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::NONE))
                    == Some("Home")
                {
                    found = true;
                    break;
                }
            }
            assert!(found);
            // Held until the release is checked: a fast write would end the
            // lock before Escape or the press could release it.
            let held = hold_next_worker();
            app.save_document(root.path().join("released.flc"))?;
            home_disabled(&mut app, &ctx);
            assert_eq!(focused(&gui_frame(&mut app, &ctx, vec![])), Some("Home"));
            if pointer {
                let pos = egui::pos2(1200.0, 300.0);
                for pressed in [true, false] {
                    gui_frame(
                        &mut app,
                        &ctx,
                        vec![egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        }],
                    );
                }
            } else {
                tap(&mut app, &ctx, egui::Key::Escape, egui::Modifiers::NONE);
            }
            assert!(app.documents.persisting(), "still locked");
            for _ in 0..3 {
                assert_ne!(
                    focused(&gui_frame(&mut app, &ctx, vec![])),
                    Some("Home"),
                    "pointer={pointer}"
                );
            }
            drop(held);
            while app.documents.persisting() {
                std::thread::sleep(Duration::from_millis(1));
                gui_frame(&mut app, &ctx, vec![]);
            }
        }
        Ok(())
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn operation_focus_yields_to_a_newly_chosen_control() -> anyhow::Result<()> {
        let ctx = crate::text::test_context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.sync_document(false)?;
        let root = crate::test_dirs::tempdir()?;
        app.documents.path = Some(root.path().join("moved.flc"));
        app.documents.last_recovery = Some(Instant::now());
        gui_frame(&mut app, &ctx, vec![]);
        let old = egui::Id::unique("save-control");
        ctx.memory_mut(|m| m.request_focus(old));
        app.save_document(root.path().join("moved.flc"))?;
        gui_frame(&mut app, &ctx, vec![]);
        let chosen = app.commands_focus.unwrap();
        ctx.memory_mut(|m| m.request_focus(chosen));
        while app.documents.persisting() {
            std::thread::sleep(Duration::from_millis(1));
            gui_frame(&mut app, &ctx, vec![]);
        }
        gui_frame(&mut app, &ctx, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(chosen));
        assert!(app.operation_focus.is_none());
        Ok(())
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn accepted_close_does_not_start_due_recovery() -> anyhow::Result<()> {
        let ctx = crate::text::test_context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.sync_document(false)?;
        let root = crate::test_dirs::tempdir()?;
        app.documents.recovery_path = Some(root.path().join("closing.flc"));
        app.perform_document_action(Action::Close, &ctx);
        assert!(app.documents.allow_close);
        gui_frame(&mut app, &ctx, vec![]);
        assert!(!app.documents.persisting());
        assert!(!root.path().join("closing.flc").exists());
        Ok(())
    }
    #[cfg(feature = "gui-tests")]
    fn tap(
        app: &mut Workspace,
        ctx: &egui::Context,
        key: egui::Key,
        modifiers: egui::Modifiers,
    ) -> egui::accesskit::TreeUpdate {
        for pressed in [true, false] {
            gui_frame(
                app,
                ctx,
                vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                }],
            );
        }
        gui_frame(app, ctx, vec![])
    }
    // The focus hold is only meaningful while Home is really locked.
    #[cfg(feature = "gui-tests")]
    fn home_disabled(app: &mut Workspace, ctx: &egui::Context) {
        let tree = gui_frame(app, ctx, vec![]);
        let home = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some("Home"))
            .expect("Home node");
        assert!(home.1.is_disabled(), "Home enabled during the write lock");
    }
    #[cfg(feature = "gui-tests")]
    fn focused(tree: &egui::accesskit::TreeUpdate) -> Option<&str> {
        tree.nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .and_then(|(_, n)| n.label())
    }
    /// An automatic snapshot goes to the workspace's own recovery folder,
    /// and File → Recover lists what is there and nothing else (#260).
    #[cfg(feature = "gui-tests")]
    #[test]
    fn recover_lists_the_snapshots_of_its_own_folder() -> anyhow::Result<()> {
        let ctx = crate::stage_layout_tests::context();
        let mut app = Workspace::default();
        app.file_recover();
        assert!(app.documents.recovery_candidates.is_empty());
        assert_eq!(app.status, "No recovery snapshots found");
        app.sync_document(false)?;
        app.documents
            .document
            .as_mut()
            .unwrap()
            .set_interrupted(true);
        assert!(app.documents.document.as_ref().unwrap().dirty());
        app.documents.last_recovery = None;
        gui_frame(&mut app, &ctx, vec![]);
        finish(&mut app);
        let snapshot = app.documents.recovery_path.clone().expect("a snapshot");
        assert_eq!(
            snapshot.parent(),
            Some(app.recovery_folder.create()?.as_path())
        );
        assert!(snapshot.is_file());
        app.file_recover();
        assert_eq!(app.documents.recovery_candidates, [snapshot]);
        // Another workspace has none of it.
        let mut other = Workspace::default();
        other.file_recover();
        assert!(other.documents.recovery_candidates.is_empty());
        Ok(())
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn recovery_list_starts_on_cancel_and_escape_returns_to_commands() {
        let ctx = crate::text::test_context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        gui_frame(&mut app, &ctx, vec![]);
        app.documents.recovery_candidates = vec![PathBuf::from("recovery-1-2.flc")];
        app.documents.recovery_list_focused = false;
        gui_frame(&mut app, &ctx, vec![]);
        assert_eq!(
            focused(&gui_frame(&mut app, &ctx, vec![])),
            Some("Cancel recovery")
        );
        // Tab reaches the snapshot without leaving the safe default behind.
        assert_eq!(
            focused(&tap(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::SHIFT)),
            Some("recovery-1-2.flc")
        );
        tap(&mut app, &ctx, egui::Key::Escape, egui::Modifiers::NONE);
        assert!(
            app.documents.recovery_candidates.is_empty(),
            "Escape cancels recovery"
        );
        let mut tree = gui_frame(&mut app, &ctx, vec![]);
        for _ in 0..3 {
            tree = gui_frame(&mut app, &ctx, vec![]);
        }
        assert_eq!(focused(&tree), Some("File"));
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn dirty_selection_modal_handoff_and_cancel_escape() -> anyhow::Result<()> {
        for blank in [false, true] {
            for escape in [false, true] {
                let ctx = crate::text::test_context();
                ctx.enable_accesskit();
                let home = crate::test_dirs::tempdir()?;
                let (study, study_root) =
                    fluidcraft::study::Study::create(home.path(), "Original")?;
                let original = study
                    .case_folder(&study_root)
                    .to_string_lossy()
                    .into_owned();
                let mut app = Workspace {
                    case: original.clone(),
                    materials: fluidcraft::material_library::StudyMaterials::at(310.0),
                    ..Default::default()
                };
                app.documents.study = Some((study, study_root));
                app.sync_document(false)?;
                app.documents.last_recovery = Some(Instant::now());
                app.pending_template = (!blank).then_some(fluidcraft::template::EXTERNAL_FLOW);
                app.pending_blank = blank;
                app.pending_location = home.path().to_string_lossy().into_owned();
                gui_frame(&mut app, &ctx, vec![]);
                gui_frame(&mut app, &ctx, vec![]);
                assert_eq!(
                    focused(&tap(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::NONE)),
                    Some("Start new case")
                );
                let tree = tap(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
                assert!(matches!(app.documents.pending, Some(Action::Selection)));
                assert!(
                    !tree
                        .nodes
                        .iter()
                        .any(|(_, n)| n.label() == Some("Start new case")),
                    "selection must relinquish its modal"
                );
                assert_eq!(focused(&tree), Some("Cancel"));
                tap(
                    &mut app,
                    &ctx,
                    if escape {
                        egui::Key::Escape
                    } else {
                        egui::Key::Enter
                    },
                    egui::Modifiers::NONE,
                );
                assert!(app.documents.pending.is_none());
                assert!(!app.selection_pending());
                assert!(app.confirmation_focus.is_none());
                gui_frame(&mut app, &ctx, vec![]);
                let tree = gui_frame(&mut app, &ctx, vec![]);
                assert_eq!(focused(&tree), Some("File"));
                app.pending_template = Some(fluidcraft::template::EXTERNAL_FLOW);
                gui_frame(&mut app, &ctx, vec![]);
                let tree = gui_frame(&mut app, &ctx, vec![]);
                assert_eq!(focused(&tree), Some("Cancel — keep current setup"));
                tap(&mut app, &ctx, egui::Key::Escape, egui::Modifiers::NONE);

                assert_eq!(app.case, original);
                assert!(!home.path().join("Study 1").exists());
                assert_eq!(app.materials.environment.temperature_k, 310.0);
                app.save_document(home.path().join("Original/later.flc"))?;
                finish(&mut app);
                assert_eq!(
                    app.case, original,
                    "a later save cannot replay the cancelled selection"
                );
            }
        }
        Ok(())
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn dirty_selection_save_discard_and_keyboard_cycle() -> anyhow::Result<()> {
        for blank in [false, true] {
            for save in [false, true] {
                let root = crate::test_dirs::tempdir()?;
                let original = root.path().join("original.step");
                std::fs::write(&original, b"original geometry")?;
                let path = root.path().join("saved.flc");
                let ctx = crate::text::test_context();
                ctx.enable_accesskit();
                let mut app = Workspace {
                    geometry: original.to_string_lossy().into_owned(),
                    materials: fluidcraft::material_library::StudyMaterials::at(310.0),
                    ..Default::default()
                };
                app.sync_document(false)?;
                app.documents.path = Some(path.clone());
                app.documents.last_recovery = Some(Instant::now());
                app.pending_template = (!blank).then_some(fluidcraft::template::EXTERNAL_FLOW);
                app.pending_blank = blank;
                let location = root.path().to_string_lossy().into_owned();
                app.pending_location = location.clone();
                gui_frame(&mut app, &ctx, vec![]);
                gui_frame(&mut app, &ctx, vec![]);
                tap(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::NONE);
                tap(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
                for (modifiers, labels) in [
                    (egui::Modifiers::NONE, ["Save", "Discard", "Cancel"]),
                    (egui::Modifiers::SHIFT, ["Discard", "Save", "Cancel"]),
                ] {
                    for expected in labels {
                        assert_eq!(
                            focused(&tap(&mut app, &ctx, egui::Key::Tab, modifiers)),
                            Some(expected)
                        );
                        assert!(matches!(app.documents.pending, Some(Action::Selection)));
                        assert_eq!(app.pending_blank, blank);
                        assert_eq!(app.pending_template.is_some(), !blank);
                        assert_eq!(app.pending_location, location);
                    }
                }
                tap(
                    &mut app,
                    &ctx,
                    egui::Key::Tab,
                    if save {
                        egui::Modifiers::NONE
                    } else {
                        egui::Modifiers::SHIFT
                    },
                );
                tap(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
                finish(&mut app);
                assert!(app.documents.pending.is_none(), "{}", app.documents.error);
                assert!(!app.selection_pending());
                assert!(app.confirmation_focus.is_none());
                gui_frame(&mut app, &ctx, vec![]);
                let tree = gui_frame(&mut app, &ctx, vec![]);
                assert_eq!(focused(&tree), Some("File"));
                app.pending_template = Some(fluidcraft::template::EXTERNAL_FLOW);
                gui_frame(&mut app, &ctx, vec![]);
                let tree = gui_frame(&mut app, &ctx, vec![]);
                assert_eq!(focused(&tree), Some("Cancel — keep current setup"));
                tap(&mut app, &ctx, egui::Key::Escape, egui::Modifiers::NONE);

                assert!(app.geometry.is_empty());
                assert_eq!(
                    app.case,
                    root.path()
                        .join("Study 1/Design 1/Scenario 1")
                        .to_string_lossy()
                );
                assert_eq!(app.route(), Route::Setup(0));
                assert_eq!(path.exists(), save);
                if save {
                    let saved = Document::open(&path, Default::default())?;
                    assert_eq!(saved.manifest().setup["temperature"], 310.0);
                    let mut bytes = Vec::new();
                    saved.read_asset("source/geometry.step", &mut bytes)?;
                    assert_eq!(bytes, b"original geometry");
                }
            }
        }
        Ok(())
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn picker_cancel_restores_commands_or_safe_unsaved_prompt() -> anyhow::Result<()> {
        for (pending, disconnected) in [(false, false), (true, false), (false, true), (true, true)]
        {
            let ctx = crate::text::test_context();
            ctx.enable_accesskit();
            let mut app = Workspace::default();
            app.sync_document(false)?;
            app.documents.last_recovery = Some(Instant::now());
            gui_frame(&mut app, &ctx, vec![]);
            if pending {
                app.documents.pending = Some(Action::New);
            }
            let (tx, rx) = std::sync::mpsc::channel();
            app.documents.picker = Some(rx);
            app.documents.prompt_focused = true;
            if !disconnected {
                tx.send((true, Ok(None)))?;
            }
            drop(tx);
            gui_frame(&mut app, &ctx, vec![]);
            gui_frame(&mut app, &ctx, vec![]);
            let tree = gui_frame(&mut app, &ctx, vec![]);
            assert_eq!(
                focused(&tree),
                Some(if pending { "Cancel" } else { "File" })
            );
        }
        Ok(())
    }
    #[test]
    fn history_worker_join_precedes_case_cleanup_and_close_keeps_unsaved_prompt(
    ) -> anyhow::Result<()> {
        let mut app = Workspace::default();
        app.documents.working = Some(crate::test_dirs::tempdir()?);
        app.case = app
            .documents
            .working
            .as_ref()
            .unwrap()
            .path()
            .to_string_lossy()
            .into_owned();
        app.sync_document(false)?;
        let case = app.case.clone();
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        app.start_history_work(move |_| {
            started_tx.send(())?;
            release_rx.recv()?;
            anyhow::ensure!(
                std::path::Path::new(&case).is_dir(),
                "case dropped before worker"
            );
            Ok(simulations::HistoryCompletion::Template)
        })?;
        started_rx.recv()?;
        app.closing = true;
        let ctx = egui::Context::default();
        app.document_frame(&ctx);
        assert!(matches!(app.documents.pending, Some(Action::Close)));
        assert!(!app.documents.allow_close);
        assert!(app.documents.persisting());
        release_tx.send(())?;
        while app.documents.persisting() {
            app.poll_persistence(&ctx);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(matches!(app.documents.pending, Some(Action::Close)));
        assert!(app.documents.document.as_ref().unwrap().dirty());
        let path = app.documents.working.as_ref().unwrap().path().to_owned();
        let (tx, rx) = std::sync::mpsc::channel();
        app.start_history_work(move |_| {
            std::thread::sleep(Duration::from_millis(25));
            tx.send(path.is_dir())?;
            Ok(simulations::HistoryCompletion::Template)
        })?;
        drop(app);
        assert!(rx.recv()?);
        Ok(())
    }
    #[test]
    fn retained_validation_is_worker_owned_for_save_rename_and_terminal() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let mut app = Workspace {
            case: root.path().to_string_lossy().into_owned(),
            ..Default::default()
        };
        std::fs::write(root.path().join("p"), "retained evidence")?;
        app.sync_document(true)?;
        app.history_start()?;
        app.history_finish(fluidcraft::history::Status::Completed)?;
        assert!(app.documents.document.is_none());
        finish(&mut app);
        let history =
            fluidcraft::history::History::load_from(app.documents.document.as_ref().unwrap())?;
        let id = *history.simulations().keys().next().unwrap();
        // Valid history descriptors but a different backing store: never trust them.
        app.documents.document = Some(Document::new("missing backing chunks", Default::default())?);
        app.rename_simulation(id, "Renamed")?;
        assert!(app.documents.document.is_none());
        finish(&mut app);
        assert!(app.documents.capture_failed);
        let path = root.path().join("invalid.flc");
        app.case.clear();
        app.simulations.case_paths.clear();
        app.save_document(path.clone())?;
        assert!(app.documents.document.is_none());
        finish(&mut app);
        assert!(app.documents.capture_failed);
        assert!(!path.exists());
        app.delete_simulation(id)?;
        assert!(app.documents.document.is_none());
        finish(&mut app);
        assert!(!app.documents.capture_failed);
        Ok(())
    }
    #[test]
    fn old_simulation_variation_keeps_exact_geometry_across_switch_save_open() -> anyhow::Result<()>
    {
        let root = crate::test_dirs::tempdir()?;
        let a = root.path().join("a.step");
        let b = root.path().join("b.step");
        std::fs::write(&a, b"exact geometry A")?;
        std::fs::write(&b, b"exact geometry B")?;
        let mut app = Workspace {
            geometry: a.to_string_lossy().into_owned(),
            ..Default::default()
        };
        app.sync_document(true)?;
        app.history_start()?;
        app.history_finish(fluidcraft::history::Status::Completed)?;
        finish(&mut app);
        let history =
            fluidcraft::history::History::load_from(app.documents.document.as_ref().unwrap())?;
        let simulation = *history.simulations().keys().next().unwrap();
        let original = *history.scenarios().keys().next().unwrap();
        app.geometry = b.to_string_lossy().into_owned();
        app.create_variation(simulation, "From A")?;
        finish(&mut app);
        assert_eq!(std::fs::read(&app.geometry)?, b"exact geometry A");
        let history =
            fluidcraft::history::History::load_from(app.documents.document.as_ref().unwrap())?;
        let variation = *history.scenarios().keys().last().unwrap();
        app.activate_scenario(original)?;
        finish(&mut app);
        assert_eq!(std::fs::read(&app.geometry)?, b"exact geometry B");
        app.activate_scenario(variation)?;
        finish(&mut app);
        let path = root.path().join("geometry.flc");
        app.save_document(path.clone())?;
        finish(&mut app);
        app.open_document(path, false)?;
        assert_eq!(std::fs::read(&app.geometry)?, b"exact geometry A");
        app.activate_scenario(original)?;
        finish(&mut app);
        assert_eq!(std::fs::read(&app.geometry)?, b"exact geometry B");
        app.activate_scenario(variation)?;
        finish(&mut app);
        assert_eq!(std::fs::read(&app.geometry)?, b"exact geometry A");
        Ok(())
    }
    #[test]
    fn blocked_save_retains_newer_view_and_pending_close_or_new() -> anyhow::Result<()> {
        for action in [Action::Close, Action::New] {
            let root = crate::test_dirs::tempdir()?;
            let path = root.path().join("saved.flc");
            let mut app = Workspace {
                home_page: false,
                ..Default::default()
            };
            app.sync_document(false)?;
            let saved_view = app.view_value();
            let (tx, rx) = std::sync::mpsc::channel();
            let destination = path.clone();
            app.documents.worker = Some(PersistenceWorker::spawn(
                app.documents.document.take().unwrap(),
                path.clone(),
                false,
                move |doc| {
                    rx.recv()?;
                    doc.save(&destination)
                },
            ));
            app.documents.pending = Some(action.clone());
            app.yaw += 0.5;
            app.pitch += 0.1;
            app.zoom *= 1.5;
            app.pan = vec2(12.0, -8.0);
            app.visible = !app.visible;
            let current_view = app.view_value();
            // Poll while blocked, then release the immutable save snapshot.
            app.poll_persistence(&egui::Context::default());
            assert!(app.documents.persisting());
            tx.send(())?;
            finish(&mut app);
            assert!(!app.documents.allow_close);
            assert!(!app.home_page);
            assert!(matches!(
                (&action, &app.documents.pending),
                (Action::Close, Some(Action::Close)) | (Action::New, Some(Action::New))
            ));
            let document = app.documents.document.as_ref().unwrap();
            assert!(document.dirty());
            assert_eq!(document.manifest().view, current_view);
            assert_eq!(
                Document::open(&path, Default::default())?.manifest().view,
                saved_view
            );
            // A second explicit Save includes the recent edits and may proceed.
            app.save_document(path.clone())?;
            finish(&mut app);
            assert!(app.documents.pending.is_none());
            match action {
                Action::Close => assert!(app.documents.allow_close),
                Action::New => assert!(app.home_page),
                _ => unreachable!(),
            }
            assert_eq!(
                Document::open(&path, Default::default())?.manifest().view,
                current_view
            );
        }
        Ok(())
    }
    #[test]
    fn running_save_close_waits_for_terminal_capture_and_new_decision() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let mut app = Workspace::default();
        let case = std::path::PathBuf::from(give_study(&mut app, root.path())?);
        std::fs::write(case.join("p"), "frozen")?;
        app.case = case.to_string_lossy().into();
        app.sync_document(true)?;
        // Finished workers remain owned until the UI polls and joins them.
        app.job = Some(Job::start(Command::Check)?);
        let path = root.path().join("saved.flc");
        app.save_document(path.clone())?;
        app.documents.pending = Some(Action::Close);
        finish(&mut app);
        assert!(app.job.is_some());
        assert!(!app.documents.allow_close);
        assert!(matches!(app.documents.pending, Some(Action::Close)));
        let saved = Document::open(&path, Default::default())?;
        assert!(saved.manifest().interrupted);
        // A study's running save keeps no copy of the case either.
        assert!(!saved.manifest().assets.contains_key("case/p"));
        assert_eq!(std::fs::read(case.join("p"))?, b"frozen");
        app.job.as_mut().unwrap().shutdown_and_join().ok();
        std::fs::write(case.join("p"), "terminal")?;
        app.lifecycle(&egui::Context::default(), Some(Ok(())));
        assert!(app.documents.persisting());
        assert!(!app.documents.allow_close);
        finish(&mut app);
        assert!(app.job.is_none());
        assert!(!app.documents.allow_close);
        assert!(matches!(app.documents.pending, Some(Action::Close)));
        assert!(app.documents.document.as_ref().unwrap().dirty());
        assert!(
            !app.documents
                .document
                .as_ref()
                .unwrap()
                .manifest()
                .interrupted
        );
        // Only the second Save decision authorizes closing terminal evidence.
        app.save_document(path.clone())?;
        finish(&mut app);
        assert!(app.documents.allow_close);
        let saved = Document::open(&path, Default::default())?;
        // The terminal case is in its Case folder; the save holds no copy.
        assert!(!saved.manifest().assets.contains_key("case/p"));
        assert_eq!(std::fs::read(case.join("p"))?, b"terminal");
        assert!(!saved.manifest().interrupted);
        Ok(())
    }
    #[test]
    fn terminal_capture_marks_success_complete_and_failures_interrupted() -> anyhow::Result<()> {
        for outcome in [
            Ok(()),
            Err(JobFailure::Cancelled),
            Err(JobFailure::Operation("fixture".into())),
        ] {
            let root = crate::test_dirs::tempdir()?;
            let mut app = Workspace {
                case: root.path().to_string_lossy().into(),
                ..Default::default()
            };
            app.sync_document(true)?;
            app.documents
                .document
                .as_mut()
                .unwrap()
                .set_interrupted(true);
            let interrupted = outcome.is_err();
            app.lifecycle(&egui::Context::default(), Some(outcome));
            finish(&mut app);
            assert_eq!(
                app.documents
                    .document
                    .as_ref()
                    .unwrap()
                    .manifest()
                    .interrupted,
                interrupted
            );
            let path = root.path().join("result.flc");
            app.documents.document.as_mut().unwrap().save(&path)?;
            assert_eq!(
                Document::open(&path, Default::default())?
                    .manifest()
                    .interrupted,
                interrupted
            );
        }
        Ok(())
    }
    #[test]
    fn capture_failure_does_not_dispatch_or_replace_retained_assets() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let mut app = Workspace {
            case: root.path().to_string_lossy().into(),
            ..Default::default()
        };
        std::fs::write(root.path().join("p"), "old")?;
        app.sync_document(true)?;
        std::fs::write(root.path().join("p"), "new")?;
        app.geometry = root.path().join("missing.step").to_string_lossy().into();
        app.start_capture(CaptureNext::Dispatch(Command::Check))?;
        finish(&mut app);
        assert!(app.job.is_none());
        assert!(app.documents.capture_failed);
        let mut bytes = Vec::new();
        app.documents
            .document
            .as_ref()
            .unwrap()
            .read_asset("case/p", &mut bytes)?;
        assert_eq!(bytes, b"old");
        app.documents
            .document
            .as_mut()
            .unwrap()
            .set_interrupted(true);
        app.start_capture(CaptureNext::Terminal(Ok(())))?;
        finish(&mut app);
        assert!(app.documents.capture_failed);
        assert!(
            app.documents
                .document
                .as_ref()
                .unwrap()
                .manifest()
                .interrupted
        );
        app.creating_case = Some("failed".into());
        app.start_capture(CaptureNext::Terminal(Err(JobFailure::Cancelled)))?;
        finish(&mut app);
        assert!(app.creating_case.is_none());
        assert!(app.status.contains("cancelled"));
        assert!(app.documents.capture_failed);
        Ok(())
    }
    #[test]
    fn close_during_capture_cancels_dispatch_but_waits_for_owner() -> anyhow::Result<()> {
        let mut app = Workspace::default();
        app.sync_document(false)?;
        let (tx, rx) = std::sync::mpsc::channel();
        app.documents.worker = Some(PersistenceWorker::spawn(
            app.documents.document.take().unwrap(),
            PathBuf::new(),
            true,
            move |_| {
                rx.recv()?;
                Ok(())
            },
        ));
        app.documents.capture_next = Some(CaptureNext::Dispatch(Command::Check));
        app.closing = true;
        app.document_frame(&egui::Context::default());
        assert!(matches!(app.documents.pending, Some(Action::Close)));
        assert!(app.documents.capture_next.is_none());
        assert!(app.documents.persisting());
        assert!(!app.documents.allow_close);
        tx.send(())?;
        finish(&mut app);
        assert!(app.job.is_none());
        assert!(matches!(app.documents.pending, Some(Action::Close)));
        Ok(())
    }
    #[test]
    fn terminal_capture_defers_completion_and_retains_selected_source() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let source = root.path().join("selected.step");
        std::fs::write(&source, "selected bytes")?;
        let mut app = Workspace {
            case: root.path().to_string_lossy().into(),
            geometry: source.to_string_lossy().into(),
            creating_case: Some("finished".into()),
            ..Default::default()
        };
        app.lifecycle(&egui::Context::default(), Some(Ok(())));
        assert!(app.documents.persisting());
        assert!(app.recent.is_empty());
        assert!(app.creating_case.is_some());
        assert!(!app.case_editable());
        finish(&mut app);
        assert_eq!(app.recent, vec!["finished"]);
        let mut bytes = Vec::new();
        app.documents
            .document
            .as_ref()
            .unwrap()
            .read_asset("source/geometry.step", &mut bytes)?;
        assert_eq!(bytes, b"selected bytes");
        assert_eq!(
            app.documents.observed_inputs,
            Some((app.case.clone(), app.geometry.clone()))
        );
        Ok(())
    }
    #[test]
    fn cancelled_dispatch_is_never_launched_and_drop_joins_before_cleanup() -> anyhow::Result<()> {
        let mut app = Workspace::default();
        app.sync_document(false)?;
        let working = crate::test_dirs::tempdir()?;
        let path = working.path().to_owned();
        app.documents.working = Some(working);
        let worker_path = path.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        app.documents.worker = Some(PersistenceWorker::spawn(
            app.documents.document.take().unwrap(),
            PathBuf::new(),
            true,
            move |_| {
                rx.recv()?;
                assert!(worker_path.is_dir());
                Ok(())
            },
        ));
        app.documents.capture_next = Some(CaptureNext::Dispatch(Command::Check));
        app.cancel_pending_dispatch();
        assert!(app.job.is_none());
        assert!(app.documents.persisting());
        tx.send(())?;
        finish(&mut app);
        assert!(app.job.is_none());
        // A second blocked worker proves destruction joins before TempDir cleanup.
        let worker_path = path.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        app.documents.worker = Some(PersistenceWorker::spawn(
            app.documents.document.take().unwrap(),
            PathBuf::new(),
            true,
            move |_| {
                rx.recv()?;
                assert!(worker_path.is_dir());
                Ok(())
            },
        ));
        let releaser = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            tx.send(()).unwrap();
        });
        drop(app);
        releaser.join().unwrap();
        assert!(!path.exists());
        Ok(())
    }
    #[test]
    fn asynchronous_open_replaces_only_complete_valid_state() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join("valid.flc");
        let (study, study_root) = fluidcraft::study::Study::create(root.path(), "Study")?;
        let mut doc = Document::new("opened", Default::default())?;
        doc.set_study(Some(study.located(&path, &study_root)?));
        doc.set_setup(serde_json::json!({"temperature":310.0}));
        doc.save(&path)?;
        fluidcraft::study::Study::record_document(&study_root, &path)?;
        let mut app = Workspace {
            case: "old-case".into(),
            materials: fluidcraft::material_library::StudyMaterials::at(290.0),
            ..Default::default()
        };
        app.sync_document(false)?;
        app.start_open(path, false)?;
        assert_eq!(app.case, "old-case");
        assert_eq!(app.materials.environment.temperature_k, 290.0);
        assert!(!app.case_editable());
        while app.documents.persisting() {
            app.poll_open();
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(app.materials.environment.temperature_k, 310.0);
        let before = app.case.clone();
        app.start_open(root.path().join("missing.flc"), false)?;
        while app.documents.persisting() {
            app.poll_open();
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(app.case, before);
        assert_eq!(app.materials.environment.temperature_k, 310.0);
        assert!(!app.documents.error.is_empty());
        assert!(app.documents.document.is_some());
        Ok(())
    }
    #[test]
    fn worker_keeps_ui_available_and_retains_document_on_panic() -> anyhow::Result<()> {
        let mut app = Workspace::default();
        app.sync_document(false)?;
        app.documents.pending = Some(Action::New);
        let (tx, rx) = std::sync::mpsc::channel();
        app.documents.worker = Some(PersistenceWorker::spawn(
            app.documents.document.take().unwrap(),
            PathBuf::new(),
            false,
            move |_| {
                rx.recv().unwrap();
                panic!("injected worker failure");
            },
        ));
        assert!(!app.case_editable());
        assert!(app.sync_document(false).is_err());
        app.document_frame(&egui::Context::default());
        assert!(app.documents.document.is_none());
        app.request_document_action(Action::Open, &egui::Context::default());
        assert!(matches!(app.documents.pending, Some(Action::New)));
        tx.send(())?;
        finish(&mut app);
        assert!(app.documents.document.as_ref().unwrap().dirty());
        assert!(app.documents.error.contains("panicked"));
        assert!(matches!(app.documents.pending, Some(Action::New)));
        Ok(())
    }
    #[test]
    fn save_owner_and_document_picker_reject_history_mutations() -> anyhow::Result<()> {
        let mut app = Workspace::default();
        app.sync_document(true)?;
        app.history_start()?;
        app.persist_history()?;
        finish(&mut app);
        app.history_finish(fluidcraft::history::Status::Completed)?;
        finish(&mut app);
        let original =
            fluidcraft::history::History::load_from(app.documents.document.as_ref().unwrap())?;
        let id = *original.simulations().keys().next().unwrap();
        let scenario = *original.scenarios().keys().next().unwrap();
        let (_picker_tx, picker_rx) = std::sync::mpsc::channel();
        app.documents.picker = Some(picker_rx);
        assert!(app.rename_simulation(id, "lost").is_err());
        assert!(app.delete_simulation(id).is_err());
        assert!(app.create_variation(id, "lost").is_err());
        assert!(app.activate_scenario(scenario).is_err());
        assert!(app.select_simulation_results(id).is_err());
        app.documents.picker = None;
        let (tx, rx) = std::sync::mpsc::channel();
        app.documents.worker = Some(PersistenceWorker::spawn(
            app.documents.document.take().unwrap(),
            PathBuf::new(),
            true,
            move |_| {
                rx.recv()?;
                Ok(())
            },
        ));
        assert!(app.persist_history().is_err());
        assert!(app.rename_simulation(id, "lost").is_err());
        assert!(app.delete_simulation(id).is_err());
        assert!(app.create_variation(id, "lost").is_err());
        assert!(app.activate_scenario(scenario).is_err());
        assert!(app.select_simulation_results(id).is_err());
        tx.send(())?;
        finish(&mut app);
        app.persist_history()?;
        finish(&mut app);
        assert_eq!(
            fluidcraft::history::History::load_from(app.documents.document.as_ref().unwrap())?,
            original
        );
        Ok(())
    }
    #[test]
    fn failed_scenario_materialization_preserves_entire_active_document() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let mut app = Workspace {
            materials: fluidcraft::material_library::StudyMaterials::at(315.0),
            ..Default::default()
        };
        app.sync_document(true)?;
        app.history_start()?;
        app.persist_history()?;
        finish(&mut app);
        app.history_finish(fluidcraft::history::Status::Completed)?;
        finish(&mut app);
        let original =
            fluidcraft::history::History::load_from(app.documents.document.as_ref().unwrap())?;
        let case = app.case.clone();
        let mut bad = Document::new("bad scenario", Default::default())?;
        let mut history = fluidcraft::history::History::default();
        let id = history.add_scenario("Broken", serde_json::json!({}))?;
        history.save_to(&mut bad)?;
        // Valid asset names that cannot coexist on a filesystem.
        bad.add_reader(
            &format!("scenarios/{id}/system"),
            AssetKind::Setup,
            &b"file"[..],
        )?;
        bad.add_reader(
            &format!("scenarios/{id}/system/controlDict"),
            AssetKind::Setup,
            &b"child"[..],
        )?;
        let path = root.path().join("bad.flc");
        bad.save(&path)?;
        assert!(app.open_document(path, false).is_err());
        assert_eq!(app.materials.environment.temperature_k, 315.0);
        assert_eq!(app.case, case);
        assert_eq!(
            fluidcraft::history::History::load_from(app.documents.document.as_ref().unwrap())?,
            original
        );
        app.persist_history()?;
        finish(&mut app);
        assert_eq!(
            fluidcraft::history::History::load_from(app.documents.document.as_ref().unwrap())?,
            original
        );
        Ok(())
    }
    #[test]
    fn cleared_geometry_stays_absent_after_capture_save_and_reopen() -> anyhow::Result<()> {
        for mode in 0..3 {
            let root = crate::test_dirs::tempdir()?;
            let source = root.path().join("part.step");
            std::fs::write(&source, "source A")?;
            let mut app = Workspace {
                geometry: source.to_string_lossy().into_owned(),
                ..Default::default()
            };
            app.sync_document(true)?;
            app.geometry.clear();
            if mode == 0 {
                app.sync_document(true)?;
            } else if mode == 1 {
                app.start_capture(CaptureNext::Terminal(Ok(())))?;
                finish(&mut app);
            }
            let path = root.path().join("cleared.flc");
            app.save_document(path.clone())?;
            finish(&mut app);
            assert!(app.documents.error.is_empty());
            app.open_document(path, false)?;
            assert!(app.geometry.is_empty());
            assert!(!app
                .documents
                .document
                .as_ref()
                .unwrap()
                .manifest()
                .assets
                .contains_key("source/geometry.step"));
        }
        Ok(())
    }
    /// A study saved before #173 with a STEP model that states millimetres
    /// read in inches (scale 0.0254) reopens as it was saved: nothing
    /// rescales its model unasked.
    #[test]
    fn a_saved_scale_reopens_unchanged_for_a_step_that_states_its_unit() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let source = root.path().join("part.step");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/pipe/fluid.step"),
            &source,
        )?;
        assert_eq!(
            fluidcraft::step_units::stated_length_unit(&source).unit(),
            Some(fluidcraft::units::LengthUnit::Millimetre)
        );
        let mut app = Workspace {
            geometry: source.to_string_lossy().into_owned(),
            scale: 0.0254,
            unit_system: fluidcraft::units::UnitSystem::Inch,
            ..Default::default()
        };
        app.sync_document(true)?;
        let path = root.path().join("old.flc");
        app.save_document(path.clone())?;
        finish(&mut app);
        assert!(app.documents.error.is_empty());
        let mut app = Workspace::default();
        app.open_document(path, false)?;
        finish(&mut app);
        assert!(!app.geometry.is_empty());
        assert_eq!(app.scale, 0.0254);
        assert_eq!(app.unit_system, fluidcraft::units::UnitSystem::Inch);
        assert_eq!(
            app.temperature,
            fluidcraft::units::TemperatureUnit::Celsius,
            "the study's temperature is saved and read back apart from the length"
        );
        Ok(())
    }
    /// #349: the vector display settings round-trip through the document:
    /// every setting the Global strip's vector controls change comes back
    /// from the saved view as the document saved it — a density-clamp
    /// adjusted spacing (#346) as the value it was adjusted to — and an
    /// unchanged save does not rewrite the view.
    #[test]
    fn vector_display_settings_round_trip_through_the_document() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let mut app = Workspace {
            home_page: false,
            ..Default::default()
        };
        app.sync_document(false)?;
        // The settings as the controls leave them: a spacing (the value a
        // clamp adjusted it to, kept in metres), a scale factor, hidden
        // arrowheads at a size, and a filter range in SI (#348).
        app.fields.vector_spacing = Some(0.02);
        app.fields.vector_scale = Some(2.5);
        app.fields.arrowheads_visible = Some(false);
        app.fields.arrowhead_size = Some(1.5);
        app.fields.vector_filter = Some([1.0, 2.0]);
        let path = root.path().join("study.flc");
        app.save_document(path.clone())?;
        finish(&mut app);
        assert!(app.documents.error.is_empty(), "{}", app.documents.error);

        // The saved view carries every setting, in the units the app
        // keeps them in.
        let saved = Document::open(&path, Default::default())?
            .manifest()
            .view
            .clone();
        assert_eq!(
            saved["vector_display"],
            serde_json::json!({
                "spacing": 0.02,
                "scale_factor": 2.5,
                "arrowheads_visible": false,
                "arrowhead_size": 1.5,
                "filter": [1.0, 2.0],
            })
        );

        // Reopened: every field comes back as saved, and nothing is kept
        // as unread.
        let mut reopened = Workspace::default();
        reopened.open_document(path.clone(), false)?;
        finish(&mut reopened);
        assert!(
            reopened.documents.error.is_empty(),
            "{}",
            reopened.documents.error
        );
        assert_eq!(reopened.fields.vector_spacing, Some(0.02));
        assert_eq!(reopened.fields.vector_scale, Some(2.5));
        assert_eq!(reopened.fields.arrowheads_visible, Some(false));
        assert_eq!(reopened.fields.arrowhead_size, Some(1.5));
        assert_eq!(reopened.fields.vector_filter, Some([1.0, 2.0]));
        assert!(reopened.fields.vector_display_unread.is_empty());

        // An unchanged save does not rewrite the view: the reopened
        // document is clean, and saving it gives back the same view.
        assert!(!reopened.documents.document.as_ref().unwrap().dirty());
        reopened.save_document(path.clone())?;
        finish(&mut reopened);
        assert!(
            reopened.documents.error.is_empty(),
            "{}",
            reopened.documents.error
        );
        let again = Document::open(&path, Default::default())?
            .manifest()
            .view
            .clone();
        assert_eq!(again, saved);
        Ok(())
    }

    /// #349: a document saved before the vector display settings opens
    /// with the defaults — no crash, and no alteration of the view beyond
    /// them — and an unchanged save adds no entry.
    #[test]
    fn a_document_from_before_the_vector_settings_opens_with_the_defaults() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let mut app = Workspace {
            home_page: false,
            ..Default::default()
        };
        app.sync_document(false)?;
        let path = root.path().join("old.flc");
        app.save_document(path.clone())?;
        finish(&mut app);
        assert!(app.documents.error.is_empty(), "{}", app.documents.error);

        // The document as a pre-#349 build saved it: no `vector_display`
        // entry in the view. The document file is a SQLite database with
        // the manifest as a BLOB, so the entry is removed there.
        let connection = rusqlite::Connection::open(&path)?;
        let bytes: Vec<u8> =
            connection.query_row("SELECT data FROM manifest WHERE id=1", [], |row| row.get(0))?;
        let mut manifest: serde_json::Value = serde_json::from_slice(&bytes)?;
        assert!(
            manifest["view"].get("vector_display").is_some(),
            "the current build saves the entry"
        );
        manifest["view"]
            .as_object_mut()
            .unwrap()
            .remove("vector_display");
        connection.execute(
            "UPDATE manifest SET data=?1 WHERE id=1",
            [serde_json::to_vec(&manifest)?],
        )?;
        drop(connection);

        let mut reopened = Workspace::default();
        reopened.open_document(path.clone(), false)?;
        finish(&mut reopened);
        assert!(
            reopened.documents.error.is_empty(),
            "{}",
            reopened.documents.error
        );
        assert_eq!(reopened.fields.vector_spacing, None);
        assert_eq!(reopened.fields.vector_scale, None);
        assert_eq!(reopened.fields.arrowheads_visible, None);
        assert_eq!(reopened.fields.arrowhead_size, None);
        assert_eq!(reopened.fields.vector_filter, None);
        assert!(reopened.fields.vector_display_unread.is_empty());

        // An unchanged save keeps the view as it was: no entry added.
        reopened.save_document(path.clone())?;
        finish(&mut reopened);
        assert!(
            reopened.documents.error.is_empty(),
            "{}",
            reopened.documents.error
        );
        let again = Document::open(&path, Default::default())?
            .manifest()
            .view
            .clone();
        assert!(again.get("vector_display").is_none(), "{again}");
        Ok(())
    }

    /// #336: the custom result quantities round-trip through the
    /// document's view as `custom_quantities`, and a document saved
    /// before #336 — no entry — opens with none defined.
    #[test]
    fn custom_quantities_round_trip_through_the_document() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let mut app = Workspace {
            home_page: false,
            ..Default::default()
        };
        app.sync_document(false)?;
        app.fields.restore_custom(&serde_json::json!([
            {"name": "dyn", "expression": "0.5*U^2"},
            {"name": "q", "expression": "2*U + p"},
        ]));
        let path = root.path().join("study.flc");
        app.save_document(path.clone())?;
        finish(&mut app);
        assert!(app.documents.error.is_empty(), "{}", app.documents.error);

        // The saved view carries the definitions, as they were saved.
        let saved = Document::open(&path, Default::default())?
            .manifest()
            .view
            .clone();
        assert_eq!(
            saved["custom_quantities"],
            serde_json::json!([
                {"name": "dyn", "expression": "0.5*U^2"},
                {"name": "q", "expression": "2*U + p"},
            ])
        );

        // Reopened: the definitions come back in their saved order.
        let mut reopened = Workspace::default();
        reopened.open_document(path.clone(), false)?;
        finish(&mut reopened);
        assert!(
            reopened.documents.error.is_empty(),
            "{}",
            reopened.documents.error
        );
        let names: Vec<String> = reopened
            .fields
            .custom_value()
            .as_array()
            .unwrap()
            .iter()
            .map(|q| q["name"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(names, ["dyn", "q"]);

        // The document as a pre-#336 build saved it: no entry, so none
        // are defined when it opens.
        let old = root.path().join("old.flc");
        let mut plain = Workspace {
            home_page: false,
            ..Default::default()
        };
        plain.sync_document(false)?;
        plain.save_document(old.clone())?;
        finish(&mut plain);
        let connection = rusqlite::Connection::open(&old)?;
        let bytes: Vec<u8> =
            connection.query_row("SELECT data FROM manifest WHERE id=1", [], |row| row.get(0))?;
        let mut manifest: serde_json::Value = serde_json::from_slice(&bytes)?;
        manifest["view"]
            .as_object_mut()
            .unwrap()
            .remove("custom_quantities");
        connection.execute(
            "UPDATE manifest SET data=?1 WHERE id=1",
            [serde_json::to_vec(&manifest)?],
        )?;
        drop(connection);

        let mut without = Workspace::default();
        without.open_document(old, false)?;
        finish(&mut without);
        assert!(
            without.documents.error.is_empty(),
            "{}",
            without.documents.error
        );
        assert_eq!(
            without.fields.custom_value(),
            serde_json::json!([]),
            "a document from before #336 defines none"
        );
        Ok(())
    }

    #[test]
    fn autosave_captures_current_case_and_source_without_clearing_dirty() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let case = root.path().join("case");
        std::fs::create_dir(&case)?;
        std::fs::write(case.join("p"), "new field")?;
        let source = root.path().join("part.step");
        std::fs::write(&source, "new source")?;
        let mut app = Workspace {
            case: case.to_string_lossy().into(),
            geometry: source.to_string_lossy().into(),
            ..Default::default()
        };
        app.sync_document(true)?;
        app.history_start()?;
        app.persist_history()?;
        finish(&mut app);
        let history =
            fluidcraft::history::History::load_from(app.documents.document.as_ref().unwrap())?;
        let scenario = *history.scenarios().keys().next().unwrap();
        std::fs::write(case.join("p"), "worker field")?;
        let path = root.path().join("recovery.flc");
        app.start_persistence(path.clone(), true)?;
        finish(&mut app);
        assert!(app.documents.document.as_ref().unwrap().dirty());
        assert!(app.documents.path.is_none());
        let saved = Document::open(&path, Default::default())?;
        let mut bytes = Vec::new();
        saved.read_asset("case/p", &mut bytes)?;
        assert_eq!(bytes, b"worker field");
        bytes.clear();
        saved.read_asset(&format!("scenarios/{scenario}/p"), &mut bytes)?;
        assert_eq!(bytes, b"worker field");
        bytes.clear();
        saved.read_asset("source/geometry.step", &mut bytes)?;
        assert_eq!(bytes, b"new source");
        app.documents.pending = Some(Action::New);
        app.save_document(root.path().join("missing/save.flc"))?;
        finish(&mut app);
        assert!(!app.documents.error.is_empty());
        assert!(app.documents.document.as_ref().unwrap().dirty());
        assert!(app.documents.pending.is_some());
        Ok(())
    }
    #[test]
    fn incomplete_metadata_opens_clean_and_patches_only_edits() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let (study, study_root) = fluidcraft::study::Study::create(root.path(), "Study")?;
        for setup in [serde_json::Value::Null, serde_json::json!({"future":42})] {
            let path = root.path().join("partial.flc");
            let mut doc = Document::new("partial", Default::default())?;
            doc.set_study(Some(study.located(&path, &study_root)?));
            doc.set_setup(setup.clone());
            doc.save(&path)?;
            fluidcraft::study::Study::record_document(&study_root, &path)?;
            let mut app = Workspace::default();
            app.open_document(path, false)?;
            app.sync_document(false)?;
            assert!(!app.documents.document.as_ref().unwrap().dirty());
            assert_eq!(app.setup_value(), setup);
            app.materials.environment.temperature_k = 315.0;
            app.sync_document(false)?;
            let mut expected = setup.as_object().cloned().unwrap_or_default();
            // The Environment temperature, in the materials entry and as
            // older versions read it.
            expected.insert("temperature".into(), serde_json::json!(315.0));
            expected.insert("materials".into(), app.materials.value());
            assert_eq!(app.setup_value(), serde_json::Value::Object(expected));
            assert!(app.job.is_none());
        }
        Ok(())
    }
    /// #171: a document saved before held the outlet's kinematic pressure
    /// (m²/s²). It opens in Pa (× the density of its water at 20 °C), is
    /// saved in Pa only, and the case it writes has the same 0/p.
    #[test]
    fn an_older_kinematic_outlet_pressure_opens_in_pascals() -> anyhow::Result<()> {
        use fluidcraft::domain::Face;
        use fluidcraft::internal_flow::Boundary;
        use fluidcraft::units::{Quantity, Unit};
        let older = serde_json::json!({
            "fluid": "water",
            "temperature": 293.15,
            "domain_enabled": true,
            "domain_setup": {
                "envelope_min": [0.0, 0.0, 0.0],
                "envelope_max": [1.0, 1.0, 1.0],
                "fluid_point": [0.05, 0.05, 0.05],
                "cell_size": 0.1,
                "inlet_velocity": [0.1, 0.0, 0.0],
                "outlet_pressure": 2.0
            }
        });
        // The older document is admitted as it is.
        super::super::domain_editor::Editor::from_metadata(&older)?;
        // One whose older pressure is not a number, or that also has one in
        // Pa, is refused rather than opened at 0 Pa or with one dropped.
        for (key, value) in [
            ("outlet_pressure", serde_json::json!("2")),
            ("outlet_pressure_pa", serde_json::json!(5.0)),
        ] {
            let mut bad = older.clone();
            bad["domain_setup"][key] = value;
            assert!(super::super::domain_editor::Editor::from_metadata(&bad).is_err());
        }
        let mut app = Workspace::default();
        app.apply_setup_value(&older, false);
        let rho = app.scenario_snapshot().expect("water").density_kg_m3;
        assert!((rho - 998.2).abs() < 0.05, "{rho}");
        let x_max = |app: &Workspace| app.domain.setup.faces.get(Face::XMax).clone();
        assert_eq!(x_max(&app), Boundary::pressure(2.0 * rho));
        assert_eq!(
            app.field_unit(
                &super::super::domain_editor::outlet_pressure_key("x-max"),
                Quantity::Pressure
            ),
            Unit::Pascal
        );
        // Opening alone changes nothing in the document.
        assert_eq!(app.setup_value(), older);
        // The case it writes: 0/p is 2.0 m²/s² again.
        let dir = crate::test_dirs::tempdir()?;
        app.case = dir.path().join("case").to_string_lossy().into_owned();
        tokio::runtime::Runtime::new()?.block_on(fluidcraft::cli::run(fluidcraft::cli::Args {
            command: app.create_command(),
        }))?;
        let p = std::fs::read_to_string(dir.path().join("case/0/p"))?;
        let outlet: f64 = p
            .lines()
            .find(|l| l.starts_with("xMax"))
            .and_then(|l| l.split("uniform ").nth(1))
            .map(|v| v.trim_end_matches("; }").parse())
            .expect("an outlet value")?;
        assert!((outlet - 2.0).abs() <= 2.0 * 1e-12, "{outlet}");
        // Any change saves the pressure in Pa, for the fluid it was meant
        // for: changing the fluid to air keeps 2 × ρ(water) Pa.
        let flow_box = [fluidcraft::geometry_tree::Key::FlowBox.text()];
        assert!(app.apply_material(&flow_box, "default/fluid/dry_air"));
        let saved = app.setup_value();
        // The faces are unchanged, so the older key holds the outlet, in
        // Pa now, as earlier builds read it.
        assert_eq!(
            saved["domain_setup"]["outlet_pressure_pa"],
            serde_json::json!(2.0 * rho)
        );
        assert!(saved["domain_setup"].get("outlet_pressure").is_none());
        let mut reopened = Workspace::default();
        reopened.apply_setup_value(&saved, false);
        assert_eq!(x_max(&reopened), Boundary::pressure(2.0 * rho));
        // Internal flow: each pressure outlet the same way.
        let mut internal = older.clone();
        internal["domain_setup"]["internal"] = serde_json::json!({
            "cell_size": 0.001,
            "wall_layers": 3,
            "boundaries": {
                "inlet": {"type": "velocity_inlet", "speed": 0.1},
                "outlet": {"type": "pressure_outlet", "pressure": 2.0},
                "wall": {"type": "wall"}
            }
        });
        super::super::domain_editor::Editor::from_metadata(&internal)?;
        app.apply_setup_value(&internal, false);
        let flow = app.domain.setup.internal.as_ref().expect("internal flow");
        assert_eq!(
            flow.boundaries["outlet"],
            fluidcraft::internal_flow::Boundary::pressure(2.0 * rho)
        );
        Ok(())
    }
    /// #182: the generated box (no size set) takes the faces too. A wall
    /// saved below by #159 (`outer_faces`) opens as a Wall on y-min and
    /// reaches the case the document writes; opening alone changes nothing
    /// in the document; a face changed since is saved in `faces`, which
    /// overrides the older key when the document is opened again.
    #[test]
    fn the_generated_box_faces_reach_the_case_and_are_saved() -> anyhow::Result<()> {
        use fluidcraft::domain::Face;
        use fluidcraft::internal_flow::Boundary;
        let saved = serde_json::json!({
            "fluid": "water",
            "temperature": 293.15,
            "domain_setup": {"outer_faces": {"lower": "wall"}}
        });
        let mut app = Workspace::default();
        app.apply_setup_value(&saved, false);
        assert!(!app.domain.enabled);
        assert_eq!(app.domain.setup.faces.get(Face::YMin), &Boundary::Wall {});
        assert_eq!(app.setup_value(), saved);
        let dir = crate::test_dirs::tempdir()?;
        app.case = dir.path().join("case").to_string_lossy().into_owned();
        tokio::runtime::Runtime::new()?.block_on(fluidcraft::cli::run(fluidcraft::cli::Args {
            command: app.create_command(),
        }))?;
        let u = std::fs::read_to_string(dir.path().join("case/0/U"))?;
        let words = u.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(words.contains("yMin { type noSlip; }"), "{u}");
        assert!(words.contains("yMax { type slip; }"), "{u}");
        app.domain.setup.faces.set(Face::YMin, Boundary::Slip {});
        app.domain.setup.faces.set(Face::ZMin, Boundary::Wall {});
        let changed = app.setup_value();
        assert_eq!(
            changed["domain_setup"]["faces"]["y-min"],
            serde_json::json!({"type": "slip"}),
            "{changed}"
        );
        let mut reopened = Workspace::default();
        reopened.apply_setup_value(&changed, false);
        assert_eq!(reopened.domain.setup.faces, app.domain.setup.faces);
        Ok(())
    }
    #[test]
    fn domain_controls_round_trip() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join("domain.flc");
        let mut app = Workspace::default();
        app.domain.enabled = true;
        app.domain.setup.envelope_max = [2., 3., 4.];
        (app.domain.setup.faces).set(
            fluidcraft::domain::Face::YMax,
            fluidcraft::internal_flow::Boundary::velocity(0.25),
        );
        (app.domain.setup.faces).set(
            fluidcraft::domain::Face::XMin,
            fluidcraft::internal_flow::Boundary::pressure(1.5),
        );
        let expected = app.domain.setup.clone();
        app.save_document(path.clone())?;
        finish(&mut app);
        let mut reopened = Workspace::default();
        reopened.open_document(path.clone(), false)?;
        assert!(reopened.domain.enabled);
        assert_eq!(reopened.domain.setup, expected);
        reopened.domain.enabled = false;
        reopened.domain.setup.cell_size = 0.2;
        reopened.sync_document(false)?;
        assert!(reopened.documents.document.as_ref().unwrap().dirty());
        reopened.save_document(path.clone())?;
        finish(&mut reopened);
        app.open_document(path, true)?;
        assert!(!app.domain.enabled);
        assert_eq!(app.domain.setup.cell_size, 0.2);
        assert!(app.documents.path.is_none());
        assert!(app.documents.document.as_ref().unwrap().dirty());
        app.apply_setup_value(&serde_json::Value::Null, true);
        assert!(!app.domain.enabled);
        assert_eq!(app.domain.setup, fluidcraft::domain::Setup::default());
        Ok(())
    }
    /// The hidden geometry pieces (#107) are saved with the document's view
    /// and reopen as they were; a document from before the tree hides
    /// nothing and opening it alone changes nothing; damaged saved entries
    /// are skipped.
    #[test]
    fn hidden_geometry_pieces_are_saved_and_older_documents_migrate() -> anyhow::Result<()> {
        use fluidcraft::geometry_tree::Key;
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join("geometry.flc");
        let mut app = Workspace::default();
        let wall = Key::Region("wall".into());
        assert!(app.geometry_tree.hidden.set_visible(&wall, false));
        app.save_document(path.clone())?;
        finish(&mut app);
        let saved = serde_json::to_value(Document::open(&path, Default::default())?.manifest())?;
        assert_eq!(
            saved["view"]["geometry"]["hidden"],
            serde_json::json!(["region:wall"])
        );
        let mut reopened = Workspace::default();
        reopened.open_document(path.clone(), false)?;
        assert!(reopened.geometry_tree.hidden.is_hidden(&wall));
        assert!(!reopened.geometry_tree.hidden.is_hidden(&Key::Body));
        reopened.sync_document(false)?;
        assert!(!reopened.documents.document.as_ref().unwrap().dirty());
        let rewrite = |change: &dyn Fn(&mut serde_json::Value)| -> anyhow::Result<()> {
            let db = rusqlite::Connection::open(&path)?;
            let bytes: Vec<u8> = db.query_row("SELECT data FROM manifest", [], |r| r.get(0))?;
            let mut metadata: serde_json::Value = serde_json::from_slice(&bytes)?;
            change(&mut metadata);
            db.execute(
                "UPDATE manifest SET data=?1",
                [serde_json::to_vec(&metadata)?],
            )?;
            Ok(())
        };
        // Hostile saved state: unknown ids, wrong types, a huge list.
        let many: Vec<String> = (0..50_000).map(|i| format!("region:r{i}")).collect();
        rewrite(&|m| {
            let mut list = vec![serde_json::json!("nonsense"), serde_json::json!(7)];
            list.extend(many.iter().map(|k| serde_json::json!(k)));
            m["view"]["geometry"] = serde_json::json!({ "version": 1, "hidden": list });
        })?;
        let mut hostile = Workspace::default();
        hostile.open_document(path.clone(), false)?;
        assert_eq!(
            hostile.geometry_tree.hidden.len(),
            fluidcraft::geometry_tree::MAX_HIDDEN
        );
        // A newer saved version is ignored: nothing hidden.
        rewrite(&|m| {
            m["view"]["geometry"] = serde_json::json!({ "version": 2, "hidden": ["body"] });
        })?;
        let mut newer = Workspace::default();
        newer.open_document(path.clone(), false)?;
        assert!(newer.geometry_tree.hidden.is_empty());
        // A document from before the tree: no `geometry` entry.
        rewrite(&|m| {
            m["view"].as_object_mut().unwrap().remove("geometry");
        })?;
        let mut legacy = Workspace::default();
        legacy.geometry_tree.hidden.set_visible(&Key::Body, false);
        legacy.open_document(path.clone(), false)?;
        assert!(legacy.geometry_tree.hidden.is_empty());
        legacy.sync_document(false)?;
        let doc = legacy.documents.document.as_ref().unwrap();
        assert!(!doc.dirty(), "opening alone changes nothing");
        assert!(doc.manifest().view.get("geometry").is_none());
        // Hiding a piece is then saved.
        legacy.geometry_tree.hidden.set_visible(&Key::Body, false);
        legacy.sync_document(false)?;
        let doc = legacy.documents.document.as_ref().unwrap();
        assert!(doc.dirty());
        assert_eq!(doc.manifest().view["geometry"]["hidden"][0], "body");
        Ok(())
    }
    /// Body names (#165) are saved with the document's view and reopen as
    /// they were; a document from before renaming holds no names and
    /// opening it alone changes nothing; a rename is then saved.
    #[test]
    fn body_names_are_saved_and_reopen() -> anyhow::Result<()> {
        use fluidcraft::geometry_tree::Key;
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join("named-bodies.flc");
        let mut app = Workspace::default();
        assert!(app.geometry_tree.names.set(&Key::Part(1), "Heater"));
        assert!(app.geometry_tree.names.set(&Key::Part(2), "Housing"));
        app.save_document(path.clone())?;
        finish(&mut app);
        let saved = serde_json::to_value(Document::open(&path, Default::default())?.manifest())?;
        assert_eq!(
            saved["view"]["geometry"]["names"],
            serde_json::json!({ "body:1": "Heater", "body:2": "Housing" })
        );
        let mut reopened = Workspace::default();
        reopened.open_document(path.clone(), false)?;
        assert_eq!(
            reopened.geometry_tree.names.get(&Key::Part(1)),
            Some("Heater")
        );
        assert_eq!(
            reopened.geometry_tree.names.get(&Key::Part(2)),
            Some("Housing")
        );
        reopened.sync_document(false)?;
        assert!(!reopened.documents.document.as_ref().unwrap().dirty());
        // A document from before renaming holds no names: opening it alone
        // changes nothing.
        let db = rusqlite::Connection::open(&path)?;
        let bytes: Vec<u8> = db.query_row("SELECT data FROM manifest", [], |r| r.get(0))?;
        let mut metadata: serde_json::Value = serde_json::from_slice(&bytes)?;
        metadata["view"]["geometry"] = serde_json::json!({ "version": 1, "hidden": [] });
        db.execute(
            "UPDATE manifest SET data=?1",
            [serde_json::to_vec(&metadata)?],
        )?;
        let mut legacy = Workspace::default();
        legacy.open_document(path.clone(), false)?;
        assert!(legacy.geometry_tree.names.is_empty());
        legacy.sync_document(false)?;
        let doc = legacy.documents.document.as_ref().unwrap();
        assert!(!doc.dirty(), "opening alone changes nothing");
        assert!(doc.manifest().view["geometry"].get("names").is_none());
        // A rename is then saved.
        legacy.geometry_tree.names.set(&Key::Body, "Main");
        legacy.sync_document(false)?;
        let doc = legacy.documents.document.as_ref().unwrap();
        assert!(doc.dirty());
        assert_eq!(
            doc.manifest().view["geometry"]["names"],
            serde_json::json!({ "body": "Main" })
        );
        Ok(())
    }
    /// Slices are saved with the document's view and reopen as they were;
    /// a document from before slices has none defined, so its first field
    /// load adds the one default slice it used to show, and opening it
    /// alone changes nothing.
    #[test]
    fn slices_are_saved_with_the_document_and_older_documents_migrate() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join("slices.flc");
        let bounds = [[0.0, 0.0, 0.0], [4.0, 1.0, 2.0]];
        let mut app = Workspace::default();
        let first = app.fields.slices.add_default(&bounds).unwrap();
        let second = app.fields.slices.add_default(&bounds).unwrap();
        app.fields.slices.set_visible(first, false);
        app.fields.slices.get_mut(second).unwrap().offset = 3.5;
        app.save_document(path.clone())?;
        finish(&mut app);
        let saved = serde_json::to_value(Document::open(&path, Default::default())?.manifest())?;
        assert_eq!(
            saved["view"]["slices"]["items"].as_array().map(Vec::len),
            Some(2)
        );
        let mut reopened = Workspace::default();
        reopened.open_document(path.clone(), false)?;
        let slices: Vec<_> = reopened
            .fields
            .slices
            .items()
            .iter()
            .map(|s| (s.name.clone(), s.axis, s.offset, s.visible))
            .collect();
        use fluidcraft::section::Axis;
        assert_eq!(
            slices,
            [
                ("Plane 1".to_owned(), Axis::Y, 0.5, false),
                ("Plane 2".to_owned(), Axis::X, 3.5, true)
            ]
        );
        assert_eq!(
            reopened
                .fields
                .slices
                .selected_slice()
                .map(|s| s.name.as_str()),
            Some("Plane 2")
        );
        reopened.sync_document(false)?;
        assert!(!reopened.documents.document.as_ref().unwrap().dirty());
        // A document from before slices: no `slices` entry.
        let db = rusqlite::Connection::open(&path)?;
        let bytes: Vec<u8> = db.query_row("SELECT data FROM manifest", [], |r| r.get(0))?;
        let mut metadata: serde_json::Value = serde_json::from_slice(&bytes)?;
        metadata["view"].as_object_mut().unwrap().remove("slices");
        db.execute(
            "UPDATE manifest SET data=?1",
            [serde_json::to_vec(&metadata)?],
        )?;
        drop(db);
        let mut legacy = Workspace::default();
        legacy.open_document(path.clone(), false)?;
        assert!(!legacy.fields.slices.defined() && legacy.fields.slices.items().is_empty());
        legacy.sync_document(false)?;
        let doc = legacy.documents.document.as_ref().unwrap();
        assert!(!doc.dirty(), "opening alone changes nothing");
        assert!(doc.manifest().view.get("slices").is_none());
        // Its first field load adds the default slice, which is then saved.
        assert!(legacy.fields.slices.ensure_default(&bounds));
        legacy.sync_document(false)?;
        let doc = legacy.documents.document.as_ref().unwrap();
        assert!(doc.dirty());
        assert_eq!(doc.manifest().view["slices"]["items"][0]["name"], "Plane 1");
        Ok(())
    }
    /// Documents saved before the study order (#100) open on the stage that
    /// took over their settings, with their Domain and Materials data on
    /// Physics, Boundary conditions and Mesh, and unchanged until edited.
    #[test]
    fn documents_from_before_the_study_order_open_on_the_new_stages() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join("old.flc");
        let mut app = Workspace::default();
        app.save_document(path.clone())?;
        finish(&mut app);
        let db = rusqlite::Connection::open(&path)?;
        let bytes: Vec<u8> = db.query_row("SELECT data FROM manifest", [], |r| r.get(0))?;
        let mut metadata: serde_json::Value = serde_json::from_slice(&bytes)?;
        // An older document: a Domain-stage internal-flow setup, a Materials
        // fluid and temperature (no materials), and a view with the
        // seven-stage index only.
        metadata["setup"]
            .as_object_mut()
            .unwrap()
            .remove("materials");
        metadata["setup"]["fluid"] = serde_json::json!("dry_air");
        metadata["setup"]["temperature"] = serde_json::json!(300.0);
        metadata["setup"]["domain_enabled"] = serde_json::json!(true);
        metadata["setup"]["domain_setup"] = serde_json::json!({
            "internal": {"cell_size": 0.002, "wall_layers": 2,
                "boundaries": {"in": {"type": "velocity_inlet", "speed": 0.3}, "out": {"type": "pressure_outlet", "pressure": 0.0}, "side": {"type": "wall"}}}});
        let view = metadata["view"].as_object_mut().unwrap();
        view.remove("study_stage");
        view.remove("stage_marks");
        db.execute(
            "UPDATE manifest SET data=?1",
            [serde_json::to_vec(&metadata)?],
        )?;
        let mut opened_on = Vec::new();
        for (old, new, name) in [
            (0, GEOMETRY, "Geometry"),
            (1, PHYSICS, "Domain"),
            (2, MESH, "Mesh"),
            (3, PHYSICS, "Materials"),
            (4, BOUNDARY_CONDITIONS, "Boundaries"),
            (5, SOLVE, "Solve"),
            (6, RESULTS, "Results"),
        ] {
            metadata["view"]["stage"] = serde_json::json!(old);
            db.execute(
                "UPDATE manifest SET data=?1",
                [serde_json::to_vec(&metadata)?],
            )?;
            app.open_document(path.clone(), false)?;
            assert_eq!(app.stage, new, "old {name} stage");
            opened_on.push(STAGES[app.stage]);
            // Opening alone changes nothing in the document.
            app.sync_document(false)?;
            assert!(!app.documents.document.as_ref().unwrap().dirty(), "{name}");
        }
        drop(db);
        // Domain and Materials data, on the stages that took them over.
        assert!(app.domain.internal(), "Physics: internal flow");
        // A document from before materials: its fluid goes to the fluid
        // region, its temperature is the Environment's.
        assert_eq!(app.scenario_fluid_id(), Some("dry_air"));
        assert_eq!(
            app.materials.reference_of("body"),
            Some("default/fluid/dry_air")
        );
        assert_eq!(app.materials.environment.temperature_k, 300.0);
        let flow = app.domain.setup.internal.as_ref().unwrap();
        assert_eq!((flow.cell_size, flow.wall_layers), (0.002, 2), "Mesh");
        assert_eq!(
            flow.boundaries.keys().collect::<Vec<_>>(),
            ["in", "out", "side"],
            "Boundary conditions"
        );
        // Saved again: the study-order stage, and the nearest older index.
        app.navigate(Route::Setup(MESH));
        app.marks.mesh_stale = true;
        app.sync_document(false)?;
        let copy = path.clone();
        app.save_document(copy.clone())?;
        finish(&mut app);
        let saved = serde_json::to_value(Document::open(&copy, Default::default())?.manifest())?;
        assert_eq!(saved["view"]["study_stage"], MESH);
        assert_eq!(saved["view"]["stage"], 2, "older versions open Mesh");
        assert_eq!(saved["view"]["stage_marks"]["mesh_stale"], true);
        app.open_document(copy, false)?;
        assert_eq!(app.stage, MESH);
        assert!(app.marks.mesh_stale);
        assert_eq!(opened_on.len(), 7);
        Ok(())
    }
    #[test]
    fn unknown_metadata_survives_inert_open_edit_and_save_as() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join("original.flc");
        // Save As of a study to another document is refused until it copies
        // the whole study (#158): the edit is saved over the same document.
        let copy = path.clone();
        let mut app = Workspace::default();
        app.save_document(path.clone())?;
        finish(&mut app);
        let db = rusqlite::Connection::open(&path)?;
        let bytes: Vec<u8> = db.query_row("SELECT data FROM manifest", [], |r| r.get(0))?;
        let mut metadata: serde_json::Value = serde_json::from_slice(&bytes)?;
        metadata["setup"]["domain_enabled"] = serde_json::json!(true);
        metadata["setup"]["domain_setup"] =
            serde_json::json!({"cell_size":0.125,"nested":[1,{"future":true}]});
        metadata["history"] = serde_json::json!({"next_id":1,"scenarios":{"1":{"name":"Retained","setup":{"future":42},"needs_geometry_review":false}},"simulations":{}});
        metadata["future_manifest"] =
            serde_json::json!({"command":"never execute","values":[null,42]});
        metadata["view"]["future_view"] = serde_json::json!([1, 2, 3]);
        db.execute(
            "UPDATE manifest SET data=?1",
            [serde_json::to_vec(&metadata)?],
        )?;
        drop(db);
        app.open_document(path.clone(), false)?;
        app.sync_document(false)?;
        assert!(!app.documents.document.as_ref().unwrap().dirty());
        assert!(app.job.is_none());
        app.materials.environment.temperature_k = 315.0;
        app.sync_document(false)?;
        assert!(app.documents.document.as_ref().unwrap().dirty());
        app.save_document(copy.clone())?;
        finish(&mut app);
        assert!(app.documents.error.is_empty(), "{}", app.documents.error);
        let saved = Document::open(&copy, Default::default())?;
        let result = serde_json::to_value(saved.manifest())?;
        metadata["setup"]["temperature"] = serde_json::json!(315.0);
        metadata["setup"]["materials"]["environment"]["temperature_k"] = serde_json::json!(315.0);
        metadata["history"]["scenarios"]["1"]["setup"] = result["setup"].clone();
        metadata["history"]["scenarios"]["1"]["setup"]["future"] = serde_json::json!(42);
        // Selecting the first known scenario updates the explicit selection asset.
        metadata["assets"] = result["assets"].clone();
        assert_eq!(result, metadata);
        app.open_document(copy, false)?;
        app.sync_document(false)?;
        assert!(!app.documents.document.as_ref().unwrap().dirty());
        assert!(app.job.is_none());
        let limits = fluidcraft::document::Limits {
            metadata_bytes: 32,
            ..Default::default()
        };
        assert!(Document::open(&path, limits).is_err());
        let active_case = app.case.clone();
        let db = rusqlite::Connection::open(&path)?;
        metadata["setup"] = serde_json::json!(["unsupported", {"retain":true}]);
        db.execute(
            "UPDATE manifest SET data=?1",
            [serde_json::to_vec(&metadata)?],
        )?;
        drop(db);
        assert!(app.open_document(path, false).is_err());
        assert_eq!(app.case, active_case);
        assert!(!app.documents.document.as_ref().unwrap().dirty());
        Ok(())
    }
    #[test]
    fn save_relocate_open_and_failed_open_preserve_active_setup() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let case = root.path().join("case");
        std::fs::create_dir_all(case.join("1"))?;
        std::fs::write(case.join("1/p"), "retained field")?;
        let mut app = Workspace {
            case: case.to_string_lossy().into(),
            materials: fluidcraft::material_library::StudyMaterials::at(310.0),
            ..Default::default()
        };
        let path = root.path().join("portable.flc");
        app.save_document(path.clone())?;
        finish(&mut app);
        std::fs::remove_dir_all(&case)?;
        app.materials.environment.temperature_k = 290.0;
        app.open_document(path, false)?;
        assert_eq!(app.materials.environment.temperature_k, 310.0);
        assert_eq!(
            std::fs::read_to_string(std::path::Path::new(&app.case).join("1/p"))?,
            "retained field"
        );
        let before = app.case.clone();
        let bad = root.path().join("bad.flc");
        std::fs::write(&bad, "not a document")?;
        assert!(app.open_document(bad, false).is_err());
        assert_eq!(app.case, before);
        assert_eq!(app.materials.environment.temperature_k, 310.0);
        Ok(())
    }
    #[test]
    fn dirty_replacement_requires_decision_and_recovery_stays_dirty() -> anyhow::Result<()> {
        let mut app = Workspace::default();
        app.sync_document(false)?;
        app.request_document_action(Action::New, &egui::Context::default());
        assert!(app.documents.pending.is_some());
        app.documents.pending = None;
        assert!(app.documents.document.as_ref().unwrap().dirty());
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join("recovery.flc");
        app.documents
            .document
            .as_mut()
            .unwrap()
            .save_snapshot(&path)?;
        app.open_document(path, true)?;
        assert!(app.documents.document.as_ref().unwrap().dirty());
        assert!(app.documents.path.is_none());
        Ok(())
    }
    #[test]
    fn draft_source_and_case_switch_retain_evidence() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let source = root.path().join("part.step");
        std::fs::write(&source, "selected source")?;
        let mut app = Workspace {
            case: root
                .path()
                .join("new-destination")
                .to_string_lossy()
                .into_owned(),
            geometry: source.to_string_lossy().into_owned(),
            ..Default::default()
        };
        let path = root.path().join("draft.flc");
        app.save_document(path.clone())?;
        finish(&mut app);
        assert!(app.documents.error.is_empty());
        let saved = Document::open(&path, Default::default())?;
        let mut bytes = Vec::new();
        saved.read_asset("source/geometry.step", &mut bytes)?;
        assert_eq!(bytes, b"selected source");
        // Cases are switched with their studies (as Open Recent does).
        let (study_a, root_a) = fluidcraft::study::Study::create(root.path(), "A")?;
        let (study_b, root_b) = fluidcraft::study::Study::create(root.path(), "B")?;
        let a = study_a.case_folder(&root_a);
        let b = study_b.case_folder(&root_b);
        std::fs::write(a.join("p"), "old result")?;
        std::fs::write(b.join("p"), "new result")?;
        app.set_case(a.to_string_lossy().into_owned(), Some((study_a, root_a)));
        assert!(
            app.documents.path.is_none(),
            "the document stays with its study"
        );
        app.sync_document(true)?;
        app.set_case(b.to_string_lossy().into_owned(), Some((study_b, root_b)));
        app.save_document(path.clone())?;
        finish(&mut app);
        let saved = Document::open(&path, Default::default())?;
        bytes.clear();
        saved.read_asset("attachments/0/case/p", &mut bytes)?;
        assert_eq!(bytes, b"old result");
        // A study's save holds no copy of the case.
        assert!(app.documents.study.is_some());
        assert!(!saved.manifest().assets.contains_key("case/p"));
        app.geometry = root
            .path()
            .join("other.step")
            .to_string_lossy()
            .into_owned();
        app.sync_document(false)?;
        assert!(app.documents.document.as_ref().unwrap().dirty());
        Ok(())
    }
    fn new_study(app: &mut Workspace, location: &std::path::Path, name: &str) {
        app.start_new_study(super::super::home::NewStudy {
            model: String::new(),
            name: name.into(),
            location: location.to_string_lossy().into_owned(),
            template: None,
        });
    }
    /// A branch with no panel (the Note) selected and a branch closed in the
    /// Design study tree: opening a document, a new study, File → New and
    /// File → Close each start the tree afresh, on the shown panel's branch.
    #[test]
    fn opening_starting_or_closing_a_document_resets_the_study_tree() -> anyhow::Result<()> {
        use crate::study_tree::Branch;
        let mark = |app: &mut Workspace| {
            app.home_page = false;
            app.study_tree.selected = Some(Branch::Note);
            app.study_tree.closed.insert(Branch::Scenario);
            assert_eq!(app.selected_branch(), Branch::Note);
        };
        let fresh = |app: &Workspace, how: &str| {
            assert_eq!(app.study_tree.selected, None, "{how}");
            assert!(app.study_tree.closed.is_empty(), "{how}");
            assert_eq!(app.selected_branch(), Branch::for_stage(app.stage), "{how}");
        };
        let place = crate::test_dirs::tempdir()?;
        let mut app = Workspace::default();
        mark(&mut app);
        new_study(&mut app, place.path(), "Tree");
        fresh(&app, "new study");
        let path = place.path().join("Tree/Tree.flc");
        app.save_document(path.clone())?;
        finish(&mut app);
        assert!(app.documents.error.is_empty(), "{}", app.documents.error);
        drop(app);
        let mut app = Workspace::default();
        mark(&mut app);
        app.open_document(path, false)?;
        fresh(&app, "open");
        let ctx = egui::Context::default();
        for (action, how) in [(Action::New, "New"), (Action::CloseDocument, "Close")] {
            mark(&mut app);
            app.perform_document_action(action, &ctx);
            fresh(&app, how);
        }
        Ok(())
    }
    /// Save, close and reopen restores the Design and Scenario; the save
    /// holds no copy of the case, and moving the whole Study folder (with
    /// the document inside it) still opens.
    #[test]
    fn a_study_reopens_from_its_case_folder_after_the_folder_moves() -> anyhow::Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let mut app = Workspace::default();
        new_study(&mut app, place.path(), "Bend");
        let root = place.path().join("Bend");
        let case = root.join("Design 1/Scenario 1");
        assert_eq!(app.case, case.to_string_lossy());
        assert_eq!(
            app.study_folder_label(),
            format!("Study folder: {}", root.display())
        );
        std::fs::create_dir_all(case.join("system"))?;
        std::fs::write(case.join("system/controlDict"), "dictionary")?;
        app.materials.environment.temperature_k = 315.0;
        let path = root.join("Bend.flc");
        app.save_document(path.clone())?;
        finish(&mut app);
        assert!(app.documents.error.is_empty(), "{}", app.documents.error);
        let saved = Document::open(&path, Default::default())?;
        let study = saved.manifest().study.clone().unwrap();
        assert_eq!(study.name, "Bend");
        assert_eq!(study.folder, ".");
        assert_eq!(study.designs[0].name, "Design 1");
        assert_eq!(study.designs[0].scenarios[0].name, "Scenario 1");
        assert!(
            !saved
                .manifest()
                .assets
                .keys()
                .any(|n| n.starts_with("case/")),
            "the save copied the case"
        );
        drop(app);
        let other = crate::test_dirs::tempdir()?;
        let moved = other.path().join("Renamed");
        std::fs::rename(&root, &moved)?;
        let mut app = Workspace::default();
        app.open_document(moved.join("Bend.flc"), false)?;
        let moved = std::fs::canonicalize(&moved)?;
        assert_eq!(
            app.case,
            moved.join("Design 1/Scenario 1").to_string_lossy()
        );
        assert_eq!(
            std::fs::read_to_string(moved.join("Design 1/Scenario 1/system/controlDict"))?,
            "dictionary"
        );
        assert_eq!(app.materials.environment.temperature_k, 315.0);
        assert_eq!(app.documents.study.as_ref().unwrap().0.name, "Bend");
        assert_eq!(
            app.study_folder_label(),
            format!("Study folder: {}", moved.display())
        );
        // The document without its Study folder: a message, nothing changes.
        let alone = other.path().join("Alone.flc");
        std::fs::copy(moved.join("Bend.flc"), &alone)?;
        let before = app.case.clone();
        let error = app.open_document(alone, false).unwrap_err().to_string();
        assert!(
            error.contains("Study folder of this document was not found"),
            "{error}"
        );
        assert_eq!(app.case, before);
        Ok(())
    }
    /// A document from before design studies is refused with a message,
    /// on the open worker too, and the open document stays.
    #[test]
    fn documents_from_before_design_studies_are_refused_with_a_message() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join("older.flc");
        let mut doc = Document::new("older", Default::default())?;
        doc.add_reader("case/system/controlDict", AssetKind::Setup, &b"dict"[..])?;
        doc.save(&path)?;
        let mut app = Workspace {
            case: "current".into(),
            materials: fluidcraft::material_library::StudyMaterials::at(290.0),
            ..Default::default()
        };
        let error = app
            .open_document(path.clone(), false)
            .unwrap_err()
            .to_string();
        assert_eq!(error, OLDER_DOCUMENT);
        app.start_open(path, false)?;
        while app.documents.persisting() {
            app.poll_open();
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(app.documents.error, OLDER_DOCUMENT);
        assert_eq!(app.case, "current");
        assert_eq!(app.materials.environment.temperature_k, 290.0);
        Ok(())
    }
    /// An example opens as a self-contained unsaved copy; its first Save
    /// creates the Study folder beside the document and moves work there.
    /// A folder of that name with files is refused.
    #[test]
    fn an_example_copy_gets_its_study_folder_on_first_save() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let example = root.path().join("example.flc");
        let mut doc = Document::new("example", Default::default())?;
        doc.add_reader("case/system/controlDict", AssetKind::Setup, &b"dict"[..])?;
        doc.save(&example)?;
        let open_copy = |app: &mut Workspace| -> anyhow::Result<()> {
            app.opening_example = Some(example.clone());
            app.open_document(example.clone(), false)
        };
        let mut app = Workspace::default();
        open_copy(&mut app)?;
        assert!(app.documents.study.is_none() && app.documents.path.is_none());
        assert!(app.study_folder_label().contains("none yet"));
        let saves = crate::test_dirs::tempdir()?;
        let path = saves.path().join("Copy.flc");
        app.save_document(path.clone())?;
        finish(&mut app);
        assert!(app.documents.error.is_empty(), "{}", app.documents.error);
        let case = saves.path().join("Copy/Design 1/Scenario 1");
        assert_eq!(std::fs::read(case.join("system/controlDict"))?, b"dict");
        assert_eq!(
            app.case,
            std::fs::canonicalize(saves.path())?
                .join("Copy/Design 1/Scenario 1")
                .to_string_lossy()
        );
        assert!(!app.documents.document.as_ref().unwrap().dirty());
        let saved = Document::open(&path, Default::default())?;
        assert_eq!(saved.manifest().study.as_ref().unwrap().folder, "Copy");
        assert!(!saved
            .manifest()
            .assets
            .keys()
            .any(|n| n.starts_with("case/")));
        let mut reopened = Workspace::default();
        reopened.open_document(path.clone(), false)?;
        assert_eq!(reopened.case, app.case);
        // The same name again: the folder has files, so it is refused.
        let mut again = Workspace::default();
        open_copy(&mut again)?;
        again.save_document(path.clone())?;
        finish(&mut again);
        assert!(
            again.documents.error.contains("already has files"),
            "{}",
            again.documents.error
        );
        assert!(again.documents.study.is_none());
        Ok(())
    }
    /// A recovery snapshot of a study records its Study folder relative to
    /// the snapshot, copies no case and leaves the unsaved state; recovering
    /// it works on the Case folder again.
    #[test]
    fn a_study_recovery_snapshot_points_at_its_case_folder() -> anyhow::Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let mut app = Workspace::default();
        new_study(&mut app, place.path(), "Recover");
        std::fs::write(std::path::Path::new(&app.case).join("p"), "field")?;
        app.materials.environment.temperature_k = 305.0;
        app.sync_document(false)?;
        let snapshots = crate::test_dirs::tempdir()?;
        let snapshot = snapshots.path().join("recovery.flc");
        app.start_persistence(snapshot.clone(), true)?;
        finish(&mut app);
        assert!(app.documents.document.as_ref().unwrap().dirty());
        assert!(app.documents.path.is_none());
        let saved = Document::open(&snapshot, Default::default())?;
        assert!(saved
            .manifest()
            .study
            .as_ref()
            .unwrap()
            .folder
            .starts_with(".."));
        assert!(!saved
            .manifest()
            .assets
            .keys()
            .any(|n| n.starts_with("case/")));
        let snapshot_again = snapshot.clone();
        let mut recovered = Workspace::default();
        recovered.open_document(snapshot, true)?;
        assert_eq!(
            recovered.case,
            std::fs::canonicalize(place.path())?
                .join("Recover/Design 1/Scenario 1")
                .to_string_lossy()
        );
        assert_eq!(recovered.materials.environment.temperature_k, 305.0);
        assert!(recovered.documents.path.is_none());
        assert!(recovered.documents.document.as_ref().unwrap().dirty());
        // Without its Study folder it recovers, and the status says so.
        let study_root = place.path().join("Recover");
        std::fs::remove_dir_all(&study_root)?;
        let mut alone = Workspace::default();
        alone.open_document(snapshot_again, true)?;
        assert!(alone.documents.study.is_none());
        assert!(
            alone
                .status
                .contains("The Study folder of this snapshot was not found at"),
            "{}",
            alone.status
        );
        assert!(alone.status.contains("Recover"), "{}", alone.status);
        Ok(())
    }
    /// Open Recent on a study's Case folder brings its Study folder back:
    /// the status names it and Save does not make another one.
    #[test]
    fn open_recent_on_a_case_folder_finds_its_study() -> anyhow::Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let mut first = Workspace::default();
        new_study(&mut first, place.path(), "Again");
        let case = first.case.clone();
        let mut app = Workspace::default();
        app.open_recent(case.clone());
        assert_eq!(app.case, case);
        let root = place.path().join("Again");
        assert_eq!(
            app.study_folder_label(),
            format!("Study folder: {}", root.display())
        );
        app.save_document(root.join("Again.flc"))?;
        finish(&mut app);
        assert!(app.documents.error.is_empty(), "{}", app.documents.error);
        assert_eq!(app.case, case, "no second Study folder");
        assert_eq!(std::fs::read_dir(place.path())?.count(), 1);
        // Any other folder is not opened: the study and case stay, and the
        // next Save makes no new Study folder.
        let other = crate::test_dirs::tempdir()?;
        app.materials.environment.temperature_k = 301.0;
        app.open_recent(other.path().to_string_lossy().into_owned());
        assert_eq!(app.status, super::super::home::NOT_A_STUDY);
        assert_eq!(app.case, case);
        assert_eq!(app.documents.study.as_ref().unwrap().0.name, "Again");
        assert_eq!(app.documents.path, Some(root.join("Again.flc")));
        app.save_document(root.join("Again.flc"))?;
        finish(&mut app);
        assert!(app.documents.error.is_empty(), "{}", app.documents.error);
        assert_eq!(std::fs::read_dir(place.path())?.count(), 1);
        assert_eq!(std::fs::read_dir(other.path())?.count(), 0);
        Ok(())
    }
    /// Save As never makes two documents share a Study folder (ADR 0008):
    /// a saved study is refused to another document until Save As copies
    /// the whole study, and saving to its own document still works.
    #[test]
    fn save_as_of_a_saved_study_to_another_document_is_refused() -> anyhow::Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let mut app = Workspace::default();
        new_study(&mut app, place.path(), "Kept");
        let root = place.path().join("Kept");
        let path = root.join("Kept.flc");
        // The first save of a new study goes where it is asked.
        app.save_document(path.clone())?;
        finish(&mut app);
        assert!(app.documents.error.is_empty(), "{}", app.documents.error);
        app.materials.environment.temperature_k = 320.0;
        let elsewhere = place.path().join("Other.flc");
        let error = app.save_document(elsewhere.clone()).unwrap_err();
        assert_eq!(error.to_string(), SAVE_AS_STUDY);
        assert!(!elsewhere.exists());
        assert!(!app.documents.persisting());
        assert_eq!(app.documents.path, Some(path.clone()));
        // The same document, however it is spelled, is saved.
        app.save_document(root.join(".").join("Kept.flc"))?;
        finish(&mut app);
        assert!(app.documents.error.is_empty(), "{}", app.documents.error);
        let mut reopened = Workspace::default();
        reopened.open_document(path, false)?;
        assert_eq!(reopened.materials.environment.temperature_k, 320.0);
        Ok(())
    }
    /// A received document cannot aim the app at a folder Fluidcraft did
    /// not make as a Study folder: the folder is named and nothing changes.
    #[test]
    fn a_document_naming_an_unmarked_folder_is_refused() -> anyhow::Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let victim = place.path().join("victim");
        std::fs::create_dir_all(victim.join("Design 1/Scenario 1"))?;
        std::fs::write(victim.join("Design 1/Scenario 1/keep"), "keep")?;
        std::fs::create_dir(place.path().join("docs"))?;
        let path = place.path().join("docs/received.flc");
        let mut doc = Document::new("received", Default::default())?;
        doc.set_study(Some(fluidcraft::study::Study {
            folder: "../victim".into(),
            ..fluidcraft::study::Study::new("victim")
        }));
        doc.save(&path)?;
        for recovery in [false, true] {
            let mut app = Workspace {
                case: "current".into(),
                ..Default::default()
            };
            let error = app
                .open_document(path.clone(), recovery)
                .unwrap_err()
                .to_string();
            assert!(error.contains("not a Fluidcraft Study folder"), "{error}");
            assert!(error.contains("victim"), "{error}");
            assert_eq!(app.case, "current");
            assert!(app.documents.study.is_none());
        }
        assert_eq!(
            std::fs::read_to_string(victim.join("Design 1/Scenario 1/keep"))?,
            "keep"
        );
        Ok(())
    }
    /// A snapshot whose Study folder cannot be stored relative to it copies
    /// the case instead, so it can still be recovered.
    #[cfg(unix)]
    #[test]
    fn a_snapshot_copies_the_case_when_its_study_cannot_be_recorded() -> anyhow::Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let mut app = Workspace::default();
        new_study(&mut app, &place.path().join("..."), "Odd");
        assert!(app.documents.study.is_some());
        std::fs::write(std::path::Path::new(&app.case).join("p"), "field")?;
        app.materials.environment.temperature_k = 307.0;
        app.sync_document(false)?;
        let snapshot = place.path().join("snapshots/recovery.flc");
        std::fs::create_dir(place.path().join("snapshots"))?;
        app.start_persistence(snapshot.clone(), true)?;
        finish(&mut app);
        assert!(app.documents.error.is_empty(), "{}", app.documents.error);
        let saved = Document::open(&snapshot, Default::default())?;
        assert!(saved.manifest().study.is_none());
        assert!(saved.manifest().assets.contains_key("case/p"));
        let mut recovered = Workspace::default();
        recovered.open_document(snapshot, true)?;
        assert_eq!(recovered.materials.environment.temperature_k, 307.0);
        assert_eq!(
            std::fs::read_to_string(std::path::Path::new(&recovered.case).join("p"))?,
            "field"
        );
        Ok(())
    }
    /// Open Recent asked for during a snapshot changes the study together
    /// with the case, when it runs; the old study's document is not reused.
    #[cfg(feature = "gui-tests")]
    #[test]
    fn a_queued_open_recent_changes_the_study_with_the_case() -> anyhow::Result<()> {
        let ctx = crate::text::test_context();
        ctx.enable_accesskit();
        let root = crate::test_dirs::tempdir()?;
        let mut app = writing_recovery_snapshot(&ctx, root.path())?;
        let place = crate::test_dirs::tempdir()?;
        let (old, old_root) = fluidcraft::study::Study::create(place.path(), "Old")?;
        app.documents.study = Some((old, old_root.clone()));
        app.documents.path = Some(old_root.join("Old.flc"));
        let (new, new_root) = fluidcraft::study::Study::create(place.path(), "New")?;
        let case = new.case_folder(&new_root).to_string_lossy().into_owned();
        app.recent = vec![case.clone()];
        app.choose_home(HomeAction::Recent(0), &ctx);
        assert_eq!(app.documents.study.as_ref().unwrap().0.name, "Old");
        settle(&mut app, &ctx);
        assert_eq!(app.documents.study.as_ref().unwrap().0.name, "Old");
        discard(&mut app, &ctx);
        assert_eq!(app.case, case);
        assert_eq!(app.documents.study.as_ref().unwrap().0.name, "New");
        assert_eq!(app.documents.study.as_ref().unwrap().1, new_root);
        assert!(app.documents.path.is_none(), "a fresh document for New");
        // A queued switch carries its study too.
        let root = crate::test_dirs::tempdir()?;
        let mut app = writing_recovery_snapshot(&ctx, root.path())?;
        let (third, third_root) = fluidcraft::study::Study::create(place.path(), "Third")?;
        let case = third
            .case_folder(&third_root)
            .to_string_lossy()
            .into_owned();
        app.set_case(case.clone(), Some((third, third_root)));
        assert!(
            app.documents.study.is_none(),
            "changed before the switch ran"
        );
        settle(&mut app, &ctx);
        assert_eq!(app.case, case);
        assert_eq!(app.documents.study.as_ref().unwrap().0.name, "Third");
        Ok(())
    }

    /// The document recorded in a Study folder's marker, as stored there.
    fn marker_document(root: &std::path::Path) -> anyhow::Result<Option<String>> {
        let marker: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(
            root.join(fluidcraft::study::MARKER),
        )?)?;
        Ok(marker["document"].as_str().map(str::to_owned))
    }
    /// The `.flc` files in `folder`.
    fn documents_in(folder: &std::path::Path) -> anyhow::Result<Vec<String>> {
        let mut names: Vec<_> = std::fs::read_dir(folder)?
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".flc"))
            .collect();
        names.sort();
        Ok(names)
    }
    /// A new study's first save records its document in the Study folder's
    /// marker, relative to the folder, so moving the whole folder keeps
    /// working; a document beside the folder is recorded as `../`.
    #[test]
    fn a_new_study_records_its_document_on_first_save() -> anyhow::Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let mut app = Workspace::default();
        new_study(&mut app, place.path(), "Inside");
        let root = place.path().join("Inside");
        app.save_document(root.join("Inside.flc"))?;
        finish(&mut app);
        assert!(app.documents.error.is_empty(), "{}", app.documents.error);
        assert_eq!(marker_document(&root)?.as_deref(), Some("Inside.flc"));
        let other = crate::test_dirs::tempdir()?;
        let moved = other.path().join("Moved");
        std::fs::rename(&root, &moved)?;
        Workspace::default().open_document(moved.join("Inside.flc"), false)?;
        // Beside the Study folder.
        let mut beside = Workspace::default();
        new_study(&mut beside, place.path(), "Beside");
        beside.save_document(place.path().join("Beside.flc"))?;
        finish(&mut beside);
        assert!(
            beside.documents.error.is_empty(),
            "{}",
            beside.documents.error
        );
        assert_eq!(
            marker_document(&place.path().join("Beside"))?.as_deref(),
            Some("../Beside.flc")
        );
        Ok(())
    }
    /// Save of a new study writes `<Study folder>/<name>.flc` without asking
    /// where, and records it.
    #[test]
    fn a_new_study_saves_to_its_default_document() -> anyhow::Result<()> {
        let ctx = egui::Context::default();
        let place = crate::test_dirs::tempdir()?;
        let mut app = Workspace::default();
        new_study(&mut app, place.path(), "Plain");
        let root = place.path().join("Plain");
        app.file_save(&ctx);
        assert!(app.documents.picker.is_none(), "the save dialog was used");
        finish(&mut app);
        assert!(app.documents.error.is_empty(), "{}", app.documents.error);
        assert_eq!(documents_in(&root)?, ["Plain.flc"]);
        assert_eq!(app.documents.path, Some(root.join("Plain.flc")));
        assert_eq!(marker_document(&root)?.as_deref(), Some("Plain.flc"));
        Ok(())
    }
    /// #214: the Design's, Geometry's and Scenario's renamed names are saved
    /// with the document and come back when it is opened; a rename counts as
    /// unsaved work, and no folder ever moves (ADR 0006, #34).
    #[test]
    fn renamed_study_parts_are_saved_and_reopened() -> anyhow::Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let mut app = Workspace::default();
        new_study(&mut app, place.path(), "Renames");
        app.rename_design("Pipe study");
        app.rename_geometry("Pipe v2");
        app.rename_scenario("Steady");
        // A rename counts as unsaved work.
        app.sync_document(false)?;
        assert!(app.documents.document.as_ref().unwrap().dirty());
        let document = place.path().join("Renames/Renames.flc");
        app.save_document(document.clone())?;
        finish(&mut app);
        anyhow::ensure!(app.documents.error.is_empty(), "{}", app.documents.error);
        assert!(!app.documents.document.as_ref().unwrap().dirty());
        let saved = Document::open(&document, Default::default())?;
        let study = saved
            .manifest()
            .study
            .as_ref()
            .expect("the saved Study record");
        assert_eq!(study.designs[0].name, "Pipe study");
        assert_eq!(study.designs[0].geometry_name.as_deref(), Some("Pipe v2"));
        assert_eq!(study.designs[0].scenarios[0].name, "Steady");
        // The folders never move: the record keeps the original folder names.
        assert_eq!(study.designs[0].folder, "Design 1");
        assert_eq!(study.designs[0].scenarios[0].folder, "Scenario 1");
        // Opening the document brings the names back on the rows.
        let mut reopened = Workspace::default();
        reopened.open_document(document, false)?;
        assert_eq!(
            reopened.branch_name(crate::study_tree::Branch::Design),
            "Pipe study"
        );
        assert_eq!(
            reopened.branch_name(crate::study_tree::Branch::Geometry),
            "Pipe v2"
        );
        assert_eq!(
            reopened.branch_name(crate::study_tree::Branch::Scenario),
            "Steady"
        );
        Ok(())
    }
    /// #214: a rename counts as unsaved work even in a copy opened without a
    /// path (a recovery, template or example copy), whose close confirmation
    /// is gated on the document's dirty flag; the located Study record keeps
    /// the folder of its last save.
    #[test]
    fn a_rename_counts_as_unsaved_in_a_copy_opened_without_a_path() -> anyhow::Result<()> {
        let place = crate::test_dirs::tempdir()?;
        // As a recovery, template or example copy opens: no path, but the
        // document's record holds the located Study, and the document is
        // clean. A rename must count as unsaved work without losing the
        // folder the record holds.
        let (study, root) = fluidcraft::study::Study::create(place.path(), "T")?;
        let document = place.path().join("T/T.flc");
        let mut doc = Document::new("T", Default::default())?;
        doc.set_study(Some(study.located(&document, &root)?));
        doc.save(&document)?;
        assert!(!doc.dirty());
        let mut app = Workspace::default();
        app.documents.document = Some(doc);
        app.documents.study = Some((study, root));
        app.documents.path = None;
        let folder = app
            .documents
            .document
            .as_ref()
            .unwrap()
            .manifest()
            .study
            .as_ref()
            .unwrap()
            .folder
            .clone();
        app.rename_design("Renamed in recovery");
        app.sync_document(false)?;
        let doc = app.documents.document.as_ref().unwrap();
        assert!(doc.dirty());
        let study = doc.manifest().study.as_ref().unwrap();
        assert_eq!(study.designs[0].name, "Renamed in recovery");
        // The record keeps the folder of its last save.
        assert_eq!(study.folder, folder);
        Ok(())
    }
    /// Open Recent, then wait for a document it opens.
    fn recent(app: &mut Workspace, case: &str) {
        app.open_recent(case.to_owned());
        while app.documents.persisting() {
            app.poll_open();
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    /// A saved study `name` in `place` with `temperature` and a source
    /// model; returns its case and document.
    fn saved_study(
        place: &std::path::Path,
        name: &str,
        temperature: f64,
    ) -> anyhow::Result<(String, PathBuf)> {
        let mut app = Workspace::default();
        new_study(&mut app, place, name);
        let model = place.join(format!("{name}.step"));
        std::fs::write(&model, format!("{name} model"))?;
        app.geometry = model.to_string_lossy().into_owned();
        app.materials.environment.temperature_k = temperature;
        let document = place.join(name).join(format!("{name}.flc"));
        app.save_document(document.clone())?;
        finish(&mut app);
        anyhow::ensure!(app.documents.error.is_empty(), "{}", app.documents.error);
        Ok((app.case.clone(), document))
    }
    /// Open Recent on another study opens that study's own document through
    /// Open: a Save then never writes the previous study's state over it,
    /// and the previous study's document is not touched.
    #[test]
    fn open_recent_then_save_never_writes_another_studys_document() -> anyhow::Result<()> {
        let ctx = egui::Context::default();
        let place = crate::test_dirs::tempdir()?;
        let (_, a) = saved_study(place.path(), "A", 301.0)?;
        let (b_case, b) = saved_study(place.path(), "B", 302.0)?;
        let a_bytes = std::fs::read(&a)?;
        let mut app = Workspace::default();
        app.open_document(a.clone(), false)?;
        recent(&mut app, &b_case);
        assert!(app.documents.error.is_empty(), "{}", app.documents.error);
        assert_eq!(app.documents.path, Some(b.clone()), "B's document is open");
        assert_eq!(app.materials.environment.temperature_k, 302.0);
        app.file_save(&ctx);
        assert!(app.documents.picker.is_none(), "the save dialog was used");
        finish(&mut app);
        assert!(app.documents.error.is_empty(), "{}", app.documents.error);
        assert_eq!(std::fs::read(&a)?, a_bytes, "A's document changed");
        let saved = Document::open(&b, Default::default())?;
        assert_eq!(saved.manifest().setup["temperature"], 302.0);
        let mut model = Vec::new();
        saved.read_asset("source/geometry.step", &mut model)?;
        assert_eq!(model, b"B model");
        // Without a Save, B's document is byte for byte as it was.
        let b_bytes = std::fs::read(&b)?;
        let mut app = Workspace::default();
        app.open_document(a.clone(), false)?;
        recent(&mut app, &b_case);
        drop(app);
        assert_eq!(std::fs::read(&b)?, b_bytes);
        assert_eq!(std::fs::read(&a)?, a_bytes);
        // Unsaved changes are asked about first, as for Open: nothing
        // changes until the answer.
        let mut app = Workspace::default();
        app.open_document(a.clone(), false)?;
        let case = app.case.clone();
        app.materials.environment.temperature_k = 299.0;
        app.sync_document(false)?;
        recent(&mut app, &b_case);
        assert!(app.documents.action_pending(), "no unsaved-changes prompt");
        assert_eq!(app.case, case);
        assert_eq!(app.documents.path, Some(a.clone()));
        assert_eq!(std::fs::read(&a)?, a_bytes);
        assert_eq!(std::fs::read(&b)?, b_bytes);
        Ok(())
    }
    /// Open Recent on a study without a saved document starts a fresh
    /// document for it: no setup, model, case or history crosses over from
    /// the previous study, and Save records `<Study folder>/<name>.flc`.
    #[test]
    fn open_recent_carries_no_setup_or_history_between_studies() -> anyhow::Result<()> {
        let ctx = egui::Context::default();
        let place = crate::test_dirs::tempdir()?;
        let (_, a) = saved_study(place.path(), "A", 301.0)?;
        let a_bytes = std::fs::read(&a)?;
        let (fresh, fresh_root) = fluidcraft::study::Study::create(place.path(), "Fresh")?;
        let fresh_case = fresh.case_folder(&fresh_root);
        // A saved study whose document is gone opens fresh too.
        let (_, gone) = saved_study(place.path(), "Gone", 303.0)?;
        std::fs::remove_file(&gone)?;
        let gone_case = place.path().join("Gone/Design 1/Scenario 1");
        for (case, root, name) in [
            (&fresh_case, fresh_root.clone(), "Fresh"),
            (&gone_case, place.path().join("Gone"), "Gone"),
        ] {
            let mut app = Workspace::default();
            app.open_document(a.clone(), false)?;
            recent(&mut app, &case.to_string_lossy());
            assert!(app.documents.error.is_empty(), "{}", app.documents.error);
            assert_eq!(app.case, case.to_string_lossy());
            assert_eq!(app.documents.study.as_ref().unwrap().0.name, name);
            assert!(app.documents.path.is_none());
            assert!(app.geometry.is_empty(), "the model crossed over");
            assert_ne!(
                app.materials.environment.temperature_k, 301.0,
                "the setup crossed over"
            );
            assert!(
                app.simulations.case_paths.is_empty(),
                "history crossed over"
            );
            app.file_save(&ctx);
            assert!(app.documents.picker.is_none(), "the save dialog was used");
            finish(&mut app);
            assert!(app.documents.error.is_empty(), "{}", app.documents.error);
            let document = root.join(format!("{name}.flc"));
            assert_eq!(app.documents.path, Some(document.clone()));
            assert_eq!(
                marker_document(&root)?.as_deref(),
                Some(format!("{name}.flc").as_str())
            );
            let saved = Document::open(&document, Default::default())?;
            assert_ne!(saved.manifest().setup["temperature"], 301.0);
            let foreign: Vec<_> = saved
                .manifest()
                .assets
                .keys()
                .filter(|n| {
                    n.starts_with("source/")
                        || n.starts_with("attachments/")
                        || n.starts_with("scenarios/")
                        || n.starts_with("case/")
                })
                .cloned()
                .collect();
            assert!(foreign.is_empty(), "{foreign:?}");
            assert_eq!(std::fs::read(&a)?, a_bytes, "A's document changed");
        }
        Ok(())
    }
    /// A marker naming its document in any form Fluidcraft does not write
    /// is damaged: Save and Open are refused with a plain message.
    #[test]
    fn a_damaged_marker_refuses_save_and_open() -> anyhow::Result<()> {
        let ctx = egui::Context::default();
        let place = crate::test_dirs::tempdir()?;
        let (_, own) = saved_study(place.path(), "Mark", 300.0)?;
        let root = place.path().join("Mark");
        let bytes = std::fs::read(&own)?;
        let elsewhere = place.path().join("elsewhere.flc");
        for bad in [
            "../../../x".to_owned(),
            elsewhere.to_string_lossy().into_owned(),
            "Mark.txt".to_owned(),
        ] {
            let mut app = Workspace::default();
            app.open_document(own.clone(), false)?;
            let marker = serde_json::json!({"format": 1, "name": "Mark", "document": bad});
            std::fs::write(root.join(fluidcraft::study::MARKER), marker.to_string())?;
            app.materials.environment.temperature_k = 310.0;
            app.file_save(&ctx);
            finish(&mut app);
            assert!(
                app.documents.error.contains("damaged"),
                "{bad:?}: {}",
                app.documents.error
            );
            assert_eq!(std::fs::read(&own)?, bytes, "{bad:?}");
            let error = Workspace::default()
                .open_document(own.clone(), false)
                .unwrap_err()
                .to_string();
            assert!(error.contains("damaged"), "{bad:?}: {error}");
            assert!(!elsewhere.exists());
            let marker = serde_json::json!({"format": 1, "name": "Mark", "document": "Mark.flc"});
            std::fs::write(root.join(fluidcraft::study::MARKER), marker.to_string())?;
        }
        Ok(())
    }
    /// A document renamed inside its Study folder still opens while the
    /// recorded one is gone, and its next Save records it; a copy is still
    /// refused while the recorded document exists.
    #[test]
    fn a_renamed_document_opens_and_is_recorded_on_save() -> anyhow::Result<()> {
        let ctx = egui::Context::default();
        let place = crate::test_dirs::tempdir()?;
        let (_, own) = saved_study(place.path(), "Name", 300.0)?;
        let root = place.path().join("Name");
        let renamed = root.join("Renamed.flc");
        std::fs::rename(&own, &renamed)?;
        let mut app = Workspace::default();
        app.open_document(renamed.clone(), false)?;
        assert_eq!(app.materials.environment.temperature_k, 300.0);
        app.materials.environment.temperature_k = 304.0;
        app.file_save(&ctx);
        finish(&mut app);
        assert!(app.documents.error.is_empty(), "{}", app.documents.error);
        assert_eq!(marker_document(&root)?.as_deref(), Some("Renamed.flc"));
        assert_eq!(documents_in(&root)?, ["Renamed.flc"]);
        let copy = root.join("Copy.flc");
        std::fs::copy(&renamed, &copy)?;
        let error = Workspace::default()
            .open_document(copy, false)
            .unwrap_err()
            .to_string();
        assert!(error.contains("Renamed.flc"), "{error}");
        Workspace::default().open_document(renamed, false)?;
        Ok(())
    }
    /// A study never saved records its default document from the start,
    /// so another document cannot claim it.
    #[test]
    fn a_foreign_document_cannot_claim_an_unsaved_study() -> anyhow::Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let mut app = Workspace::default();
        new_study(&mut app, place.path(), "Open");
        let root = place.path().join("Open");
        let foreign = root.join("Foreign.flc");
        let mut doc = Document::new("foreign", Default::default())?;
        doc.set_study(Some(fluidcraft::study::Study {
            folder: ".".into(),
            ..fluidcraft::study::Study::new("Open")
        }));
        doc.save(&foreign)?;
        let error = Workspace::default()
            .open_document(foreign, false)
            .unwrap_err()
            .to_string();
        assert!(error.contains("Open.flc"), "{error}");
        Ok(())
    }
    /// A Study folder without its Case folder says the Case folder is
    /// missing, naming it.
    #[test]
    fn a_study_folder_without_its_case_folder_says_so() -> anyhow::Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let (_, own) = saved_study(place.path(), "Hollow", 300.0)?;
        let root = place.path().join("Hollow");
        std::fs::remove_dir_all(root.join("Design 1"))?;
        let error = Workspace::default()
            .open_document(own, false)
            .unwrap_err()
            .to_string();
        assert!(error.contains("Case folder"), "{error}");
        assert!(error.contains("Design 1/Scenario 1"), "{error}");
        assert!(
            !error.contains("Study folder of this document was not found"),
            "{error}"
        );
        Ok(())
    }
    /// A first save whose Study folder was made but whose document could
    /// not be written saves, when retried, where the user chose.
    #[test]
    fn a_failed_first_save_retries_to_the_chosen_document() -> anyhow::Result<()> {
        let ctx = egui::Context::default();
        let root = crate::test_dirs::tempdir()?;
        let example = root.path().join("example.flc");
        let mut doc = Document::new("example", Default::default())?;
        doc.add_reader("case/system/controlDict", AssetKind::Setup, &b"dict"[..])?;
        doc.save(&example)?;
        let mut app = Workspace {
            opening_example: Some(example.clone()),
            ..Default::default()
        };
        app.open_document(example, false)?;
        let saves = crate::test_dirs::tempdir()?;
        let chosen = saves.path().join("Copy.flc");
        // Something in the way: the document cannot be written there.
        std::fs::create_dir(&chosen)?;
        std::fs::write(chosen.join("keep"), "keep")?;
        app.save_document(chosen.clone())?;
        finish(&mut app);
        assert!(!app.documents.error.is_empty(), "the save did not fail");
        assert!(app.documents.study.is_some(), "the Study folder was made");
        std::fs::remove_dir_all(&chosen)?;
        app.file_save(&ctx);
        assert!(app.documents.picker.is_none(), "the save dialog was used");
        finish(&mut app);
        assert!(app.documents.error.is_empty(), "{}", app.documents.error);
        assert!(chosen.is_file(), "not saved where chosen");
        assert_eq!(app.documents.path, Some(chosen));
        assert_eq!(
            documents_in(&saves.path().join("Copy"))?,
            Vec::<String>::new()
        );
        Ok(())
    }
    /// Saving a study to any document but the one in its marker is refused
    /// with a plain message naming it, even without a document path.
    #[test]
    fn saving_a_study_to_another_document_than_its_recorded_one_is_refused() -> anyhow::Result<()> {
        let ctx = egui::Context::default();
        let place = crate::test_dirs::tempdir()?;
        let mut first = Workspace::default();
        new_study(&mut first, place.path(), "Only");
        let root = place.path().join("Only");
        first.save_document(root.join("Only.flc"))?;
        finish(&mut first);
        // Without a document path: a recovered study.
        first.materials.environment.temperature_k = 306.0;
        first.sync_document(false)?;
        let snapshots = crate::test_dirs::tempdir()?;
        let snapshot = snapshots.path().join("recovery.flc");
        first.start_persistence(snapshot.clone(), true)?;
        finish(&mut first);
        let mut app = Workspace::default();
        app.open_document(snapshot, true)?;
        assert!(app.documents.path.is_none());
        for elsewhere in [place.path().join("Second.flc"), root.join("Second.flc")] {
            let error = app
                .save_document(elsewhere.clone())
                .unwrap_err()
                .to_string();
            assert!(error.starts_with(SAVE_AS_STUDY), "{error}");
            assert!(error.contains("Only.flc"), "{error}");
            assert!(!elsewhere.exists());
            assert!(!app.documents.persisting());
        }
        // Save As of a saved study does not open the save dialog either.
        first.file_save_as(&ctx);
        assert!(first.documents.picker.is_none(), "the save dialog was used");
        assert!(
            first.documents.error.starts_with(SAVE_AS_STUDY),
            "{}",
            first.documents.error
        );
        Ok(())
    }
    /// A document whose Study folder's marker names another document is
    /// not opened; the message names both, and the study's own one opens.
    #[test]
    fn a_document_whose_marker_names_another_is_refused_on_open() -> anyhow::Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let mut app = Workspace::default();
        new_study(&mut app, place.path(), "Own");
        let root = place.path().join("Own");
        let own = root.join("Own.flc");
        app.save_document(own.clone())?;
        finish(&mut app);
        for copy in [root.join("Copy.flc"), place.path().join("Own.flc")] {
            std::fs::copy(&own, &copy)?;
            if copy.parent() == Some(place.path()) {
                // Beside the folder, its record must still reach the study.
                let mut doc = Document::open(&copy, Default::default())?;
                let study = doc.manifest().study.clone().unwrap();
                doc.set_study(Some(fluidcraft::study::Study {
                    folder: "Own".into(),
                    ..study
                }));
                doc.save(&copy)?;
            }
            let mut other = Workspace {
                case: "current".into(),
                ..Default::default()
            };
            let error = other
                .open_document(copy.clone(), false)
                .unwrap_err()
                .to_string();
            assert!(error.contains("Own.flc"), "{error}");
            assert!(error.contains(&copy.display().to_string()), "{error}");
            assert_eq!(other.case, "current");
        }
        Workspace::default().open_document(own, false)?;
        Ok(())
    }
    /// A recovered study restores to its recorded document: Save writes it
    /// without asking where.
    #[test]
    fn a_recovered_study_saves_to_its_recorded_document() -> anyhow::Result<()> {
        let ctx = egui::Context::default();
        let place = crate::test_dirs::tempdir()?;
        let mut app = Workspace::default();
        new_study(&mut app, place.path(), "Lost");
        let root = place.path().join("Lost");
        let own = root.join("Kept name.flc");
        app.save_document(own.clone())?;
        finish(&mut app);
        app.materials.environment.temperature_k = 333.0;
        app.sync_document(false)?;
        let snapshots = crate::test_dirs::tempdir()?;
        let snapshot = snapshots.path().join("recovery.flc");
        app.start_persistence(snapshot.clone(), true)?;
        finish(&mut app);
        let mut recovered = Workspace::default();
        recovered.open_document(snapshot, true)?;
        recovered.file_save(&ctx);
        assert!(
            recovered.documents.picker.is_none(),
            "the save dialog was used"
        );
        finish(&mut recovered);
        assert!(
            recovered.documents.error.is_empty(),
            "{}",
            recovered.documents.error
        );
        assert_eq!(recovered.documents.path, Some(own.clone()));
        assert_eq!(documents_in(&root)?, ["Kept name.flc"]);
        let mut reopened = Workspace::default();
        reopened.open_document(own, false)?;
        assert_eq!(reopened.materials.environment.temperature_k, 333.0);
        Ok(())
    }

    /// The names of `document`'s assets that copy a case.
    fn case_copies(document: &std::path::Path) -> anyhow::Result<Vec<String>> {
        Ok(Document::open(document, Default::default())?
            .manifest()
            .assets
            .keys()
            .filter(|n| n.starts_with("case/") || n.starts_with("scenarios/"))
            .cloned()
            .collect())
    }
    /// A study's working case is always its Case folder: after a run, Save
    /// copies no case into the document, and reopening works on the Case
    /// folder (an edit on disk is seen). The run keeps its evidence.
    #[test]
    fn a_run_leaves_the_case_in_its_case_folder() -> anyhow::Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let mut app = Workspace::default();
        new_study(&mut app, place.path(), "Run");
        let root = place.path().join("Run");
        let case = root.join("Design 1/Scenario 1");
        std::fs::create_dir_all(case.join("system"))?;
        std::fs::write(case.join("system/controlDict"), "first")?;
        // Dispatch captures the case as run evidence, then the run ends.
        app.sync_document(true)?;
        app.history_start()?;
        app.history_finish(fluidcraft::history::Status::Completed)?;
        finish(&mut app);
        let document = root.join("Run.flc");
        app.save_document(document.clone())?;
        finish(&mut app);
        assert!(app.documents.error.is_empty(), "{}", app.documents.error);
        assert_eq!(case_copies(&document)?, Vec::<String>::new());
        let case = std::fs::canonicalize(&case)?;
        for round in 0..2 {
            let mut reopened = Workspace::default();
            reopened.open_document(document.clone(), false)?;
            assert_eq!(reopened.case, case.to_string_lossy(), "round {round}");
            std::fs::write(case.join("system/controlDict"), format!("edit {round}"))?;
            assert_eq!(
                std::fs::read_to_string(
                    std::path::Path::new(&reopened.case).join("system/controlDict")
                )?,
                format!("edit {round}")
            );
            // The run is still listed, with its evidence.
            let saved = reopened.documents.document.as_ref().unwrap();
            let history = fluidcraft::history::History::load_from(saved)?;
            assert_eq!(history.simulations().len(), 1);
            let run = history.simulations().values().next().unwrap();
            let mut evidence = Vec::new();
            saved.read_retained_asset(&run.assets()["case/system/controlDict"], &mut evidence)?;
            assert_eq!(evidence, b"first");
            reopened.materials.environment.temperature_k = 300.0 + f64::from(round);
            reopened.save_document(document.clone())?;
            finish(&mut reopened);
            assert!(
                reopened.documents.error.is_empty(),
                "{}",
                reopened.documents.error
            );
            assert_eq!(case_copies(&document)?, Vec::<String>::new());
        }
        Ok(())
    }
    /// A Case folder record that maps more than one scenario to the Case
    /// folder (here: a run's scenario and a variation) is damaged: it is
    /// ignored, and the variation's stored case is never dropped for it.
    #[test]
    fn a_damaged_case_folder_record_never_drops_a_stored_case() -> anyhow::Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let mut app = Workspace::default();
        new_study(&mut app, place.path(), "Run");
        let root = place.path().join("Run");
        let case = root.join("Design 1/Scenario 1");
        std::fs::create_dir_all(case.join("system"))?;
        std::fs::write(case.join("system/controlDict"), "run")?;
        app.sync_document(true)?;
        app.history_start()?;
        app.history_finish(fluidcraft::history::Status::Completed)?;
        finish(&mut app);
        let history =
            fluidcraft::history::History::load_from(app.documents.document.as_ref().unwrap())?;
        let simulation = *history.simulations().keys().next().unwrap();
        let base = *history.scenarios().keys().next().unwrap();
        app.create_variation(simulation, "Variation")?;
        finish(&mut app);
        let history =
            fluidcraft::history::History::load_from(app.documents.document.as_ref().unwrap())?;
        let variation = *history.scenarios().keys().last().unwrap();
        assert_ne!(variation, base);
        let document = root.join("Run.flc");
        app.save_document(document.clone())?;
        finish(&mut app);
        assert!(app.documents.error.is_empty(), "{}", app.documents.error);
        let stored = format!("scenarios/{variation}/system/controlDict");
        assert!(case_copies(&document)?.contains(&stored));
        // The record is edited to map both scenarios to the Case folder.
        let mut edited = Document::open(&document, Default::default())?;
        let record = serde_json::json!({
            base.to_string(): "Design 1/Scenario 1",
            variation.to_string(): "Design 1/Scenario 1",
        });
        edited.add_reader(
            "analysis/case-folders.json",
            AssetKind::Analysis,
            &serde_json::to_vec(&record)?[..],
        )?;
        edited.save(&document)?;
        drop(edited);
        let mut reopened = Workspace::default();
        reopened.open_document(document.clone(), false)?;
        reopened.materials.environment.temperature_k += 1.0;
        reopened.save_document(document.clone())?;
        finish(&mut reopened);
        assert!(
            reopened.documents.error.is_empty(),
            "{}",
            reopened.documents.error
        );
        assert!(
            case_copies(&document)?.contains(&stored),
            "{:?}",
            case_copies(&document)?
        );
        // The variation still opens, on its own stored case.
        let mut again = Workspace::default();
        again.open_document(document.clone(), false)?;
        again.activate_scenario(variation)?;
        finish(&mut again);
        assert!(
            again.documents.error.is_empty(),
            "{}",
            again.documents.error
        );
        assert_eq!(
            std::fs::read_to_string(std::path::Path::new(&again.case).join("system/controlDict"))?,
            "run"
        );
        assert_ne!(
            std::fs::canonicalize(&again.case)?,
            std::fs::canonicalize(&case)?
        );
        Ok(())
    }
    /// A one-entry Case folder record that maps a variation, which still
    /// has its stored `scenarios/<id>/` case, to the Case folder is damaged
    /// (a genuine record never has both): it is ignored, and Save keeps
    /// the variation's stored case.
    #[test]
    fn a_case_folder_record_for_a_scenario_with_a_stored_case_is_ignored() -> anyhow::Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let mut app = Workspace::default();
        new_study(&mut app, place.path(), "Run");
        let root = place.path().join("Run");
        let case = root.join("Design 1/Scenario 1");
        std::fs::create_dir_all(case.join("system"))?;
        std::fs::write(case.join("system/controlDict"), "run")?;
        app.sync_document(true)?;
        app.history_start()?;
        app.history_finish(fluidcraft::history::Status::Completed)?;
        finish(&mut app);
        let history =
            fluidcraft::history::History::load_from(app.documents.document.as_ref().unwrap())?;
        let simulation = *history.simulations().keys().next().unwrap();
        app.create_variation(simulation, "Variation")?;
        finish(&mut app);
        let history =
            fluidcraft::history::History::load_from(app.documents.document.as_ref().unwrap())?;
        let variation = *history.scenarios().keys().last().unwrap();
        let document = root.join("Run.flc");
        app.save_document(document.clone())?;
        finish(&mut app);
        assert!(app.documents.error.is_empty(), "{}", app.documents.error);
        let stored = format!("scenarios/{variation}/system/controlDict");
        assert!(case_copies(&document)?.contains(&stored));
        // The record is edited to map only the variation, which is active.
        let mut edited = Document::open(&document, Default::default())?;
        let record = serde_json::json!({ variation.to_string(): "Design 1/Scenario 1" });
        edited.add_reader(
            "analysis/case-folders.json",
            AssetKind::Analysis,
            &serde_json::to_vec(&record)?[..],
        )?;
        edited.add_reader(
            "analysis/active-scenario.json",
            AssetKind::Analysis,
            &serde_json::to_vec(&Some(variation))?[..],
        )?;
        edited.save(&document)?;
        drop(edited);
        let mut reopened = Workspace::default();
        reopened.open_document(document.clone(), false)?;
        reopened.save_document(document.clone())?;
        finish(&mut reopened);
        assert!(
            reopened.documents.error.is_empty(),
            "{}",
            reopened.documents.error
        );
        assert!(
            case_copies(&document)?.contains(&stored),
            "{:?}",
            case_copies(&document)?
        );
        let mut again = Workspace::default();
        again.open_document(document.clone(), false)?;
        again.activate_scenario(variation)?;
        finish(&mut again);
        assert!(
            again.documents.error.is_empty(),
            "{}",
            again.documents.error
        );
        assert_eq!(
            std::fs::read_to_string(std::path::Path::new(&again.case).join("system/controlDict"))?,
            "run"
        );
        assert_ne!(
            std::fs::canonicalize(&again.case)?,
            std::fs::canonicalize(&case)?
        );
        Ok(())
    }
    /// Save during a run of a study keeps no `case/` copy: the run's
    /// evidence is captured by its history record when it ends.
    #[test]
    fn a_save_during_a_run_of_a_study_keeps_no_case_copy() -> anyhow::Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let mut app = Workspace::default();
        new_study(&mut app, place.path(), "Running");
        let root = place.path().join("Running");
        let case = root.join("Design 1/Scenario 1");
        std::fs::create_dir_all(case.join("system"))?;
        std::fs::write(case.join("system/controlDict"), "dispatched")?;
        // Dispatch captures the case, then the run is going.
        app.sync_document(true)?;
        assert!(app
            .documents
            .document
            .as_ref()
            .unwrap()
            .manifest()
            .assets
            .contains_key("case/system/controlDict"));
        app.job = Some(Job::start(Command::Check)?);
        let document = root.join("Running.flc");
        app.save_document(document.clone())?;
        finish(&mut app);
        app.job.as_mut().unwrap().shutdown_and_join().ok();
        assert!(app.documents.error.is_empty(), "{}", app.documents.error);
        assert_eq!(case_copies(&document)?, Vec::<String>::new());
        assert_eq!(
            std::fs::read_to_string(case.join("system/controlDict"))?,
            "dispatched"
        );
        Ok(())
    }
    /// An example copy (`example.flc` in `place`), opened unsaved.
    fn example_copy(place: &std::path::Path) -> anyhow::Result<Workspace> {
        let example = place.join("example.flc");
        if !example.exists() {
            let mut doc = Document::new("example", Default::default())?;
            doc.add_reader("case/system/controlDict", AssetKind::Setup, &b"dict"[..])?;
            doc.save(&example)?;
        }
        let mut app = Workspace {
            opening_example: Some(example.clone()),
            ..Default::default()
        };
        app.open_document(example, false)?;
        Ok(app)
    }
    /// The first save of a copy is refused inside another study's folders.
    #[test]
    fn a_copy_is_not_first_saved_inside_another_study() -> anyhow::Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let (case, _) = saved_study(place.path(), "Host", 300.0)?;
        let root = place.path().join("Host");
        for folder in [std::path::PathBuf::from(&case), root.clone()] {
            let mut app = example_copy(place.path())?;
            let before: Vec<_> = std::fs::read_dir(&folder)?.collect();
            app.save_document(folder.join("Copy.flc"))?;
            finish(&mut app);
            assert!(
                app.documents.error.contains("inside the study"),
                "{}",
                app.documents.error
            );
            assert!(app.documents.study.is_none());
            assert_eq!(std::fs::read_dir(&folder)?.count(), before.len());
        }
        Ok(())
    }
    /// The first save of a copy never replaces another study's document.
    #[test]
    fn a_copy_is_not_first_saved_over_another_studys_document() -> anyhow::Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let mut other = Workspace::default();
        new_study(&mut other, place.path(), "Other");
        let document = place.path().join("Report.flc");
        other.save_document(document.clone())?;
        finish(&mut other);
        assert!(
            other.documents.error.is_empty(),
            "{}",
            other.documents.error
        );
        let bytes = std::fs::read(&document)?;
        let mut app = example_copy(place.path())?;
        app.save_document(document.clone())?;
        finish(&mut app);
        assert!(
            app.documents.error.contains("is the document of the study"),
            "{}",
            app.documents.error
        );
        assert_eq!(std::fs::read(&document)?, bytes);
        assert!(!place.path().join("Report").exists());
        Ok(())
    }
    /// A link anywhere inside the Case folder refuses open and recovery,
    /// naming the link.
    #[cfg(unix)]
    #[test]
    fn links_inside_the_case_folder_refuse_open_and_recovery() -> anyhow::Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let elsewhere = crate::test_dirs::tempdir()?;
        let (case, document) = saved_study(place.path(), "Linked", 300.0)?;
        let mut app = Workspace::default();
        app.open_document(document.clone(), false)?;
        app.materials.environment.temperature_k = 301.0;
        app.sync_document(false)?;
        let snapshots = crate::test_dirs::tempdir()?;
        let snapshot = snapshots.path().join("recovery.flc");
        app.start_persistence(snapshot.clone(), true)?;
        finish(&mut app);
        let link = std::path::Path::new(&case).join("constant/deep/outside");
        std::fs::create_dir_all(link.parent().unwrap())?;
        std::os::unix::fs::symlink(elsewhere.path(), &link)?;
        for (path, recovery) in [(document, false), (snapshot, true)] {
            let error = Workspace::default()
                .open_document(path, recovery)
                .unwrap_err()
                .to_string();
            assert!(error.contains("link"), "{error}");
            assert!(error.contains("constant/deep/outside"), "{error}");
        }
        Ok(())
    }
    /// A refused Save of an open study says what to do instead.
    #[test]
    fn a_refused_save_says_what_to_do() -> anyhow::Result<()> {
        let place = crate::test_dirs::tempdir()?;
        let mut first = Workspace::default();
        new_study(&mut first, place.path(), "Guide");
        let root = place.path().join("Guide");
        first.save_document(root.join("Guide.flc"))?;
        finish(&mut first);
        first.materials.environment.temperature_k = 306.0;
        first.sync_document(false)?;
        let snapshots = crate::test_dirs::tempdir()?;
        let snapshot = snapshots.path().join("recovery.flc");
        first.start_persistence(snapshot.clone(), true)?;
        finish(&mut first);
        let mut app = Workspace::default();
        app.open_document(snapshot, true)?;
        std::fs::create_dir(place.path().join("Away"))?;
        for elsewhere in [root.join("Second.flc"), place.path().join("Away/Guide.flc")] {
            let error = app.save_document(elsewhere).unwrap_err().to_string();
            assert!(error.contains("Use Save"), "{error}");
            assert!(error.contains("close this study and open"), "{error}");
        }
        Ok(())
    }
    /// Open Recent follows a document beside the Study folder only when
    /// that document's own record points back to the folder; otherwise the
    /// study opens as a fresh document and Save never writes the other one.
    #[test]
    fn open_recent_follows_a_beside_document_only_back_to_its_study() -> anyhow::Result<()> {
        let ctx = egui::Context::default();
        let place = crate::test_dirs::tempdir()?;
        let mut owner = Workspace::default();
        new_study(&mut owner, place.path(), "Owner");
        let shared = place.path().join("Shared.flc");
        owner.materials.environment.temperature_k = 307.0;
        owner.save_document(shared.clone())?;
        finish(&mut owner);
        assert!(
            owner.documents.error.is_empty(),
            "{}",
            owner.documents.error
        );
        let bytes = std::fs::read(&shared)?;
        let (stray, stray_root) = fluidcraft::study::Study::create(place.path(), "Stray")?;
        std::fs::write(
            stray_root.join(fluidcraft::study::MARKER),
            serde_json::json!({"format": 1, "name": "Stray", "document": "../Shared.flc", "saved": true})
                .to_string(),
        )?;
        let mut app = Workspace::default();
        recent(&mut app, &stray.case_folder(&stray_root).to_string_lossy());
        assert!(app.documents.error.is_empty(), "{}", app.documents.error);
        assert!(app.documents.path.is_none(), "Shared.flc was opened");
        assert_eq!(app.documents.study.as_ref().unwrap().0.name, "Stray");
        app.file_save(&ctx);
        finish(&mut app);
        assert!(app.documents.error.is_empty(), "{}", app.documents.error);
        assert_eq!(std::fs::read(&shared)?, bytes, "Shared.flc changed");
        assert_eq!(app.documents.path, Some(stray_root.join("Stray.flc")));
        // The owner's own Open Recent still opens it.
        let mut app = Workspace::default();
        recent(&mut app, &owner.case);
        assert_eq!(app.documents.path, Some(shared));
        assert_eq!(app.materials.environment.temperature_k, 307.0);
        Ok(())
    }
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "document_fixtures_tests.rs"]
mod fixtures_tests;
