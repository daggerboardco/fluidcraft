//! Named, undoable setup commands (docs/adr/0015, #145).
//!
//! Every setup change in a converted area goes through [`Workspace::execute`],
//! which records a named command holding the value before and after. Edit →
//! Undo and Redo (Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z) walk the two stacks and are
//! named after the command ("Undo Edit material"). Converted so far: the
//! materials of the Scenario (Edit material, which assigns a material to
//! bodies and keeps the study's Local copies, and Edit scenario
//! environment, #149), the Solve stage's settings,
//! the study's **Unit system** (Change length units, #148), the unit
//! each value field shows (Change unit), and on Geometry (#147) the
//! model's unit (Change model unit) and the model itself (Import
//! geometry); on Boundary conditions (#150) each condition with the STEP
//! faces it names (Boundary condition, Remove boundary condition); on Mesh
//! (#152) the mesh sizes and wall layers (Edit mesh sizes, Autosize,
//! Remove all mesh sizes); in the Solve dialog (#153) Flow type, Momentum
//! model, Inlet turbulence intensity and Inlet length scale.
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
use fluidcraft::units::{Quantity, Resize, Unit, UnitSystem};

/// The name of a material change: the bodies' materials and the Local
/// copies they use.
pub(super) const EDIT_MATERIAL: &str = "Edit material";
/// The name of a change of the Scenario's Environment.
pub(super) const EDIT_ENVIRONMENT: &str = "Edit scenario environment";
/// The name of a change of a fluid body's initial condition (#151).
pub(super) const EDIT_INITIAL: &str = "Edit initial condition";
/// The name of a change to the settings on the Solve stage.
pub(super) const EDIT_SOLVE_SETTINGS: &str = "Edit solve settings";
/// The name of a change of the study's Unit system.
pub(super) const CHANGE_LENGTH_UNITS: &str = "Change length units";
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
/// The name of Mesh sizes…'s Apply (#152).
pub(super) const EDIT_MESH_SIZES: &str = "Edit mesh sizes";
/// The names of the Solve dialog's Physics settings (#153): the flow
/// type, the momentum model and its inlet turbulence (ADR 0011).
pub(super) const FLOW_TYPE: &str = "Flow type";
pub(super) const MOMENTUM_MODEL: &str = "Momentum model";
pub(super) const INLET_TURBULENCE_INTENSITY: &str = "Inlet turbulence intensity";
pub(super) const INLET_LENGTH_SCALE: &str = "Inlet length scale";
/// The name of the Solve dialog's gravity setting (#154, docs/adr/0017).
pub(super) const GRAVITY: &str = "Gravity";
/// The name of Autosize (#152).
pub(super) const AUTOSIZE: &str = "Autosize";
/// The name of the Mesh branch's Remove all (#152).
pub(super) const REMOVE_ALL_SIZES: &str = "Remove all mesh sizes";
/// Import geometry commands, newest first, that keep the bytes of the
/// model they replaced and of its preview (see the module documentation).
const KEPT_MODELS: usize = 4;
/// Why Change length units is not offered.
pub(super) const LENGTH_UNITS_LOCKED: &str =
    "Length units are locked: a Scenario of this study has results. Values can still be shown in other units from each field's unit selector.";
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
    /// The study's Unit system and, for a resize, the factor every length
    /// of the study is multiplied by to reach it.
    LengthUnits(Box<LengthUnits>),
    /// One value field's own unit, or `None` for its default.
    FieldUnit { key: String, unit: Option<Unit> },
    /// The model's metres per file unit (Model unit…).
    ModelScale(f32),
    /// The region name of each STEP face and the names offered for them.
    FaceNames(FaceNaming),
    /// The model itself (Import geometry).
    Model(Box<ModelState>),
    /// Every boundary condition, whole (#150).
    Boundaries(Box<super::boundary_conditions::BoundaryState>),
    /// Every mesh setting of the Mesh branch, whole (#152).
    Mesh(Box<super::mesh_sizes::MeshState>),
    /// The flow type: Internal flow (true) or External flow (#153).
    FlowType(bool),
    /// Internal flow's momentum model with its inlet turbulence (#153).
    Momentum(fluidcraft::internal_flow::Momentum),
    /// Internal flow's gravity in m/s², or off (#154).
    Gravity(Option<[f64; 3]>),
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
    /// Each body's material (#149): a model read as several bodies moves
    /// the whole model's material to them, which Undo puts back.
    pub(super) materials: fluidcraft::material_library::StudyMaterials,
    /// Where `source` was last put back as a private copy.
    pub(super) copy: PrivateCopy,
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
            .field("materials", &self.materials)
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

/// One end of Change length units. Undo and Redo apply the change to the
/// study as it is then, so an edit made after it is kept: they set the
/// system and, for a resize, multiply every length by `factor`. `lengths`
/// are the exact values at this end, put back instead of the product only
/// where nothing has changed them since.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct LengthUnits {
    pub(super) system: UnitSystem,
    /// What every length is multiplied by to reach this end; 1 when the
    /// model keeps its size.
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
    /// The Solve dialog's momentum settings while a value is being typed or
    /// dragged, with the name of the command it becomes; recorded as one
    /// command like the Ranks draft.
    momentum_draft: Option<(&'static str, fluidcraft::internal_flow::Momentum)>,
    /// The Solve dialog's gravity while its magnitude is being typed or
    /// dragged; recorded as one Gravity command.
    gravity_draft: Option<Option<[f64; 3]>>,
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

/// What Undo and Redo say gravity `gravity` is: "Gravity: off.",
/// "Gravity: 9.80665 m/s² toward −Z." or, off the axes, toward its unit
/// direction.
fn describe_gravity(gravity: Option<[f64; 3]>) -> String {
    let Some(g) = gravity else {
        return "Gravity: off.".into();
    };
    let size = (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt();
    let number = |v: f64| {
        let text = format!("{:.6}", v);
        let text = text.trim_end_matches('0').trim_end_matches('.');
        match text {
            "-0" => "0".to_string(),
            t => t.replace('-', "−"),
        }
    };
    let toward = match super::solve_dialog::direction_name(g) {
        Some(name) => name.to_string(),
        None if size > 0.0 => format!(
            "({}, {}, {})",
            number(g[0] / size),
            number(g[1] / size),
            number(g[2] / size)
        ),
        None => "nowhere".into(),
    };
    format!("Gravity: {} m/s² toward {toward}.", number(size))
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
            Change::Initial(_) => Change::Initial(Box::new(self.initial_conditions.clone())),
            Change::LengthUnits(_) => Change::LengthUnits(Box::new(LengthUnits {
                system: self.unit_system,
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
            Change::FlowType(_) => Change::FlowType(self.domain.internal()),
            Change::Momentum(_) => Change::Momentum(self.momentum_now()),
            Change::Gravity(_) => Change::Gravity(self.gravity_now()),
            Change::Several(changes) => {
                Change::Several(changes.iter().map(|c| self.current(c)).collect())
            }
        }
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
            materials: self.materials.clone(),
            copy: PrivateCopy::default(),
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
        self.geometry_tree.selected = None;
        self.materials = state.materials.clone();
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
            Change::Initial(conditions) => self.initial_conditions = (**conditions).clone(),
            Change::LengthUnits(units) => {
                self.unit_system = units.system;
                // Keeping the size changes no length.
                if let (Change::LengthUnits(from), true) = (from, units.factor != 1.0) {
                    self.resize_lengths(&from.lengths, &units.lengths, units.factor);
                }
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
            Change::Model(state) => self.put_model(state),
            Change::Boundaries(state) => self.put_boundaries(state),
            Change::Mesh(state) => self.put_mesh(state),
            Change::FlowType(internal) => self.put_flow_type(*internal),
            Change::Momentum(momentum) => {
                if let Some(flow) = self.domain.setup.internal.as_mut() {
                    flow.momentum = momentum.clone();
                }
            }
            Change::Gravity(gravity) => {
                if let Some(flow) = self.domain.setup.internal.as_mut() {
                    flow.gravity = *gravity;
                }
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
        let after = self.current(&change);
        self.record(name, before, after);
        true
    }

    /// Push a command that has been applied onto the undo stack.
    fn record(&mut self, name: &'static str, before: Change, after: Change) {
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
        if let Some((name, momentum)) = self.history.momentum_draft.take() {
            self.execute(name, Change::Momentum(momentum));
        }
        if let Some(gravity) = self.history.gravity_draft.take() {
            self.execute(GRAVITY, Change::Gravity(gravity));
        }
    }

    /// Internal flow's gravity now (off without Internal flow).
    fn gravity_now(&self) -> Option<[f64; 3]> {
        self.domain.setup.internal.as_ref().and_then(|f| f.gravity)
    }

    /// The gravity the Solve dialog shows: the value being typed, else the
    /// setting.
    pub(super) fn gravity_shown(&self) -> Option<[f64; 3]> {
        self.history
            .gravity_draft
            .unwrap_or_else(|| self.gravity_now())
    }

    /// The named command Gravity: `gravity` in m/s², or off. False when it
    /// is set already.
    pub(super) fn set_gravity(&mut self, gravity: Option<[f64; 3]>) -> bool {
        self.commit_drafts();
        self.execute(GRAVITY, Change::Gravity(gravity))
    }

    /// The Solve dialog's gravity changed to `gravity` while its magnitude
    /// is being edited: held as a draft, recorded by
    /// [`Self::commit_drafts`].
    pub(super) fn draft_gravity(&mut self, gravity: Option<[f64; 3]>) {
        self.history.gravity_draft = Some(gravity);
    }

    /// Internal flow's momentum settings now (laminar without Internal flow).
    fn momentum_now(&self) -> fluidcraft::internal_flow::Momentum {
        (self.domain.setup.internal.as_ref()).map_or_else(Default::default, |f| f.momentum.clone())
    }

    /// The momentum settings the Solve dialog shows: the value being typed,
    /// else the setting.
    pub(super) fn momentum_shown(&self) -> fluidcraft::internal_flow::Momentum {
        (self.history.momentum_draft.as_ref())
            .map_or_else(|| self.momentum_now(), |(_, m)| m.clone())
    }

    /// The command that takes the momentum settings from `from` to `to`:
    /// another model, else another intensity, else another length scale.
    fn momentum_command(
        from: &fluidcraft::internal_flow::Momentum,
        to: &fluidcraft::internal_flow::Momentum,
    ) -> &'static str {
        use fluidcraft::internal_flow::Momentum::KOmegaSst;
        match (from, to) {
            (
                KOmegaSst {
                    turbulence_intensity: a,
                    ..
                },
                KOmegaSst {
                    turbulence_intensity: b,
                    ..
                },
            ) if a != b => INLET_TURBULENCE_INTENSITY,
            (KOmegaSst { .. }, KOmegaSst { .. }) => INLET_LENGTH_SCALE,
            _ => MOMENTUM_MODEL,
        }
    }

    /// The named command for the momentum settings `momentum` (Momentum
    /// model, Inlet turbulence intensity or Inlet length scale). False when
    /// they are set already.
    pub(super) fn set_momentum(&mut self, momentum: fluidcraft::internal_flow::Momentum) -> bool {
        self.commit_drafts();
        let name = Self::momentum_command(&self.momentum_now(), &momentum);
        self.execute(name, Change::Momentum(momentum))
    }

    /// The Solve dialog's momentum settings changed to `momentum` while a
    /// field may still be being edited: held as a draft, recorded by
    /// [`Self::commit_drafts`]. A change of another kind first records the
    /// one before it.
    pub(super) fn draft_momentum(&mut self, momentum: fluidcraft::internal_flow::Momentum) {
        let shown = self.momentum_shown();
        let name = Self::momentum_command(&shown, &momentum);
        if self
            .history
            .momentum_draft
            .as_ref()
            .is_some_and(|(n, _)| *n != name)
        {
            self.commit_drafts();
        }
        let name = Self::momentum_command(&self.momentum_now(), &momentum);
        self.history.momentum_draft = Some((name, momentum));
    }

    /// What Undo and Redo say the momentum settings `momentum` are.
    fn describe_momentum(&self, momentum: &fluidcraft::internal_flow::Momentum) -> String {
        use fluidcraft::internal_flow::Momentum::KOmegaSst;
        match momentum {
            KOmegaSst {
                turbulence_intensity,
                mixing_length,
            } => {
                let intensity = self
                    .field_unit("turbulence_intensity", Quantity::TurbulenceIntensity)
                    .format(*turbulence_intensity, 4);
                let length = match mixing_length {
                    Some(length) => self
                        .field_unit("mixing_length", Quantity::TurbulenceLengthScale)
                        .format(*length, 4),
                    None => "from the inlet (0.07 × hydraulic diameter)".into(),
                };
                format!(
                    "Momentum model: {}; inlet turbulence intensity {intensity}, length scale {length}.",
                    momentum.label()
                )
            }
            _ => format!("Momentum model: {}.", momentum.label()),
        }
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
            Change::Initial(conditions) => self.describe_initial(conditions),
            Change::LengthUnits(units) => format!("Length units: {}.", units.system.label()),
            Change::FieldUnit { key, unit } => {
                let unit = unit.or_else(|| self.field_units.get(key).copied());
                match unit {
                    Some(unit) => format!("Unit: {}.", unit.symbol()),
                    None => "Unit: the default.".into(),
                }
            }
            Change::ModelScale(scale) => format!(
                "Model unit: {}.",
                super::geometry_import::units_for(*scale)
                    .map_or_else(|| format!("×{scale}"), |(_, symbol, _)| symbol.into())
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
            Change::FlowType(internal) => format!(
                "Flow type: {}.",
                if *internal {
                    "Internal flow"
                } else {
                    "External flow"
                }
            ),
            Change::Momentum(momentum) => self.describe_momentum(momentum),
            Change::Gravity(gravity) => describe_gravity(*gravity),
            // The first change is what the command is named after; the
            // units it keeps go with it unannounced.
            Change::Several(changes) => changes
                .first()
                .map(|c| self.describe(c))
                .unwrap_or_default(),
        }
    }

    /// Whether the study's length units are locked: once any Scenario has
    /// results they stay as they are (CONTEXT.md, **Unit system**).
    pub(super) fn length_units_locked(&self) -> bool {
        self.disk.results || self.disk.study_results
    }

    /// Change length units to `to`: keep the model's size and convert the
    /// numbers, or keep the numbers and resize the model with every length
    /// of the study: the setup, the internal-flow settings kept while
    /// External flow is selected, and the slice offsets. Returns false, recording nothing, when locked or when
    /// `to` is already the system.
    pub(super) fn change_length_units(&mut self, to: UnitSystem, resize: Resize) -> bool {
        if self.length_units_locked() {
            self.status = LENGTH_UNITS_LOCKED.into();
            return false;
        }
        let from = self.unit_system;
        if from == to {
            return false;
        }
        let factor = from.resize_factor(to, resize);
        let lengths = self.study_lengths();
        let before = Change::LengthUnits(Box::new(LengthUnits {
            system: from,
            factor: 1.0 / factor,
            lengths: lengths.clone(),
        }));
        let after = Change::LengthUnits(Box::new(LengthUnits {
            system: to,
            factor,
            lengths: lengths.scaled(factor),
        }));
        self.write(&before, &after);
        self.record(CHANGE_LENGTH_UNITS, before, after);
        let unit = to.length();
        self.status = match resize {
            Resize::KeepSize => format!(
                "Length units: {}. The model keeps its size: 1 m is shown as {}.",
                to.label(),
                unit.format(1.0, unit.decimals_for(0))
            ),
            Resize::KeepNumbers => format!(
                "Length units: {}. The model is resized: its numbers stay, now in {}.",
                to.label(),
                unit.symbol()
            ),
        };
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
    /// The Ranks field; returns its id.
    pub(super) fn ranks_field(&mut self, ui: &mut super::egui::Ui) -> super::egui::Id {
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
        response.id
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
            "Undo Edit material. Flow box: Unassigned. Environment: 101325 Pa, 20 °C."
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
            unit_system: UnitSystem::InchFahrenheit,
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
        use fluidcraft::units::{Resize, UnitSystem};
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
        assert!(app.change_length_units(UnitSystem::Metre, Resize::KeepSize));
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
    }

    #[test]
    fn change_length_units_can_resize_the_model_instead() {
        use fluidcraft::units::{Resize, UnitSystem};
        let mut app = Workspace {
            scale: 0.001,
            ..Default::default()
        };
        let setup = app.domain.setup.clone();
        assert!(app.change_length_units(UnitSystem::InchFahrenheit, Resize::KeepNumbers));
        // The numbers stay: 1 mm of the model becomes 1 in.
        assert_eq!(app.scale, 0.0254);
        assert_eq!(app.domain.setup, setup.scaled(25.4));
        assert!(app.status.contains("resized"), "{}", app.status);
        app.undo();
        assert_eq!((app.scale, &app.domain.setup), (0.001, &setup));
        assert_eq!(app.unit_system, UnitSystem::Millimetre);
        // The same system changes nothing and records nothing.
        assert!(!app.change_length_units(UnitSystem::Millimetre, Resize::KeepNumbers));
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
        assert!(app.change_length_units(UnitSystem::InchFahrenheit, Resize::KeepNumbers));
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

    #[test]
    fn undoing_a_resize_keeps_a_later_edit() {
        let mut app = sized_app();
        assert!(app.change_length_units(UnitSystem::InchFahrenheit, Resize::KeepNumbers));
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
        assert!(app.change_length_units(UnitSystem::InchFahrenheit, Resize::KeepNumbers));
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
        assert!(app.change_length_units(UnitSystem::InchFahrenheit, Resize::KeepNumbers));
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
        assert!(app.change_length_units(UnitSystem::Metre, Resize::KeepSize));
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
        assert!(app.change_length_units(UnitSystem::InchFahrenheit, Resize::KeepNumbers));
        assert_eq!(app.scale, 0.0254);
        // Model units: the file is in feet after all.
        app.scale = 0.3048;
        app.undo();
        assert_eq!(app.unit_system, UnitSystem::Millimetre);
        assert_eq!(app.scale, 0.3048, "the model chosen since is not resized");
        app.redo();
        assert_eq!(app.scale, 0.3048);
    }

    #[test]
    fn length_units_are_locked_once_a_scenario_has_results() {
        use fluidcraft::units::{Resize, UnitSystem};
        let mut app = Workspace::default();
        app.disk.results = true;
        assert!(app.length_units_locked());
        assert!(!app.change_length_units(UnitSystem::Foot, Resize::KeepSize));
        assert_eq!(app.unit_system, UnitSystem::Millimetre);
        assert_eq!(app.history.undo_name(), None);
        assert_eq!(app.status, LENGTH_UNITS_LOCKED);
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
        assert_eq!(app.unit_system, UnitSystem::InchFahrenheit);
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

    /// Document replacement loads these; it is not a setup change. A new
    /// model's first preview gives its faces the guessed names.
    const ALLOWED: [(&str, &str); 35] = [
        ("documents.rs", "self.materials = stored_materials"),
        // An older document's whole-model material, once the model reads
        // as several bodies (#147): document loading, not a setup change.
        ("home.rs", "self.materials.migrate_key("),
        ("commands.rs", "self.materials = state.materials.clone()"),
        ("documents.rs", "self.initial_conditions = stored_initial"),
        (
            "commands.rs",
            "Change::Initial(conditions) => self.initial_conditions = (**conditions).clone()",
        ),
        ("documents.rs", "self.ranks = setup[\"ranks\"]"),
        ("documents.rs", "self.unit_system = stored_system"),
        // A new study's Unit system from its STEP model (#173): creation.
        ("home.rs", "self.unit_system = *system"),
        ("documents.rs", "self.field_units = stored_units"),
        ("commands.rs", "self.unit_system = units.system"),
        ("commands.rs", "None => self.field_units.remove(key)"),
        (
            "commands.rs",
            "Change::Materials(materials) => self.materials = (**materials).clone()",
        ),
        (
            "commands.rs",
            "Change::Ranks(ranks) => self.ranks = (*ranks).max(1)",
        ),
        ("commands.rs", "Some(unit) => self.field_units.insert"),
        ("documents.rs", "self.scale = setup[\"scale\"]"),
        ("documents.rs", "self.face_names = setup[\"face_names\"]"),
        ("documents.rs", "self.face_name_choices = match setup"),
        ("documents.rs", "self.face_name_choices.clear()"),
        ("home.rs", "self.face_names = faces.guess.clone()"),
        ("geometry_import.rs", "self.face_names.clear()"),
        ("commands.rs", "self.scale = to.scale"),
        ("commands.rs", "self.scale = *scale"),
        ("commands.rs", "self.scale = state.scale"),
        ("commands.rs", "self.scale = scale;"),
        ("commands.rs", "self.face_names = state.names.clone()"),
        ("commands.rs", "self.face_names = naming.names.clone()"),
        (
            "commands.rs",
            "self.face_name_choices = naming.choices.clone()",
        ),
        // The Flow type and momentum commands (#153).
        ("physics.rs", "self.domain.set_internal(internal)"),
        ("commands.rs", "flow.momentum = momentum.clone()"),
        ("commands.rs", "flow.gravity = *gravity"),
        // A new study's flow type, chosen when it is created: creation.
        ("home.rs", "self.domain.set_internal(self.pending_internal)"),
        // Screenshot scenes stage the window they draw (tests only).
        ("screenshot_scenes.rs", "app.domain.set_internal("),
        (
            "screenshot_scenes.rs",
            "flow.momentum = fluidcraft::internal_flow::Momentum::SST_DEFAULT",
        ),
        (
            "screenshot_scenes.rs",
            "flow.gravity = Some([0.0, 0.0, -9.80665])",
        ),
        // A test-only stand-in for a scenario's geometry replacement.
        ("simulations.rs", "self.scale = scale;"),
    ];
    /// The spellings of a direct write to a converted setting.
    const WRITES: [&str; 43] = [
        "self.initial_conditions =",
        "&mut self.initial_conditions",
        "self.initial_conditions.insert",
        "self.initial_conditions.set.insert",
        "self.initial_conditions.set.remove",
        "self.initial_conditions.set.clear",
        "self.initial_conditions.set.get_mut",
        "self.initial_conditions.unreadable.insert",
        "self.initial_conditions.unreadable.remove",
        "self.initial_conditions.unreadable.clear",
        "self.initial_conditions.unreadable.get_mut",
        "self.initial_conditions.set =",
        "self.initial_conditions.unreadable =",
        "self.unit_system =",
        "&mut self.unit_system",
        "self.field_units =",
        "self.field_units.insert",
        "self.field_units.remove",
        "self.field_units.clear",
        "self.materials =",
        "&mut self.materials",
        "self.materials.assign",
        "environment.temperature_k =",
        "environment.pressure_pa =",
        ".ranks =",
        ".ranks=",
        "&mut self.ranks",
        "&mut self.materials.environment",
        "self.materials.migrate",
        "self.scale =",
        "&mut self.scale",
        "self.face_names =",
        "self.face_names[",
        "self.face_names.clear",
        "&mut self.face_names",
        "face_name_choices.push",
        "self.face_name_choices =",
        "self.face_name_choices.clear",
        "&mut self.face_name_choices",
        ".momentum =",
        ".gravity =",
        "gravity.as_mut()",
        "domain.set_internal(",
    ];

    /// The production code of a source file: every line except the test
    /// modules (`#[cfg(test)]` or `#[cfg(all(test, …))]`, then any further
    /// attributes, then `mod name { … }` matched by brace depth or
    /// `mod name;`). Tests set up their own state directly. Any other item
    /// under a test attribute is kept, as is everything after a test module.
    fn production(text: &str) -> String {
        let lines: Vec<&str> = text.lines().collect();
        let mut kept = String::new();
        let mut i = 0;
        while i < lines.len() {
            let line = lines[i].trim_start();
            if line.starts_with("#[cfg(test)]") || line.starts_with("#[cfg(all(test") {
                let mut j = i + 1;
                while j < lines.len() && lines[j].trim_start().starts_with("#[") {
                    j += 1;
                }
                let item = lines.get(j).map_or("", |l| l.trim_start());
                let item = item.strip_prefix("pub(super) ").unwrap_or(item);
                let item = item.strip_prefix("pub ").unwrap_or(item);
                if item.starts_with("mod ") {
                    i = if item.trim_end().ends_with(';') {
                        j + 1
                    } else {
                        module_end(&lines, j) + 1
                    };
                    continue;
                }
            }
            kept.push_str(lines[i]);
            kept.push('\n');
            i += 1;
        }
        kept
    }

    /// The line that closes the module opened on line `start`, counting
    /// braces outside comments, strings (raw ones too, across lines) and
    /// character literals.
    fn module_end(lines: &[&str], start: usize) -> usize {
        let text = lines[start..].join("\n");
        let chars: Vec<char> = text.chars().collect();
        let at = |k: usize| chars.get(k).copied();
        let (mut depth, mut line, mut k) = (0usize, start, 0);
        while k < chars.len() {
            match (chars[k], at(k + 1)) {
                ('\n', _) => line += 1,
                ('/', Some('/')) => {
                    while at(k + 1).is_some_and(|c| c != '\n') {
                        k += 1;
                    }
                }
                ('/', Some('*')) => {
                    k += 2;
                    while k < chars.len() && !(chars[k] == '*' && at(k + 1) == Some('/')) {
                        line += usize::from(chars[k] == '\n');
                        k += 1;
                    }
                    k += 1;
                }
                ('r', Some('"' | '#')) if !at(k.wrapping_sub(1)).is_some_and(is_ident) => {
                    // r"…" or r#"…"#: ends at the quote and as many hashes.
                    let mut hashes = 0;
                    while at(k + 1 + hashes) == Some('#') {
                        hashes += 1;
                    }
                    if at(k + 1 + hashes) == Some('"') {
                        k += 2 + hashes;
                        while k < chars.len()
                            && !(chars[k] == '"' && (1..=hashes).all(|h| at(k + h) == Some('#')))
                        {
                            line += usize::from(chars[k] == '\n');
                            k += 1;
                        }
                        k += hashes;
                    }
                }
                ('"', _) => {
                    k += 1;
                    while k < chars.len() && chars[k] != '"' {
                        line += usize::from(chars[k] == '\n');
                        k += if chars[k] == '\\' { 2 } else { 1 };
                    }
                }
                // A character literal ('x' or '\…'); a lifetime ('a) has no
                // closing quote and is passed over as one character.
                ('\'', Some('\\')) => {
                    k += 2;
                    while at(k + 1).is_some_and(|c| c != '\'') {
                        k += 1;
                    }
                    k += 1;
                }
                ('\'', Some(_)) if at(k + 2) == Some('\'') => k += 2,
                ('{', _) => depth += 1,
                ('}', _) => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return line;
                    }
                }
                _ => {}
            }
            k += 1;
        }
        lines.len()
    }

    fn is_ident(c: char) -> bool {
        c.is_alphanumeric() || c == '_'
    }

    /// Every production line of `files` (name, text) that writes a
    /// converted setting outside the command layer.
    fn bypasses(files: &[(String, String)]) -> Vec<String> {
        let mut found = Vec::new();
        for (file, text) in files {
            for line in production(text).lines() {
                let code = line.split("//").next().unwrap();
                if WRITES.iter().any(|w| code.contains(w))
                    && !ALLOWED
                        .iter()
                        .any(|(f, allowed)| *f == file.as_str() && code.contains(allowed))
                {
                    found.push(format!("{file}: {}", line.trim()));
                }
            }
        }
        found
    }

    /// A converted setting written anywhere but here (or in document
    /// replacement) bypasses the command layer: Undo would miss it.
    #[test]
    fn converted_setup_changes_go_through_commands() {
        fn sources(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                if path.is_dir() {
                    sources(&path, out);
                } else if name.ends_with(".rs") && !name.ends_with("_tests.rs") {
                    out.push((name, std::fs::read_to_string(&path).unwrap()));
                }
            }
        }
        let bin = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/bin");
        let mut files = vec![(
            "gui.rs".to_owned(),
            std::fs::read_to_string(bin.join("gui.rs")).unwrap(),
        )];
        sources(&bin.join("gui"), &mut files);
        assert!(
            files.iter().any(|(f, _)| f == "physics.rs"),
            "sources found"
        );
        let found = bypasses(&files);
        assert!(
            found.is_empty(),
            "setup changes outside commands: {found:#?}"
        );
    }

    /// The initial conditions' two maps (#151 review): a write to either
    /// outside a command is a bypass; reading them is not.
    #[test]
    fn the_bypass_check_sees_a_write_to_the_initial_conditions_maps() {
        let source = r#"impl Workspace {
    fn set(&mut self, key: String, initial: Initial) {
        self.initial_conditions.set.insert(key.clone(), initial);
        self.initial_conditions.unreadable.remove(&key);
        if let Some(i) = self.initial_conditions.set.get_mut(&key) { *i = initial; }
        self.initial_conditions.unreadable.clear();
        let kept = self.initial_conditions.unreadable.get(&key).is_some();
        let set = self.initial_conditions.set.contains_key(&key);
    }
}
"#;
        assert_eq!(
            bypasses(&[("physics.rs".into(), source.into())]),
            [
                "physics.rs: self.initial_conditions.set.insert(key.clone(), initial);",
                "physics.rs: self.initial_conditions.unreadable.remove(&key);",
                "physics.rs: if let Some(i) = self.initial_conditions.set.get_mut(&key) { *i = initial; }",
                "physics.rs: self.initial_conditions.unreadable.clear();",
            ]
        );
    }

    #[test]
    fn the_bypass_check_sees_a_direct_write_after_a_mid_file_test_item() {
        let source = r#"use super::Workspace;
#[cfg(test)]
fn helper() -> usize {
    1
}
impl Workspace {
    fn pick(&mut self, id: &str) {
        self.materials = id.into();
    }
}
#[cfg(test)]
mod tests {
    fn set(app: &mut super::Workspace) {
        app.materials = Default::default();
        let brace = '}';
        let text = "}}";
    }
}
impl Workspace {
    fn ranks(&mut self, ui: &mut egui::Ui) {
        ui.add(egui::DragValue::new(&mut self.ranks));
    }
}
"#;
        assert_eq!(
            bypasses(&[("physics.rs".into(), source.into())]),
            [
                "physics.rs: self.materials = id.into();",
                "physics.rs: ui.add(egui::DragValue::new(&mut self.ranks));",
            ]
        );
    }

    #[test]
    fn the_bypass_check_sees_a_direct_write_in_the_solve_area_of_gui_rs() {
        let source = r#"#[path = "gui/accessibility.rs"]
mod accessibility;
#[cfg(all(test, feature = "gui-tests"))]
#[path = "gui/stage_layout_tests.rs"]
mod stage_layout_tests;
#[cfg(test)]
thread_local! {
    static CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
impl Workspace {
    fn stage(&mut self, ui: &mut egui::Ui) {
        match self.stage {
            SOLVE => {
                ui.add(egui::DragValue::new(&mut self.ranks).prefix("Ranks: "));
            }
        }
    }
}
#[cfg(all(test, feature = "gui-tests"))]
mod tests {
    #[test]
    fn t() {
        app.ranks = 4;
    }
}
"#;
        assert_eq!(
            bypasses(&[("gui.rs".into(), source.into())]),
            ["gui.rs: ui.add(egui::DragValue::new(&mut self.ranks).prefix(\"Ranks: \"));"]
        );
    }
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "commands_tests.rs"]
mod gui_tests;
