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
}
struct PersistenceWorker {
    handle: Option<std::thread::JoinHandle<(Document, Result<(), String>)>>,
    path: PathBuf,
    snapshot: bool,
    // An automatic recovery snapshot: it writes in the background and locks
    // nothing but the document itself.
    background: bool,
}
impl PersistenceWorker {
    fn spawn(
        mut document: Document,
        path: PathBuf,
        snapshot: bool,
        work: impl FnOnce(&mut Document) -> anyhow::Result<()> + Send + 'static,
    ) -> Self {
        let handle = std::thread::spawn(move || {
            let result =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&mut document)))
                    .map_err(|_| "Document worker panicked; document retained".to_owned())
                    .and_then(|r| r.map_err(|e| format!("{e:#}")));
            (document, result)
        });
        Self {
            handle: Some(handle),
            path,
            snapshot,
            background: false,
        }
    }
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
    /// Switch to this case once the snapshot's document is back, so the
    /// captured case is archived.
    SetCase(String),
    /// Start the new case accepted in the New case dialog: its setup,
    /// route and status change together with the case.
    Accept(String),
}
impl AfterRecovery {
    /// Kept across a case switch: a Save writes the document, not a case.
    fn document_wide(&self) -> bool {
        matches!(self, Self::Save | Self::SaveAs) || self.switch().is_some()
    }
    /// The case a switch request (case switch or new case) changes to.
    fn switch(&self) -> Option<&str> {
        match self {
            Self::SetCase(case) | Self::Accept(case) => Some(case),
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

struct OpenedDocument {
    simulations: simulations::Simulations,
    case: String,
    document: Document,
    working: tempfile::TempDir,
    source_directory: tempfile::TempDir,
}
impl OpenedDocument {
    fn load(path: &std::path::Path) -> anyhow::Result<Self> {
        let document = Document::open(path, Default::default())?;
        for metadata in [&document.manifest().setup, &document.manifest().view] {
            anyhow::ensure!(
                metadata.is_null() || metadata.is_object(),
                "unsupported editor metadata shape"
            );
        }
        super::domain_editor::Editor::from_metadata(&document.manifest().setup)?;
        let working = document_case::materialize(&document)?;
        let mut case = working.path().to_string_lossy().into_owned();
        let simulations = Workspace::prepare_history(&document, &mut case)?;
        let source_directory = tempfile::tempdir()?;
        if let Some((name, extension)) = stored_source(&document.manifest().assets, "source/") {
            document.read_asset(
                &name,
                std::fs::File::create(source_directory.path().join(format!("source.{extension}")))?,
            )?;
        }
        Ok(Self {
            case,
            simulations,
            document,
            working,
            source_directory,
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
    worker: Option<PersistenceWorker>,
    capture_next: Option<CaptureNext>,
    pub(super) validating_dispatch: bool,
    history_completion: Option<std::sync::mpsc::Receiver<simulations::HistoryCompletion>>,
    opening: Option<OpenWorker>,
    pub(super) path: Option<PathBuf>,
    pub(super) working: Option<tempfile::TempDir>,
    source_directory: Option<tempfile::TempDir>,
    observed_inputs: Option<(String, String)>,
    setup_metadata: serde_json::Value,
    setup_baseline: serde_json::Value,
    domain_baseline: serde_json::Value,
    view_baseline: serde_json::Value,
    view_metadata: serde_json::Value,
    pending: Option<Action>,
    // Requests made during a recovery snapshot, in the order they were made.
    pub(super) after_recovery: std::collections::VecDeque<Queued>,
    prompt_focused: bool,
    pub(super) selection_prompt_focused: bool,
    pub(super) picker: Option<std::sync::mpsc::Receiver<(bool, Option<PathBuf>)>>,
    pub(super) last_recovery: Option<Instant>,
    recovery_keyboard_activity: Option<Instant>,
    recovery_keyboard_deferred: Option<Instant>,
    // Folder the last document picker started in.
    pub(super) picker_start: Option<String>,
    pub(super) recovery_path: Option<PathBuf>,
    recovery_candidates: Vec<PathBuf>,
    // Keyboard focus moves into the recovery list once when it opens.
    recovery_list_focused: bool,
    error: String,
    allow_close: bool,
    pub(super) capture_failed: bool,
}
impl Documents {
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
        merge_metadata(
            &self.documents.setup_metadata,
            &self.documents.setup_baseline,
            serde_json::json!({"scale":self.scale,"layers":self.layers,"fluid":self.fluid,"temperature":self.temperature,"ranks":self.ranks,
                "domain_enabled": self.domain.enabled,
                "face_names": self.face_names,
                "face_name_choices": self.face_name_choices,
                "face_fingerprints": self.face_fingerprints,
                "domain_setup": merge_metadata(
                    &self.documents.setup_metadata["domain_setup"],
                    &self.documents.domain_baseline,
                    self.domain.metadata_value())}),
        )
    }
    fn view_value(&self) -> serde_json::Value {
        merge_metadata(
            &self.documents.view_metadata,
            &self.documents.view_baseline,
            serde_json::json!({"yaw":self.yaw,"pitch":self.pitch,"zoom":self.zoom,"pan":[self.pan.x,self.pan.y],"visible":self.visible,
                "stage": legacy_stage(self.stage), "study_stage": self.stage, "stage_marks": self.marks.value(),
                "slices": self.fields.slices.value(),
                "geometry": self.geometry_tree.hidden.value()}),
        )
    }
    /// `new_case`: an empty setup for a new or closed document starts from the
    /// app-wide rank default; a stored setup without ranks keeps 1.
    pub(super) fn apply_setup_value(&mut self, setup: &serde_json::Value, new_case: bool) {
        self.documents.setup_baseline = serde_json::Value::Null;
        self.documents.setup_metadata = setup.clone();
        self.domain = super::domain_editor::Editor::from_metadata(setup)
            .expect("setup admitted before workspace replacement");
        self.scale = setup["scale"].as_f64().unwrap_or(1.0) as f32;
        self.layers = setup["layers"].as_bool().unwrap_or(false);
        self.fluid = setup["fluid"].as_str().unwrap_or("water").into();
        self.temperature = setup["temperature"].as_f64().unwrap_or(293.15);
        let default_ranks = if new_case {
            self.prefs.solver_cores() as u64
        } else {
            1
        };
        self.ranks = setup["ranks"].as_u64().unwrap_or(default_ranks).max(1) as usize;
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
        self.documents.domain_baseline = self.domain.metadata_value();
        self.documents.setup_baseline = self.setup_value();
        // The loaded setup is what the case files were written with.
        self.settle_case_files();
    }
    pub(super) fn sync_document(&mut self, capture: bool) -> anyhow::Result<()> {
        anyhow::ensure!(!self.documents.persisting(), "Document persistence is busy");
        if self.documents.document.is_none() {
            self.documents.document = Some(Document::new("Untitled", Default::default())?);
        }
        let setup = self.setup_value();
        let view = self.view_value();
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
        if capture {
            doc.update_assets(|doc| {
                if std::path::Path::new(&self.case).is_dir() {
                    document_case::capture(doc, std::path::Path::new(&self.case))?;
                }
                replace_source(doc, "source/", &self.geometry)?;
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
                    Ok(())
                })
            },
        ));
        self.documents.capture_next = Some(next);
        self.status = "Capturing document…".into();
        Ok(())
    }
    /// The operation a document capture will dispatch, if one is pending.
    #[cfg(all(test, feature = "gui-tests"))]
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
        let handle = std::thread::spawn(move || {
            std::panic::catch_unwind(|| OpenedDocument::load(&input))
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
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        let dialog = self
            .folder_dialog
            .clone()
            .add_filter("Fluidcraft document", &["flc"]);
        self.documents.picker_start = self.browse_start().map(str::to_owned);
        let dialog = match &self.documents.picker_start {
            Some(start) => dialog.set_directory(start),
            None => dialog,
        };
        self.documents.picker = Some(rx);
        // Tests never open a native picker; the dropped sender reads as cancel.
        #[cfg(test)]
        {
            let _ = (tx, dialog, ctx, save);
        }
        #[cfg(not(test))]
        std::thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .ok()
                .and_then(|rt| {
                    rt.block_on(async {
                        if save {
                            dialog.set_file_name("Untitled.flc").save_file().await
                        } else {
                            dialog.pick_file().await
                        }
                    })
                })
                .map(|f| f.path().to_owned());
            let _ = tx.send((save, result));
            ctx.request_repaint();
        });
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
        self.sync_document(false)?;
        let (history, selection) = self.history_snapshot()?;
        let capture = self.job.is_none();
        let case = self.case.clone();
        let geometry = self.geometry.clone();
        let scenario_paths = self.simulations.case_paths.clone();
        let geometry_paths = self.simulations.geometry_paths.clone();
        let destination = path.clone();
        let document = self.documents.document.take().unwrap();
        self.documents.worker = Some(PersistenceWorker::spawn(
            document,
            path,
            snapshot,
            move |doc| {
                if capture {
                    doc.update_assets(|doc| {
                        simulations::capture_scenarios(doc, &scenario_paths)?;
                        simulations::capture_geometry(doc, &geometry_paths)?;
                        if std::path::Path::new(&case).is_dir() {
                            let case = std::path::Path::new(&case);
                            if recovery {
                                document_case::capture_for_recovery(doc, case)?;
                            } else {
                                document_case::capture(doc, case)?;
                            }
                        }
                        replace_source(doc, "source/", &geometry)?;
                        Ok(())
                    })?;
                }
                simulations::persist(doc, &history, selection)?;
                if snapshot {
                    doc.save_snapshot(&destination)
                } else {
                    doc.save(&destination)
                }
            },
        ));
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
            AfterRecovery::SetCase(_) | AfterRecovery::Accept(_) => {}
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
            if self.documents.persisting()
                || self.documents.picker.is_some()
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
                AfterRecovery::SetCase(case) => self.set_case(case),
                AfterRecovery::Accept(case) => self.start_accepted_case(case),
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
        let opened = OpenedDocument::load(&path)?;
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
        let source = SOURCE_EXTENSIONS
            .map(|extension| source_directory.path().join(format!("source.{extension}")))
            .into_iter()
            .find(|path| path.is_file())
            .unwrap_or_default();
        self.apply_setup_value(&setup, false);
        self.yaw = view["yaw"].as_f64().unwrap_or(0.65);
        self.pitch = view["pitch"].as_f64().unwrap_or(0.45);
        self.zoom = view["zoom"].as_f64().unwrap_or(1.0) as f32;
        self.pan = vec2(
            view["pan"][0].as_f64().unwrap_or(0.0) as f32,
            view["pan"][1].as_f64().unwrap_or(0.0) as f32,
        );
        self.visible = view["visible"].as_bool().unwrap_or(true);
        self.stage = stage_from_view(&view);
        self.marks = super::stages::Marks::from_value(&view["stage_marks"]);
        // A document from before slices has none: its field load adds the
        // one default slice it used to show.
        self.fields = Default::default();
        self.fields.slices = fluidcraft::slices::Slices::from_value(&view["slices"]);
        // A document from before the geometry tree hides nothing.
        self.geometry_tree = super::geometry_tree::GeometryTree {
            hidden: fluidcraft::geometry_tree::Hidden::from_value(&view["geometry"]),
            ..Default::default()
        };
        self.documents.view_baseline = serde_json::Value::Null;
        self.documents.view_baseline = self.view_value();
        self.case = case;
        self.geometry = if let Some(geometry) = simulations.selected_geometry() {
            geometry.to_owned()
        } else if source.is_file() {
            source.to_string_lossy().into_owned()
        } else {
            String::new()
        };
        self.preview_source = None;
        self.preview_mesh = None;
        self.mesh = None;
        self.detail.clear();
        self.documents.capture_failed = false;
        self.documents.document = Some(doc);
        self.documents.working = Some(working);
        self.documents.source_directory = Some(source_directory);
        self.simulations = simulations;
        self.documents.observed_inputs = Some((self.case.clone(), self.geometry.clone()));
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
        self.auto_preview = example;
        self.status = if example {
            "Opened the example as an unsaved copy at Results; loading the base run's saved field. Save chooses a new destination"
        } else if template {
            "Created unsaved template copy; Save chooses a new destination"
        } else {
            "Opened inert native document; no tools executed"
        }
        .into();
    }
    pub(super) fn request_document_open(&mut self, ctx: &egui::Context) {
        self.request_document_action(Action::Open, ctx);
    }
    pub(super) fn request_document_action(&mut self, action: Action, ctx: &egui::Context) {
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
    }
    pub(super) fn request_setup_selection(&mut self, ctx: &egui::Context) {
        // Start needs the case directory the New case dialog asks for.
        if self.selection_ready() {
            self.request_document_action(Action::Selection, ctx);
        }
    }
    fn perform_document_action(&mut self, action: Action, ctx: &egui::Context) {
        self.documents.prompt_focused = false;
        self.restore_commands_focus = 2;
        match action {
            Action::Selection => {
                self.documents = Documents::default();
                self.fields = Default::default();
                self.geometry_tree = Default::default();
                self.simulations = Default::default();
                self.accept_selection();
            }
            Action::Recover(path) => {
                if let Err(e) = self.start_open(path, true) {
                    self.documents.error = e.to_string();
                }
            }
            Action::Open => self.document_picker(false, ctx),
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
                self.fields = Default::default();
                self.geometry_tree = Default::default();
                self.simulations = Default::default();
                self.documents = Documents::default();
                self.case.clear();
                self.geometry.clear();
                self.mesh = None;
                self.preview_source = None;
                self.preview_mesh = None;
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
        if self.documents.recovering() {
            self.after_recovery(AfterRecovery::Save);
            return;
        }
        if let Some(path) = self.documents.path.clone() {
            if let Err(e) = self.save_document(path) {
                self.documents.error = e.to_string();
            }
        } else {
            self.document_picker(true, ctx);
        }
    }
    pub(super) fn file_save_as(&mut self, ctx: &egui::Context) {
        if self.documents.recovering() && self.documents.picker.is_none() {
            self.after_recovery(AfterRecovery::SaveAs);
        } else if self.file_save_as_enabled() {
            self.document_picker(true, ctx);
        }
    }
    pub(super) fn file_recover(&mut self) {
        if !self.file_new_enabled() {
            return;
        }
        self.documents.recovery_candidates = recovery_directory()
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
        if self.documents.document.is_some() || !self.case.is_empty() || !self.geometry.is_empty() {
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
        if let Some((save, path)) = picked {
            self.documents.picker = None;
            self.documents.prompt_focused = false;
            if self.documents.pending.is_none() {
                self.restore_commands_focus = 2;
            }
            if let Some(path) = path {
                let result = if save {
                    self.save_document(path)
                } else {
                    self.start_open(path, false)
                };
                match result {
                    Ok(()) => {}
                    Err(e) => self.documents.error = format!("{e:#}"),
                }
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
                        if let Some(path) = self.documents.path.clone() {
                            match self.save_document(path) {
                                Ok(()) => {}
                                Err(e) => self.documents.error = e.to_string(),
                            }
                        } else {
                            self.document_picker(true, ctx);
                        }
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
        {
            let result = (|| -> anyhow::Result<()> {
                let dir = recovery_directory()?;
                let path = self
                    .documents
                    .recovery_path
                    .get_or_insert_with(|| {
                        dir.join(format!(
                            "recovery-{}-{}.flc",
                            std::process::id(),
                            std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_nanos()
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
fn recovery_directory() -> anyhow::Result<PathBuf> {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .ok_or_else(|| anyhow::anyhow!("no recovery state directory"))?;
    let dir = base.join("fluidcraft/recovery");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let root = tempfile::tempdir()?;
        let source = root.path().join("template.flc");
        let saved_copy = root.path().join("copy.flc");
        let mut app = Workspace {
            temperature: 320.0,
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
        assert_eq!(app.temperature, 320.0);
        assert!(
            fluidcraft::history::History::load_from(app.documents.document.as_ref().unwrap())?
                .simulations()
                .is_empty()
        );
        assert!(app.job.is_none());
        app.temperature = 330.0;
        app.save_document(saved_copy.clone())?;
        finish(&mut app);
        assert_eq!(std::fs::read(&source)?, original);
        app.open_document(saved_copy.clone(), false)?;
        assert_eq!(app.documents.path, Some(saved_copy));
        assert!(!app.documents.document.as_ref().unwrap().dirty());
        assert_eq!(app.temperature, 330.0);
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
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.sync_document(false)?;
        let root = tempfile::tempdir()?;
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
    #[cfg(feature = "gui-tests")]
    #[test]
    fn recovery_keyboard_boundary_preserves_traversal() -> anyhow::Result<()> {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.sync_document(false)?;
        let root = tempfile::tempdir()?;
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
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let root = tempfile::tempdir()?;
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
        app.temperature = 300.0;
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
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let root = tempfile::tempdir()?;
        let mut app = writing_recovery_snapshot(&ctx, root.path())?;
        let saved = root.path().join("saved.flc");
        app.documents.path = Some(saved.clone());
        app.temperature = 301.0;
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
        let deadline = Instant::now() + Duration::from_secs(60);
        let mut job = false;
        while !app.documents.after_recovery.is_empty() || app.documents.persisting() {
            gui_frame(app, ctx, vec![]);
            job |= app.job.is_some();
            assert!(Instant::now() < deadline, "queue never drained");
            std::thread::sleep(Duration::from_millis(2));
        }
        job
    }
    /// Past the limit, operations and actions are refused out loud; Save and
    /// Save As are always accepted, and a repeat merges into the waiting one.
    #[cfg(feature = "gui-tests")]
    #[test]
    fn a_full_recovery_queue_refuses_operations_but_never_a_save() -> anyhow::Result<()> {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let root = tempfile::tempdir()?;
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
        app.set_case(other.to_string_lossy().into_owned());
        assert!(
            app.documents
                .after_recovery
                .iter()
                .any(|q| matches!(q.next, AfterRecovery::SetCase(_))),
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
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let root = tempfile::tempdir()?;
        let mut app = writing_recovery_snapshot(&ctx, root.path())?;
        let saved = root.path().join("saved.flc");
        app.documents.path = Some(saved.clone());
        app.start(Command::Check);
        app.file_save(&ctx);
        let other = root.path().join("other");
        std::fs::create_dir_all(&other)?;
        app.set_case(other.to_string_lossy().into_owned());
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
        let root = tempfile::tempdir()?;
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
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let root = tempfile::tempdir()?;
        let mut app = writing_recovery_snapshot(&ctx, root.path())?;
        let old = app.case.clone();
        let other = root.path().join("other");
        std::fs::create_dir_all(&other)?;
        app.set_case(other.to_string_lossy().into_owned());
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
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let root = tempfile::tempdir()?;
        let mut app = writing_recovery_snapshot(&ctx, root.path())?;
        let b = root.path().join("b");
        std::fs::create_dir_all(&b)?;
        let b = b.to_string_lossy().into_owned();
        app.set_case(b.clone());
        app.set_case(b.clone());
        let switches = |app: &Workspace| {
            app.documents
                .after_recovery
                .iter()
                .filter(|q| matches!(q.next, AfterRecovery::SetCase(_)))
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
        let root = tempfile::tempdir()?;
        let mut app = writing_recovery_snapshot(&ctx, root.path())?;
        app.recent = vec![b.clone()];
        app.choose_home(HomeAction::Recent(0), &ctx);
        assert_eq!(app.queued_case(), b);
        app.start(Command::Check);
        let ran = settle(&mut app, &ctx);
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
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let root = tempfile::tempdir()?;
        let mut app = writing_recovery_snapshot(&ctx, root.path())?;
        app.temperature = 333.0;
        app.start(Command::Check);
        let route = app.route();
        app.choose_home(HomeAction::Blank, &ctx);
        app.pending_case = root.path().join("new").to_string_lossy().into_owned();
        assert!(app.selection_pending() && app.documents.recovering());
        // selection_ready needs an editable case; a snapshot leaves it so.
        app.accept_selection();
        assert_eq!(app.temperature, 333.0, "the new setup showed early");
        assert_eq!(app.route(), route, "the new case's route showed early");
        assert!(!app.status.contains("Set up each stage"), "{}", app.status);
        assert!(app.status.contains("will not run"), "{}", app.status);
        let ran = settle(&mut app, &ctx);
        assert!(!ran);
        assert!(app.case.ends_with("new"), "{}", app.case);
        assert_ne!(app.temperature, 333.0);
        assert_eq!(app.route(), Route::Setup(0));
        assert!(app.status.contains("Set up each stage"), "{}", app.status);
        assert!(app.status.contains("not run"), "{}", app.status);
        Ok(())
    }
    /// Open Recent asked for during a snapshot opens the case chosen, even if
    /// the recent list changes before it runs.
    #[cfg(feature = "gui-tests")]
    #[test]
    fn a_queued_open_recent_opens_the_case_chosen() -> anyhow::Result<()> {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let root = tempfile::tempdir()?;
        let mut app = writing_recovery_snapshot(&ctx, root.path())?;
        let (a, b) = (root.path().join("a"), root.path().join("b"));
        std::fs::create_dir_all(&a)?;
        std::fs::create_dir_all(&b)?;
        app.recent = vec![a.to_string_lossy().into_owned()];
        app.choose_home(HomeAction::Recent(0), &ctx);
        app.recent.insert(0, b.to_string_lossy().into_owned());
        settle(&mut app, &ctx);
        assert_eq!(app.case, a.to_string_lossy());
        Ok(())
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn recovery_keyboard_grace_is_bounded_and_does_not_steal_new_focus() -> anyhow::Result<()> {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.sync_document(false)?;
        let root = tempfile::tempdir()?;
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
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.sync_document(false)?;
        let root = tempfile::tempdir()?;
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
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(0));
        app.sync_document(false)?;
        let root = tempfile::tempdir()?;
        app.documents.recovery_path = Some(root.path().join("off-results.flc"));
        app.documents.last_recovery = Some(Instant::now() - Duration::from_secs(31));
        let reading = app.fields.start_test_reading();
        gui_frame(&mut app, &ctx, vec![]);
        assert!(!app.documents.persisting(), "waits while reading");
        reading.send(Err(anyhow::anyhow!("saved field unavailable")))?;
        for _ in 0..3 {
            gui_frame(&mut app, &ctx, vec![]);
        }
        assert_eq!(app.route(), Route::Setup(0));
        assert!(!app.fields.reading(), "the finished read was collected");
        assert!(app.documents.persisting(), "recovery is no longer blocked");
        finish(&mut app);
        Ok(())
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn keyboard_file_save_returns_focus_to_file_after_writer_finishes() -> anyhow::Result<()> {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.sync_document(false)?;
        let root = tempfile::tempdir()?;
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
        tap(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        assert!(
            app.documents.persisting(),
            "File → Save started the in-place save"
        );
        gui_frame(&mut app, &ctx, vec![]);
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
            let ctx = kit::test_support::context();
            ctx.enable_accesskit();
            let mut app = Workspace::default();
            app.sync_document(false)?;
            let root = tempfile::tempdir()?;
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
            let ctx = kit::test_support::context();
            ctx.enable_accesskit();
            let mut app = Workspace::default();
            app.sync_document(false)?;
            let root = tempfile::tempdir()?;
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
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.sync_document(false)?;
        let root = tempfile::tempdir()?;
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
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.sync_document(false)?;
        let root = tempfile::tempdir()?;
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
    #[cfg(feature = "gui-tests")]
    #[test]
    fn recovery_list_starts_on_cancel_and_escape_returns_to_commands() {
        let ctx = kit::test_support::context();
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
                let ctx = kit::test_support::context();
                ctx.enable_accesskit();
                let mut app = Workspace {
                    case: "original-destination".into(),
                    temperature: 310.0,
                    ..Default::default()
                };
                app.sync_document(false)?;
                app.documents.last_recovery = Some(Instant::now());
                app.pending_box = !blank;
                app.pending_blank = blank;
                app.pending_case = "new-destination".into();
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
                app.pending_box = true;
                gui_frame(&mut app, &ctx, vec![]);
                let tree = gui_frame(&mut app, &ctx, vec![]);
                assert_eq!(focused(&tree), Some("Cancel — keep current setup"));
                tap(&mut app, &ctx, egui::Key::Escape, egui::Modifiers::NONE);

                assert_eq!(app.case, "original-destination");
                assert_eq!(app.temperature, 310.0);
                let root = tempfile::tempdir()?;
                app.save_document(root.path().join("later.flc"))?;
                finish(&mut app);
                assert_eq!(
                    app.case, "original-destination",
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
                let root = tempfile::tempdir()?;
                let original = root.path().join("original.step");
                std::fs::write(&original, b"original geometry")?;
                let path = root.path().join("saved.flc");
                let ctx = kit::test_support::context();
                ctx.enable_accesskit();
                let mut app = Workspace {
                    geometry: original.to_string_lossy().into_owned(),
                    temperature: 310.0,
                    ..Default::default()
                };
                app.sync_document(false)?;
                app.documents.path = Some(path.clone());
                app.documents.last_recovery = Some(Instant::now());
                app.pending_box = !blank;
                app.pending_blank = blank;
                app.pending_case = "new-destination".into();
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
                        assert_eq!(app.pending_box, !blank);
                        assert_eq!(app.pending_case, "new-destination");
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
                app.pending_box = true;
                gui_frame(&mut app, &ctx, vec![]);
                let tree = gui_frame(&mut app, &ctx, vec![]);
                assert_eq!(focused(&tree), Some("Cancel — keep current setup"));
                tap(&mut app, &ctx, egui::Key::Escape, egui::Modifiers::NONE);

                assert!(app.geometry.is_empty());
                assert_eq!(app.case, "new-destination");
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
            let ctx = kit::test_support::context();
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
                tx.send((true, None))?;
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
        app.documents.working = Some(tempfile::tempdir()?);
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
        let root = tempfile::tempdir()?;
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
        let root = tempfile::tempdir()?;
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
            let root = tempfile::tempdir()?;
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
        let root = tempfile::tempdir()?;
        let case = root.path().join("case");
        std::fs::create_dir(&case)?;
        std::fs::write(case.join("p"), "frozen")?;
        let mut app = Workspace {
            case: case.to_string_lossy().into(),
            ..Default::default()
        };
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
        let mut bytes = Vec::new();
        saved.read_asset("case/p", &mut bytes)?;
        assert_eq!(bytes, b"frozen");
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
        bytes.clear();
        saved.read_asset("case/p", &mut bytes)?;
        assert_eq!(bytes, b"terminal");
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
            let root = tempfile::tempdir()?;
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
        let root = tempfile::tempdir()?;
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
        let root = tempfile::tempdir()?;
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
        let working = tempfile::tempdir()?;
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
        let root = tempfile::tempdir()?;
        let path = root.path().join("valid.flc");
        let mut doc = Document::new("opened", Default::default())?;
        doc.set_setup(serde_json::json!({"temperature":310.0}));
        doc.save(&path)?;
        let mut app = Workspace {
            case: "old-case".into(),
            temperature: 290.0,
            ..Default::default()
        };
        app.sync_document(false)?;
        app.start_open(path, false)?;
        assert_eq!(app.case, "old-case");
        assert_eq!(app.temperature, 290.0);
        assert!(!app.case_editable());
        while app.documents.persisting() {
            app.poll_open();
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(app.temperature, 310.0);
        let before = app.case.clone();
        app.start_open(root.path().join("missing.flc"), false)?;
        while app.documents.persisting() {
            app.poll_open();
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(app.case, before);
        assert_eq!(app.temperature, 310.0);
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
        let root = tempfile::tempdir()?;
        let mut app = Workspace {
            temperature: 315.0,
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
        assert_eq!(app.temperature, 315.0);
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
            let root = tempfile::tempdir()?;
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
    #[test]
    fn autosave_captures_current_case_and_source_without_clearing_dirty() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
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
        let root = tempfile::tempdir()?;
        for setup in [serde_json::Value::Null, serde_json::json!({"future":42})] {
            let path = root.path().join("partial.flc");
            let mut doc = Document::new("partial", Default::default())?;
            doc.set_setup(setup.clone());
            doc.save(&path)?;
            let mut app = Workspace::default();
            app.open_document(path, false)?;
            app.sync_document(false)?;
            assert!(!app.documents.document.as_ref().unwrap().dirty());
            assert_eq!(app.setup_value(), setup);
            app.temperature = 315.0;
            app.sync_document(false)?;
            let mut expected = setup.as_object().cloned().unwrap_or_default();
            expected.insert("temperature".into(), serde_json::json!(315.0));
            assert_eq!(app.setup_value(), serde_json::Value::Object(expected));
            assert!(app.job.is_none());
        }
        Ok(())
    }
    #[test]
    fn domain_controls_round_trip() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("domain.flc");
        let mut app = Workspace::default();
        app.domain.enabled = true;
        app.domain.setup.envelope_max = [2., 3., 4.];
        app.domain.setup.inlet_velocity = [0.25, 0.01, 0.02];
        app.domain.setup.outlet_pressure = 1.5;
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
        let root = tempfile::tempdir()?;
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
    /// Slices are saved with the document's view and reopen as they were;
    /// a document from before slices has none defined, so its first field
    /// load adds the one default slice it used to show, and opening it
    /// alone changes nothing.
    #[test]
    fn slices_are_saved_with_the_document_and_older_documents_migrate() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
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
                ("Slice 1".to_owned(), Axis::Y, 0.5, false),
                ("Slice 2".to_owned(), Axis::X, 3.5, true)
            ]
        );
        assert_eq!(
            reopened
                .fields
                .slices
                .selected_slice()
                .map(|s| s.name.as_str()),
            Some("Slice 2")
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
        assert_eq!(doc.manifest().view["slices"]["items"][0]["name"], "Slice 1");
        Ok(())
    }
    /// Documents saved before the study order (#100) open on the stage that
    /// took over their settings, with their Domain and Materials data on
    /// Physics, Boundary conditions and Mesh, and unchanged until edited.
    #[test]
    fn documents_from_before_the_study_order_open_on_the_new_stages() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("old.flc");
        let mut app = Workspace::default();
        app.save_document(path.clone())?;
        finish(&mut app);
        let db = rusqlite::Connection::open(&path)?;
        let bytes: Vec<u8> = db.query_row("SELECT data FROM manifest", [], |r| r.get(0))?;
        let mut metadata: serde_json::Value = serde_json::from_slice(&bytes)?;
        // An older document: a Domain-stage internal-flow setup, a Materials
        // fluid and temperature, and a view with the seven-stage index only.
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
        assert_eq!(app.fluid, "dry_air");
        assert_eq!(app.temperature, 300.0);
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
        let copy = root.path().join("new.flc");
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
        let root = tempfile::tempdir()?;
        let path = root.path().join("original.flc");
        let copy = root.path().join("copy.flc");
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
        app.temperature = 315.0;
        app.sync_document(false)?;
        assert!(app.documents.document.as_ref().unwrap().dirty());
        app.save_document(copy.clone())?;
        finish(&mut app);
        assert!(app.documents.error.is_empty(), "{}", app.documents.error);
        let saved = Document::open(&copy, Default::default())?;
        let result = serde_json::to_value(saved.manifest())?;
        metadata["setup"]["temperature"] = serde_json::json!(315.0);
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
        let root = tempfile::tempdir()?;
        let case = root.path().join("case");
        std::fs::create_dir_all(case.join("1"))?;
        std::fs::write(case.join("1/p"), "retained field")?;
        let mut app = Workspace {
            case: case.to_string_lossy().into(),
            temperature: 310.0,
            ..Default::default()
        };
        let path = root.path().join("portable.flc");
        app.save_document(path.clone())?;
        finish(&mut app);
        std::fs::remove_dir_all(&case)?;
        app.temperature = 290.0;
        app.open_document(path, false)?;
        assert_eq!(app.temperature, 310.0);
        assert_eq!(
            std::fs::read_to_string(std::path::Path::new(&app.case).join("1/p"))?,
            "retained field"
        );
        let before = app.case.clone();
        let bad = root.path().join("bad.flc");
        std::fs::write(&bad, "not a document")?;
        assert!(app.open_document(bad, false).is_err());
        assert_eq!(app.case, before);
        assert_eq!(app.temperature, 310.0);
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
        let root = tempfile::tempdir()?;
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
        let root = tempfile::tempdir()?;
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
        let a = root.path().join("a");
        let b = root.path().join("b");
        std::fs::create_dir(&a)?;
        std::fs::create_dir(&b)?;
        std::fs::write(a.join("p"), "old result")?;
        std::fs::write(b.join("p"), "new result")?;
        app.set_case(a.to_string_lossy().into_owned());
        app.sync_document(true)?;
        app.set_case(b.to_string_lossy().into_owned());
        app.save_document(path.clone())?;
        finish(&mut app);
        let saved = Document::open(&path, Default::default())?;
        bytes.clear();
        saved.read_asset("attachments/0/case/p", &mut bytes)?;
        assert_eq!(bytes, b"old result");
        bytes.clear();
        saved.read_asset("case/p", &mut bytes)?;
        assert_eq!(bytes, b"new result");
        app.geometry = root
            .path()
            .join("other.step")
            .to_string_lossy()
            .into_owned();
        app.sync_document(false)?;
        assert!(app.documents.document.as_ref().unwrap().dirty());
        Ok(())
    }
}
