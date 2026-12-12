//! Stage completion (#100) and applying setup edits to the open case (#104).
//!
//! Each panel has a completion state, shown on its branch of the Design
//! study tree (#146). A later stage names what an earlier one is missing. Setting edits are written to the
//! open case's files shortly after they stop changing, on a worker thread;
//! the mesh and results are kept and marked stale, never deleted.
use super::{
    accessibility, Workspace, BOUNDARY_CONDITIONS, GEOMETRY, MESH, PHYSICS, RESULTS, SOLVE, STAGES,
};
use eframe::egui;
use fluidcraft::case_update::{self, CaseSettings, CaseUpdate};
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

/// How long settings must stay unchanged before the case files are updated,
/// so dragging a value writes the case once, not every frame.
pub(super) const SETTLE: Duration = Duration::from_millis(400);
/// A case-file update blocked by the case lock is tried again after this,
/// doubling up to [`RETRY_MAX`].
const RETRY_FIRST: Duration = Duration::from_millis(250);
const RETRY_MAX: Duration = Duration::from_secs(8);
/// The status while a case update waits for the case lock.
const BUSY: &str = "The case is busy with another operation;";

/// The wait before the next try after `last` (none yet: the first wait).
fn next_retry_wait(last: Option<Duration>) -> Duration {
    last.map_or(RETRY_FIRST, |wait| (wait * 2).min(RETRY_MAX))
}

/// What Geometry needs once its model and settings are ready.
pub(super) const CREATE_CASE: &str = "Create the case.";
/// What Solve needs once everything before it, the mesh too, is ready.
pub(super) const START_SOLVE: &str = "Start the simulation.";
/// What Results needs before there are any.
pub(super) const SOLVE_FIRST: &str = "Solve the case first.";

/// How often the case directory is looked at for its mesh and results.
const DISK_CHECK: Duration = Duration::from_secs(1);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum State {
    Complete,
    Missing(String),
    /// An earlier change affects this stage: check it.
    Review(String),
    /// The stage's output is out of date: run it again.
    Rerun(String),
    /// Results from an earlier setup, kept.
    Stale(String),
}

/// Stage marks that outlive a frame, saved with the document's view.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Marks {
    /// Stages an earlier change affects (a flow-type change: Geometry and
    /// Boundary conditions), until the user has been on them.
    pub(super) review: BTreeSet<usize>,
    /// The case files changed after the mesh was generated.
    pub(super) mesh_stale: bool,
    /// The case files changed after the case was solved.
    pub(super) results_stale: bool,
    /// The flow type the stages were set up for before the first change
    /// that marked them for review: going back to it clears the marks.
    pub(super) flow_before_review: Option<bool>,
}

impl Marks {
    pub(super) fn value(&self) -> serde_json::Value {
        serde_json::json!({
            "review": self.review,
            "mesh_stale": self.mesh_stale,
            "results_stale": self.results_stale,
            "flow_before_review": self.flow_before_review,
        })
    }
    pub(super) fn from_value(value: &serde_json::Value) -> Self {
        Self {
            review: value["review"]
                .as_array()
                .map(|stages| {
                    stages
                        .iter()
                        .filter_map(serde_json::Value::as_u64)
                        .map(|s| s as usize)
                        .filter(|s| *s < STAGES.len())
                        .collect()
                })
                .unwrap_or_default(),
            mesh_stale: value["mesh_stale"].as_bool().unwrap_or(false),
            results_stale: value["results_stale"].as_bool().unwrap_or(false),
            flow_before_review: value["flow_before_review"].as_bool(),
        }
    }
}

/// What the case directory holds, looked at no more than once a second.
#[derive(Default)]
pub(super) struct Disk {
    checked: Option<(String, Instant)>,
    pub(super) created: bool,
    pub(super) mesh: bool,
    pub(super) results: bool,
    /// Another Scenario of the study has results: the study's length
    /// units are locked (#148).
    pub(super) study_results: bool,
}

/// The settings that decide the case files, as compared between frames.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Fingerprint {
    case: String,
    settings: String,
    /// Geometry and region names: a change needs the fluid region again.
    regions: String,
}

/// The open case's files against the settings.
#[derive(Default)]
pub(super) struct CaseSync {
    /// The settings the case files were last written with (or, before the
    /// case exists, the current ones).
    applied: Option<Fingerprint>,
    /// The settings last seen, and when they last changed.
    seen: Option<(Fingerprint, Instant)>,
    /// Settings whose update failed; not retried until they change.
    failed: Option<Fingerprint>,
    running: Option<(
        Fingerprint,
        std::sync::mpsc::Receiver<anyhow::Result<CaseUpdate>>,
    )>,
    /// Why the case files could not be updated.
    pub(super) error: Option<String>,
    /// The case lock was busy: when to try again, and the wait used.
    retry: Option<(Instant, Duration)>,
}

impl Workspace {
    /// The case directory has the files Fluidcraft creates.
    pub(super) fn case_created(&self) -> bool {
        !self.case.is_empty() && case_update::is_created(std::path::Path::new(&self.case))
    }

    pub(super) fn refresh_disk(&mut self) {
        let now = Instant::now();
        if self
            .disk
            .checked
            .as_ref()
            .is_some_and(|(case, at)| *case == self.case && now - *at < DISK_CHECK)
        {
            return;
        }
        let case = std::path::Path::new(&self.case);
        let some = !self.case.is_empty();
        self.disk.created = some && case_update::is_created(case);
        self.disk.mesh = some && case.join("constant/polyMesh/boundary").is_file();
        self.disk.results = some && case_update::has_results(case);
        self.disk.study_results = self.documents.study.as_ref().is_some_and(|(study, root)| {
            study.designs.iter().any(|design| {
                design.scenarios.iter().any(|scenario| {
                    let folder = root.join(&design.folder).join(&scenario.folder);
                    folder != case && case_update::has_results(&folder)
                })
            })
        });
        self.disk.checked = Some((self.case.clone(), now));
    }

    /// Look at the case directory again on the next frame.
    pub(super) fn recheck_disk(&mut self) {
        self.disk.checked = None;
    }

    /// What is missing from a stage before it is complete, if anything.
    fn missing(&self, stage: usize) -> Option<String> {
        match stage {
            GEOMETRY => {
                if self.case.trim().is_empty() {
                    Some("Start a study with File → New.".into())
                } else if let Some(blocker) = self
                    .domain
                    .internal()
                    .then(|| self.internal_flow_blocker(false))
                    .flatten()
                {
                    Some(blocker)
                } else if !self.geometry.is_empty() && !self.preview_ready() {
                    Some("Preview the geometry.".into())
                } else if !self.domain.internal() && !self.domain.valid(self.preview_bounds()) {
                    Some("Fix the External volume.".into())
                } else {
                    None
                }
            }
            PHYSICS => self.materials_missing(),
            BOUNDARY_CONDITIONS => match &self.domain.setup.internal {
                // The External volume's faces (#182): flow coming in and a
                // pressure condition, and each face's own values.
                _ if !self.domain.internal() => self.domain.setup.faces.validate().err().map(|e| {
                    let text = e.to_string();
                    let prefix = format!("{}: ", STAGES[BOUNDARY_CONDITIONS]);
                    text.strip_prefix(&prefix)
                        .map_or(text.clone(), str::to_owned)
                }),
                Some(flow) if flow.boundaries.is_empty() => {
                    Some("Import a model in Geometry first.".into())
                }
                Some(_) if self.waiting_missing().is_some() => self.waiting_missing(),
                // Said once, under the branch's own name.
                Some(flow) => flow.validate().err().map(|e| {
                    let text = e.to_string();
                    let prefix = format!("{}: ", STAGES[BOUNDARY_CONDITIONS]);
                    text.strip_prefix(&prefix)
                        .map_or(text.clone(), str::to_owned)
                }),
                None => None,
            },
            MESH if !self.disk.created => Some("Create the case in Geometry.".into()),
            MESH if !self.disk.mesh => Some("Generate the mesh.".into()),
            SOLVE | RESULTS if !self.disk.mesh && !self.disk.results => {
                Some("Generate the mesh first.".into())
            }
            SOLVE if !self.disk.results => Some(START_SOLVE.into()),
            RESULTS if !self.disk.results => Some(SOLVE_FIRST.into()),
            _ => None,
        }
    }

    pub(super) fn stage_state(&self, stage: usize) -> State {
        if self.marks.review.contains(&stage) {
            let check = match stage {
                GEOMETRY => "The flow type changed: check the geometry and its named regions.",
                _ => "The flow type changed: check each boundary condition.",
            };
            // What the stage still misses is said too, not hidden by the review.
            return State::Review(match self.missing(stage) {
                Some(missing) => format!("{check} {missing}"),
                None => check.into(),
            });
        }
        let mesh_stale = self.marks.mesh_stale && self.disk.mesh;
        // One test for staleness, shared with the solve confirmation (#202).
        let results_stale = self.results_stale();
        match stage {
            MESH if self.disk.created && mesh_stale => {
                return State::Rerun(
                    "The mesh settings or geometry changed: generate the mesh again.".into(),
                )
            }
            SOLVE if results_stale => {
                return State::Rerun(
                    "The setup changed after the last solve: solve again.".into(),
                )
            }
            RESULTS if results_stale => {
                return State::Stale(
                    "These results come from an earlier setup. They are kept; solve again to update them.".into(),
                )
            }
            _ => {}
        }
        self.missing(stage).map_or(State::Complete, State::Missing)
    }

    /// What earlier stages still miss, one line each, named by stage.
    pub(super) fn earlier_missing(&self, stage: usize) -> Vec<String> {
        (0..stage.min(MESH))
            .filter_map(|earlier| {
                self.missing(earlier)
                    .map(|why| format!("{} is incomplete: {why}", STAGES[earlier]))
            })
            .collect()
    }

    /// The current stage's own state and what earlier stages miss, above its
    /// controls. Reruns and stale results are said, not hidden.
    pub(super) fn stage_notice(&mut self, ui: &mut egui::Ui) {
        if let Some(error) = &self.sync.error {
            let text = format!("The case files could not be updated: {error}");
            let response = ui.colored_label(egui::Color32::LIGHT_RED, &text);
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.set_role(egui::accesskit::Role::Alert);
                node.set_label(text);
            });
        }
        match self.stage_state(self.stage) {
            State::Review(why) | State::Rerun(why) | State::Stale(why) => {
                accessibility::status(ui, &why);
            }
            _ => {}
        }
        for line in self.earlier_missing(self.stage) {
            ui.label(line);
        }
    }

    /// The settings the case files depend on.
    pub(super) fn fingerprint(&self) -> Fingerprint {
        let internal = self.domain.internal();
        Fingerprint {
            case: self.case.clone(),
            settings: serde_json::json!({
                "setup": self.domain.selected(),
                // The generated box's faces when the size is not set (#182).
                "faces": (!self.domain.enabled).then_some(&self.domain.setup.faces),
                "layers": self.layers && !internal,
                // The fluid as the case files take it: its Local copy's
                // properties at the Environment.
                "material": self.scenario_snapshot().map(|s| (
                    s.definition.id,
                    s.temperature_k,
                    s.environment_temperature_k,
                    s.density_kg_m3,
                    s.dynamic_viscosity_pa_s,
                )),
                "initial": self.case_initial().ok(),
                "solve": self.solve_settings.settings,
            })
            .to_string(),
            regions: serde_json::json!({
                "internal": internal,
                "geometry": self.geometry,
                "scale": self.scale,
                "faces": self.face_names,
            })
            .to_string(),
        }
    }

    /// The case files now match the settings (a document opened, a case
    /// started or created): nothing to write.
    pub(super) fn settle_case_files(&mut self) {
        self.sync = Default::default();
        self.sync.applied = Some(self.fingerprint());
        self.recheck_disk();
    }

    /// Write setting edits to the open case once they settle. Called every frame.
    pub(super) fn poll_case_files(&mut self, ctx: &egui::Context) {
        self.refresh_disk();
        if let Some((_, receiver)) = &self.sync.running {
            match receiver.try_recv() {
                Ok(result) => {
                    let (fingerprint, _) = self.sync.running.take().expect("running update");
                    self.finish_case_update(fingerprint, result);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    let (fingerprint, _) = self.sync.running.take().expect("running update");
                    self.finish_case_update(
                        fingerprint,
                        Err(anyhow::anyhow!("the update stopped unexpectedly")),
                    );
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
            }
        }
        let current = self.fingerprint();
        let now = Instant::now();
        match &self.sync.seen {
            Some((seen, _)) if *seen == current => {}
            _ => self.sync.seen = Some((current.clone(), now)),
        }
        let Some(applied) = &self.sync.applied else {
            self.sync.applied = Some(current);
            return;
        };
        if *applied == current {
            return;
        }
        if self.sync.failed.as_ref() == Some(&current) {
            // Retried only when the failure was a busy case lock.
            match self.sync.retry {
                Some((at, _)) if now >= at => self.sync.failed = None,
                Some((at, _)) => {
                    ctx.request_repaint_after(at - now);
                    return;
                }
                None => return,
            }
        }
        if !self.disk.created || applied.case != current.case {
            // Nothing on disk yet: case creation uses the settings as they are.
            self.sync.applied = Some(current);
            self.sync.error = None;
            return;
        }
        let settled = self
            .sync
            .seen
            .as_ref()
            .is_some_and(|(_, since)| now - *since >= SETTLE);
        if !settled || !self.case_editable() || self.documents.persisting() {
            ctx.request_repaint_after(SETTLE);
            return;
        }
        match self.case_settings(applied, &current) {
            Ok(settings) => {
                let (sender, receiver) = std::sync::mpsc::channel();
                let case = std::path::PathBuf::from(&self.case);
                let repaint = ctx.clone();
                let spawned = std::thread::Builder::new()
                    .name("case-update".into())
                    .spawn(fluidcraft::run_log::inherit(move || {
                        let _ = sender.send(settings.apply(&case));
                        repaint.request_repaint();
                    }));
                match spawned {
                    Ok(_) => self.sync.running = Some((current, receiver)),
                    Err(error) => self.finish_case_update(current, Err(error.into())),
                }
            }
            Err(error) => self.finish_case_update(current, Err(error)),
        }
    }

    /// Wait for a running case-file update (it holds the case lock).
    pub(super) fn wait_for_case_update(&mut self) {
        if let Some((fingerprint, receiver)) = self.sync.running.take() {
            let result = receiver
                .recv()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("the update stopped unexpectedly")));
            self.finish_case_update(fingerprint, result);
        }
    }

    /// Before an operation reads the case: bring its files in line with the
    /// settings now. This always compares with the files on disk (only files
    /// whose contents differ are rewritten), so a document whose case files
    /// were written by another setup is corrected too, not just pending edits.
    pub(super) fn flush_case_files(&mut self) -> anyhow::Result<()> {
        self.wait_for_case_update();
        self.refresh_disk();
        let current = self.fingerprint();
        let Some(applied) = self.sync.applied.clone() else {
            return Ok(());
        };
        if !self.case_created() || applied.case != current.case {
            return match &self.sync.error {
                Some(error) if self.sync.failed.as_ref() == Some(&current) => Err(anyhow::anyhow!(
                    "The case files could not be updated: {error}"
                )),
                _ => Ok(()),
            };
        }
        let result = self
            .case_settings(&applied, &current)
            .and_then(|settings| settings.apply(std::path::Path::new(&self.case)));
        let failed = result.as_ref().err().map(|e| format!("{e:#}"));
        self.finish_case_update(current, result);
        match failed {
            Some(error) => Err(anyhow::anyhow!(
                "The case files could not be updated: {error}"
            )),
            None => Ok(()),
        }
    }

    fn case_settings(
        &self,
        applied: &Fingerprint,
        current: &Fingerprint,
    ) -> anyhow::Result<OwnedSettings> {
        // No fluid assigned yet: the material files are left as they are.
        let material = self.scenario_snapshot();
        let internal = self.domain.internal();
        // Renamed regions (or a change to Internal flow) need the fluid
        // region again, from the geometry previewed on the Geometry stage.
        let surface = if internal && applied.regions != current.regions {
            anyhow::ensure!(
                self.preview_ready(),
                "preview the geometry in Geometry so its named regions reach the case files"
            );
            let staged = self
                .preview_source
                .as_ref()
                .map(|s| s.staged.clone())
                .ok_or_else(|| anyhow::anyhow!("the geometry preview is missing"))?;
            let path = match &self.step_faces {
                Some(faces) => self.write_face_regions(&faces.faces.clone(), &staged)?,
                None => staged,
            };
            Some((path, f64::from(self.scale)))
        } else {
            None
        };
        let initial = self.case_initial().map_err(|why| anyhow::anyhow!(why))?;
        // #237: an External-flow case whose surface STL went missing
        // re-imports it from the open model instead of meshing a plain box;
        // a missing or unconvertible source refuses the update.
        let source = (!internal && !self.geometry.trim().is_empty()).then(|| OwnedSource {
            path: self.geometry.clone().into(),
            scale: self.scale,
            solidcraft: self.converter.clone(),
        });
        Ok(OwnedSettings {
            initial,
            environment_pressure_pa: self.materials.environment.pressure_pa,
            setup: self.domain.selected(),
            layers: self.layers && !internal,
            material,
            surface,
            source,
            solve: self.solve_settings.settings,
            faces: self.domain.setup.faces.clone(),
        })
    }

    fn finish_case_update(&mut self, fingerprint: Fingerprint, result: anyhow::Result<CaseUpdate>) {
        self.recheck_disk();
        match result {
            Ok(update) => {
                self.sync.applied = Some(fingerprint);
                self.sync.failed = None;
                self.sync.error = None;
                self.sync.retry = None;
                if update.mesh_stale() {
                    self.marks.mesh_stale = true;
                }
                if update.results_stale() {
                    self.marks.results_stale = true;
                }
                if let Some(text) = update_text(&update) {
                    self.status = text;
                }
            }
            Err(error) => {
                // Files an interrupted update had already replaced still make
                // the mesh and results out of date.
                if let Some(partial) = error.downcast_ref::<case_update::PartialUpdate>() {
                    self.marks.mesh_stale |= partial.update.mesh_stale();
                    self.marks.results_stale |= partial.update.results_stale();
                }
                let busy = case_update::is_lock_contention(&error);
                // The same setup waits longer each time; a new one starts over.
                let same = self.sync.failed.as_ref() == Some(&fingerprint);
                let last = self.sync.retry.filter(|_| same).map(|(_, wait)| wait);
                let error = format!("{error:#}");
                if busy {
                    let wait = next_retry_wait(last);
                    self.sync.retry = Some((Instant::now() + wait, wait));
                    // Said once per setup, not rewritten on every retry.
                    if !(same && self.status.starts_with(BUSY)) {
                        self.status = format!("{BUSY} trying again shortly.");
                    }
                } else {
                    self.sync.retry = None;
                    self.status = format!("The case files could not be updated: {error}");
                }
                self.sync.failed = Some(fingerprint);
                self.sync.error = Some(error);
            }
        }
    }

    /// An operation finished: a new mesh or solve is up to date again.
    pub(super) fn operation_succeeded(&mut self, operation: Option<super::Operation>) {
        match operation {
            Some(super::Operation::Create) => {
                self.marks = Default::default();
                self.settle_case_files();
            }
            Some(super::Operation::Mesh) => {
                self.marks.mesh_stale = false;
                // The domain's size is known now (#296): the automatic
                // rank count follows the case's cells.
                self.refresh_auto_ranks();
            }
            Some(super::Operation::Solve) => {
                self.marks.mesh_stale = false;
                self.marks.results_stale = false;
            }
            None => {}
        }
        self.recheck_disk();
    }

    /// The automatic rank count (#296): this computer's cores, capped by
    /// the case's domain size with the CLI's rule ([`fluidcraft::hardware::auto_ranks_for`],
    /// #290). An unmeshed case keeps the hardware default: the rule never
    /// guesses a size it cannot see.
    pub(super) fn auto_ranks(&self) -> usize {
        fluidcraft::hardware::auto_ranks_for(
            self.prefs.solver_cores(),
            fluidcraft::hardware::case_cell_count(std::path::Path::new(&self.case)),
        )
    }

    /// Re-resolve the automatic rank count once the domain size is known
    /// (#296): after a new mesh the count follows the case's cells, unless
    /// the user edited it.
    pub(super) fn refresh_auto_ranks(&mut self) {
        if !self.ranks_chosen {
            self.ranks = self.auto_ranks();
        }
    }
}

/// What the case files were written with, owned for the worker thread.
struct OwnedSettings {
    setup: Option<fluidcraft::domain::Setup>,
    layers: bool,
    material: Option<fluidcraft::materials::Snapshot>,
    surface: Option<(std::path::PathBuf, f64)>,
    /// The source model an External-flow case re-imports from (#237).
    source: Option<OwnedSource>,
    initial: fluidcraft::initial::Initial,
    environment_pressure_pa: f64,
    solve: fluidcraft::solve_settings::SolveSettings,
    faces: fluidcraft::domain::ExternalFaces,
}

/// The open model an External-flow case was made from, owned for the worker
/// thread (#237).
struct OwnedSource {
    path: std::path::PathBuf,
    scale: f32,
    solidcraft: Option<std::path::PathBuf>,
}

impl OwnedSettings {
    fn apply(&self, case: &std::path::Path) -> anyhow::Result<CaseUpdate> {
        case_update::update_case(
            case,
            &CaseSettings {
                setup: self.setup.as_ref(),
                layers: self.layers,
                material: self.material.as_ref(),
                surface: self.surface.as_ref().map(|(p, s)| (p.as_path(), *s)),
                source: self.source.as_ref().map(|s| case_update::SourceModel {
                    path: s.path.as_path(),
                    scale: s.scale,
                    solidcraft: s.solidcraft.as_deref(),
                }),
                initial: self.initial,
                environment_pressure_pa: self.environment_pressure_pa,
                solve: self.solve,
                faces: self.faces.clone(),
            },
        )
    }
}

/// The status after an update: which files changed and what is now stale.
pub(super) fn update_text(update: &CaseUpdate) -> Option<String> {
    if update.changed.is_empty() {
        return None;
    }
    let mut text = format!("Case files updated: {}.", update.changed.join(", "));
    if update.mesh_stale() {
        text.push_str(" The mesh is out of date: generate it again in Mesh.");
    }
    if update.results_stale() {
        text.push_str(" The results come from an earlier setup: they are kept and marked stale; solve again to update them.");
    }
    // Run control written (#160): its saved times, and a warning when
    // they are not at the save interval.
    for note in &update.notes {
        text.push(' ');
        text.push_str(note);
    }
    Some(text)
}

#[cfg(all(test, feature = "gui-tests"))]
pub(super) mod tests {
    use super::super::stage_layout_tests::{context, frame};
    use super::super::{Operation, Route};
    use super::*;
    use fluidcraft::internal_flow::InternalFlow;

    fn duct() -> InternalFlow {
        InternalFlow {
            cell_size: 0.001,
            wall_layers: 0,
            ..Default::default()
        }
    }

    /// A created, meshed and solved internal-flow case, open in the app.
    pub(in super::super) fn open_case(dir: &std::path::Path) -> (Workspace, std::path::PathBuf) {
        let stl = dir.join("fluid.stl");
        let surface = fluidcraft::internal_flow::fixtures::cylinder(5., 30., 32);
        std::fs::write(&stl, surface.to_ascii()).unwrap();
        let setup = fluidcraft::domain::Setup {
            internal: Some(duct()),
            ..Default::default()
        };
        let case = dir.join("case");
        let profile = fluidcraft::of::GeometryProfile {
            input: stl,
            scale: 0.001,
            solidcraft: None,
            add_layers: false,
        };
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(fluidcraft::of::create_case_with_setup(
                &case,
                false,
                Some(profile),
                Some(&setup),
                &Default::default(),
            ))
            .unwrap();
        let water = fluidcraft::materials::builtin("water").unwrap();
        fluidcraft::materials::write_case(&case, &water.evaluate(293.15, None).unwrap()).unwrap();
        std::fs::create_dir_all(case.join("constant/polyMesh")).unwrap();
        std::fs::write(case.join("constant/polyMesh/boundary"), "mesh").unwrap();
        std::fs::create_dir_all(case.join("0.5")).unwrap();
        std::fs::write(case.join("0.5/U"), "result").unwrap();
        let mut app = Workspace {
            case: case.to_string_lossy().into_owned(),
            ..Default::default()
        };
        app.domain.enabled = true;
        app.domain.setup.internal = Some(duct());
        app.give_water();
        // No automatic recovery write during the test (it would lock the case).
        app.documents.last_recovery = Some(std::time::Instant::now());
        app.settle_case_files();
        app.navigate(Route::Setup(PHYSICS));
        (app, case)
    }

    /// Frames until the edit has settled and its update has finished.
    fn settle(app: &mut Workspace, ctx: &egui::Context) {
        frame(app, ctx, vec![]);
        std::thread::sleep(SETTLE + Duration::from_millis(50));
        for _ in 0..200 {
            frame(app, ctx, vec![]);
            if app.sync.running.is_none() && app.sync.applied == Some(app.fingerprint()) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the case files were not updated: {:?}", app.sync.error);
    }

    /// An External flow case with the External volume's size set (#182):
    /// the new study's faces, water, written and settled.
    fn open_external_case(dir: &std::path::Path) -> (Workspace, std::path::PathBuf) {
        let case = dir.join("case");
        let setup = fluidcraft::domain::Setup::default();
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(fluidcraft::of::create_case_with_setup(
                &case,
                false,
                None,
                Some(&setup),
                &Default::default(),
            ))
            .unwrap();
        let water = fluidcraft::materials::builtin("water").unwrap();
        fluidcraft::materials::write_case(&case, &water.evaluate(293.15, None).unwrap()).unwrap();
        let mut app = Workspace {
            case: case.to_string_lossy().into_owned(),
            ..Default::default()
        };
        app.domain.enabled = true;
        app.give_water();
        app.documents.last_recovery = Some(std::time::Instant::now());
        app.settle_case_files();
        app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
        (app, case)
    }

    /// Moving the inlet from x-min to y-max (#182), one face at a time: in
    /// between, the faces have no inflow, and the case files are still
    /// written (x-min Slip/Symmetry) with no error; only Solve is held
    /// back, naming what is missing. Once y-max takes the Velocity, Solve
    /// is no longer held back by Boundary conditions.
    #[test]
    fn moving_the_inlet_between_faces_keeps_the_case_files_written() {
        use super::super::boundary_conditions::Subject;
        use fluidcraft::domain::Face;
        use fluidcraft::internal_flow::Boundary;
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, case) = open_external_case(dir.path());
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let u = || std::fs::read_to_string(case.join("0/U")).unwrap();
        let bc_need = |app: &Workspace| {
            (app.solve_needs().into_iter())
                .find(|n| n.stage == Some(BOUNDARY_CONDITIONS))
                .map(|n| n.text)
        };
        let set = |app: &mut Workspace, face: Face, boundary: Boundary| {
            app.open_boundary_dialog(Some(Subject::Face(face)), None);
            let mut dialog = app.boundary_dialog.take().unwrap();
            dialog.boundary = boundary;
            assert!(app.apply_boundary(&dialog), "{face:?}: {}", app.status);
        };
        set(&mut app, Face::XMin, Boundary::Slip {});
        settle(&mut app, &ctx);
        assert_eq!(app.sync.error, None);
        assert!(u().contains("xMin { type slip; }"), "{}", u());
        assert_eq!(
            bc_need(&app).as_deref(),
            Some(fluidcraft::domain::NO_INFLOW)
        );
        assert_eq!(app.creation_blocker(), None);
        set(&mut app, Face::YMax, Boundary::velocity(2.0));
        settle(&mut app, &ctx);
        assert_eq!(app.sync.error, None);
        assert!(
            u().contains("yMax { type fixedValue; value uniform (0 -2 0); }"),
            "{}",
            u()
        );
        assert_eq!(bc_need(&app), None);
    }

    /// A new External flow study whose faces have no pressure condition is
    /// created and can be meshed (#182): the case's mesh dictionaries are
    /// written and Mesh needs only the mesh generated; Solve is what the
    /// faces hold back.
    #[test]
    fn a_case_with_incomplete_faces_is_created_and_can_be_meshed() {
        use fluidcraft::domain::Face;
        use fluidcraft::internal_flow::Boundary;
        let dir = crate::test_dirs::tempdir().unwrap();
        let mut app = Workspace {
            case: dir.path().join("case").to_string_lossy().into_owned(),
            ..Default::default()
        };
        app.give_water();
        app.domain.setup.faces.set(Face::XMax, Boundary::Wall {});
        assert_eq!(app.creation_blocker(), None);
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(fluidcraft::cli::run(fluidcraft::cli::Args {
                command: app.create_command(),
            }))
            .unwrap();
        let case = dir.path().join("case");
        assert!(case.join("system/blockMeshDict").is_file());
        let u = std::fs::read_to_string(case.join("0/U")).unwrap();
        assert!(u.contains("xMax { type noSlip; }"), "{u}");
        app.recheck_disk();
        app.refresh_disk();
        assert!(app.mesh_ready() && app.bodies_blocker().is_none());
        assert_eq!(
            app.stage_state(MESH),
            State::Missing("Generate the mesh.".into())
        );
        let needs = app.solve_needs();
        assert!(
            (needs.iter()).any(|n| n.stage == Some(BOUNDARY_CONDITIONS)
                && n.text == fluidcraft::domain::NO_PRESSURE),
            "{needs:?}"
        );
    }

    /// A case update that wrote run control shows its report in the status
    /// (#157 story 13): the saved-times warning and the disk estimate.
    #[test]
    fn the_status_carries_the_run_control_report() {
        let update = CaseUpdate {
            changed: vec!["system/controlDict".into()],
            notes: vec![
                "Warning: uneven saves.".into(),
                "Run control: 3 saved times.".into(),
            ],
            ..Default::default()
        };
        assert_eq!(
            update_text(&update).unwrap(),
            "Case files updated: system/controlDict. Warning: uneven saves. Run control: 3 saved times."
        );
    }

    /// A changed advection (#158) reaches the open case's fvSchemes; the
    /// mesh still fits, the results do not.
    #[test]
    fn a_changed_advection_applies_to_the_open_case() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, case) = open_case(dir.path());
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let read = || std::fs::read_to_string(case.join("system/fvSchemes")).unwrap();
        assert!(read().contains("Gauss linearUpwind grad(U);"), "{}", read());
        app.solve_settings.settings.advection = fluidcraft::solve_settings::Advection::FirstOrder;
        settle(&mut app, &ctx);
        assert!(
            read().contains("div(phi,U)      Gauss upwind;"),
            "{}",
            read()
        );
        assert!(!app.marks.mesh_stale && app.marks.results_stale);
        assert!(app.status.contains("system/fvSchemes"), "{}", app.status);
    }

    #[test]
    fn an_edit_applies_to_the_open_case_and_marks_mesh_and_results_stale() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, case) = open_case(dir.path());
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        for stage in [MESH, SOLVE, RESULTS] {
            assert_eq!(app.stage_state(stage), State::Complete, "{}", STAGES[stage]);
        }
        let read = |path: &str| std::fs::read_to_string(case.join(path)).unwrap();
        let transport = read("constant/transportProperties");
        let block = read("system/blockMeshDict");

        // A Physics edit: the fluid properties are written at once; the
        // mesh still fits, the results do not.
        app.materials.environment.temperature_k = 313.15;
        settle(&mut app, &ctx);
        assert_ne!(read("constant/transportProperties"), transport);
        assert_eq!(read("system/blockMeshDict"), block);
        assert!(!app.marks.mesh_stale && app.marks.results_stale);
        assert_eq!(app.stage_state(MESH), State::Complete);
        assert!(matches!(app.stage_state(SOLVE), State::Rerun(_)));
        assert!(matches!(app.stage_state(RESULTS), State::Stale(_)));
        assert!(
            app.status.contains("kept and marked stale"),
            "{}",
            app.status
        );
        assert!(app.status.contains("constant/transportProperties"));

        // A Mesh edit: the mesh dictionaries change and the mesh is stale.
        app.domain.setup.internal.as_mut().unwrap().cell_size = 0.0008;
        settle(&mut app, &ctx);
        assert_ne!(read("system/blockMeshDict"), block);
        assert!(app.marks.mesh_stale);
        assert!(matches!(app.stage_state(MESH), State::Rerun(_)));
        assert!(app.status.contains("generate it again"), "{}", app.status);
        // Nothing was deleted.
        assert_eq!(read("constant/polyMesh/boundary"), "mesh");
        assert_eq!(read("0.5/U"), "result");

        // A new mesh, then a new solve, bring the stages up to date.
        app.operation_succeeded(Some(Operation::Mesh));
        assert_eq!(app.stage_state(MESH), State::Complete);
        assert!(matches!(app.stage_state(SOLVE), State::Rerun(_)));
        app.operation_succeeded(Some(Operation::Solve));
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.stage_state(SOLVE), State::Complete);
        assert_eq!(app.stage_state(RESULTS), State::Complete);
    }

    #[test]
    fn mesh_and_solve_write_pending_edits_first() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, case) = open_case(dir.path());
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        // Edited and not yet settled: the operation's flush writes it.
        app.domain.setup.internal.as_mut().unwrap().wall_layers = 2;
        frame(&mut app, &ctx, vec![]);
        app.flush_case_files().unwrap();
        let snappy = std::fs::read_to_string(case.join("system/snappyHexMeshDict")).unwrap();
        assert!(snappy.contains("nSurfaceLayers 2"), "{snappy}");
        assert!(app.marks.mesh_stale);
    }

    /// #296: the automatic rank count follows the case's domain size once
    /// the mesh is known, and a count the user edited stays fixed.
    #[test]
    fn the_auto_rank_count_follows_the_mesh_and_an_edit_stays() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, case) = open_case(dir.path());
        let hardware = app.prefs.solver_cores();
        // A mesh of 50,000 cells: at most 5 ranks at the 10,000-cell floor.
        let mesh = case.join("constant").join("polyMesh");
        std::fs::create_dir_all(&mesh).unwrap();
        std::fs::write(
            mesh.join("owner"),
            "FoamFile\n{\n    note \"nCells:50000\";\n}\n",
        )
        .unwrap();
        app.operation_succeeded(Some(Operation::Mesh));
        assert_eq!(app.ranks, hardware.min(5));
        // A count the user edited stays fixed through the next mesh.
        app.execute(
            super::super::commands::EDIT_SOLVE_SETTINGS,
            super::super::commands::Change::Ranks(2),
        );
        app.operation_succeeded(Some(Operation::Mesh));
        assert_eq!(app.ranks, 2);
    }

    /// Every file under `dir`, by path, with its bytes.
    fn files(dir: &std::path::Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
        let mut out = std::collections::BTreeMap::new();
        let mut todo = vec![dir.to_path_buf()];
        while let Some(folder) = todo.pop() {
            for entry in std::fs::read_dir(&folder).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    todo.push(path);
                } else {
                    out.insert(path.clone(), std::fs::read(&path).unwrap());
                }
            }
        }
        out
    }

    /// #172 (ADR 0007, 0027): the study's unit system is display only.
    /// Changed to every system in a case with results and the case brought
    /// in line as Mesh and Solve do first, no case file is written and
    /// nothing is marked stale: the results stay valid, so they need not
    /// lock it.
    #[test]
    fn a_unit_system_change_writes_no_case_file_and_keeps_the_results() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, case) = open_case(dir.path());
        std::fs::create_dir_all(case.join("0.5")).unwrap();
        std::fs::write(case.join("0.5/U"), "result").unwrap();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        assert!(app.disk.results);
        // The files as the setup writes them: the test's case was made
        // with another material snapshot (`open_case`).
        app.flush_case_files().unwrap();
        assert!(app.marks.results_stale, "the snapshot was rewritten");
        app.operation_succeeded(Some(Operation::Mesh));
        app.operation_succeeded(Some(Operation::Solve));
        frame(&mut app, &ctx, vec![]);
        assert!(!app.marks.mesh_stale && !app.marks.results_stale);
        let before = files(&case);
        for system in fluidcraft::units::UnitSystem::ALL.into_iter().rev() {
            app.change_length_units(system);
            assert_eq!(app.unit_system, system);
            settle(&mut app, &ctx);
            app.flush_case_files().unwrap();
            let after = files(&case);
            let changed: Vec<_> = (before.keys().chain(after.keys()))
                .filter(|p| before.get(*p) != after.get(*p))
                .collect();
            assert!(changed.is_empty(), "{system:?}: {changed:?}");
            assert!(
                !app.marks.mesh_stale && !app.marks.results_stale,
                "{system:?}"
            );
            assert_eq!(app.stage_state(RESULTS), State::Complete, "{system:?}");
        }
        // Control: a change the case files are written from is seen.
        app.domain.setup.internal.as_mut().unwrap().cell_size = 0.0008;
        settle(&mut app, &ctx);
        app.flush_case_files().unwrap();
        assert!(files(&case) != before, "the check sees a written file");
        assert!(app.marks.mesh_stale);
    }

    #[test]
    fn a_loaded_setup_that_disagrees_with_the_case_files_is_written_before_mesh() {
        // An older document opens with 40 °C while its case files were written
        // at 20 °C: loading must not assume they match.
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, case) = open_case(dir.path());
        let before = std::fs::read_to_string(case.join("constant/transportProperties")).unwrap();
        app.materials.environment.temperature_k = 313.15;
        app.settle_case_files(); // what loading a document does
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        app.flush_case_files().unwrap(); // what Mesh and Solve do first
        let after = std::fs::read_to_string(case.join("constant/transportProperties")).unwrap();
        assert_ne!(after, before, "the case files follow the loaded setup");
        let snapshot = std::fs::read_to_string(case.join("fluidcraft-material.json")).unwrap();
        assert!(snapshot.contains("313.15"), "{snapshot}");
        assert!(
            app.marks.results_stale,
            "results from the old setup are stale"
        );
    }

    #[test]
    fn an_update_blocked_by_the_case_lock_is_retried_on_its_own() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, case) = open_case(dir.path());
        let ctx = context();
        let read = |path: &str| std::fs::read_to_string(case.join(path)).unwrap();
        let before = read("constant/transportProperties");
        let held = fluidcraft::reports::RunLock::acquire(&case).unwrap();
        app.materials.environment.temperature_k = 313.15;
        let until = |app: &mut Workspace, what: &str, done: &dyn Fn(&Workspace) -> bool| {
            let start = Instant::now();
            while !done(app) {
                assert!(
                    start.elapsed() < Duration::from_secs(10),
                    "{what}: {}",
                    app.status
                );
                frame(app, &ctx, vec![]);
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        until(&mut app, "the lock is reported", &|app| {
            app.sync.error.is_some()
        });
        assert!(app.status.contains("trying again"), "{}", app.status);
        assert_eq!(read("constant/transportProperties"), before);
        drop(held);
        until(&mut app, "retried", &|app| {
            app.sync.error.is_none() && app.sync.running.is_none()
        });
        assert_ne!(read("constant/transportProperties"), before);
    }

    #[test]
    fn edits_before_the_case_exists_write_nothing() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let mut app = Workspace {
            case: dir.path().join("new").to_string_lossy().into_owned(),
            ..Default::default()
        };
        app.settle_case_files();
        let ctx = context();
        app.materials.environment.temperature_k = 300.;
        frame(&mut app, &ctx, vec![]);
        std::thread::sleep(SETTLE + Duration::from_millis(50));
        frame(&mut app, &ctx, vec![]);
        assert!(!dir.path().join("new").exists());
        assert!(app.sync.running.is_none() && app.sync.error.is_none());
        app.flush_case_files().unwrap();
    }

    #[test]
    fn a_flow_type_change_marks_geometry_and_boundary_conditions_for_review() {
        let ctx = context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(PHYSICS));
        app.set_flow_type(true);
        assert!(app.domain.internal());
        for stage in [GEOMETRY, BOUNDARY_CONDITIONS] {
            assert!(
                matches!(app.stage_state(stage), State::Review(_)),
                "{stage}"
            );
        }
        // The tree row keeps the branch's name; its state is in the description.
        frame(&mut app, &ctx, vec![]);
        assert!(super::super::stage_layout_tests::tree_row_to(
            &mut app,
            &ctx,
            super::super::stage_layout_tests::SIZES[0],
            "Boundary conditions"
        ));
        let tree = frame(&mut app, &ctx, vec![])
            .platform_output
            .accesskit_update
            .unwrap();
        let (_, row) = tree.nodes.iter().find(|(id, _)| *id == tree.focus).unwrap();
        assert!(
            row.description()
                .is_some_and(|d| d.contains("Needs: The flow type changed")),
            "{:?}",
            row.description()
        );
        // Having been on a stage clears its mark; the other stays.
        app.navigate(Route::Setup(GEOMETRY));
        app.navigate(Route::Setup(PHYSICS));
        assert!(!matches!(app.stage_state(GEOMETRY), State::Review(_)));
        assert!(matches!(
            app.stage_state(BOUNDARY_CONDITIONS),
            State::Review(_)
        ));
    }

    #[test]
    fn a_later_stage_names_what_an_earlier_stage_misses() {
        let mut app = Workspace {
            case: "case".into(),
            ..Default::default()
        };
        app.set_flow_type(true);
        app.materials.environment.temperature_k = 400.;
        let missing = app.earlier_missing(MESH);
        assert!(
            missing.iter().any(
                |l| l.starts_with("Geometry is incomplete: Internal flow needs a fluid region")
            ),
            "{missing:?}"
        );
        // No body yet: Materials waits for Geometry. In External flow the
        // flow box holds the fluid and needs a material; an Environment
        // outside every fluid's data is never a need.
        assert!(
            !missing.iter().any(|l| l.starts_with("Materials")),
            "{missing:?}"
        );
        app.set_flow_type(false);
        assert!(app
            .earlier_missing(MESH)
            .iter()
            .any(|l| l == "Materials is incomplete: Assign a material to External volume."));
        app.give_water();
        assert!(!app
            .earlier_missing(MESH)
            .iter()
            .any(|l| l.starts_with("Materials")));
        assert!(app.earlier_missing(GEOMETRY).is_empty());
        assert!(matches!(app.stage_state(MESH), State::Missing(_)));
    }

    #[test]
    fn solve_and_results_say_the_mesh_is_missing() {
        let mut app = Workspace {
            case: "case".into(),
            ..Default::default()
        };
        app.disk.created = true;
        for stage in [SOLVE, RESULTS] {
            assert_eq!(
                app.stage_state(stage),
                State::Missing("Generate the mesh first.".into()),
                "{}",
                STAGES[stage]
            );
        }
        app.disk.mesh = true;
        assert_eq!(
            app.stage_state(SOLVE),
            State::Missing("Start the simulation.".into())
        );
        assert_eq!(
            app.stage_state(RESULTS),
            State::Missing("Solve the case first.".into())
        );
    }

    #[test]
    fn review_also_says_what_is_missing_and_clears_when_the_flow_type_returns() {
        let mut app = Workspace {
            case: "case".into(),
            ..Default::default()
        };
        assert!(!app.domain.internal());
        app.set_flow_type(true);
        // Internal flow without a fluid region: Geometry is to review and incomplete.
        match app.stage_state(GEOMETRY) {
            State::Review(why) => {
                assert!(why.contains("Internal flow needs a fluid region"), "{why}")
            }
            other => panic!("{other:?}"),
        }
        // Back to the flow type the stages were set up for: nothing to review.
        app.set_flow_type(false);
        assert!(app.marks.review.is_empty(), "{:?}", app.marks.review);
        assert!(!matches!(app.stage_state(GEOMETRY), State::Review(_)));
    }

    fn busy() -> anyhow::Error {
        anyhow::Error::new(std::io::Error::from(std::io::ErrorKind::AlreadyExists))
            .context("case is locked or unavailable")
    }

    fn wait(app: &Workspace) -> Duration {
        app.sync.retry.expect("a retry is scheduled").1
    }

    #[test]
    fn retry_waits_double_from_a_quarter_second_up_to_eight() {
        let mut waits = vec![];
        let mut last = None;
        for _ in 0..8 {
            let next = next_retry_wait(last);
            waits.push(next.as_millis());
            last = Some(next);
        }
        assert_eq!(waits, [250, 500, 1000, 2000, 4000, 8000, 8000, 8000]);
    }

    #[test]
    fn a_changed_setup_restarts_the_backoff_and_the_status_is_not_rewritten() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, _case) = open_case(dir.path());
        let first = app.fingerprint();
        app.finish_case_update(first.clone(), Err(busy()));
        let said = app.status.clone();
        assert!(said.contains("trying again"), "{said}");
        app.finish_case_update(first.clone(), Err(busy()));
        app.finish_case_update(first, Err(busy()));
        assert_eq!(wait(&app), Duration::from_secs(1));
        assert_eq!(
            app.status, said,
            "the same message, not rewritten per retry"
        );
        app.materials.environment.temperature_k = 313.15;
        app.finish_case_update(app.fingerprint(), Err(busy()));
        assert_eq!(
            wait(&app),
            RETRY_FIRST,
            "a new setup starts again from the first wait"
        );
    }

    #[test]
    fn no_case_file_is_written_while_a_job_runs() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, case) = open_case(dir.path());
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        // A job owns the case (joined here; it stays owned until polled).
        let mut job = fluidcraft::workspace::Job::start(fluidcraft::cli::Command::Check).unwrap();
        job.shutdown_and_join().ok();
        app.job = Some(job);
        let read = |path: &str| std::fs::read_to_string(case.join(path)).unwrap();
        let before = read("constant/transportProperties");
        app.materials.environment.temperature_k = 313.15;
        let start = Instant::now();
        while start.elapsed() < SETTLE * 3 {
            frame(&mut app, &ctx, vec![]);
            assert!(
                app.sync.running.is_none(),
                "no update starts while the job runs"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(read("constant/transportProperties"), before);
        // The job ends: the edit is written then.
        app.job = None;
        settle(&mut app, &ctx);
        assert_ne!(read("constant/transportProperties"), before);
    }
}
