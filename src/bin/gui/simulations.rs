use super::*;
use fluidcraft::history::{History, Scenario, Status};
// Payload work shares Documents' joined worker: it drops before every case/source
// directory and blocks all document/setup mutation until ownership returns.
pub(super) enum HistoryCompletion {
    Results {
        id: u64,
        root: tempfile::TempDir,
        source: String,
    },
    Activate {
        id: u64,
        history: History,
        case: String,
        root: Option<tempfile::TempDir>,
        geometry: String,
        source_root: Option<tempfile::TempDir>,
    },
    Template,
    Persisted,
    Dispatch(Command),
}
/// Scenarios whose working case is a Case folder of the study, by the
/// folder's path inside the Study folder (`Design 1/Scenario 1`).
pub(super) type CaseFolders = std::collections::BTreeMap<u64, String>;
/// Where the document keeps `CaseFolders`.
const CASE_FOLDERS: &str = "analysis/case-folders.json";
pub(super) fn persist(
    doc: &mut fluidcraft::document::Document,
    history: &History,
    selection: Option<u64>,
    case_folders: &CaseFolders,
) -> anyhow::Result<()> {
    doc.update_assets(|doc| {
        history.save_to(doc)?;
        let selection = serde_json::to_vec(&selection)?;
        doc.add_reader(
            "analysis/active-scenario.json",
            fluidcraft::document::AssetKind::Analysis,
            &selection[..],
        )?;
        let case_folders = serde_json::to_vec(case_folders)?;
        doc.add_reader(
            CASE_FOLDERS,
            fluidcraft::document::AssetKind::Analysis,
            &case_folders[..],
        )?;
        Ok(())
    })
}
/// The scenarios a document refers to by Case folder; none when it has
/// no readable record. A study has one Case folder, worked on by one
/// scenario: a record that maps more than one scenario, or any scenario
/// to another folder than `study`'s Case folder, or a scenario that still
/// has a stored `scenarios/<id>/` case (the Save that writes a mapping
/// drops that copy, so a genuine record never has both), is damaged and
/// ignored as a whole (each scenario then uses its stored case, as without
/// a record), so it can never cost a scenario its stored case.
fn read_case_folders(
    doc: &fluidcraft::document::Document,
    study: Option<&fluidcraft::study::Study>,
) -> CaseFolders {
    let mut bytes = Vec::new();
    let record: CaseFolders = doc
        .read_asset(CASE_FOLDERS, &mut bytes)
        .ok()
        .and_then(|()| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let reference = study.and_then(fluidcraft::study::Study::case_reference);
    let assets = &doc.manifest().assets;
    let sound = record.len() <= 1
        && reference.is_some_and(|reference| record.values().all(|r| *r == reference))
        && record.keys().all(|id| {
            let prefix = format!("scenarios/{id}/");
            !assets.keys().any(|name| name.starts_with(&prefix))
        });
    if sound {
        record
    } else {
        CaseFolders::new()
    }
}
fn capture_inputs(
    doc: &mut fluidcraft::document::Document,
    case: &str,
    geometry: &str,
) -> anyhow::Result<()> {
    doc.update_assets(|doc| {
        if std::path::Path::new(case).is_dir() {
            fluidcraft::document_case::capture(doc, std::path::Path::new(case))?;
        }
        super::documents::replace_source(doc, "source/", geometry)?;
        Ok(())
    })
}
fn retained_case(
    doc: &fluidcraft::document::Document,
    simulation: &fluidcraft::history::Simulation,
    setup_only: bool,
) -> anyhow::Result<tempfile::TempDir> {
    // The app's own working folder, not a test folder (see clippy.toml).
    #[allow(clippy::disallowed_methods)]
    let root = tempfile::tempdir()?;
    for (name, asset) in simulation.assets() {
        let Some(relative) = name.strip_prefix("case/") else {
            continue;
        };
        if setup_only
            && !(relative.starts_with("constant/")
                || relative.starts_with("system/")
                || relative.starts_with("0/"))
        {
            continue;
        }
        anyhow::ensure!(
            std::path::Path::new(relative)
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_))),
            "invalid retained path"
        );
        let path = root.path().join(relative);
        std::fs::create_dir_all(path.parent().unwrap())?;
        doc.read_retained_asset(asset, std::fs::File::create(path)?)?;
    }
    Ok(root)
}
#[derive(Default)]
pub(super) struct Simulations {
    history: History,
    pub(super) scenario: Option<u64>,
    cases: std::collections::BTreeMap<u64, tempfile::TempDir>,
    sources: std::collections::BTreeMap<u64, tempfile::TempDir>,
    pub(super) geometry_paths: std::collections::BTreeMap<u64, String>,
    pub(super) case_paths: std::collections::BTreeMap<u64, String>,
    pub(super) captured: Option<(u64, Scenario)>,
    geometry_review: [bool; 3],
    selected: Option<u64>,
    result_id: Option<u64>,
    retained_requested: bool,
    name: String,
    variation: Option<u64>,
    variation_name: String,
    delete: Option<u64>,
    prompt_focused: bool,
    worker_focus: Option<egui::Id>,
    worker_focus_captured: bool,
    prompt_open: bool,
    pub(super) results: Option<tempfile::TempDir>,
    pub(super) source: String,
    pub(super) show: bool,
    error: String,
    template_picker: Option<std::sync::mpsc::Receiver<Option<std::path::PathBuf>>>,
}
impl Simulations {
    pub(super) fn clear_results(&mut self) {
        self.retained_requested = false;
        self.results = None;
        self.result_id = None;
        self.source.clear();
    }

    pub(super) fn selected_geometry(&self) -> Option<&str> {
        self.scenario
            .and_then(|id| self.geometry_paths.get(&id))
            .map(String::as_str)
    }
    pub(super) fn interacting(&self) -> bool {
        self.show || self.variation.is_some() || self.delete.is_some()
    }
    // Confirmation modal owns keyboard focus.
    pub(super) fn prompting(&self) -> bool {
        self.prompt_open || self.variation.is_some() || self.delete.is_some()
    }
    pub(super) fn busy(&self) -> bool {
        self.template_picker.is_some()
    }
    /// History and template-export errors, shown in the document status row.
    pub(super) fn error(&self) -> &str {
        &self.error
    }
    #[cfg(all(test, feature = "gui-tests"))]
    pub(super) fn template_picker_open(&self) -> bool {
        self.template_picker.is_some()
    }
}
/// Copy each scenario's working case into the document as
/// `scenarios/<id>/`, except the scenarios in `case_folders`: their case is
/// a Case folder of the study, never copied, and older copies are dropped.
pub(super) fn capture_scenarios(
    doc: &mut fluidcraft::document::Document,
    paths: &std::collections::BTreeMap<u64, String>,
    case_folders: &CaseFolders,
) -> anyhow::Result<()> {
    for id in case_folders.keys() {
        let prefix = format!("scenarios/{id}/");
        let copies: Vec<_> = doc
            .manifest()
            .assets
            .keys()
            .filter(|name| name.starts_with(&prefix))
            .cloned()
            .collect();
        for name in copies {
            doc.delete_asset(&name);
        }
    }
    for (id, path) in paths {
        let path = std::path::Path::new(path);
        if !path.is_dir() || case_folders.contains_key(id) {
            continue;
        }
        let mut frozen = fluidcraft::document::Document::new("Scenario", Default::default())?;
        fluidcraft::document_case::capture(&mut frozen, path)?;
        doc.update_assets(|doc| {
            let prefix = format!("scenarios/{id}/");
            let stale: Vec<_> = doc
                .manifest()
                .assets
                .keys()
                .filter(|name| name.starts_with(&prefix))
                .cloned()
                .collect();
            for name in stale {
                doc.delete_asset(&name);
            }
            for (name, asset) in &frozen.manifest().assets {
                let relative = name.strip_prefix("case/").unwrap();
                let mut bytes = tempfile::tempfile()?;
                frozen.read_asset(name, &mut bytes)?;
                use std::io::{Seek, SeekFrom};
                bytes.seek(SeekFrom::Start(0))?;
                doc.add_reader(
                    &format!("scenarios/{id}/{relative}"),
                    asset.kind.clone(),
                    bytes,
                )?;
            }
            Ok(())
        })?;
    }
    Ok(())
}
pub(super) fn capture_geometry(
    doc: &mut fluidcraft::document::Document,
    paths: &std::collections::BTreeMap<u64, String>,
) -> anyhow::Result<()> {
    for (id, path) in paths {
        super::documents::replace_source(doc, &format!("scenario-sources/{id}/"), path)?;
    }
    Ok(())
}
fn prepare_activation(
    doc: &mut fluidcraft::document::Document,
    history: &History,
    id: u64,
    case: &str,
    geometry: &str,
) -> anyhow::Result<()> {
    super::domain_editor::Editor::from_metadata(&history.scenarios()[&id].setup)?;
    // Commit the selection and retained metadata only after every payload succeeds.
    doc.update_assets(|doc| {
        capture_inputs(doc, case, geometry)?;
        history.save_to(doc)?;
        let selection = serde_json::to_vec(&Some(id))?;
        doc.add_reader(
            "analysis/active-scenario.json",
            fluidcraft::document::AssetKind::Analysis,
            &selection[..],
        )?;
        Ok(())
    })?;
    doc.set_setup(history.scenarios()[&id].setup.clone());
    Ok(())
}
impl Workspace {
    pub(super) fn preserve_uncertain_cases(&mut self) {
        // Never remove scenario locks or partial evidence on uncertain cleanup.
        for (_, root) in std::mem::take(&mut self.simulations.cases) {
            let _ = root.keep();
        }
    }
    fn ensure_history_idle(&self) -> anyhow::Result<()> {
        anyhow::ensure!(
            self.case_editable() && self.preview_reader.is_none(),
            "Wait for the current workspace operation"
        );
        anyhow::ensure!(
            !self.documents.recovering(),
            "The recovery snapshot is being written; try again in a moment"
        );
        anyhow::ensure!(self.documents.document.is_some(), "no document");
        Ok(())
    }
    pub(super) fn rename_simulation(&mut self, id: u64, name: &str) -> anyhow::Result<()> {
        self.ensure_history_idle()?;
        self.simulations.history.rename_simulation(id, name)?;
        self.persist_history()
    }
    pub(super) fn delete_simulation(&mut self, id: u64) -> anyhow::Result<()> {
        self.ensure_history_idle()?;
        self.simulations.history.delete_simulation(id);
        self.simulations.delete = None;
        self.simulations.variation = None;
        self.simulations.selected = None;
        self.simulations.clear_results();
        self.persist_history()
    }

    /// Native editor mutation, not scenario restoration. Retained evidence is untouched.
    /// No GUI control replaces geometry since the STEP start was removed; the
    /// geometry-review tests still drive the history through it.
    #[cfg(test)]
    pub(super) fn edit_geometry(&mut self, geometry: String, scale: f32) {
        if self.geometry == geometry && self.scale.to_bits() == scale.to_bits() {
            return;
        }
        self.geometry = geometry;
        self.geometry_imports += 1;
        self.scale = scale;
        self.preview_source = None;
        self.preview_mesh = None;
        self.mesh = None;
        self.simulations.geometry_review = [false; 3];
        if let Some(id) = self.simulations.scenario {
            if let Err(error) = self.simulations.history.replace_geometry(id) {
                self.status = error.to_string();
            }
        }
    }
    pub(super) fn geometry_review_pending(&self) -> bool {
        self.simulations
            .scenario
            .is_some_and(|id| self.simulations.history.scenarios()[&id].needs_geometry_review)
    }
    pub(super) fn require_geometry_review(&self, command: &Command) -> anyhow::Result<()> {
        anyhow::ensure!(
            !self.geometry_review_pending()
                || !matches!(command, Command::Mesh { .. } | Command::Solve { .. } | Command::Parallel { .. }),
            "Geometry changed — review domain, boundary assignments and mesh settings before meshing or solving"
        );
        Ok(())
    }
    fn complete_geometry_review(&mut self) -> anyhow::Result<()> {
        self.ensure_history_idle()?;
        anyhow::ensure!(
            self.simulations
                .geometry_review
                .iter()
                .all(|reviewed| *reviewed),
            "Review domain, boundary assignments and mesh settings separately"
        );
        let id = self
            .simulations
            .scenario
            .ok_or_else(|| anyhow::anyhow!("no selected scenario"))?;
        self.simulations.history.confirm_geometry_review(id)?;
        self.persist_history()
    }
    pub(super) fn geometry_review_ui(&mut self, ui: &mut egui::Ui) {
        if !self.geometry_review_pending() {
            return;
        }
        ui.group(|ui| {
            ui.heading("Geometry assignments need review");
            ui.label("Path or scale changed. Existing case dictionaries and mesh are NOT updated automatically. Create an independent case at a fresh destination for the replacement geometry; inspect/edit its dictionaries outside this GUI. Do not reuse the old volume mesh.");
            ui.checkbox(&mut self.simulations.geometry_review[0], "Domain reviewed: current geometry, scale and fluid envelope");
            ui.checkbox(&mut self.simulations.geometry_review[1], "Boundary conditions reviewed: current patch names and conditions");
            ui.checkbox(&mut self.simulations.geometry_review[2], "Mesh reviewed: current dictionaries; old mesh discarded or regenerated");
            if ui.add_enabled(self.simulations.geometry_review.iter().all(|v| *v),
                egui::Button::new("Confirm domain, boundary and mesh review")).clicked() {
                if let Err(error) = self.complete_geometry_review() {
                    self.status = error.to_string();
                }
            }
        });
    }

    /// Capture the active Scenario before a run. In a study its working
    /// case is its Case folder: recorded by reference (see
    /// `case_folder_references`), never copied into the document; the run
    /// keeps its own evidence when it finishes.
    pub(super) fn history_start(&mut self) -> anyhow::Result<()> {
        anyhow::ensure!(
            !self.geometry_review_pending(),
            "Geometry assignments require review"
        );
        let setup = self.setup_value();
        let id = if let Some(id) = self.simulations.scenario {
            self.simulations.history.edit_setup(id, setup)?;
            id
        } else {
            let id = self
                .simulations
                .history
                .add_scenario("Base scenario", setup)?;
            self.simulations.scenario = Some(id);
            id
        };
        self.simulations.case_paths.insert(id, self.case.clone());
        self.simulations
            .geometry_paths
            .insert(id, self.geometry.clone());
        self.simulations.captured = Some((id, self.simulations.history.scenarios()[&id].clone()));
        self.refresh_history()?;
        Ok(())
    }
    pub(super) fn history_finish(&mut self, status: Status) -> anyhow::Result<()> {
        if let Some((id, captured)) = self.simulations.captured.take() {
            let assets = self
                .documents
                .document
                .as_ref()
                .unwrap()
                .manifest()
                .assets
                .iter()
                .filter(|(name, _)| name.starts_with("case/") || name.starts_with("source/"))
                .map(|(name, asset)| (name.clone(), asset.clone()))
                .collect();
            let time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_secs()
                .to_string();
            let name = format!("{} run", captured.name);

            let sim = self
                .simulations
                .history
                .record(id, captured, &name, status, &time, assets)?;
            self.simulations.selected = Some(sim);
            self.simulations.name = name;
            self.persist_history()?;
        }
        Ok(())
    }
    pub(super) fn refresh_history(&mut self) -> anyhow::Result<()> {
        anyhow::ensure!(
            self.documents.document.is_some(),
            "no document available for history persistence"
        );
        if let Some(id) = self.simulations.scenario {
            self.simulations
                .geometry_paths
                .insert(id, self.geometry.clone());
            self.simulations
                .history
                .edit_setup(id, self.setup_value())?;
        }
        if let Some(id) = self.simulations.result_id {
            self.simulations.source = self.simulations.history.result_source(id)?;
        }
        Ok(())
    }
    /// The scenarios whose working case is the study's Case folder, by
    /// its path inside the Study folder. None outside a study.
    pub(super) fn case_folder_references(&self) -> CaseFolders {
        let Some((study, root)) = &self.documents.study else {
            return CaseFolders::new();
        };
        let (Some(reference), folder) = (study.case_reference(), study.case_folder(root)) else {
            return CaseFolders::new();
        };
        let canonical = std::fs::canonicalize(&folder).ok();
        let references: CaseFolders = self
            .simulations
            .case_paths
            .iter()
            .filter(|(_, path)| {
                let path = std::path::Path::new(path);
                path == folder
                    || canonical.is_some() && std::fs::canonicalize(path).ok() == canonical
            })
            .map(|(id, _)| (*id, reference.clone()))
            .collect();
        // One scenario works in the Case folder. More is a damaged state:
        // refer to none, so no scenario's stored case is dropped for it.
        if references.len() > 1 {
            CaseFolders::new()
        } else {
            references
        }
    }
    pub(super) fn history_snapshot(&mut self) -> anyhow::Result<(History, Option<u64>)> {
        self.refresh_history()?;
        Ok((self.simulations.history.clone(), self.simulations.scenario))
    }
    pub(super) fn persist_history(&mut self) -> anyhow::Result<()> {
        let (history, selection) = self.history_snapshot()?;
        let case_folders = self.case_folder_references();
        self.start_history_work(move |doc| {
            persist(doc, &history, selection, &case_folders)?;
            Ok(HistoryCompletion::Persisted)
        })
    }
    #[cfg(test)]
    pub(super) fn restore_history(&mut self) -> anyhow::Result<()> {
        let study = self.documents.study.clone();
        self.simulations = Self::prepare_history(
            self.documents.document.as_ref().unwrap(),
            &mut self.case,
            study.as_ref().map(|(study, root)| (study, root.as_path())),
        )?;
        Ok(())
    }
    /// The history of `doc` ready to use. A scenario the document refers
    /// to by Case folder works in that folder of `study` (the study and its
    /// Study folder); the others work in private copies of their case.
    pub(super) fn prepare_history(
        doc: &fluidcraft::document::Document,
        case: &mut String,
        study: Option<(&fluidcraft::study::Study, &std::path::Path)>,
    ) -> anyhow::Result<Simulations> {
        let case_folders = read_case_folders(doc, study.map(|(study, _)| study));
        let history = History::load_from(doc)?;
        for scenario in history.scenarios().values() {
            super::domain_editor::Editor::from_metadata(&scenario.setup)?;
        }
        for simulation in history.simulations().values() {
            super::domain_editor::Editor::from_metadata(&simulation.configuration().setup)?;
        }
        let mut selection = Vec::new();
        let selected = if doc
            .read_asset("analysis/active-scenario.json", &mut selection)
            .is_ok()
        {
            serde_json::from_slice::<Option<u64>>(&selection)
                .ok()
                .flatten()
        } else {
            None
        };
        let selected = selected
            .filter(|id| history.scenarios().contains_key(id))
            .or_else(|| history.scenarios().keys().next().copied());
        let mut sources = std::collections::BTreeMap::new();
        let mut geometry_paths = std::collections::BTreeMap::new();
        let mut cases = std::collections::BTreeMap::new();
        let mut paths = std::collections::BTreeMap::new();
        for id in history.scenarios().keys() {
            let assets = &doc.manifest().assets;
            let stored =
                super::documents::stored_source(assets, &format!("scenario-sources/{id}/"))
                    .or_else(|| {
                        (Some(*id) == selected)
                            .then(|| super::documents::stored_source(assets, "source/"))
                            .flatten()
                    });
            if let Some((name, extension)) = stored {
                // The app's own working folder, not a test folder (see clippy.toml).
                #[allow(clippy::disallowed_methods)]
                let source = tempfile::tempdir()?;
                let path = source.path().join(format!("geometry.{extension}"));
                doc.read_asset(&name, std::fs::File::create(&path)?)?;
                geometry_paths.insert(*id, path.to_string_lossy().into_owned());
                sources.insert(*id, source);
            }

            if let Some(folder) = study
                .zip(case_folders.get(id))
                .and_then(|((study, root), reference)| study.referenced_case(root, reference))
            {
                paths.insert(*id, folder.to_string_lossy().into_owned());
                continue;
            }
            // The app's own working folder, not a test folder (see clippy.toml).
            #[allow(clippy::disallowed_methods)]
            let root = tempfile::tempdir()?;
            let prefix = format!("scenarios/{id}/");
            let mut found = false;
            for name in doc.manifest().assets.keys() {
                if let Some(relative) = name.strip_prefix(&prefix) {
                    anyhow::ensure!(
                        std::path::Path::new(relative)
                            .components()
                            .all(|c| matches!(c, std::path::Component::Normal(_))),
                        "invalid scenario path"
                    );
                    let path = root.path().join(relative);
                    std::fs::create_dir_all(path.parent().unwrap())?;
                    doc.read_asset(name, std::fs::File::create(path)?)?;
                    found = true;
                }
            }
            if found {
                paths.insert(*id, root.path().to_string_lossy().into_owned());
                cases.insert(*id, root);
            }
        }
        if let Some(id) = selected {
            paths.entry(id).or_insert_with(|| case.clone());
            *case = paths[&id].clone();
        }
        Ok(Simulations {
            scenario: selected,
            case_paths: paths,
            sources,
            geometry_paths,
            cases,
            history,
            ..Default::default()
        })
    }
    pub(super) fn finish_history_work(&mut self, completion: HistoryCompletion) {
        match completion {
            HistoryCompletion::Results { id, root, source } => {
                self.fields.discard();
                self.simulations.source = source;
                self.simulations.result_id = Some(id);
                self.status = format!("Viewing retained results — {}", self.simulations.source);
                self.simulations.results = Some(root);
                self.set_stage(super::RESULTS);
                self.home_page = false;
            }
            HistoryCompletion::Activate {
                id,
                history,
                case,
                root,
                geometry,
                source_root,
            } => {
                if let Some(current) = self.simulations.scenario {
                    self.simulations
                        .case_paths
                        .insert(current, self.case.clone());
                }
                self.apply_setup_value(&history.scenarios()[&id].setup, false);
                self.simulations.history = history;
                self.simulations.scenario = Some(id);
                self.simulations.geometry_review = [false; 3];
                self.simulations.case_paths.insert(id, case.clone());
                if let Some(root) = root {
                    self.simulations.cases.insert(id, root);
                }
                self.simulations.geometry_paths.insert(id, geometry.clone());
                if let Some(root) = source_root {
                    self.simulations.sources.insert(id, root);
                }
                if self.geometry != geometry {
                    // Another model: nothing read from the last one stays.
                    self.forget_model_preview();
                }
                self.geometry = geometry;
                self.settle_legacy_units();
                self.preview_source = None;
                self.preview_mesh = None;
                self.fields.discard();
                self.case = case;
                self.mesh = None;
                self.simulations.variation = None;
            }
            HistoryCompletion::Dispatch(command) => {
                if std::mem::take(&mut self.documents.validating_dispatch)
                    && !self.closing
                    && !self.documents.action_pending()
                {
                    self.launch_command(command);
                } else {
                    self.simulations.captured = None;
                }
            }
            HistoryCompletion::Template | HistoryCompletion::Persisted => {}
        }
        self.simulations.error.clear();
    }
    fn history_for_activation(&self) -> anyhow::Result<History> {
        let mut history = self.simulations.history.clone();
        if let Some(current) = self.simulations.scenario {
            history.edit_setup(current, self.setup_value())?;
        }
        Ok(history)
    }
    pub(super) fn activate_scenario(&mut self, id: u64) -> anyhow::Result<()> {
        self.ensure_history_idle()?;
        self.commit_drafts();
        let history = self.history_for_activation()?;
        anyhow::ensure!(history.scenarios().contains_key(&id), "unknown scenario");
        let case = self
            .simulations
            .case_paths
            .get(&id)
            .cloned()
            .unwrap_or_default();
        if let Some(current) = self.simulations.scenario {
            self.simulations
                .geometry_paths
                .insert(current, self.geometry.clone());
        }
        let geometry = self
            .simulations
            .geometry_paths
            .get(&id)
            .cloned()
            .unwrap_or_default();
        self.start_history_work(move |doc| {
            prepare_activation(doc, &history, id, &case, &geometry)?;
            Ok(HistoryCompletion::Activate {
                id,
                history,
                case,
                root: None,
                geometry,
                source_root: None,
            })
        })
    }
    pub(super) fn create_variation(&mut self, id: u64, name: &str) -> anyhow::Result<()> {
        self.ensure_history_idle()?;
        self.commit_drafts();
        let mut history = self.history_for_activation()?;
        let new = history.create_variation(id, name)?;
        super::domain_editor::Editor::from_metadata(&history.scenarios()[&new].setup)?;
        if let Some(current) = self.simulations.scenario {
            self.simulations
                .geometry_paths
                .insert(current, self.geometry.clone());
        }
        self.start_history_work(move |doc| {
            // The app's own working folder, not a test folder (see clippy.toml).
            #[allow(clippy::disallowed_methods)]
            let source_root = tempfile::tempdir()?;
            let assets = history.simulations()[&id].assets();
            let geometry = if let Some((name, extension)) =
                super::documents::stored_source(assets, "source/")
            {
                let path = source_root.path().join(format!("geometry.{extension}"));
                doc.read_retained_asset(&assets[&name], std::fs::File::create(&path)?)?;
                path.to_string_lossy().into_owned()
            } else {
                String::new()
            };
            let root = retained_case(doc, &history.simulations()[&id], true)?;
            let case = root.path().to_string_lossy().into_owned();
            prepare_activation(doc, &history, new, &case, &geometry)?;
            Ok(HistoryCompletion::Activate {
                id: new,
                history,
                case,
                root: Some(root),
                geometry,
                source_root: Some(source_root),
            })
        })
    }
    pub(super) fn select_simulation_results(&mut self, id: u64) -> anyhow::Result<()> {
        let result = self.request_simulation_results(id);
        if result.is_err() {
            // Announce through the live status; never substitute current results.
            self.status =
                "Retained results unavailable — current case results not substituted".into();
        }
        result
    }
    fn request_simulation_results(&mut self, id: u64) -> anyhow::Result<()> {
        self.ensure_history_idle()?;
        self.fields.discard();
        self.simulations.clear_results();
        self.simulations.retained_requested = true;
        self.simulations.source =
            format!("Retained simulation {id}: unavailable until loading succeeds");
        let simulation = self
            .simulations
            .history
            .simulations()
            .get(&id)
            .ok_or_else(|| anyhow::anyhow!("unknown simulation"))?
            .clone();
        let source = self.simulations.history.result_source(id)?;
        self.start_history_work(move |doc| {
            let root = retained_case(doc, &simulation, false)?;
            Ok(HistoryCompletion::Results { id, root, source })
        })
    }
    /// Field-viewer integration must use this immutable directory and label, not
    /// the current mutable scenario case. No execution happens during selection.
    pub(super) fn result_case(&self) -> &str {
        if self.simulations.retained_requested && self.simulations.results.is_none() {
            return "";
        }
        self.simulations
            .results
            .as_ref()
            .and_then(|r| r.path().to_str())
            .unwrap_or(&self.case)
    }
    pub(super) fn export_template(&mut self, path: std::path::PathBuf) -> anyhow::Result<()> {
        self.ensure_history_idle()?;
        let case = self.case.clone();
        let geometry = self.geometry.clone();
        let setup = self.setup_value();
        self.start_history_work(move |current| {
            capture_inputs(current, &case, &geometry)?;
            let mut template =
                fluidcraft::document::Document::new("Reusable setup", Default::default())?;
            template.set_setup(setup);
            template.set_view(serde_json::json!({"fluidcraft_template": 1}));
            for (name, asset) in &current.manifest().assets {
                if !(name.starts_with("source/")
                    || name.starts_with("case/system/")
                    || name.starts_with("case/constant/")
                    || name.starts_with("case/0/"))
                {
                    continue;
                }
                let mut temporary = tempfile::tempfile()?;
                current.read_asset(name, &mut temporary)?;
                use std::io::{Seek, SeekFrom};
                temporary.seek(SeekFrom::Start(0))?;
                template.add_reader(name, asset.kind.clone(), temporary)?;
            }
            template.save(&path)?;
            Ok(HistoryCompletion::Template)
        })
    }
    // Preserve keyboard continuation across the disabled worker frames.
    // Modal owners retain their own safe focus handoff.
    pub(super) fn history_worker_focus(&mut self, ctx: &egui::Context) {
        // A background recovery snapshot disables nothing.
        if self.documents.persisting()
            && !self.documents.recovering()
            && !self.simulations.worker_focus_captured
        {
            self.simulations.worker_focus_captured = true;
            if self.simulations.show
                && !self.simulations.prompt_open
                && self.restore_commands_focus == 0
            {
                self.simulations.worker_focus = ctx.memory(|m| m.focused());
            }
        }
        if !self.documents.persisting() {
            self.simulations.worker_focus_captured = false;
        }
        if let Some(id) = self.simulations.worker_focus {
            if ctx
                .memory(|m| m.focused())
                .is_some_and(|current| current != id)
                || !self.simulations.show
                || self.simulations.prompt_open
                || self.documents.busy() && !self.documents.persisting()
                || self.confirmation_focus.is_some()
            {
                self.simulations.worker_focus = None;
            } else if !self.documents.persisting() {
                self.simulations.worker_focus = None;
                if self.case_editable() {
                    ctx.memory_mut(|m| m.request_focus(id));
                }
            }
        }
    }

    pub(super) fn save_template_enabled(&self) -> bool {
        // case_editable() is false while the template picker is open.
        self.case_editable()
    }
    pub(super) fn current_results_enabled(&self) -> bool {
        self.case_editable()
    }
    /// File → Save setup as template…: native destination picker.
    pub(super) fn save_template(&mut self, ctx: &egui::Context) {
        if !self.save_template_enabled() {
            self.announce_unavailable("Save setup as template");
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.simulations.template_picker = Some(rx);
        #[cfg(not(test))]
        {
            let dialog = self.folder_dialog.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let result = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .ok()
                    .and_then(|rt| {
                        rt.block_on(dialog.set_file_name("Setup-template.flc").save_file())
                    })
                    .map(|f| f.path().to_owned());
                let _ = tx.send(result);
                ctx.request_repaint();
            });
        }
        // Tests never open a native picker: it is cancelled at once.
        #[cfg(test)]
        {
            let _ = (tx.send(None), ctx);
        }
    }
    /// Case → Use current case results.
    pub(super) fn use_current_results(&mut self) {
        if !self.current_results_enabled() {
            self.announce_unavailable("Use current case results");
            return;
        }
        self.simulations.clear_results();
        self.fields.discard();
        // On the Results page the pane's polite source status already
        // announces the change; a second status would be read twice.
        if !self.results_pane_visible() {
            self.status = "Viewing current case results".into();
        }
    }
    pub(super) fn results_pane_visible(&self) -> bool {
        !self.home_page && self.stage == super::RESULTS && self.menu_bar.task_pane
    }
    /// Results-source status line for the Results task pane.
    pub(super) fn results_source_label(&self) -> String {
        if self.simulations.source.is_empty() {
            "Results source: current unsnapshotted case".into()
        } else {
            format!("Results source: {}", self.simulations.source)
        }
    }
    /// Template picker completion and the Simulation history windows; the
    /// commands that open them are in the File and Case menus.
    pub(super) fn history_windows(&mut self, ctx: &egui::Context) {
        match self
            .simulations
            .template_picker
            .as_ref()
            .map(|rx| rx.try_recv())
        {
            Some(Ok(result)) => {
                self.simulations.template_picker = None;
                if let Some(path) = result {
                    if let Err(e) = self.export_template(path) {
                        self.simulations.error = e.to_string();
                    }
                }
            }
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.simulations.template_picker = None;
                self.simulations.error = "Template picker disconnected".into();
            }
            _ => {}
        }
        if !self.simulations.show {
            return;
        }
        // Keep the same windows and hit-test surfaces while a worker owns the
        // document. Removing them loses focus and exposes underlying controls.
        let idle = self.ensure_history_idle().is_ok();
        let mut select = None;
        let mut variation = None;
        let mut rename = false;
        let mut remove = None;
        egui::Window::new("Simulation history").default_width(520.0).show(ctx,|ui|{
            if !idle { ui.disable(); }
            ui.label("Completed means execution finished, not validated accuracy. Time is Unix UTC seconds.");
            ui.heading("Scenario setup");
            let mut scenario=None;
            for (id,s) in self.simulations.history.scenarios(){if ui.selectable_label(self.simulations.scenario==Some(*id),&s.name).clicked(){scenario=Some(*id);}}
            if let Some(id)=scenario {
                if self.job.is_none(){
                    if let Err(e)=self.activate_scenario(id){self.simulations.error=e.to_string();}
                }
            }
            ui.heading("Retained simulations");
            for (id,s) in self.simulations.history.simulations(){
                let response=ui.selectable_label(self.simulations.selected==Some(*id),format!("{} · {:?} · {}",s.name(),s.status(),s.recorded_at()));
                if response.clicked(){self.simulations.selected=Some(*id);self.simulations.name=s.name().into();}
                response.context_menu(|ui|{if ui.button("Create variation…").clicked(){variation=Some(*id);ui.close();}});
            }
            if let Some(id)=self.simulations.selected {
                ui.separator();ui.label("Selected simulation details");
                let name = ui.text_edit_singleline(&mut self.simulations.name);
                ctx.accesskit_node_builder(name.id, |node| node.set_label("Simulation name"));
                if ui.button("Rename simulation").clicked(){rename=true;}
                if ui.button("View retained results").clicked(){select=Some(id);}
                if ui.button("Create variation…").clicked(){variation=Some(id);}
                if ui.button("Delete retained simulation…").clicked(){remove=Some(id);}
            }
        });
        if rename {
            if let Some(id) = self.simulations.selected {
                let name = self.simulations.name.clone();
                let result = self.rename_simulation(id, &name);
                if let Err(e) = result {
                    self.simulations.error = e.to_string();
                }
            }
        }
        if let Some(id) = select {
            if let Err(e) = self.select_simulation_results(id) {
                self.simulations.error = e.to_string();
            }
        }
        if let Some(id) = variation {
            self.simulations.variation = Some(id);
            self.simulations.variation_name.clear();
        }
        if let Some(id) = remove {
            self.simulations.delete = Some(id);
        }
        let prompt = self.simulations.variation.is_some() || self.simulations.delete.is_some();
        if prompt {
            self.simulations.prompt_open = true;
            let reverse = ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab));
            let tab =
                reverse || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab));
            if tab {
                ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
            }
            let idle = self.ensure_history_idle().is_ok();
            let first = !self.simulations.prompt_focused;
            // Disabled controls cannot receive focus; retry the safe initial
            // focus when the worker returns ownership.
            self.simulations.prompt_focused = idle;
            let variation = self.simulations.variation;
            let title = if variation.is_some() {
                "Create variation"
            } else {
                "Delete retained simulation?"
            };
            let modal = egui::Modal::new(egui::Id::unique("history-confirmation")).show(ctx, |ui| {
                if !idle { ui.disable(); }
                ui.heading(title);
                ctx.accesskit_node_builder(ui.scope_id(), |node| {
                    node.set_role(egui::accesskit::Role::Dialog);
                    node.set_label(title);
                });
                let mut controls = Vec::new();
                if let Some(id) = variation {
                    ui.label("Independent editable configuration, not solver restart. Existing evidence is unchanged.");
                    let name = ui.text_edit_singleline(&mut self.simulations.variation_name);
                    ctx.accesskit_node_builder(name.id, |node| node.set_label("Variation name"));
                    controls.push(name);
                    let create = ui.add_enabled(self.job.is_none(), egui::Button::new("Create named variation"));
                    if create.clicked() {
                        let name = self.simulations.variation_name.clone();
                        if let Err(e) = self.create_variation(id, &name) { self.simulations.error = e.to_string(); }
                    }
                    controls.push(create);
                    let cancel = ui.button("Cancel variation");
                    if cancel.clicked() { self.simulations.variation = None; }
                    controls.push(cancel);
                } else if let Some(id) = self.simulations.delete {
                    ui.label("This removes this simulation's retained evidence on the next save. Other simulations keep shared assets.");
                    let delete = ui.button("Delete simulation permanently");
                    if delete.clicked() {
                        if let Err(e) = self.delete_simulation(id) { self.simulations.error = e.to_string(); }
                    }
                    controls.push(delete);
                    let keep = ui.button("Keep simulation");
                    if keep.clicked() { self.simulations.delete = None; }
                    controls.push(keep);
                }
                let controls: Vec<_> = controls.iter().filter(|r| r.enabled()).collect();
                if let Some(safe) = controls.last() {
                    if first || ctx.memory(|m| m.focused().is_none()) { safe.request_focus(); }
                    if tab {
                        let n = controls.len();
                        let current = controls.iter().position(|r| r.has_focus()).unwrap_or(n - 1);
                        controls[(current + if reverse { n - 1 } else { 1 }) % n].request_focus();
                    }
                }
            });
            // Escape must respect the same worker lock as the disabled buttons.
            if idle && modal.should_close() {
                self.simulations.variation = None;
                self.simulations.delete = None;
            }
        }
        if self.simulations.prompt_open
            && self.simulations.variation.is_none()
            && self.simulations.delete.is_none()
        {
            self.simulations.prompt_focused = false;
            self.simulations.prompt_open = false;
            self.restore_commands_focus = 2;
        }
        self.history_worker_focus(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "gui-tests")]
    fn keyboard_frame(
        app: &mut Workspace,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
    ) -> egui::accesskit::TreeUpdate {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(900.0, 600.0))),
                events,
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        output.textures_delta.clear();
        output.platform_output.accesskit_update.unwrap()
    }
    #[cfg(feature = "gui-tests")]
    fn keyboard_tap(
        app: &mut Workspace,
        ctx: &egui::Context,
        key: egui::Key,
        modifiers: egui::Modifiers,
    ) -> egui::accesskit::TreeUpdate {
        for pressed in [true, false] {
            keyboard_frame(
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
        keyboard_frame(app, ctx, vec![])
    }
    #[cfg(feature = "gui-tests")]
    fn focus_label(tree: &egui::accesskit::TreeUpdate) -> Option<&str> {
        tree.nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .and_then(|(_, n)| n.label())
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn history_modal_keyboard_cycle_escape_and_reopen() -> anyhow::Result<()> {
        for variation in [false, true] {
            let ctx = kit::test_support::context();
            ctx.enable_accesskit();
            let mut app = Workspace::default();
            app.sync_document(false)?;
            app.simulations.show = true;
            app.simulations.selected = Some(1);
            for _ in 0..2 {
                if variation {
                    app.simulations.variation = Some(1);
                } else {
                    app.simulations.delete = Some(1);
                }
                keyboard_frame(&mut app, &ctx, vec![]);
                let tree = keyboard_frame(&mut app, &ctx, vec![]);
                let safe = if variation {
                    "Cancel variation"
                } else {
                    "Keep simulation"
                };
                assert_eq!(focus_label(&tree), Some(safe));
                assert!(tree
                    .nodes
                    .iter()
                    .any(|(_, n)| n.label() == Some("Simulation name")));
                for reverse in [false, true] {
                    let labels = if variation {
                        if reverse {
                            vec!["Create named variation", "Variation name", safe]
                        } else {
                            vec!["Variation name", "Create named variation", safe]
                        }
                    } else {
                        vec!["Delete simulation permanently", safe]
                    };
                    for label in labels {
                        let tree = keyboard_tap(
                            &mut app,
                            &ctx,
                            egui::Key::Tab,
                            if reverse {
                                egui::Modifiers::SHIFT
                            } else {
                                egui::Modifiers::NONE
                            },
                        );
                        assert_eq!(focus_label(&tree), Some(label));
                    }
                }
                let tree = keyboard_tap(&mut app, &ctx, egui::Key::Escape, egui::Modifiers::NONE);
                assert!(app.simulations.variation.is_none() && app.simulations.delete.is_none());
                assert_eq!(focus_label(&tree), Some("File"));
            }
        }
        Ok(())
    }
    /// Viewing retained results from Simulation history shows Results: a
    /// branch with no panel selected in the Design study tree (the Note)
    /// does not stay selected over it.
    #[test]
    fn viewing_retained_results_selects_the_results_branch() -> anyhow::Result<()> {
        use crate::study_tree::Branch;
        let mut app = Workspace {
            case: "case".into(),
            ..Default::default()
        };
        app.navigate(Route::Setup(super::super::GEOMETRY));
        app.select_branch(Branch::Note);
        assert_eq!(app.selected_branch(), Branch::Note);
        app.finish_history_work(HistoryCompletion::Results {
            id: 1,
            root: crate::test_dirs::tempdir()?,
            source: "run 1".into(),
        });
        assert_eq!(app.stage, super::super::RESULTS);
        assert_eq!(app.selected_branch(), Branch::Results);
        Ok(())
    }
    #[test]
    fn malformed_captured_domain_is_rejected_without_mutation() -> anyhow::Result<()> {
        let mut app = Workspace::default();
        app.sync_document(false)?;
        let mut history = History::default();
        let scenario = history.add_scenario("Live", serde_json::json!({}))?;
        let mut captured = history.scenarios()[&scenario].clone();
        captured.setup = serde_json::json!({"domain_enabled":"invalid"});
        let id = history.record(
            scenario,
            captured,
            "Captured",
            Status::Completed,
            "fixture",
            Default::default(),
        )?;
        history.save_to(app.documents.document.as_mut().unwrap())?;
        let before = app.documents.document.as_ref().unwrap().manifest().clone();
        let case = app.case.clone();
        assert!(Workspace::prepare_history(
            app.documents.document.as_ref().unwrap(),
            &mut app.case,
            None
        )
        .is_err());
        assert_eq!(app.case, case);
        app.simulations.history = history.clone();
        app.simulations.scenario = Some(scenario);
        assert!(app.create_variation(id, "Rejected").is_err());
        assert_eq!(app.simulations.history, history);
        assert_eq!(app.documents.document.as_ref().unwrap().manifest(), &before);
        let new = history.create_variation(id, "Rejected worker")?;
        assert!(prepare_activation(
            app.documents.document.as_mut().unwrap(),
            &history,
            new,
            "",
            ""
        )
        .is_err());
        assert_eq!(app.documents.document.as_ref().unwrap().manifest(), &before);
        Ok(())
    }
    // Needs the kit's offscreen test context.
    #[cfg(feature = "gui-tests")]
    #[test]
    fn uncertain_cleanup_retains_scenario_case_after_workspace_drop() -> anyhow::Result<()> {
        let parent = crate::test_dirs::tempdir()?;
        let root = tempfile::tempdir_in(parent.path())?;
        let path = root.path().to_owned();
        std::fs::write(path.join(".fluidcraft.lock"), "owned process")?;
        std::fs::write(path.join("partial"), "evidence")?;
        let mut app = Workspace {
            case: path.to_string_lossy().into_owned(),
            ..Default::default()
        };
        app.simulations.cases.insert(1, root);
        app.finish_terminal(
            &kit::test_support::context(),
            Err(JobFailure::CleanupIncomplete("fixture".into())),
        );
        drop(app);
        assert_eq!(
            std::fs::read_to_string(path.join(".fluidcraft.lock"))?,
            "owned process"
        );
        assert_eq!(std::fs::read_to_string(path.join("partial"))?, "evidence");
        Ok(())
    }
    #[test]
    fn native_geometry_editor_requires_review_without_changing_retained_evidence(
    ) -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let source = root.path().join("source.step");
        std::fs::write(&source, b"original geometry")?;
        let mut app = Workspace {
            geometry: source.to_string_lossy().into_owned(),
            ..Default::default()
        };
        app.sync_document(true)?;
        app.history_start()?;
        app.history_finish(Status::Completed)?;
        wait_history(&mut app)?;
        let sim = app.simulations.selected.unwrap();
        let original = app.simulations.scenario.unwrap();
        let evidence = app.simulations.history.simulations()[&sim].clone();
        let original_setup = app.simulations.history.scenarios()[&original].clone();
        app.create_variation(sim, "Replacement")?;
        wait_history(&mut app)?;
        let variation = app.simulations.scenario.unwrap();
        for change_path in [true, false] {
            if change_path {
                app.edit_geometry(source.to_string_lossy().into_owned(), app.scale);
            } else {
                app.edit_geometry(app.geometry.clone(), 0.001);
            }
            assert!(app.geometry_review_pending());
            assert_eq!(app.simulations.geometry_review, [false; 3]);
            let mesh = || Command::Mesh {
                path: "unused".into(),
            };
            app.start(mesh());
            assert!(app.job.is_none() && !app.documents.persisting());
            app.dispatch_command(mesh());
            assert!(app.job.is_none() && !app.documents.persisting());
            let solve = Command::Solve {
                path: "unused".into(),
                solver: "foamRun".into(),
                backend: fluidcraft::of::Backend::Cpu,
                parallel: 1,
            };
            app.dispatch_command(solve);
            assert!(app.job.is_none() && app.simulations.captured.is_none());
            assert!(app.history_start().is_err());
            assert!(app.complete_geometry_review().is_err());
            app.simulations.geometry_review = [true, true, false];
            assert!(app.complete_geometry_review().is_err());
            app.simulations.geometry_review = [true; 3];
            app.complete_geometry_review()?;
            wait_history(&mut app)?;
            assert!(!app.geometry_review_pending());
            app.require_geometry_review(&mesh())?;
            assert_eq!(app.simulations.history.simulations()[&sim], evidence);
            assert_eq!(
                app.simulations.history.scenarios()[&original],
                original_setup
            );
        }
        app.edit_geometry(app.geometry.clone(), 0.01);
        app.persist_history()?;
        wait_history(&mut app)?;
        assert!(
            History::load_from(app.documents.document.as_ref().unwrap())?.scenarios()[&variation]
                .needs_geometry_review
        );
        app.activate_scenario(original)?;
        wait_history(&mut app)?;
        assert!(!app.geometry_review_pending());
        app.activate_scenario(variation)?;
        wait_history(&mut app)?;
        assert!(app.geometry_review_pending());
        assert_eq!(app.simulations.geometry_review, [false; 3]);
        let mut bytes = Vec::new();
        app.documents
            .document
            .as_ref()
            .unwrap()
            .read_retained_asset(&evidence.assets()["source/geometry.step"], &mut bytes)?;
        assert_eq!(bytes, b"original geometry");
        Ok(())
    }

    #[test]
    fn geometry_review_confirmation_persists_from_clean_reopened_document() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let source = root.path().join("source.step");
        std::fs::write(&source, b"original geometry")?;
        let mut app = Workspace {
            geometry: source.to_string_lossy().into_owned(),
            ..Default::default()
        };
        app.sync_document(true)?;
        app.history_start()?;
        app.history_finish(Status::Completed)?;
        wait_history(&mut app)?;
        let simulation = app.simulations.selected.unwrap();
        let original = app.simulations.scenario.unwrap();
        let evidence = app.simulations.history.simulations()[&simulation].clone();
        let original_setup = app.simulations.history.scenarios()[&original].clone();
        app.create_variation(simulation, "Reviewed variation")?;
        wait_history(&mut app)?;
        let variation = app.simulations.scenario.unwrap();
        app.edit_geometry(app.geometry.clone(), 0.001);
        app.persist_history()?;
        wait_history(&mut app)?;
        let path = root.path().join("review.flc");
        app.documents.document.as_mut().unwrap().save(&path)?;
        app.documents.document = Some(fluidcraft::document::Document::open(
            &path,
            Default::default(),
        )?);
        app.restore_history()?;
        assert!(!app.documents.document.as_ref().unwrap().dirty());
        assert!(app.geometry_review_pending());
        assert_eq!(app.simulations.scenario, Some(variation));
        assert_eq!(app.simulations.geometry_review, [false; 3]);

        app.simulations.geometry_review = [true; 3];
        app.complete_geometry_review()?;
        wait_history(&mut app)?;
        let doc = app.documents.document.as_mut().unwrap();
        assert!(doc.dirty());
        assert!(!History::load_from(doc)?.scenarios()[&variation].needs_geometry_review);
        doc.save(&path)?;
        app.documents.document = Some(fluidcraft::document::Document::open(
            &path,
            Default::default(),
        )?);
        app.restore_history()?;
        assert!(!app.documents.document.as_ref().unwrap().dirty());
        assert!(!app.geometry_review_pending());
        assert_eq!(app.simulations.scenario, Some(variation));
        assert_eq!(app.simulations.history.simulations()[&simulation], evidence);
        assert_eq!(
            app.simulations.history.scenarios()[&original],
            original_setup
        );
        let mut bytes = Vec::new();
        app.documents
            .document
            .as_ref()
            .unwrap()
            .read_retained_asset(&evidence.assets()["source/geometry.step"], &mut bytes)?;
        assert_eq!(bytes, b"original geometry");
        Ok(())
    }

    #[cfg(feature = "gui-tests")]
    #[test]
    fn rendered_geometry_review_requires_all_three_controls() -> anyhow::Result<()> {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.sync_document(false)?;
        app.history_start()?;
        app.simulations.captured = None;
        app.edit_geometry("replacement.step".into(), 0.001);
        let frame = |app: &mut Workspace, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1100.0, 600.0))),
                    events,
                    ..Default::default()
                },
                |ui| app.geometry_review_ui(ui),
            );
            output.textures_delta.clear();
            output
        };
        let labels = [
            "Domain reviewed: current geometry, scale and fluid envelope",
            "Boundary conditions reviewed: current patch names and conditions",
            "Mesh reviewed: current dictionaries; old mesh discarded or regenerated",
            "Confirm domain, boundary and mesh review",
        ];
        for (index, label) in labels.iter().enumerate() {
            let _ = frame(&mut app, vec![]);
            let output = frame(&mut app, vec![]);
            let tree = output.platform_output.accesskit_update.unwrap();
            let node = tree
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some(*label))
                .unwrap()
                .1
                .clone();
            let bounds = node.bounds().unwrap();
            let point = pos2(
                (bounds.x0 + bounds.x1) as f32 / 2.0,
                (bounds.y0 + bounds.y1) as f32 / 2.0,
            );
            for pressed in [true, false] {
                let _ = frame(
                    &mut app,
                    vec![
                        egui::Event::PointerMoved(point),
                        egui::Event::PointerButton {
                            pos: point,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
            assert_eq!(app.geometry_review_pending(), index < 3);
            if index < 3 {
                assert!(app.simulations.geometry_review[index]);
            }
        }
        wait_history(&mut app)?;
        Ok(())
    }

    #[cfg(feature = "gui-tests")]
    #[test]
    fn history_worker_keyboard_continuation() -> anyhow::Result<()> {
        for outcome in 0..5 {
            let failure = outcome == 1;
            let ctx = kit::test_support::context();
            ctx.enable_accesskit();
            let mut app = Workspace::default();
            app.sync_document(false)?;
            app.simulations.show = true;
            app.simulations.selected = Some(1);
            keyboard_frame(&mut app, &ctx, vec![]);
            keyboard_frame(&mut app, &ctx, vec![]);
            let mut found = false;
            for _ in 0..60 {
                if focus_label(&keyboard_tap(
                    &mut app,
                    &ctx,
                    egui::Key::Tab,
                    egui::Modifiers::NONE,
                )) == Some("Rename simulation")
                {
                    found = true;
                    break;
                }
            }
            assert!(found, "rename must be keyboard reachable");
            let focus = ctx.memory(|m| m.focused());
            // Hold a real persistence worker across multiple disabled renders.
            let (tx, rx) = std::sync::mpsc::channel();
            app.start_history_work(move |_| {
                rx.recv()?;
                anyhow::ensure!(!failure, "injected history failure");
                Ok(HistoryCompletion::Persisted)
            })?;
            // The real render captures before disabled controls surrender focus.
            assert!(focus.is_some());
            for _ in 0..3 {
                keyboard_frame(&mut app, &ctx, vec![]);
            }
            // Focus stays on the disabled control instead of falling to the window.
            assert_eq!(ctx.memory(|m| m.focused()), focus);
            if outcome == 2 {
                ctx.memory_mut(|m| m.request_focus(app.commands_focus.unwrap()));
                keyboard_frame(&mut app, &ctx, vec![]);
                assert!(app.simulations.worker_focus.is_none());
            } else if outcome >= 3 {
                if outcome == 3 {
                    app.simulations.variation = Some(1);
                } else {
                    app.simulations.delete = Some(1);
                }
                keyboard_frame(&mut app, &ctx, vec![]);
            }
            tx.send(())?;
            wait_history(&mut app)?;
            let tree = keyboard_frame(&mut app, &ctx, vec![]);
            if outcome == 2 {
                assert_eq!(focus_label(&tree), Some("File"));
                continue;
            } else if outcome >= 3 {
                assert_eq!(
                    focus_label(&tree),
                    Some(if outcome == 3 {
                        "Cancel variation"
                    } else {
                        "Keep simulation"
                    })
                );
                continue;
            }
            assert_eq!(focus_label(&tree), Some("Rename simulation"));
            assert_eq!(
                focus_label(&keyboard_tap(
                    &mut app,
                    &ctx,
                    egui::Key::Tab,
                    egui::Modifiers::NONE
                )),
                Some("View retained results")
            );
        }
        Ok(())
    }

    #[cfg(feature = "gui-tests")]
    #[test]
    fn history_mutations_keep_keyboard_handoff() -> anyhow::Result<()> {
        for action in 0..4 {
            let ctx = kit::test_support::context();
            ctx.enable_accesskit();
            let mut app = Workspace::default();
            app.sync_document(false)?;
            app.history_start()?;
            app.history_finish(Status::Completed)?;
            wait_history(&mut app)?;
            let id = *app.simulations.history.simulations().keys().next().unwrap();
            app.simulations.show = true;
            app.simulations.selected = Some(id);
            app.simulations.name = "Renamed by keyboard".into();
            keyboard_frame(&mut app, &ctx, vec![]);
            keyboard_frame(&mut app, &ctx, vec![]);
            let label = match action {
                0 => "Rename simulation",
                1 | 3 => "Create variation…",
                _ => "Delete retained simulation…",
            };
            let mut found = false;
            for _ in 0..60 {
                if focus_label(&keyboard_tap(
                    &mut app,
                    &ctx,
                    egui::Key::Tab,
                    egui::Modifiers::NONE,
                )) == Some(label)
                {
                    found = true;
                    break;
                }
            }
            assert!(found);
            keyboard_tap(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
            if action != 0 {
                if action == 1 {
                    app.simulations.variation_name = "Keyboard variation".into();
                }
                keyboard_tap(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::SHIFT);
                keyboard_tap(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
            }
            wait_history(&mut app)?;
            keyboard_frame(&mut app, &ctx, vec![]);
            let mut tree = keyboard_frame(&mut app, &ctx, vec![]);
            // A slow worker may finish outside the tapped frames; the
            // two-frame commands handoff then completes on later frames.
            for _ in 0..2 {
                if app.restore_commands_focus == 0 {
                    break;
                }
                tree = keyboard_frame(&mut app, &ctx, vec![]);
            }
            if action == 3 {
                assert!(app.simulations.variation.is_some());
                assert!(!app.simulations.error.is_empty());
                assert_eq!(focus_label(&tree), Some("Create named variation"));
                keyboard_tap(&mut app, &ctx, egui::Key::Escape, egui::Modifiers::NONE);
                continue;
            }
            if action == 0 {
                assert_eq!(
                    app.simulations.history.simulations()[&id].name(),
                    "Renamed by keyboard"
                );
                assert_eq!(focus_label(&tree), Some("Rename simulation"));
            } else {
                assert_eq!(focus_label(&tree), Some("File"));
                assert!(app.simulations.variation.is_none() && app.simulations.delete.is_none());
                if action == 1 {
                    assert_eq!(app.simulations.history.scenarios().len(), 2);
                } else {
                    assert!(app.simulations.history.simulations().is_empty());
                }
            }
        }
        Ok(())
    }

    fn wait_history(app: &mut Workspace) -> anyhow::Result<()> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while app.documents.persisting() {
            anyhow::ensure!(std::time::Instant::now() < deadline, "history timeout");
            app.poll_persistence(&egui::Context::default());
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        anyhow::ensure!(app.documents.document.is_some(), "document lost");
        Ok(())
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn recovery_does_not_interrupt_history_windows() -> anyhow::Result<()> {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.sync_document(false)?;
        app.simulations.show = true;
        app.simulations.variation = Some(1);
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1280.0, 800.0))),
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        output.textures_delta.clear();
        let mut output = ctx.run_ui(Default::default(), |ui| app.render(ui));
        output.textures_delta.clear();
        assert!(
            !app.documents.persisting(),
            "automatic recovery interrupted history"
        );
        let tree = output.platform_output.accesskit_update.unwrap();
        for title in ["Simulation history", "Create variation"] {
            assert!(
                tree.nodes.iter().any(|(_, n)| n.label() == Some(title)),
                "missing {title}"
            );
        }
        assert!(app.documents.document.as_ref().unwrap().dirty());
        Ok(())
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn busy_history_windows_remain_visible_and_inert() -> anyhow::Result<()> {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.sync_document(false)?;
        app.simulations.show = true;
        app.simulations.variation = Some(1);
        let (tx, rx) = std::sync::mpsc::channel();
        app.start_history_work(move |_| {
            rx.recv()?;
            Ok(HistoryCompletion::Persisted)
        })?;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1280.0, 800.0))),
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        output.textures_delta.clear();
        let mut output = ctx.run_ui(Default::default(), |ui| app.render(ui));
        output.textures_delta.clear();
        let tree = output.platform_output.accesskit_update.unwrap();
        keyboard_tap(&mut app, &ctx, egui::Key::Escape, egui::Modifiers::NONE);
        assert!(
            app.simulations.variation.is_some(),
            "Escape bypassed the worker lock"
        );
        tx.send(())?;
        for title in ["Simulation history", "Create variation"] {
            assert!(
                tree.nodes.iter().any(|(_, n)| n.label() == Some(title)),
                "missing {title}"
            );
        }
        let create = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some("Create named variation"))
            .unwrap();
        assert!(create.1.is_disabled());
        wait_history(&mut app)?;
        Ok(())
    }
    #[test]
    fn blocked_dispatch_validation_cancellation_and_failure_never_launch() -> anyhow::Result<()> {
        for outcome in 0..3 {
            let mut app = Workspace::default();
            app.sync_document(true)?;
            app.history_start()?;
            let (tx, rx) = std::sync::mpsc::channel();
            app.start_history_work(move |_| {
                rx.recv()?;
                if outcome == 1 {
                    anyhow::bail!("injected validation failure");
                }
                if outcome == 2 {
                    panic!("injected validation panic");
                }
                Ok(HistoryCompletion::Dispatch(Command::Check))
            })?;
            app.documents.validating_dispatch = true;
            assert!(!app.case_editable());
            if outcome == 0 {
                app.cancel_pending_dispatch();
                assert!(app.simulations.captured.is_none());
            }
            tx.send(())?;
            wait_history(&mut app)?;
            assert!(app.job.is_none());
            assert!(app.simulations.captured.is_none());
            assert!(!app.documents.validating_dispatch);
            assert!(app.simulations.history.simulations().is_empty());
        }
        Ok(())
    }
    #[test]
    fn cleared_run_variation_has_no_source_but_older_run_retains_source() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let source = root.path().join("source.step");
        std::fs::write(&source, "source A")?;
        let mut app = Workspace {
            geometry: source.to_string_lossy().into_owned(),
            ..Default::default()
        };
        app.sync_document(true)?;
        app.history_start()?;
        app.history_finish(Status::Completed)?;
        wait_history(&mut app)?;
        let old = app.simulations.selected.unwrap();
        app.geometry.clear();
        app.start_capture(documents::CaptureNext::Dispatch(Command::Check))?;
        // Exercise async capture without starting an external tool.
        app.cancel_pending_dispatch();
        wait_history(&mut app)?;
        app.history_start()?;
        app.start_capture(documents::CaptureNext::Terminal(Ok(())))?;
        wait_history(&mut app)?;
        let cleared = app.simulations.selected.unwrap();
        assert_ne!(old, cleared);
        assert!(!app.simulations.history.simulations()[&cleared]
            .assets()
            .contains_key("source/geometry.step"));
        app.create_variation(cleared, "Without geometry")?;
        wait_history(&mut app)?;
        assert!(app.geometry.is_empty());
        assert!(!app
            .documents
            .document
            .as_ref()
            .unwrap()
            .manifest()
            .assets
            .contains_key("source/geometry.step"));
        let mut bytes = Vec::new();
        app.documents
            .document
            .as_ref()
            .unwrap()
            .read_retained_asset(
                &app.simulations.history.simulations()[&old].assets()["source/geometry.step"],
                &mut bytes,
            )?;
        assert_eq!(bytes, b"source A");
        Ok(())
    }
    #[test]
    fn history_payload_worker_is_exclusive_and_keeps_failed_variation_dialog() -> anyhow::Result<()>
    {
        let root = crate::test_dirs::tempdir()?;
        std::fs::create_dir(root.path().join("system"))?;
        std::fs::write(root.path().join("system/controlDict"), "original")?;
        let mut app = Workspace {
            case: root.path().to_string_lossy().into_owned(),
            ..Default::default()
        };
        app.sync_document(true)?;
        app.history_start()?;
        app.persist_history()?;
        wait_history(&mut app)?;
        app.history_finish(Status::Completed)?;
        wait_history(&mut app)?;
        let id = app.simulations.selected.unwrap();
        app.select_simulation_results(id)?;
        assert!(app.documents.document.is_none());
        assert!(!app.case_editable());
        assert!(app.rename_simulation(id, "lost").is_err());
        assert!(app.create_variation(id, "lost").is_err());
        assert!(app.sync_document(false).is_err());
        wait_history(&mut app)?;
        assert!(
            app.status.starts_with("Viewing retained results — "),
            "{}",
            app.status
        );
        let source = app.simulations.source.clone();
        let result = app.result_case().to_owned();
        let before = app.simulations.history.clone();
        let case = app.case.clone();
        app.materials.environment.temperature_k = 345.0;
        app.geometry = root
            .path()
            .join("missing.step")
            .to_string_lossy()
            .into_owned();
        app.simulations.variation = Some(id);
        // Corrupt retained source descriptor; validation must fail inside the worker.
        let original_doc = app.documents.document.take().unwrap();
        app.documents.document = Some(fluidcraft::document::Document::new(
            "missing payloads",
            Default::default(),
        )?);
        app.create_variation(id, "Failed copy")?;
        assert_eq!(app.simulations.history, before);
        wait_history(&mut app)?;
        assert!(app.documents.capture_failed);
        assert_eq!(app.simulations.history, before);
        assert_eq!(app.simulations.variation, Some(id));
        assert_eq!(app.materials.environment.temperature_k, 345.0);
        assert_eq!(app.case, case);
        assert_eq!(app.simulations.source, source);
        assert_eq!(app.result_case(), result);
        app.documents.document = Some(original_doc);
        app.geometry.clear();
        app.create_variation(id, "Successful copy")?;
        wait_history(&mut app)?;
        assert!(app.simulations.variation.is_none());
        let original = before.scenarios().keys().next().unwrap();
        assert_eq!(
            app.simulations.history.scenarios()[original].setup["temperature"],
            345.0
        );
        assert_eq!(app.simulations.source, source);
        Ok(())
    }
    #[test]
    fn failed_activation_preserves_document_selection_and_live_setup() -> anyhow::Result<()> {
        let mut app = Workspace::default();
        app.sync_document(true)?;
        app.history_start()?;
        app.persist_history()?;
        wait_history(&mut app)?;
        app.history_finish(Status::Completed)?;
        wait_history(&mut app)?;
        let id = app.simulations.selected.unwrap();
        let original = app.simulations.scenario.unwrap();
        app.create_variation(id, "Other")?;
        wait_history(&mut app)?;
        let selected = app.simulations.scenario;
        app.materials.environment.temperature_k = 355.0;
        let case = app.case.clone();
        let locked = crate::test_dirs::tempdir()?;
        app.simulations
            .case_paths
            .insert(original, locked.path().to_string_lossy().into_owned());
        let _lock = fluidcraft::reports::RunLock::acquire(locked.path())?;
        app.activate_scenario(original)?;
        wait_history(&mut app)?;
        assert!(app.documents.capture_failed);
        assert_eq!(app.simulations.scenario, selected);
        assert_eq!(app.materials.environment.temperature_k, 355.0);
        assert_eq!(app.case, case);
        let mut selection = Vec::new();
        app.documents
            .document
            .as_ref()
            .unwrap()
            .read_asset("analysis/active-scenario.json", &mut selection)?;
        assert_eq!(serde_json::from_slice::<Option<u64>>(&selection)?, selected);
        Ok(())
    }
    #[test]
    fn failed_retained_selection_does_not_fall_back_to_mutable_case() -> anyhow::Result<()> {
        let mut app = Workspace {
            case: "mutable-case".into(),
            ..Default::default()
        };
        app.sync_document(true)?;
        assert!(app.select_simulation_results(u64::MAX).is_err());
        assert_ne!(app.result_case(), app.case);
        assert!(app.status.starts_with("Retained results unavailable"));
        app.detail = "stale report".into();
        app.inspect();
        assert!(app.detail.is_empty());
        assert_eq!(app.status, "Results source unavailable");
        app.simulations.clear_results();
        assert_eq!(app.result_case(), app.case);
        Ok(())
    }
    #[test]
    fn busy_actions_and_missing_sources_leave_history_unchanged() -> anyhow::Result<()> {
        let mut app = Workspace::default();
        assert!(app.persist_history().is_err());
        app.sync_document(true)?;
        app.history_start()?;
        app.persist_history()?;
        wait_history(&mut app)?;
        app.history_finish(Status::Completed)?;
        wait_history(&mut app)?;
        let id = app.simulations.selected.unwrap();
        let scenario = app.simulations.scenario.unwrap();
        let before = app.simulations.history.clone();
        let case = app.case.clone();
        for busy in 0..4 {
            let (_tx, rx) = std::sync::mpsc::channel();
            match busy {
                0 => app.simulations.template_picker = Some(rx),
                1 => app.closing = true,
                2 => app.recovery = Some("pending cleanup".into()),
                _ => app.preview_read = Some(std::sync::mpsc::channel().1),
            }
            assert!(app.rename_simulation(id, "lost rename").is_err());
            assert!(app.delete_simulation(id).is_err());
            assert!(app.activate_scenario(scenario).is_err());
            assert!(app.create_variation(id, "lost variation").is_err());
            assert!(app.select_simulation_results(id).is_err());
            assert_eq!(app.simulations.history, before);
            assert_eq!(app.case, case);
            app.simulations.template_picker = None;
            app.closing = false;
            app.recovery = None;
            app.preview_read = None;
        }
        assert!(app.create_variation(u64::MAX, "missing").is_err());
        assert!(app.activate_scenario(u64::MAX).is_err());
        assert_eq!(app.simulations.history, before);
        app.simulations.variation = Some(id);
        app.delete_simulation(id)?;
        assert!(app.simulations.variation.is_none());
        assert!(app.create_variation(id, "deleted").is_err());
        Ok(())
    }
    #[test]
    fn metadata_persistence_does_not_capture_locked_case() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let mut app = Workspace {
            case: root.path().to_string_lossy().into(),
            ..Default::default()
        };
        app.sync_document(true)?;
        app.history_start()?;
        app.persist_history()?;
        wait_history(&mut app)?;
        let _lock = fluidcraft::reports::RunLock::acquire(root.path())?;
        app.persist_history()?;
        wait_history(&mut app)?;
        assert!(capture_scenarios(
            app.documents.document.as_mut().unwrap(),
            &app.simulations.case_paths,
            &CaseFolders::new()
        )
        .is_err());
        Ok(())
    }
    #[test]
    fn variation_isolated_and_old_results_stay_bound() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        for (name, value) in [
            ("system/controlDict", "setup"),
            ("constant/polyMesh/points", "mesh"),
            ("0/U", "initial"),
            ("1/p", "original output"),
        ] {
            let path = root.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap())?;
            std::fs::write(path, value)?;
        }
        let mut app = Workspace {
            case: root.path().to_string_lossy().into_owned(),
            ..Default::default()
        };
        app.sync_document(true)?;
        app.history_start()?;
        app.persist_history()?;
        wait_history(&mut app)?;
        app.history_finish(Status::Completed)?;
        wait_history(&mut app)?;
        let id = app.simulations.selected.unwrap();
        let original = app.case.clone();
        app.select_simulation_results(id)?;
        wait_history(&mut app)?;
        assert!(
            app.status.starts_with("Viewing retained results — "),
            "{}",
            app.status
        );
        let source = app.simulations.source.clone();
        let result = app.result_case().to_owned();
        let original_simulation = app.simulations.history.simulations()[&id].clone();
        app.create_variation(id, "Changed temperature")?;
        wait_history(&mut app)?;
        app.domain.enabled = true;
        app.domain.setup.envelope_max = [2., 1., 1.];
        app.domain.setup.inlet_velocity = [0.25, 0., 0.];
        assert_ne!(app.case, original);
        assert!(!std::path::Path::new(&app.case).join("1/p").exists());
        app.materials.environment.temperature_k = 330.0;
        app.persist_history()?;
        wait_history(&mut app)?;
        assert_eq!(app.simulations.source, source);
        assert_eq!(app.result_case(), result);
        assert_eq!(
            app.simulations.history.simulations()[&id]
                .configuration()
                .setup["temperature"],
            293.15
        );
        app.simulations
            .history
            .rename_simulation(id, "Reference run")?;
        app.persist_history()?;
        wait_history(&mut app)?;
        let saved = crate::test_dirs::tempdir()?;
        let file = saved.path().join("history.flc");
        app.documents.document.as_mut().unwrap().save(&file)?;
        let reopened = fluidcraft::document::Document::open(&file, Default::default())?;
        let history = History::load_from(&reopened)?;
        assert_eq!(history.simulations()[&id].name(), "Reference run");
        assert_eq!(
            history.simulations()[&id].configuration(),
            original_simulation.configuration()
        );
        assert_eq!(
            history.simulations()[&id].assets(),
            original_simulation.assets()
        );
        let varied = &history.scenarios()[&app.simulations.scenario.unwrap()].setup;
        let restored = super::super::domain_editor::Editor::from_metadata(varied)?;
        assert!(restored.enabled);
        assert_eq!(restored.setup.envelope_max, [2., 1., 1.]);
        assert_eq!(restored.setup.inlet_velocity, [0.25, 0., 0.]);
        assert_eq!(
            std::fs::read_to_string(std::path::Path::new(&result).join("1/p"))?,
            "original output"
        );
        Ok(())
    }
    #[test]
    fn template_export_contains_setup_without_results_or_history() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        std::fs::create_dir_all(root.path().join("1"))?;
        std::fs::write(root.path().join("1/p"), "output")?;
        let mut app = Workspace {
            case: root.path().to_string_lossy().into_owned(),
            materials: fluidcraft::material_library::StudyMaterials::at(320.0),
            ..Default::default()
        };
        app.sync_document(true)?;
        app.history_start()?;
        app.persist_history()?;
        wait_history(&mut app)?;
        app.history_finish(Status::Completed)?;
        wait_history(&mut app)?;
        let saved = crate::test_dirs::tempdir()?;
        let file = saved.path().join("template.flc");
        app.export_template(file.clone())?;
        wait_history(&mut app)?;
        let template = fluidcraft::document::Document::open(&file, Default::default())?;
        assert_eq!(template.manifest().setup["temperature"], 320.0);
        assert!(History::load_from(&template)?.simulations().is_empty());
        assert!(!template.manifest().assets.contains_key("case/1/p"));
        Ok(())
    }
    #[test]
    fn scenario_deletions_and_recovery_keep_correct_case() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        std::fs::create_dir_all(root.path().join("system"))?;
        std::fs::write(root.path().join("system/controlDict"), "A")?;
        let mut app = Workspace {
            case: root.path().to_string_lossy().into_owned(),
            ..Default::default()
        };
        app.sync_document(true)?;
        app.history_start()?;
        app.persist_history()?;
        wait_history(&mut app)?;
        app.history_finish(Status::Completed)?;
        wait_history(&mut app)?;
        let original = app.simulations.scenario.unwrap();
        let sim = app.simulations.selected.unwrap();
        app.create_variation(sim, "B")?;
        wait_history(&mut app)?;
        std::fs::write(
            std::path::Path::new(&app.case).join("system/controlDict"),
            "B",
        )?;
        let variation = app.simulations.scenario.unwrap();
        app.activate_scenario(original)?;
        wait_history(&mut app)?;
        std::fs::remove_file(root.path().join("system/controlDict"))?;
        app.persist_history()?;
        wait_history(&mut app)?;
        app.activate_scenario(variation)?;
        wait_history(&mut app)?;
        let saved = crate::test_dirs::tempdir()?;
        let path = saved.path().join("recovery.flc");
        capture_scenarios(
            app.documents.document.as_mut().unwrap(),
            &app.simulations.case_paths,
            &CaseFolders::new(),
        )?;
        app.documents
            .document
            .as_mut()
            .unwrap()
            .save_snapshot(&path)?;
        app.documents.document = Some(fluidcraft::document::Document::open(
            &path,
            Default::default(),
        )?);
        app.restore_history()?;
        assert_eq!(
            std::fs::read_to_string(std::path::Path::new(&app.case).join("system/controlDict"))?,
            "B"
        );
        app.activate_scenario(original)?;
        wait_history(&mut app)?;
        assert!(!std::path::Path::new(&app.case)
            .join("system/controlDict")
            .exists());
        Ok(())
    }
}
