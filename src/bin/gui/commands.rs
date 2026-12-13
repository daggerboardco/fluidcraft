//! Named, undoable setup commands (docs/adr/0015, #145).
//!
//! Every setup change in a converted area goes through [`Workspace::execute`],
//! which records a named command holding the value before and after. Edit →
//! Undo and Redo (Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z) walk the two stacks and are
//! named after the command ("Undo Edit material"). Converted so far: the
//! materials of the Scenario (Edit material, which assigns a material to
//! bodies and keeps the study's Local copies, and Edit scenario
//! environment, #149), the Solve stage's settings,
//! the study's **Unit system** (Change length units, #148, made from
//! Preferences → Units since #172), the unit each value field shows
//! (Change unit), and on Geometry (#147) the model's unit (Change model
//! unit, which can resize the setup's lengths with the model) and the
//! model itself (Import geometry); on Boundary conditions (#150) each condition with the STEP
//! faces it names (Boundary condition, Remove boundary condition); on Mesh
//! (#29) the mesh sizes and wall layers (Edit mesh sizes, Autosize,
//! Remove all mesh sizes); and the flow type (Change flow type, #125).
//!
//! Import geometry keeps what it replaced so that Undo puts it back
//! exactly: the file, its unit, the face names, the hidden pieces, each
//! body's material (#149), and the
//! bytes last read from the file and its face-tagged preview, shared with
//! the preview rather than copied. A STEP model is shown again from that
//! preview with no tool run; a file changed or removed since is put back
//! from the kept bytes as a private copy. Only the last
//! [`KEPT_MODELS`] Import geometry commands keep those bytes, so the
//! history holds at most that many replaced models in memory; an older
//! one puts back the file as it is now, and a STEP model is then
//! previewed on request.
//!
//! Solving, meshing and saving are actions, not commands. The history
//! survives Save; Open, recovery, New, Close and switching scenario from
//! Simulation history replace the setup through `apply_setup_value`, which
//! clears it. Fluidcraft has no delete-results
//! action yet; when it comes it is a named command that asks for
//! confirmation and cannot be undone.
use std::collections::VecDeque;

use super::Workspace;
use fluidcraft::units::{Quantity, Unit, UnitSystem};

/// The name of a material change: the bodies' materials and the Local
/// copies they use.
pub(super) const EDIT_MATERIAL: &str = "Edit material";
/// The name of a change of the Scenario's Environment.
pub(super) const EDIT_ENVIRONMENT: &str = "Edit scenario environment";
/// The name of a change of a fluid body's initial condition (#151).
pub(super) const EDIT_INITIAL: &str = "Edit initial condition";
/// The command that clears the materials and initial conditions saved on
/// bodies of the earlier numbering, once a model's bodies are read from its
/// file (#39).
pub(super) const CLEAR_RENUMBERED_BODIES: &str = "Clear settings of renumbered bodies";
/// The name of a change of the Solve settings: Ranks, and the Solve
/// dialog's run control and advection (#183).
pub(super) const EDIT_SOLVE_SETTINGS: &str = "Edit solve settings";
/// The name of a change of the study's Unit system.
pub(super) const CHANGE_LENGTH_UNITS: &str = "Change length units";
/// The name of a change of the study's temperature units (#315).
pub(super) const CHANGE_TEMPERATURE_UNITS: &str = "Change temperature units";
/// The name of a change of one value field's unit.
pub(super) const CHANGE_UNIT: &str = "Change unit";
/// The name of Model unit…'s change of the model's unit (#147).
pub(super) const CHANGE_MODEL_UNIT: &str = "Change model unit";
/// The name of importing a model in place of the current one (#147).
pub(super) const IMPORT_GEOMETRY: &str = "Import geometry";
/// The name of giving faces a boundary condition or editing one (#150).
pub(super) const BOUNDARY_CONDITION: &str = "Boundary condition";
/// The name of removing a boundary condition: its faces become walls.
pub(super) const REMOVE_BOUNDARY_CONDITION: &str = "Remove boundary condition";
/// The name of Mesh sizes…'s Apply (#29).
pub(super) const EDIT_MESH_SIZES: &str = "Edit mesh sizes";
/// The name of Autosize (#29).
pub(super) const AUTOSIZE: &str = "Autosize";
/// The name of the Mesh branch's Remove all (#29).
pub(super) const REMOVE_ALL_SIZES: &str = "Remove all mesh sizes";
/// The name of an edit of the External volume's size or fluid point in its
/// settings (#169).
pub(super) const EDIT_EXTERNAL_VOLUME: &str = "Edit External volume";
/// The name of a drag of one of the External volume's face handles (#169).
pub(super) const MOVE_VOLUME_FACE: &str = "Move External volume face";
/// The name of Fit to model on the External volume (#169).
pub(super) const FIT_EXTERNAL_VOLUME: &str = "Fit External volume to model";
/// The External volume's check box that uses Fit's refinement region near
/// the model, and the name of checking it (#192).
pub(super) const REFINE_NEAR_MODEL: &str = "Refine near the model";
/// The name of unchecking Refine near the model (#192).
pub(super) const DONT_REFINE_NEAR_MODEL: &str = "Don't refine near the model";
/// The name of switching between Internal flow and External flow (#125).
pub(super) const CHANGE_FLOW_TYPE: &str = "Change flow type";
/// The name of renaming a body in the geometry tree (#165).
pub(super) const RENAME_BODY: &str = "Rename body";
/// The name of renaming the External volume in the geometry tree (#214):
/// the shared rename path (#165) under the volume's own name.
pub(super) const RENAME_VOLUME: &str = "Rename External volume";
/// The name of renaming the Design row in the study tree (#214).
pub(super) const RENAME_DESIGN: &str = "Rename design";
/// The name of renaming the Geometry row in the study tree (#214).
pub(super) const RENAME_GEOMETRY: &str = "Rename geometry";
/// The name of renaming the Scenario row in the study tree (#214).
pub(super) const RENAME_SCENARIO: &str = "Rename scenario";
/// Import geometry commands, newest first, that keep the bytes of the
/// model they replaced and of its preview (see the module documentation).
const KEPT_MODELS: usize = 4;
/// The Ranks field's range.
const RANKS: std::ops::RangeInclusive<usize> = 1..=256;
/// Commands kept for Undo; the oldest is dropped beyond this.
const DEPTH: usize = 100;

/// One setup value a command changes.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Change {
    /// The Scenario's materials (assignments, Local copies and
    /// Environment), whole: one command covers every body it changed.
    Materials(Box<fluidcraft::material_library::StudyMaterials>),
    /// Each fluid body's starting values, whole (#151).
    Initial(Box<super::initial_conditions::Conditions>),
    /// Solve stage: the number of parallel ranks.
    Ranks(usize),
    /// The Solve dialog's settings, whole (#183).
    Solve(fluidcraft::solve_settings::SolveSettings),
    /// The study's Unit system: display only, no physical value changes.
    LengthUnits(UnitSystem),
    /// The study's temperature unit (#315): display only, no physical value
    /// changes; the length system does not carry it.
    Temperature(fluidcraft::units::TemperatureUnit),
    /// One value field's own unit, or `None` for its default.
    FieldUnit { key: String, unit: Option<Unit> },
    /// The model's metres per file unit (Model unit…).
    ModelScale(f32),
    /// The model's unit with every length of the setup resized with the
    /// model (Model unit… → Resize the setup with the model).
    Resize(Box<Resized>),
    /// The region name of each STEP face and the names offered for them.
    FaceNames(FaceNaming),
    /// The model itself (Import geometry).
    Model(Box<ModelState>),
    /// The External volume: its size, fluid point and cell size, whether
    /// it is set, and whether it is still to be fitted (#169).
    Volume(VolumeState),
    /// Every boundary condition, whole (#150).
    Boundaries(Box<super::boundary_conditions::BoundaryState>),
    /// Every mesh setting of the Mesh branch, whole (#29).
    Mesh(Box<super::mesh_sizes::MeshState>),
    /// The flow type with what switching it moves (Change flow type, #125).
    Flow(Box<FlowState>),
    /// Every body's custom name, whole (#165): one command covers the
    /// rename, so Undo and Redo restore it.
    BodyNames(fluidcraft::geometry_tree::Names),
    /// The Design study's record after renaming its Design, Geometry or a
    /// Scenario (#214), whole: the Study with the names changed, and the
    /// Study folder's root. One command covers the rename, so Undo and
    /// Redo restore the names exactly, and no folder ever moves.
    StudyNames(Box<(fluidcraft::study::Study, std::path::PathBuf)>),
    /// Several values changed by one command, written in order and undone
    /// together: Edit material with the units it keeps (#174).
    Several(Vec<Change>),
}

/// The names of a STEP model's faces.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct FaceNaming {
    pub(super) names: Vec<String>,
    /// Region names added for later, in the order of their colours.
    pub(super) choices: Vec<String>,
}

/// The model unit `scale` metres names, as said in a status: its symbol,
/// or the scale itself when it is no listed unit.
fn model_unit(scale: f32) -> String {
    super::geometry_import::units_for(scale)
        .map_or_else(|| format!("×{scale}"), |(_, symbol, _)| symbol.into())
}

/// Said when Undo or Redo of Import geometry puts back a model whose file
/// has changed since: the study uses a private copy of the file as it was.
pub(super) const KEPT_COPY_USED: &str = "The model file has changed since, so the copy kept when it was replaced is used; later changes to the file are not followed.";

/// The private copy a kept model was put back from, shared by every clone
/// of its [`ModelState`] so that each Undo of it reuses one copy. It says
/// nothing of the model: two states compare equal whatever it holds.
#[derive(Clone, Default)]
pub(super) struct PrivateCopy(std::sync::Arc<std::sync::Mutex<Option<String>>>);

impl PartialEq for PrivateCopy {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl PrivateCopy {
    fn get(&self) -> Option<String> {
        self.0.lock().ok().and_then(|copy| copy.clone())
    }
    fn set(&self, path: &str) {
        if let Ok(mut copy) = self.0.lock() {
            *copy = Some(path.to_owned());
        }
    }
}

/// The start of the name of a private copy's folder.
const RESTORED: &str = "restored-";

/// The model of the study as Import geometry replaces it.
#[derive(Clone, PartialEq)]
pub(super) struct ModelState {
    /// The model file; empty for none.
    pub(super) geometry: String,
    /// Which import this is (see [`StudyLengths::model`]).
    pub(super) model: u64,
    pub(super) scale: f32,
    /// The bytes last read from the file, to put back a file changed or
    /// removed since; shared with the preview's snapshot.
    pub(super) source: Option<std::sync::Arc<[u8]>>,
    /// A STEP model's face-tagged preview, to show it with no tool run.
    pub(super) preview: Option<super::home::StoredPreview>,
    pub(super) names: Vec<String>,
    pub(super) fingerprints: Vec<fluidcraft::step_faces::FaceFingerprint>,
    pub(super) hidden: fluidcraft::geometry_tree::Hidden,
    /// Each body's custom name (#165), as the import left it: an import
    /// keeps the names before it, so Undo of the import puts them back.
    pub(super) body_names: fluidcraft::geometry_tree::Names,
    /// Each body's faces' fingerprints (#165), as the import left them: a
    /// re-read matches the saved names against them.
    pub(super) body_fingerprints: Vec<Vec<fluidcraft::step_faces::FaceFingerprint>>,
    /// Each body's material (#149): a model read as several bodies moves
    /// the whole model's material to them, which Undo puts back.
    pub(super) materials: fluidcraft::material_library::StudyMaterials,
    /// Where `source` was last put back as a private copy.
    pub(super) copy: PrivateCopy,
    /// The External volume and whether it is still to be fitted around the
    /// model (a template's, docs/adr/0023): the fit is part of the import.
    pub(super) volume: VolumeState,
    /// The conditions waiting for faces (docs/adr/0023): the model's regions
    /// take those of their names, so Undo of the import puts them back.
    pub(super) unplaced: std::collections::BTreeMap<String, fluidcraft::internal_flow::Boundary>,
    /// The condition table in use (Internal flow's or the kept draft's;
    /// `None`, no table), values and options included. The import fills it
    /// from the new model's regions and drops the rows of the replaced
    /// model's, so Undo puts it back exactly (#124) and Redo the import's
    /// result; with no model, each condition is then in one place (waiting,
    /// not also a row).
    pub(super) conditions: Option<super::domain_editor::ConditionTable>,
    /// The per-surface mesh sizes and the Automatic/Manual choice in use
    /// (#248): the import drops the sizes of the surfaces the new model
    /// lacks, so Undo puts them back exactly, as it does the condition
    /// table (#124).
    pub(super) sizing: Option<super::domain_editor::SizingState>,
}

/// The flow type as Change flow type switches it (#125): Internal flow's
/// settings (`None` for External flow), the ones kept while External flow
/// is selected, the conditions waiting for faces (a table built from the
/// model's regions takes those of their names), and the External volume,
/// whose fluid point a switch to External flow can move off the model.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct FlowState {
    internal: Option<fluidcraft::internal_flow::InternalFlow>,
    draft: Option<fluidcraft::internal_flow::InternalFlow>,
    unplaced: std::collections::BTreeMap<String, fluidcraft::internal_flow::Boundary>,
    volume: VolumeState,
}

/// The External volume as its commands change it (#169), and as a template
/// fits it around the first model previewed (docs/adr/0023). Import
/// geometry keeps it before and after, so Undo of the import puts back the
/// box and the wish to fit it, and the next import fits again. An import
/// that fitted nothing has the same box at both ends and leaves the box
/// alone.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct VolumeState {
    pub(super) fits_model: bool,
    /// The box is explicit (a document saved before #169 may have none).
    pub(super) enabled: bool,
    pub(super) size: VolumeSize,
}

/// The External volume's size, its retained fluid point, its cell size and
/// its refinement regions: Fit adds one near the model and replaces it
/// together with the cell size (#192), so Undo puts back both.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct VolumeSize {
    pub(super) envelope_min: [f64; 3],
    pub(super) envelope_max: [f64; 3],
    pub(super) fluid_point: [f64; 3],
    pub(super) cell_size: f64,
    pub(super) refinement_regions: Vec<fluidcraft::domain::RefinementRegion>,
    /// Refine near the model (#192).
    pub(super) refine_near_model: bool,
}

impl VolumeSize {
    /// `setup`'s.
    pub(super) fn of(setup: &fluidcraft::domain::Setup) -> Self {
        Self {
            envelope_min: setup.envelope_min,
            envelope_max: setup.envelope_max,
            fluid_point: setup.fluid_point,
            cell_size: setup.cell_size,
            refinement_regions: setup.refinement_regions.clone(),
            refine_near_model: setup.refine_near_model,
        }
    }
    /// Put these values in `setup`.
    fn put(&self, setup: &mut fluidcraft::domain::Setup) {
        setup.envelope_min = self.envelope_min;
        setup.envelope_max = self.envelope_max;
        setup.fluid_point = self.fluid_point;
        setup.cell_size = self.cell_size;
        setup.refinement_regions = self.refinement_regions.clone();
        setup.refine_near_model = self.refine_near_model;
    }
}

impl std::fmt::Debug for ModelState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModelState")
            .field("geometry", &self.geometry)
            .field("model", &self.model)
            .field("scale", &self.scale)
            .field("source_bytes", &self.source.as_ref().map(|s| s.len()))
            .field(
                "preview_bytes",
                &self.preview.as_ref().map(|p| p.bytes.len()),
            )
            .field("names", &self.names)
            .field("hidden", &self.hidden)
            .field("body_names", &self.body_names)
            .field("body_fingerprints", &self.body_fingerprints.len())
            .field("materials", &self.materials)
            .field("volume", &self.volume)
            .field("unplaced", &self.unplaced)
            .field("conditions", &self.conditions)
            .field("sizing", &self.sizing)
            .finish()
    }
}

impl ModelState {
    /// Forget the kept bytes: the file is put back as it is now.
    fn drop_bytes(&mut self) {
        self.source = None;
        self.preview = None;
    }
}

/// One end of a Change model unit that resizes the setup with the model.
/// Undo and Redo apply the change to the study as it is then, so an edit
/// made after it is kept: they multiply every length by `factor`.
/// `lengths` are the exact values at this end, put back instead of the
/// product only where nothing has changed them since.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Resized {
    /// What every length is multiplied by to reach this end.
    pub(super) factor: f64,
    pub(super) lengths: StudyLengths,
}

/// Every length of the study a resize changes (docs/adr/0016).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct StudyLengths {
    /// The model's metres per file unit.
    pub(super) scale: f32,
    /// Which import of the model `scale` belongs to: a model imported
    /// since, even the same file again, keeps its own unit.
    pub(super) model: u64,
    pub(super) setup: fluidcraft::domain::Setup,
    /// The internal-flow settings kept while External flow is selected.
    pub(super) draft: Option<fluidcraft::internal_flow::InternalFlow>,
    /// Each slice's offset in metres, by slice id.
    pub(super) offsets: Vec<(u32, f64)>,
}

impl StudyLengths {
    /// These lengths multiplied by `factor`, the scale snapped to a file
    /// unit's.
    fn scaled(&self, factor: f64) -> Self {
        Self {
            scale: super::geometry_import::snap_scale(f64::from(self.scale) * factor),
            model: self.model,
            setup: self.setup.scaled(factor),
            draft: self.draft.as_ref().map(|flow| flow.scaled(factor)),
            offsets: self
                .offsets
                .iter()
                .map(|(id, o)| (*id, o * factor))
                .collect(),
        }
    }
}

/// Resize each length of `now` that `lengths` names: one still bit-equal to
/// its value at `from` takes its exact value at `to`; any other, edited
/// since or new, is multiplied by `factor`. Lengths are compared one by one,
/// so an edit to one leaves every other exact.
fn resize_each<T: Clone>(
    now: &mut T,
    from: Option<&T>,
    to: Option<&T>,
    factor: f64,
    lengths: fn(&mut T) -> Vec<(&'static str, &mut f64)>,
) {
    let values = |end: Option<&T>| {
        end.map(|end| {
            let mut end = end.clone();
            (lengths(&mut end).into_iter())
                .map(|(name, value)| (name, *value))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default()
    };
    let (from, to) = (values(from), values(to));
    let stored = |end: &[(&str, f64)], name: &str| {
        end.iter()
            .find(|(n, _)| *n == name)
            .map(|(_, value)| *value)
    };
    for (name, value) in lengths(now) {
        *value = match (stored(&from, name), stored(&to, name)) {
            (Some(was), Some(exact)) if was.to_bits() == value.to_bits() => exact,
            _ => *value * factor,
        };
    }
}

/// A named change with the value it replaced.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Command {
    pub(super) name: &'static str,
    before: Change,
    after: Change,
}

/// The undo and redo stacks of the open document.
#[derive(Default)]
pub(super) struct History {
    /// Oldest first; capped at [`DEPTH`] by dropping the front.
    undo: VecDeque<Command>,
    redo: Vec<Command>,
    /// The Ranks field while it is being dragged or typed in: one command is
    /// recorded when the edit is committed (focus leaves, the drag ends, or
    /// [`Workspace::commit_drafts`] runs first), not one per frame or
    /// keystroke. Each arrow-key step on the focused field is its own
    /// command, as the field is not being dragged or typed in.
    ranks_draft: Option<usize>,
    /// An External volume edit in progress (a value typed or dragged in its
    /// settings, a face handle dragged in the 3D view, #169): its command's
    /// name and the box before it. The box changes live; one command is
    /// recorded when the edit is committed.
    pub(super) volume_edit: Option<(&'static str, VolumeState)>,
}

impl History {
    /// The command Undo would revert.
    pub(super) fn undo_name(&self) -> Option<&'static str> {
        self.undo.back().map(|c| c.name)
    }
    /// The command Redo would apply again.
    pub(super) fn redo_name(&self) -> Option<&'static str> {
        self.redo.last().map(|c| c.name)
    }
    /// Forget every command (the setup was replaced).
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }
    #[cfg(test)]
    pub(super) fn undo_names(&self) -> Vec<&'static str> {
        self.undo.iter().map(|c| c.name).collect()
    }
    /// Keep the bytes of replaced models in the newest [`KEPT_MODELS`]
    /// Import geometry commands only (see the module documentation).
    fn bound_kept_models(&mut self) {
        let models = (self.redo.iter_mut().rev())
            .chain(self.undo.iter_mut().rev())
            .filter(|c| matches!(c.before, Change::Model(_)));
        for command in models.skip(KEPT_MODELS) {
            for change in [&mut command.before, &mut command.after] {
                if let Change::Model(state) = change {
                    state.drop_bytes();
                }
            }
        }
    }
    /// How many commands keep a replaced model's bytes (tests).
    #[cfg(test)]
    pub(super) fn kept_models(&self) -> usize {
        (self.undo.iter().chain(&self.redo))
            .filter(|c| matches!(&c.before, Change::Model(s) if s.source.is_some() || s.preview.is_some()))
            .count()
    }
}

/// Undo's menu text: "Undo Edit material", or "Undo" when there is nothing.
pub(super) fn undo_label(history: &History) -> String {
    history
        .undo_name()
        .map_or_else(|| "Undo".into(), |name| format!("Undo {name}"))
}

/// Redo's menu text: "Redo Edit material", or "Redo" when there is nothing.
pub(super) fn redo_label(history: &History) -> String {
    history
        .redo_name()
        .map_or_else(|| "Redo".into(), |name| format!("Redo {name}"))
}

impl Workspace {
    /// The current value of the setting `like` names.
    fn current(&self, like: &Change) -> Change {
        match like {
            Change::Materials(_) => Change::Materials(Box::new(self.materials.clone())),
            Change::Ranks(_) => Change::Ranks(self.ranks),
            Change::Solve(_) => Change::Solve(self.solve_settings.settings),
            Change::Initial(_) => Change::Initial(Box::new(self.initial_conditions.clone())),
            Change::LengthUnits(_) => Change::LengthUnits(self.unit_system),
            Change::Temperature(_) => Change::Temperature(self.temperature),
            Change::Resize(_) => Change::Resize(Box::new(Resized {
                factor: 1.0,
                lengths: self.study_lengths(),
            })),
            Change::FieldUnit { key, .. } => Change::FieldUnit {
                key: key.clone(),
                unit: self.field_units.get(key).copied(),
            },
            Change::ModelScale(_) => Change::ModelScale(self.scale),
            Change::FaceNames(_) => Change::FaceNames(FaceNaming {
                names: self.face_names.clone(),
                choices: self.face_name_choices.clone(),
            }),
            Change::Model(_) => Change::Model(Box::new(self.model_state())),
            Change::Boundaries(_) => Change::Boundaries(Box::new(self.boundary_state())),
            Change::Mesh(_) => Change::Mesh(Box::new(self.mesh_state())),
            Change::Volume(_) => Change::Volume(self.volume_state()),
            Change::Flow(_) => Change::Flow(Box::new(self.flow_state())),
            Change::BodyNames(_) => Change::BodyNames(self.geometry_tree.names.clone()),
            Change::StudyNames(_) => Change::StudyNames(Box::new(
                self.documents
                    .study
                    .clone()
                    // A rename command implies a study: Open, New and Close
                    // clear the history. The placeholder never reaches a
                    // recorded command.
                    .unwrap_or((
                        fluidcraft::study::Study::new("Study"),
                        std::path::PathBuf::new(),
                    )),
            )),
            Change::Several(changes) => {
                Change::Several(changes.iter().map(|c| self.current(c)).collect())
            }
        }
    }

    /// The flow type and what switching it moves.
    fn flow_state(&self) -> FlowState {
        FlowState {
            internal: self.domain.setup.internal.clone(),
            draft: self.domain.internal_draft().cloned(),
            unplaced: self.domain.unplaced.clone(),
            volume: self.volume_state(),
        }
    }

    /// Change flow type (#125, docs/adr/0015): Internal or External flow,
    /// with what the switch moves itself (the condition table kept aside or
    /// built from the model's regions, the waiting conditions it takes, the
    /// External volume's fluid point kept off the model), as one command.
    /// The Geometry and Boundary conditions branches are marked for review.
    pub(super) fn change_flow_type(&mut self, internal: bool) {
        let was = self.domain.internal();
        if was == internal {
            return;
        }
        // An edit still being typed is its own command, before the switch.
        self.commit_drafts();
        let before = self.flow_state();
        self.domain.set_internal(internal);
        if !internal {
            // A model imported while Internal flow was selected may cover
            // the External volume's mesher seed point (#198).
            self.keep_fluid_point_with_model();
        }
        self.mark_flow_review(was);
        let after = self.flow_state();
        self.record(
            CHANGE_FLOW_TYPE,
            Change::Flow(Box::new(before)),
            Change::Flow(Box::new(after)),
        );
    }

    /// The model as Import geometry keeps it.
    fn model_state(&self) -> ModelState {
        ModelState {
            geometry: self.geometry.clone(),
            model: self.geometry_imports,
            scale: self.scale,
            source: self.preview_source_bytes(),
            preview: self.kept_store().cloned(),
            names: self.face_names.clone(),
            fingerprints: self.face_fingerprints.clone(),
            hidden: self.geometry_tree.hidden.clone(),
            body_names: self.geometry_tree.names.clone(),
            body_fingerprints: self.body_fingerprints.clone(),
            materials: self.materials.clone(),
            copy: PrivateCopy::default(),
            volume: self.volume_state(),
            unplaced: self.domain.unplaced.clone(),
            conditions: self.domain.condition_table(),
            sizing: self.domain.sizing_state(),
        }
    }

    /// The External volume and its fit flag, as its commands and Import
    /// geometry keep them.
    pub(super) fn volume_state(&self) -> VolumeState {
        VolumeState {
            fits_model: self.domain.fit_to_model,
            enabled: self.domain.enabled,
            size: VolumeSize::of(&self.domain.setup),
        }
    }

    /// What the model just previewed changes in the setup, as part of the
    /// Import geometry that brought it (docs/adr/0015, docs/adr/0023): its
    /// regions have taken the waiting conditions of their names, the
    /// import has dropped the mesh sizes of the surfaces it lacks (#248),
    /// and the External flow template's flow box is fitted around it, once.
    /// All are kept in the command's result, so Undo of the import puts
    /// back the conditions, the sizes, the box and the wish to fit it, and
    /// Redo the import's result. Only an import's first preview settles it:
    /// a model put back
    /// by Undo or Redo, or read again, is as its import left the setup.
    pub(super) fn settle_import_setup(&mut self) {
        let (model, geometry) = (self.geometry_imports, self.geometry.clone());
        if self.unsettled_import != Some(model) {
            return;
        }
        let imported = (self.history.undo.iter().rev())
            .find_map(|command| match &command.after {
                Change::Model(after) => Some(after.model == model && after.geometry == geometry),
                _ => None,
            })
            .unwrap_or(false);
        if !imported {
            return;
        }
        self.unsettled_import = None;
        if self.domain.fit_to_model && !self.domain.internal() {
            if let Some(bounds) = self.preview_bounds() {
                self.domain.fit_around(bounds);
                self.domain.fit_to_model = false;
            }
        }
        // A box saved without its size becomes the one its case used
        // (#169), as part of the import, so Undo puts back the model and
        // the box together.
        if let Some(bounds) = self.preview_bounds() {
            if !self.domain.make_generated_box_explicit(bounds) && self.domain.enabled {
                // A new model in a box kept as it was may cover the
                // mesher's seed point: it is placed again (#198).
                self.domain.keep_fluid_point_valid(Some(bounds));
            }
        }
        let (fit, unplaced) = (self.volume_state(), self.domain.unplaced.clone());
        let conditions = self.domain.condition_table();
        let sizing = self.domain.sizing_state();
        let after = (self.history.undo.iter_mut().rev()).find_map(|c| match &mut c.after {
            Change::Model(after) => Some(after),
            _ => None,
        });
        if let Some(after) = after {
            after.volume = fit;
            after.unplaced = unplaced;
            after.conditions = conditions;
            after.sizing = sizing;
        }
    }

    /// Put back the model `state`: a file changed or removed since is put
    /// back from its kept bytes as a private copy (one per kept model,
    /// whatever the number of Undo and Redo), and a STEP model is shown
    /// from its kept preview with no tool run. An STL is read again; a STEP
    /// model with no kept preview is previewed on request.
    fn put_model(&mut self, state: &ModelState) {
        let geometry = match &state.source {
            Some(bytes) if !super::home::source_matches(&state.geometry, bytes) => {
                let made = state
                    .copy
                    .get()
                    .filter(|copy| super::home::source_matches(copy, bytes));
                match made.map_or_else(|| self.private_copy(&state.geometry, bytes), Ok) {
                    Ok(copy) => {
                        state.copy.set(&copy);
                        copy
                    }
                    Err(error) => {
                        self.detail = format!("The replaced model was not put back: {error}");
                        state.geometry.clone()
                    }
                }
            }
            _ => state.geometry.clone(),
        };
        self.forget_model_preview();
        self.geometry = geometry;
        self.geometry_imports = state.model;
        self.scale = state.scale;
        self.face_names = state.names.clone();
        self.face_fingerprints = state.fingerprints.clone();
        self.face_selection.clear();
        self.geometry_tree.hidden = state.hidden.clone();
        self.geometry_tree.names = state.body_names.clone();
        self.body_fingerprints = state.body_fingerprints.clone();
        self.geometry_tree.selected = None;
        self.materials = state.materials.clone();
        self.domain.unplaced = state.unplaced.clone();
        // Before the model is read again: its regions keep these rows.
        self.domain.put_condition_table(state.conditions.as_ref());
        // Its regions also keep these sizes (#248).
        self.domain.put_sizing(state.sizing.as_ref());
        if self.geometry.is_empty() {
            return;
        }
        let stl = fluidcraft::geometry::SourceKind::of(std::path::Path::new(&self.geometry))
            .is_ok_and(|kind| kind == fluidcraft::geometry::SourceKind::Stl);
        match &state.preview {
            Some(stored) => self.restore_preview(stored.clone()),
            None if stl => self.preview_geometry(),
            None => {}
        }
    }

    /// The model is a private copy Undo or Redo of Import geometry put
    /// back (see [`KEPT_COPY_USED`]).
    pub(super) fn model_is_kept_copy(&self) -> bool {
        let folder = std::path::Path::new(&self.geometry).parent();
        folder.is_some_and(|folder| {
            folder
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with(RESTORED))
                && self.documents.is_private_folder(folder.parent())
        })
    }

    /// Write `bytes` as a private, read-only copy named as `original`, in
    /// the open document's private folder.
    fn private_copy(&mut self, original: &str, bytes: &[u8]) -> anyhow::Result<String> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let folder = self.documents.private_folder()?.join(format!(
            "{RESTORED}{}",
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&folder)?;
        let name = std::path::Path::new(original)
            .file_name()
            .ok_or_else(|| anyhow::anyhow!("the model has no file name"))?;
        let copy = folder.join(name);
        std::fs::write(&copy, bytes)?;
        let mut permissions = std::fs::metadata(&copy)?.permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(&copy, permissions)?;
        copy.into_os_string()
            .into_string()
            .map_err(|_| anyhow::anyhow!("the private folder is not valid UTF-8"))
    }

    /// Import geometry: make `path` the model in `scale` (the current one
    /// when `None`) and preview it, as a named command that keeps the
    /// model it replaces.
    pub(super) fn import_model_command(&mut self, path: String, scale: Option<f32>) {
        let before = self.model_state();
        if let Some(scale) = scale {
            self.scale = scale;
        }
        self.import_model(path);
        self.unsettled_import = Some(self.geometry_imports);
        let after = self.model_state();
        self.record(
            IMPORT_GEOMETRY,
            Change::Model(Box::new(before)),
            Change::Model(Box::new(after)),
        );
    }

    /// The preview of an imported model is read: Redo of its Import
    /// geometry shows it from it too, with the names it was given.
    pub(super) fn settle_import(&mut self) {
        let state = self.model_state();
        for command in self.history.undo.iter_mut().rev() {
            if let Change::Model(after) = &mut command.after {
                if after.model == state.model && after.geometry == state.geometry {
                    if after.preview.is_none() && after.source.is_some() {
                        after.preview = state.preview.clone();
                        after.names = state.names.clone();
                        after.fingerprints = state.fingerprints.clone();
                        after.body_names = state.body_names.clone();
                        after.body_fingerprints = state.body_fingerprints.clone();
                    }
                    return;
                }
            }
        }
    }

    /// Read the model again at its current scale: a STEP model from its
    /// kept face-tagged preview with no tool run while the file still holds
    /// the bytes it was made from, else as a preview.
    pub(super) fn read_model_again(&mut self) {
        match self.kept_store().cloned() {
            Some(stored) => self.restore_preview(stored),
            None => self.preview_geometry(),
        }
    }

    /// Every length of the study, as a resize changes them.
    fn study_lengths(&self) -> StudyLengths {
        StudyLengths {
            scale: self.scale,
            model: self.geometry_imports,
            setup: self.domain.setup.clone(),
            draft: self.domain.internal_draft().cloned(),
            offsets: (self.fields.slices.items().iter())
                .map(|s| (s.id, s.offset))
                .collect(),
        }
    }

    /// Resize the study from the lengths at `from` to those at `to` by
    /// `factor`. Each length still as `from` left it takes its exact value
    /// at `to`; one edited since is multiplied by `factor`, so the edit is
    /// kept. The model's scale is the file's unit: one chosen since (Model
    /// units) or a model imported since belongs to that model and is left
    /// alone.
    fn resize_lengths(&mut self, from: &StudyLengths, to: &StudyLengths, factor: f64) {
        use fluidcraft::{domain::Setup, internal_flow::InternalFlow};
        let now = self.study_lengths();
        let rescaled = now.model == from.model
            && now.scale.to_bits() == from.scale.to_bits()
            && to.scale.to_bits() != now.scale.to_bits();
        if rescaled {
            self.scale = to.scale;
        }
        let mut setup = now.setup;
        resize_each(
            &mut setup,
            Some(&from.setup),
            Some(&to.setup),
            factor,
            Setup::box_lengths_mut,
        );
        if let Some(flow) = &mut setup.internal {
            let (from, to) = (from.setup.internal.as_ref(), to.setup.internal.as_ref());
            resize_each(flow, from, to, factor, InternalFlow::lengths_mut);
        }
        // Each refinement region, matched by name: one added since has no
        // exact value at either end and is multiplied.
        let named = |setup: &Setup, name: &str| {
            (setup.refinement_regions.iter())
                .find(|r| r.name() == name)
                .cloned()
        };
        for region in &mut setup.refinement_regions {
            let name = region.name().to_owned();
            let (was, exact) = (named(&from.setup, &name), named(&to.setup, &name));
            resize_each(
                region,
                was.as_ref(),
                exact.as_ref(),
                factor,
                fluidcraft::domain::RefinementRegion::lengths_mut,
            );
        }
        self.domain.setup = setup;
        let mut draft = now.draft;
        if let Some(flow) = &mut draft {
            let (from, to) = (from.draft.as_ref(), to.draft.as_ref());
            resize_each(flow, from, to, factor, InternalFlow::lengths_mut);
        }
        self.domain.set_internal_draft(draft);
        for (id, offset) in now.offsets {
            let exact = (from.offsets.contains(&(id, offset)))
                .then(|| to.offsets.iter().find(|(i, _)| *i == id))
                .flatten();
            if let Some(slice) = self.fields.slices.get_mut(id) {
                slice.offset = exact.map_or(offset * factor, |(_, o)| *o);
            }
        }
        // A resized model is read again at its new size, a STEP model from
        // its kept preview.
        if rescaled && !self.geometry.is_empty() {
            self.read_model_again();
        }
    }

    /// The one place a converted setup value is written outside document
    /// replacement (`apply_setup_value`): `to`, replacing `from`.
    fn write(&mut self, from: &Change, to: &Change) {
        match to {
            Change::Materials(materials) => self.materials = (**materials).clone(),
            Change::Ranks(ranks) => self.ranks = (*ranks).max(1),
            Change::Solve(settings) => self.solve_settings.settings = *settings,
            Change::Initial(conditions) => self.initial_conditions = (**conditions).clone(),
            // Display only: no length changes.
            Change::LengthUnits(system) => self.unit_system = *system,
            Change::Temperature(unit) => self.temperature = *unit,
            Change::Resize(resized) => {
                let Change::Resize(from) = from else {
                    unreachable!("both ends of a command are the same kind")
                };
                self.resize_lengths(&from.lengths, &resized.lengths, resized.factor);
            }
            Change::FieldUnit { key, unit } => {
                match unit {
                    Some(unit) => self.field_units.insert(key.clone(), *unit),
                    None => self.field_units.remove(key),
                };
            }
            Change::ModelScale(scale) => {
                self.scale = *scale;
                if !self.geometry.is_empty() {
                    self.read_model_again();
                }
            }
            Change::FaceNames(naming) => {
                self.face_names = naming.names.clone();
                self.face_name_choices = naming.choices.clone();
                let regions = self.face_regions();
                self.domain.import_regions(&regions);
                self.regions = Some(regions);
            }
            Change::Model(state) => {
                self.put_model(state);
                // The flow box only where the import fitted it.
                if let Change::Model(from) = from {
                    if from.volume != state.volume {
                        self.put_volume(&state.volume);
                    }
                }
            }
            Change::Boundaries(state) => self.put_boundaries(state),
            Change::Mesh(state) => self.put_mesh(state),
            Change::Volume(fit) => self.put_volume(fit),
            Change::Flow(state) => {
                let was = self.domain.internal();
                self.domain.setup.internal = state.internal.clone();
                self.domain.set_internal_draft(state.draft.clone());
                self.domain.unplaced = state.unplaced.clone();
                self.put_volume(&state.volume);
                self.mark_flow_review(was);
            }
            Change::BodyNames(names) => self.geometry_tree.names = names.clone(),
            Change::StudyNames(study) => {
                // The Study folder's root never changes with a name (#214):
                // the record keeps the root it has.
                let root = self
                    .documents
                    .study
                    .as_ref()
                    .map_or_else(|| study.1.clone(), |(_, root)| root.clone());
                self.documents.study = Some((study.0.clone(), root));
            }
            Change::Several(changes) => {
                let Change::Several(from) = from else {
                    unreachable!("both ends of a command are the same kind")
                };
                for (from, to) in from.iter().zip(changes) {
                    self.write(from, to);
                }
            }
        }
    }

    /// Run a named setup command. Returns false, recording nothing, when the
    /// value is already set.
    pub(super) fn execute(&mut self, name: &'static str, change: Change) -> bool {
        let before = self.current(&change);
        if before == change {
            return false;
        }
        self.write(&before, &change);
        if matches!(change, Change::Ranks(_)) {
            // A count the user edited stays fixed (#296): the automatic
            // default no longer follows the case's domain size.
            self.ranks_chosen = true;
        }
        let after = self.current(&change);
        self.record(name, before, after);
        true
    }

    /// Push a command that has been applied onto the undo stack.
    fn record(&mut self, name: &'static str, before: Change, after: Change) {
        // The setup is now the user's: a box saved without its size is no
        // longer settled on loading (see `settle_legacy_box`).
        self.legacy_box_pending = false;
        (self.output.log).remark(&format!("Setup: {name}. {}", self.describe(&after)));
        self.history.undo.push_back(Command {
            name,
            before,
            after,
        });
        if self.history.undo.len() > DEPTH {
            self.history.undo.pop_front();
        }
        self.history.redo.clear();
        self.history.bound_kept_models();
    }

    /// Record a pending edit (the Ranks value being typed or dragged) as its
    /// command now. Called before anything that acts on the setup or leaves
    /// the field: Save, Save As, starting a run, solve or mesh, navigation,
    /// Undo, Redo, and opening, closing or starting a document or scenario.
    pub(super) fn commit_drafts(&mut self) {
        if let Some(ranks) = self.history.ranks_draft.take() {
            self.execute(EDIT_SOLVE_SETTINGS, Change::Ranks(ranks));
        }
        if let Some((name, before)) = self.history.volume_edit.take() {
            let after = self.volume_state();
            if after != before {
                self.record(name, Change::Volume(before), Change::Volume(after));
            }
        }
    }

    /// Put back the External volume `fit`.
    fn put_volume(&mut self, state: &VolumeState) {
        self.domain.fit_to_model = state.fits_model;
        self.domain.enabled = state.enabled;
        state.size.put(&mut self.domain.setup);
    }

    /// Start or continue an External volume edit named `name` (#169): the
    /// box before it is kept, and the command recorded by
    /// [`Self::commit_drafts`]. An edit of another kind in progress is
    /// recorded first, ending at `before`. Call it with the box as it was
    /// before this change.
    pub(super) fn begin_volume_edit(&mut self, name: &'static str, before: VolumeState) {
        if let Some((other, start)) = self.history.volume_edit.take_if(|(n, _)| *n != name) {
            if start != before {
                let end = before.clone();
                self.record(other, Change::Volume(start), Change::Volume(end));
            }
        }
        self.history.volume_edit.get_or_insert((name, before));
    }

    /// Undo is offered when there is a command and the setup can be edited.
    pub(super) fn undo_enabled(&self) -> bool {
        self.history.undo_name().is_some() && self.case_editable()
    }
    pub(super) fn redo_enabled(&self) -> bool {
        self.history.redo_name().is_some() && self.case_editable()
    }

    /// Edit → Undo: put back the value the last command replaced.
    pub(super) fn undo(&mut self) {
        if !self.case_editable() {
            return self.announce_unavailable("Undo");
        }
        // A typed value is committed first, so Undo reverts it.
        self.commit_drafts();
        let Some(command) = self.history.undo.pop_back() else {
            self.status = "Nothing to undo.".into();
            return;
        };
        self.write(&command.after, &command.before);
        self.status = format!("Undo {}. {}", command.name, self.describe(&command.before));
        self.history.redo.push(command);
    }

    /// Edit → Redo: apply the last undone command again.
    pub(super) fn redo(&mut self) {
        if !self.case_editable() {
            return self.announce_unavailable("Redo");
        }
        // A typed value is a new command: it drops the redo stack.
        self.commit_drafts();
        let Some(command) = self.history.redo.pop() else {
            self.status = "Nothing to redo.".into();
            return;
        };
        self.write(&command.before, &command.after);
        self.status = format!("Redo {}. {}", command.name, self.describe(&command.after));
        self.history.undo.push_back(command);
    }

    fn describe(&self, change: &Change) -> String {
        match change {
            Change::Materials(materials) => self.describe_materials(materials),
            Change::Ranks(ranks) => format!("Ranks: {ranks}."),
            Change::Solve(settings) => super::solve_dialog::describe(settings),
            Change::Initial(conditions) => self.describe_initial(conditions),
            Change::LengthUnits(system) => format!("Length units: {}.", system.label()),
            Change::Temperature(unit) => format!("Temperature units: {}.", unit.symbol()),
            Change::FieldUnit { key, unit } => {
                let unit = unit.or_else(|| self.field_units.get(key).copied());
                match unit {
                    Some(unit) => format!("Unit: {}.", unit.symbol()),
                    None => "Unit: the default.".into(),
                }
            }
            Change::ModelScale(scale) => format!("Model unit: {}.", model_unit(*scale)),
            Change::Resize(resized) => format!(
                "Model unit: {}, with the setup resized.",
                model_unit(resized.lengths.scale)
            ),
            Change::FaceNames(naming) => {
                match fluidcraft::step_faces::region_names(&naming.names) {
                    regions if regions.is_empty() => "No faces named.".into(),
                    regions => format!("Boundary regions: {}.", regions.join(", ")),
                }
            }
            Change::Model(state) => match std::path::Path::new(&state.geometry).file_name() {
                Some(name) if self.model_is_kept_copy() => {
                    format!("Model: {}. {KEPT_COPY_USED}", name.to_string_lossy())
                }
                Some(name) => format!("Model: {}.", name.to_string_lossy()),
                None => "No model.".into(),
            },
            Change::Boundaries(state) => self.describe_boundaries(state),
            Change::Mesh(state) => self.describe_mesh(state),
            Change::Volume(fit) => self.describe_volume(fit),
            Change::Flow(state) => {
                let internal = state.volume.enabled && state.internal.is_some();
                let flow = if internal {
                    "Internal flow"
                } else {
                    "External flow"
                };
                format!("Flow type: {flow}.")
            }
            Change::BodyNames(names) => {
                if names.is_empty() {
                    "No bodies named.".into()
                } else {
                    let named: Vec<&str> = names.iter().map(|(_, name)| name.as_str()).collect();
                    format!("Body names: {}.", named.join(", "))
                }
            }
            Change::StudyNames(study) => {
                let (study, _) = study.as_ref();
                let mut parts = Vec::new();
                if let Some(design) = study.designs.first() {
                    parts.push(format!("Design: {}.", design.name));
                    if let Some(geometry) = design.geometry_name.as_deref() {
                        parts.push(format!("Geometry: {geometry}."));
                    }
                    if !design.scenarios.is_empty() {
                        let scenarios: Vec<&str> =
                            design.scenarios.iter().map(|s| s.name.as_str()).collect();
                        parts.push(format!("Scenarios: {}.", scenarios.join(", ")));
                    }
                }
                if parts.is_empty() {
                    "No names.".into()
                } else {
                    parts.join(" ")
                }
            }
            // The first change is what the command is named after; the
            // units it keeps go with it unannounced.
            Change::Several(changes) => changes
                .first()
                .map(|c| self.describe(c))
                .unwrap_or_default(),
        }
    }

    /// External volume: its size, in the study's length unit.
    fn describe_volume(&self, fit: &VolumeState) -> String {
        let unit = self.domain.clearance_unit();
        let size: Vec<String> = (0..3)
            .map(|i| {
                super::domain_editor::length_text(
                    unit,
                    fit.size.envelope_max[i] - fit.size.envelope_min[i],
                )
            })
            .collect();
        format!("External volume: {}.", size.join(" × "))
    }

    /// Change length units to `to` (Preferences → Units, #172): keep the
    /// model's size and convert the numbers shown and typed. Values are
    /// stored in SI (ADR 0007), so no physical value changes and nothing
    /// the case files or results are written from: it is not locked by
    /// results (#172, ADR 0027). Returns false, recording nothing, when
    /// `to` is already the system.
    pub(super) fn change_length_units(&mut self, to: UnitSystem) -> bool {
        // A value being typed is applied in the units it was typed in.
        self.commit_drafts();
        if !self.execute(CHANGE_LENGTH_UNITS, Change::LengthUnits(to)) {
            return false;
        }
        let unit = to.length();
        self.status = format!(
            "Length units: {}. The model keeps its size: 1 m is shown as {}.",
            to.label(),
            unit.format(1.0, unit.decimals_for(0))
        );
        true
    }

    /// Change the study's temperature units to `to` (Preferences → Units,
    /// #315): the temperature a value is shown and typed in, chosen apart
    /// from the length. Values are stored in SI (ADR 0007), so no physical
    /// value changes and nothing the case files or results are written from:
    /// it is a display change, like Change length units. Returns false,
    /// recording nothing, when `to` is already the temperature unit.
    pub(super) fn change_temperature(&mut self, to: fluidcraft::units::TemperatureUnit) -> bool {
        // A value being typed is applied in the units it was typed in.
        self.commit_drafts();
        if !self.execute(CHANGE_TEMPERATURE_UNITS, Change::Temperature(to)) {
            return false;
        }
        self.status = format!(
            "Temperature units: {}. Values are stored in SI; only what is shown or typed changes.",
            to.symbol()
        );
        true
    }

    /// Model unit… with Resize the setup with the model: read the model's
    /// numbers in units of `scale` metres and multiply every length of the
    /// study by the same factor: the setup, the internal-flow settings kept
    /// while External flow is selected, and the slice offsets. One named
    /// command, Change model unit. Returns false, recording nothing, when
    /// `scale` is already the model's.
    pub(super) fn resize_model_with_setup(&mut self, scale: f32) -> bool {
        if scale.to_bits() == self.scale.to_bits() {
            return false;
        }
        let factor = fluidcraft::units::resize_factor(f64::from(self.scale), f64::from(scale));
        let lengths = self.study_lengths();
        let mut resized = lengths.scaled(factor);
        // The chosen unit exactly, whatever the product rounds to.
        resized.scale = scale;
        let before = Change::Resize(Box::new(Resized {
            factor: 1.0 / factor,
            lengths,
        }));
        let after = Change::Resize(Box::new(Resized {
            factor,
            lengths: resized,
        }));
        self.write(&before, &after);
        self.record(CHANGE_MODEL_UNIT, before, after);
        let figures = fluidcraft::units::significant(factor, 4);
        let figures = match figures.contains('.') {
            true => figures.trim_end_matches('0').trim_end_matches('.'),
            false => &figures,
        };
        self.status = format!(
            "Model unit: {}. The model and every length of the setup are resized by the same factor (×{figures}).",
            model_unit(scale)
        );
        true
    }

    /// The unit a value field shows: its own, else the default for its
    /// quantity in this study.
    pub(super) fn field_unit(&self, key: &str, quantity: Quantity) -> Unit {
        self.units()
            .field(quantity, self.field_units.get(key).copied())
    }

    /// Change unit: show field `key` in `unit` from now on. The value is
    /// unchanged; only how it is shown and typed. A unit that does not
    /// measure `quantity` is refused.
    pub(super) fn choose_field_unit(&mut self, key: &str, quantity: Quantity, unit: Unit) -> bool {
        if !unit.measures(quantity) || self.field_unit(key, quantity) == unit {
            return false;
        }
        let recorded = self.execute(
            CHANGE_UNIT,
            Change::FieldUnit {
                key: key.into(),
                unit: Some(unit),
            },
        );
        if recorded {
            self.status = format!("Unit: {}.", unit.symbol());
        }
        recorded
    }

    /// The Solve stage's Ranks field. The value is a draft while it is
    /// dragged or typed in; the command is recorded when the edit ends or
    /// [`Self::commit_drafts`] runs. Each step of Up, Down, Page Up, Page
    /// Down or the screen reader's Increment and Decrement is one command,
    /// recorded at once (#77).
    pub(super) fn ranks_field(&mut self, ui: &mut super::egui::Ui) {
        let steps = super::spin::take_steps(ui, ui.next_auto_id());
        if steps != 0 {
            let now = self.history.ranks_draft.unwrap_or(self.ranks) as f64;
            let range = *RANKS.start() as f64..=*RANKS.end() as f64;
            let next = super::spin::stepped(now, steps, 1.0, 0, Some(&range));
            if next != now {
                self.history.ranks_draft = Some(next as usize);
                self.commit_drafts();
            }
        }
        let mut shown = self.history.ranks_draft.unwrap_or(self.ranks);
        let response = ui.add(
            super::egui::DragValue::new(&mut shown)
                .range(RANKS)
                .prefix("Ranks: "),
        );
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_label("Ranks"));
        if response.changed() {
            self.history.ranks_draft = Some(shown);
        }
        let editing = response.dragged() || (response.has_focus() && ui.ctx().text_edit_focused());
        if !editing {
            self.commit_drafts();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AIR: &str = "default/fluid/dry_air";
    const WATER: &str = "default/fluid/water";

    fn flow_box() -> Vec<String> {
        vec![fluidcraft::geometry_tree::Key::FlowBox.text()]
    }

    #[test]
    fn a_command_is_undone_and_redone_exactly() {
        let mut app = Workspace::default();
        assert_eq!(undo_label(&app.history), "Undo");
        assert!(!app.undo_enabled() && !app.redo_enabled());
        // External flow: the flow box holds the fluid; it starts Unassigned.
        assert_eq!(app.scenario_fluid_id(), None);
        assert!(app.apply_material(&flow_box(), AIR));
        assert_eq!(app.scenario_fluid_id(), Some("dry_air"));
        assert_eq!(undo_label(&app.history), "Undo Edit material");
        assert_eq!(redo_label(&app.history), "Redo");
        app.undo();
        assert_eq!(app.scenario_fluid_id(), None);
        assert_eq!(
            app.status,
            "Undo Edit material. External volume: Unassigned. Environment: 101325 Pa, 20 °C."
        );
        assert_eq!(undo_label(&app.history), "Undo");
        assert_eq!(redo_label(&app.history), "Redo Edit material");
        app.redo();
        assert_eq!(app.scenario_fluid_id(), Some("dry_air"));
        assert_eq!(undo_label(&app.history), "Undo Edit material");
        // The Environment is its own named command.
        let mut warm = app.materials.environment;
        warm.temperature_k = 313.15;
        assert!(app.apply_environment(warm));
        assert_eq!(undo_label(&app.history), "Undo Edit scenario environment");
        app.undo();
        assert_eq!(app.materials.environment.temperature_k, 293.15);
        assert_eq!(app.scenario_fluid_id(), Some("dry_air"));
    }

    /// #174 (ADR 0016): in the foot system, water → dry air changes the
    /// default pressure unit from psi to in H₂O. An outlet holding a value
    /// keeps psi, in the same Edit material command; one at 0 Pa and one
    /// added afterwards follow the new default; Undo puts the fluid and the
    /// unit back together, Redo both again.
    #[test]
    fn a_fluid_of_another_phase_keeps_the_unit_of_entered_pressures() {
        use super::super::domain_editor::outlet_pressure_key;
        use fluidcraft::internal_flow::Boundary;
        let mut app = Workspace {
            unit_system: UnitSystem::Foot,
            // The foot system's historical companion temperature (#315:
            // the temperature is a choice of its own).
            temperature: fluidcraft::units::TemperatureUnit::Fahrenheit,
            ..Default::default()
        };
        app.domain.set_internal(true);
        let body = vec![fluidcraft::geometry_tree::Key::Body.text()];
        assert!(app.apply_material(&body, WATER));
        let flow = app.domain.setup.internal.as_mut().unwrap();
        // One psi, entered, and a second outlet left at 0 Pa.
        flow.boundaries
            .insert("outlet".into(), Boundary::pressure(6894.757));
        flow.boundaries
            .insert("vent".into(), Boundary::pressure(0.0));
        let (outlet, vent) = (outlet_pressure_key("outlet"), outlet_pressure_key("vent"));
        let unit = |app: &Workspace, key: &str| app.field_unit(key, Quantity::Pressure);
        assert_eq!(unit(&app, &outlet), Unit::Psi);
        assert_eq!(unit(&app, &vent), Unit::Psi);
        assert!(app.apply_material(&body, AIR));
        assert_eq!(app.history.undo_names(), [EDIT_MATERIAL, EDIT_MATERIAL]);
        assert_eq!(unit(&app, &outlet), Unit::Psi, "entered: keeps its unit");
        assert_eq!(app.field_units.get(&outlet), Some(&Unit::Psi));
        assert_eq!(unit(&app, &vent), Unit::InchOfWater, "0 Pa: follows");
        // The value in Pa is as entered: a static pressure.
        let pressure = |app: &Workspace| {
            app.domain.setup.internal.as_ref().unwrap().boundaries["outlet"].clone()
        };
        assert_eq!(pressure(&app), Boundary::pressure(6894.757));
        // The Environment pressure still holds its default: it follows.
        assert!(!app.field_units.contains_key("environment_pressure"));
        // A new outlet starts in the gas default.
        let new = outlet_pressure_key("outlet 2");
        assert_eq!(unit(&app, &new), Unit::InchOfWater);
        app.undo();
        assert_eq!(app.scenario_fluid_id(), Some("water"));
        assert!(!app.field_units.contains_key(&outlet));
        assert_eq!(unit(&app, &outlet), Unit::Psi);
        assert_eq!(
            app.status,
            "Undo Edit material. Environment: 14.6959 psi, 68 °F."
        );
        app.redo();
        assert_eq!(app.scenario_fluid_id(), Some("dry_air"));
        assert_eq!(app.field_units.get(&outlet), Some(&Unit::Psi));
        // A unit chosen for a field is its own: a phase change leaves it.
        app.undo();
        app.undo();
        assert!(app.choose_field_unit(&outlet, Quantity::Pressure, Unit::Kilopascal));
        assert!(app.apply_material(&body, WATER));
        assert!(app.apply_material(&body, AIR));
        assert_eq!(app.field_units.get(&outlet), Some(&Unit::Kilopascal));
        // In a metric system both phases use Pa: nothing is kept.
        let mut metric = Workspace::default();
        metric.domain.set_internal(true);
        assert!(metric.apply_material(&body, WATER));
        metric
            .domain
            .setup
            .internal
            .as_mut()
            .unwrap()
            .boundaries
            .insert("outlet".into(), Boundary::pressure(5.0));
        assert!(metric.apply_material(&body, AIR));
        assert!(metric.field_units.is_empty());
    }

    /// An entered Environment pressure keeps its unit too.
    #[test]
    fn an_entered_environment_pressure_keeps_its_unit() {
        let mut app = Workspace {
            unit_system: UnitSystem::Inch,
            ..Default::default()
        };
        assert!(app.apply_material(&flow_box(), WATER));
        let mut high = app.materials.environment;
        high.pressure_pa = 200_000.0;
        assert!(app.apply_environment(high));
        assert!(app.apply_material(&flow_box(), AIR));
        assert_eq!(
            app.field_units.get("environment_pressure"),
            Some(&Unit::Psi)
        );
        app.undo();
        assert!(!app.field_units.contains_key("environment_pressure"));
    }

    #[test]
    fn setting_the_same_value_records_nothing() {
        let mut app = Workspace::default();
        assert!(app.apply_material(&flow_box(), WATER));
        assert!(!app.apply_material(&flow_box(), WATER));
        assert!(!app.apply_environment(app.materials.environment));
        assert_eq!(app.history.undo_names(), [EDIT_MATERIAL]);
        // An Environment below absolute zero is refused, recording nothing.
        let mut cold = app.materials.environment;
        cold.temperature_k = 0.0;
        assert!(!app.apply_environment(cold));
        assert_eq!(app.history.undo_names(), [EDIT_MATERIAL]);
    }

    #[test]
    fn a_new_command_drops_the_redo_stack() {
        let mut app = Workspace::default();
        app.execute(EDIT_SOLVE_SETTINGS, Change::Ranks(4));
        app.undo();
        assert_eq!(app.ranks, 1);
        app.apply_material(&flow_box(), AIR);
        assert_eq!(app.history.redo_name(), None);
        assert_eq!(app.history.undo_names(), [EDIT_MATERIAL]);
    }

    #[test]
    fn change_length_units_keeps_the_size_and_undoes() {
        use fluidcraft::units::UnitSystem;
        let mut app = Workspace {
            scale: 0.001,
            ..Default::default()
        };
        let setup = app.domain.setup.clone();
        assert_eq!(
            app.unit_system,
            UnitSystem::Millimetre,
            "a new study is in mm"
        );
        assert!(app.change_length_units(UnitSystem::Metre));
        assert_eq!(app.unit_system, UnitSystem::Metre);
        assert_eq!(app.length_unit(), fluidcraft::units::LengthUnit::Metre);
        assert_eq!((app.scale, &app.domain.setup), (0.001, &setup), "same size");
        assert_eq!(undo_label(&app.history), "Undo Change length units");
        assert_eq!(
            app.status,
            "Length units: metre. The model keeps its size: 1 m is shown as 1 m."
        );
        app.undo();
        assert_eq!(app.unit_system, UnitSystem::Millimetre);
        assert_eq!(app.status, "Undo Change length units. Length units: mm.");
        app.redo();
        assert_eq!(app.unit_system, UnitSystem::Metre);
        // The same system changes nothing and records nothing.
        assert!(!app.change_length_units(UnitSystem::Metre));
        assert_eq!(app.history.undo_names(), [CHANGE_LENGTH_UNITS]);
    }

    /// #172: the unit system is display only. Nothing the case files are
    /// written from changes (ADR 0007: values are stored in SI), so a
    /// created case is not rewritten, and no stored length moves.
    #[test]
    fn a_unit_system_change_leaves_the_case_files_as_they_are() {
        let mut app = sized_app();
        let (fingerprint, setup, offsets) = (
            app.fingerprint(),
            app.domain.setup.clone(),
            slice_offsets(&app),
        );
        let draft = app.domain.internal_draft().cloned();
        for system in UnitSystem::ALL.into_iter().rev() {
            app.change_length_units(system);
            assert_eq!(app.unit_system, system);
            assert_eq!(app.fingerprint(), fingerprint, "{system:?}");
            assert_eq!(app.scale, 0.001, "{system:?}");
            assert_eq!(app.domain.setup, setup, "{system:?}");
            assert_eq!(app.domain.internal_draft().cloned(), draft, "{system:?}");
            assert_eq!(slice_offsets(&app), offsets, "{system:?}");
        }
    }

    /// Model unit… with Resize the setup with the model (the former
    /// "Resize the model" of Change length units): the numbers stay, the
    /// study's unit system too.
    #[test]
    fn model_unit_can_resize_the_setup_with_the_model() {
        let mut app = Workspace {
            scale: 0.001,
            ..Default::default()
        };
        let setup = app.domain.setup.clone();
        assert!(app.resize_model_with_setup(0.0254));
        // The numbers stay: 1 mm of the model becomes 1 in.
        assert_eq!(app.scale, 0.0254);
        assert_eq!(app.domain.setup, setup.scaled(25.4));
        assert_eq!(app.unit_system, UnitSystem::Millimetre, "display unchanged");
        assert_eq!(undo_label(&app.history), "Undo Change model unit");
        assert!(app.status.contains("resized"), "{}", app.status);
        app.undo();
        assert_eq!((app.scale, &app.domain.setup), (0.001, &setup));
        assert_eq!(
            app.status,
            "Undo Change model unit. Model unit: mm, with the setup resized."
        );
        // The same unit changes nothing and records nothing.
        assert!(!app.resize_model_with_setup(0.001));
        assert_eq!(app.history.undo_name(), None);
    }

    /// An app with a model in mm, a Flow box, an internal-flow setup kept
    /// while External flow is selected, and a slice.
    fn sized_app() -> Workspace {
        let mut app = Workspace {
            scale: 0.001,
            ..Default::default()
        };
        app.domain.set_internal(true);
        {
            let flow = app.domain.setup.internal.as_mut().unwrap();
            flow.cell_size = 0.004;
            flow.momentum = fluidcraft::internal_flow::Momentum::KOmegaSst {
                turbulence_intensity: 0.05,
                mixing_length: Some(0.002),
            };
        }
        app.domain.set_internal(false);
        app.fields.slices.add_default(&[[0.0; 3], [1.0, 2.0, 4.0]]);
        app
    }

    fn slice_offsets(app: &Workspace) -> Vec<f64> {
        app.fields.slices.items().iter().map(|s| s.offset).collect()
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-12 * b.abs().max(1.0)
    }

    #[test]
    fn resizing_scales_every_length_of_the_study_and_undo_puts_them_back() {
        let mut app = sized_app();
        let (setup, offsets) = (app.domain.setup.clone(), slice_offsets(&app));
        let draft = app.domain.internal_draft().cloned().unwrap();
        assert!(app.resize_model_with_setup(0.0254));
        assert_eq!(app.domain.setup, setup.scaled(25.4));
        let resized = app.domain.internal_draft().unwrap();
        assert_eq!(resized.cell_size, 0.004 * 25.4, "the kept internal flow");
        assert_eq!(
            resized.momentum,
            fluidcraft::internal_flow::Momentum::KOmegaSst {
                turbulence_intensity: 0.05,
                mixing_length: Some(0.002 * 25.4),
            }
        );
        assert_eq!(slice_offsets(&app), [offsets[0] * 25.4], "slice offsets");
        app.undo();
        assert_eq!(app.scale, 0.001);
        assert_eq!(app.domain.setup, setup, "exactly as before");
        assert_eq!(app.domain.internal_draft(), Some(&draft));
        assert_eq!(slice_offsets(&app), offsets);
        app.redo();
        assert_eq!(app.scale, 0.0254);
        assert_eq!(app.domain.setup, setup.scaled(25.4));
        assert_eq!(slice_offsets(&app), [offsets[0] * 25.4]);
    }

    /// Review of #172: a refinement region is a length of the setup too;
    /// Model unit… with the setup resized multiplies it, Undo puts it back
    /// exactly, and a region edited since keeps its edit.
    #[test]
    fn resizing_scales_refinement_regions_and_undo_puts_them_back() {
        use fluidcraft::domain::RefinementRegion;
        let mut app = sized_app();
        let wake = RefinementRegion::Box {
            name: "wake".into(),
            min: [0.1, 0.2, 0.3],
            max: [0.4, 0.5, 0.6],
            cell_size: 0.004,
        };
        app.domain.setup.refinement_regions = vec![wake.clone()];
        let setup = app.domain.setup.clone();
        assert!(app.resize_model_with_setup(0.0254));
        assert_eq!(app.domain.setup, setup.scaled(25.4));
        assert_eq!(
            app.status,
            "Model unit: in. The model and every length of the setup are resized by the same factor (×25.4)."
        );
        app.undo();
        assert_eq!(
            app.domain.setup.refinement_regions,
            std::slice::from_ref(&wake),
            "exact"
        );
        app.redo();
        assert_eq!(app.domain.setup, setup.scaled(25.4));
        // An edit after the resize is kept, resized back by Undo.
        let RefinementRegion::Box { cell_size, .. } = &mut app.domain.setup.refinement_regions[0];
        *cell_size = 0.5;
        app.undo();
        let RefinementRegion::Box { min, cell_size, .. } = &app.domain.setup.refinement_regions[0];
        assert_eq!(*min, [0.1, 0.2, 0.3], "untouched lengths exact");
        assert!(close(*cell_size, 0.5 / 25.4), "edit kept: {cell_size}");
    }

    #[test]
    fn undoing_a_resize_keeps_a_later_edit() {
        let mut app = sized_app();
        assert!(app.resize_model_with_setup(0.0254));
        // Flow box, mesh and boundary edits are direct writes.
        app.domain.setup.cell_size = 0.5;
        app.domain.setup.envelope_max[0] = 40.0;
        app.undo();
        assert_eq!(app.unit_system, UnitSystem::Millimetre);
        assert_eq!(app.scale, 0.001);
        assert!(
            close(app.domain.setup.cell_size, 0.5 / 25.4),
            "edit kept, resized back"
        );
        assert!(close(app.domain.setup.envelope_max[0], 40.0 / 25.4));
        app.redo();
        assert!(close(app.domain.setup.cell_size, 0.5));
        assert!(close(app.domain.setup.envelope_max[0], 40.0));
    }

    #[test]
    fn an_edit_after_a_resize_leaves_every_other_length_exact() {
        let mut app = sized_app();
        let (setup, offsets) = (app.domain.setup.clone(), slice_offsets(&app));
        let draft = app.domain.internal_draft().cloned().unwrap();
        assert!(app.resize_model_with_setup(0.0254));
        app.domain.setup.cell_size = 0.5;
        app.undo();
        let bits = |v: &[f64]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
        assert_eq!(app.domain.setup.envelope_max, [1.0; 3]);
        assert_eq!(bits(&app.domain.setup.envelope_max), bits(&[1.0; 3]));
        assert_eq!(
            bits(&app.domain.setup.envelope_min),
            bits(&setup.envelope_min)
        );
        assert_eq!(
            bits(&app.domain.setup.fluid_point),
            bits(&setup.fluid_point)
        );
        assert_eq!(app.domain.internal_draft(), Some(&draft));
        assert_eq!(slice_offsets(&app), offsets);
        assert!(close(app.domain.setup.cell_size, 0.5 / 25.4), "edit kept");
        // Round trips leave the untouched lengths exact and the edit close.
        for _ in 0..1000 {
            app.redo();
            app.undo();
        }
        assert_eq!(bits(&app.domain.setup.envelope_max), bits(&[1.0; 3]));
        assert_eq!(app.domain.internal_draft(), Some(&draft));
        assert_eq!(slice_offsets(&app), offsets);
        assert!(close(app.domain.setup.cell_size, 0.5 / 25.4));
    }

    #[test]
    fn a_thousand_undo_redo_round_trips_of_a_resize_stay_exact() {
        let mut app = sized_app();
        let (setup, offsets) = (app.domain.setup.clone(), slice_offsets(&app));
        let draft = app.domain.internal_draft().cloned();
        assert!(app.resize_model_with_setup(0.0254));
        let resized = (app.domain.setup.clone(), slice_offsets(&app), app.scale);
        for _ in 0..1000 {
            app.undo();
            app.redo();
        }
        assert_eq!(
            (app.domain.setup.clone(), slice_offsets(&app), app.scale),
            resized
        );
        app.undo();
        assert_eq!(app.domain.setup, setup);
        assert_eq!(app.domain.internal_draft().cloned(), draft);
        assert_eq!((slice_offsets(&app), app.scale), (offsets, 0.001));
    }

    #[test]
    fn undoing_a_keep_size_change_never_touches_the_lengths() {
        let mut app = sized_app();
        assert!(app.change_length_units(UnitSystem::Metre));
        app.domain.setup.cell_size = 0.3;
        app.scale = 0.0254;
        let (setup, offsets) = (app.domain.setup.clone(), slice_offsets(&app));
        app.undo();
        assert_eq!(app.unit_system, UnitSystem::Millimetre);
        assert_eq!((app.scale, &app.domain.setup), (0.0254, &setup));
        assert_eq!(slice_offsets(&app), offsets);
        app.redo();
        assert_eq!(app.unit_system, UnitSystem::Metre);
        assert_eq!((app.scale, &app.domain.setup), (0.0254, &setup));
    }

    #[test]
    fn undoing_a_resize_after_choosing_another_file_unit_keeps_that_unit() {
        let mut app = sized_app();
        assert!(app.resize_model_with_setup(0.0254));
        assert_eq!(app.scale, 0.0254);
        // Model units: the file is in feet after all.
        app.scale = 0.3048;
        app.undo();
        assert_eq!(app.unit_system, UnitSystem::Millimetre);
        assert_eq!(app.scale, 0.3048, "the model chosen since is not resized");
        app.redo();
        assert_eq!(app.scale, 0.3048);
    }

    /// #172: results no longer lock the unit system: the change is display
    /// only, so the results stay valid.
    #[test]
    fn length_units_change_once_a_scenario_has_results() {
        use fluidcraft::units::UnitSystem;
        let mut app = Workspace::default();
        app.disk.results = true;
        app.disk.study_results = true;
        assert!(app.change_length_units(UnitSystem::Foot));
        assert_eq!(app.unit_system, UnitSystem::Foot);
        assert_eq!(app.history.undo_names(), [CHANGE_LENGTH_UNITS]);
    }

    #[test]
    fn a_field_unit_is_a_named_command() {
        use fluidcraft::units::{Quantity, Unit};
        let mut app = Workspace::default();
        assert_eq!(
            app.field_unit("temperature", Quantity::Temperature),
            Unit::Celsius
        );
        assert!(app.choose_field_unit("temperature", Quantity::Temperature, Unit::Fahrenheit));
        assert_eq!(
            app.field_unit("temperature", Quantity::Temperature),
            Unit::Fahrenheit
        );
        assert_eq!(undo_label(&app.history), "Undo Change unit");
        assert_eq!(app.status, "Unit: °F.");
        app.undo();
        assert_eq!(
            app.field_unit("temperature", Quantity::Temperature),
            Unit::Celsius
        );
        // A unit that does not measure the quantity is refused.
        assert!(!app.choose_field_unit("temperature", Quantity::Temperature, Unit::Pascal));
    }

    #[test]
    fn a_new_study_starts_in_the_startup_length_units() {
        use fluidcraft::units::UnitSystem;
        let mut app = Workspace::default();
        app.prefs.startup_length_units = UnitSystem::Foot;
        app.apply_setup_value(&serde_json::Value::Null, true);
        assert_eq!(app.unit_system, UnitSystem::Foot);
        assert_eq!(
            app.setup_value()["unit_system"],
            "ft",
            "saved with the study"
        );
        // A saved study keeps its own system, whatever the preference.
        app.apply_setup_value(&serde_json::json!({"unit_system": "cm"}), false);
        assert_eq!(app.unit_system, UnitSystem::Centimetre);
        // A study saved before #148 is in its model's length unit.
        app.geometry = "pipe.stl".into();
        app.apply_setup_value(&serde_json::json!({"scale": 0.0254}), false);
        assert_eq!(app.unit_system, UnitSystem::Inch);
        assert_eq!(
            app.temperature,
            fluidcraft::units::TemperatureUnit::Fahrenheit,
            "a study saved before #148 takes the Startup temperature for the system it settles in (#315)"
        );
        assert!(
            app.setup_value().get("unit_system").is_none(),
            "an older document is not changed by opening it"
        );
    }

    #[test]
    fn the_history_is_bounded() {
        let mut app = Workspace::default();
        for ranks in 2..(DEPTH + 10) {
            app.execute(EDIT_SOLVE_SETTINGS, Change::Ranks(ranks));
        }
        assert_eq!(app.history.undo.len(), DEPTH);
    }
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "commands_tests.rs"]
mod gui_tests;
