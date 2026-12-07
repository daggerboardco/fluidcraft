//! Boundary conditions on faces (#150, docs/adr/0010): select faces of the
//! model in the 3D view on the Boundary conditions branch, right-click →
//! **Boundary condition…** and give them a condition: Velocity, Volume flow
//! rate, Mass flow rate, Pressure or Slip/Symmetry, with its options and
//! value. The condition's name is the OpenFOAM patch name; faces without a
//! condition are insulated no-slip walls and are not listed. Each condition
//! is a row under the branch (Edit boundary condition…, Remove boundary
//! condition) and is drawn in the view in its colour with stripes, with a
//! legend. There is no task pane and no separate region naming: the dialog
//! names the faces it applies to.
//!
//! Apply and Remove are the named commands "Boundary condition" and
//! "Remove boundary condition" (ADR 0015): one command changes the faces'
//! names and the conditions together, so Undo puts both back.
//!
//! An STL model's regions come named from its file, so its conditions are
//! listed with their names and only their settings change. External flow's
//! External volume lists its six faces (x-min … z-max, #182), its size set
//! or not; each takes any of the types, a no-slip wall too, through the same
//! dialog, so any face can be the inlet or the outlet.
use super::*;
use fluidcraft::domain::{ExternalFaces, Face};
use fluidcraft::internal_flow::{self, Boundary, Profile};
use fluidcraft::units::Quantity;
use std::collections::BTreeMap;
use unit_fields::Spec;

/// The branch's and the view's menu item for the selected faces.
pub(super) const BOUNDARY_CONDITION_ITEM: &str = "Boundary condition…";
/// A condition row's menu items.
pub(super) const EDIT_ITEM: &str = "Edit boundary condition…";
pub(super) const REMOVE_ITEM: &str = "Remove boundary condition";
/// What Boundary condition… says on External flow with no face row selected.
pub(super) const SELECT_A_FACE: &str = "External flow: select a face of the External volume under Boundary conditions (x-min … z-max), then press Enter or choose Boundary condition…";
/// What the dialog and the branch say of faces with no condition.
pub(super) const WALLS_TEXT: &str =
    "Faces without a condition are insulated no-slip walls and are not listed.";
/// Why the dialog has nothing to apply to.
pub(super) const NO_FACES: &str =
    "No faces selected: click faces in the 3D view on Boundary conditions (Shift or Ctrl+click adds), or tick them in the dialog.";
/// What a condition waiting for faces says of itself.
pub(super) const NOT_ON_FACES: &str = "Not on any faces yet.";
/// The name faces without a condition take.
const WALL: &str = "wall";
/// The Velocity, Volume flow rate, Mass flow rate, Pressure and
/// Slip/Symmetry types offered (walls are automatic).
const VELOCITY: &str = "Velocity";
const VOLUME_FLOW: &str = "Volume flow rate";
const MASS_FLOW: &str = "Mass flow rate";
const PRESSURE: &str = "Pressure";
const SLIP: &str = "Slip/Symmetry";
/// A face of the External volume can also be a no-slip wall (#182): its
/// faces are listed, not automatic walls.
const WALL_TYPE: &str = "No-slip wall";
const CONSTANT: &str = "Constant";
const FULLY_DEVELOPED: &str = "Fully developed";
const GAGE: &str = "Gage";
const ABSOLUTE: &str = "Absolute";
const STATIC: &str = "Static";
const TOTAL: &str = "Total";
/// The types the dialog offers, in order (docs/adr/0010).
pub(super) const TYPES: [&str; 5] = [VELOCITY, VOLUME_FLOW, MASS_FLOW, PRESSURE, SLIP];
/// The types an External volume face takes (#182, docs/adr/0010).
pub(super) const FACE_TYPES: [&str; 6] =
    [VELOCITY, VOLUME_FLOW, MASS_FLOW, PRESSURE, SLIP, WALL_TYPE];
/// What the dialog says of the External volume's faces.
pub(super) const FACES_TEXT: &str = "Each face of the External volume has a condition: any face can be the inlet or the outlet. Solve needs flow coming in on one face and a Pressure on another.";
/// A volume flow rate starts at 0.1 L/s.
pub(super) const VOLUME_FLOW_START: f64 = 1e-4;
/// A mass flow rate starts at 0.1 kg/s.
const MASS_FLOW_START: f64 = 0.1;
/// What a gage pressure is relative to (CONTEXT.md, **Environment**).
const GAGE_TEXT: &str = "A gage pressure is relative to the Environment pressure (Materials → Edit scenario environment).";
/// What the types mean, under the type in the dialog.
const ABOUT_TYPES: &str = "Velocity and flow rates are positive into the fluid; Reverse makes the flow leave. Fully developed: the value is the mean over a flat surface. Pressure: Static fixes the pressure on the surface whichever way the flow crosses it; Total is the pressure of still fluid outside it, for openings. Slip/Symmetry: no friction.";

/// The colour an External volume face is drawn in for its condition, and
/// whether it is striped (#184, docs/adr/0010). The faces are coloured by
/// condition type (Internal flow's conditions are coloured by their names,
/// [`fluidcraft::step_faces::region_colour`]), from the same colours: a
/// Velocity the inlet's, a Pressure the outlet's, the other types the
/// palette's first three, with stripes; a No-slip wall the view's wall grey
/// without, as the model's walls.
pub(super) fn face_colour(boundary: &Boundary) -> (Color32, bool) {
    use fluidcraft::step_faces::{INLET_COLOUR, OUTLET_COLOUR, PALETTE};
    let [r, g, b] = match boundary {
        Boundary::VelocityInlet { .. } => INLET_COLOUR,
        Boundary::PressureOutlet { .. } => OUTLET_COLOUR,
        Boundary::Slip {} => PALETTE[0],
        Boundary::MassFlowRate { .. } => PALETTE[1],
        Boundary::VolumeFlowRate { .. } => PALETTE[2],
        Boundary::Wall {} => return (face_picking::WALL_GREY, false),
    };
    (Color32::from_rgb(r, g, b), true)
}

/// The condition a type name starts as.
fn start(kind: &str) -> Boundary {
    match kind {
        VELOCITY => Boundary::velocity(0.1),
        VOLUME_FLOW => Boundary::VolumeFlowRate {
            volume_flow_m3_s: VOLUME_FLOW_START,
            profile: Profile::Constant,
            reverse: false,
        },
        MASS_FLOW => Boundary::MassFlowRate {
            mass_flow_kg_s: MASS_FLOW_START,
            reverse: false,
        },
        PRESSURE => Boundary::pressure(0.),
        WALL_TYPE => Boundary::Wall {},
        _ => Boundary::Slip {},
    }
}

/// The unit key of the velocity field of condition `name`.
pub(super) fn velocity_key(name: &str) -> String {
    format!("inlet_speed:{name}")
}
/// The unit key of the volume flow field of condition `name`.
pub(super) fn volume_flow_key(name: &str) -> String {
    format!("volume_flow:{name}")
}
/// The unit key of the mass flow field of condition `name`.
pub(super) fn mass_flow_key(name: &str) -> String {
    format!("mass_flow:{name}")
}

/// Every boundary value of the setup, as Boundary condition changes it:
/// Internal flow's condition per region, and the External volume's faces.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct BoundaryState {
    pub(super) internal: Option<BTreeMap<String, Boundary>>,
    /// Named conditions not on any faces (a template's, docs/adr/0023).
    pub(super) unplaced: BTreeMap<String, Boundary>,
    /// The External volume's faces (#182).
    pub(super) faces: ExternalFaces,
    /// Internal flow's mesh sizes: they follow the faces when a condition
    /// renames them (#29).
    pub(super) sizes: Option<BTreeMap<String, f64>>,
}

/// What a dialog or a row is about.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Subject {
    /// An Internal flow condition: `original` is the condition edited (None
    /// for a new one).
    Region { original: Option<String> },
    /// A face of the External volume (#182).
    Face(Face),
}

/// One condition as the tree lists it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ConditionRow {
    pub(super) subject: Subject,
    pub(super) name: String,
    /// "inlet · Velocity"
    pub(super) label: String,
    /// What it is set to and its faces, for the row's description.
    pub(super) description: String,
}

/// The Boundary condition dialog's state.
#[derive(Clone, Debug)]
pub(super) struct BoundaryDialog {
    pub(super) subject: Subject,
    pub(super) name: String,
    pub(super) boundary: Boundary,
    /// The faces it applies to (a STEP model's), ticked in the dialog.
    pub(super) faces: Vec<usize>,
    first: bool,
    back: Option<egui::Id>,
}

/// A value without trailing zeros (see `initial_conditions::short`).
fn short(text: String) -> String {
    initial_conditions::short(text)
}

impl Workspace {
    /// The boundary values now.
    pub(super) fn boundary_state(&self) -> BoundaryState {
        BoundaryState {
            internal: (self.domain.setup.internal.as_ref()).map(|flow| flow.boundaries.clone()),
            unplaced: self.domain.unplaced.clone(),
            faces: self.domain.setup.faces.clone(),
            sizes: (self.domain.setup.internal.as_ref()).map(|flow| flow.sizes.clone()),
        }
    }

    /// Put back boundary values `state` (Undo, Redo and the commands).
    pub(super) fn put_boundaries(&mut self, state: &BoundaryState) {
        if let (Some(flow), Some(map)) = (&mut self.domain.setup.internal, &state.internal) {
            flow.boundaries = map.clone();
        }
        self.domain.unplaced = state.unplaced.clone();
        self.domain.setup.faces = state.faces.clone();
        if let (Some(flow), Some(sizes)) = (&mut self.domain.setup.internal, &state.sizes) {
            flow.sizes = sizes.clone();
        }
    }

    /// Whether the faces of the model are named one by one (a STEP model):
    /// then a condition is applied to faces; otherwise the regions come
    /// named from the file.
    pub(super) fn faces_named(&self) -> bool {
        !self.face_names.is_empty()
    }

    /// The faces of condition `name`.
    pub(super) fn condition_faces(&self, name: &str) -> Vec<usize> {
        (self.face_names.iter().enumerate())
            .filter(|(_, n)| *n == name)
            .map(|(i, _)| i)
            .collect()
    }

    /// A condition's settings in its fields' units: "Velocity 0.1 m/s",
    /// "Pressure 0 Pa (gage, static)".
    /// The value of an inflow condition on `name` in its field's unit
    /// ("0.1 m/s", "0.1 L/s"), as its row shows it; None for any other.
    pub(super) fn inflow_value(&self, name: &str, boundary: &Boundary) -> Option<String> {
        let (key, quantity, value) = match boundary {
            Boundary::VelocityInlet { speed, .. } => {
                (velocity_key(name), Quantity::Velocity, *speed)
            }
            Boundary::VolumeFlowRate {
                volume_flow_m3_s, ..
            } => (
                volume_flow_key(name),
                Quantity::VolumeFlow,
                *volume_flow_m3_s,
            ),
            Boundary::MassFlowRate { mass_flow_kg_s, .. } => {
                (mass_flow_key(name), Quantity::MassFlow, *mass_flow_kg_s)
            }
            _ => return None,
        };
        Some(short(self.field_unit(&key, quantity).format(value, 4)))
    }

    pub(super) fn condition_text(&self, name: &str, boundary: &Boundary) -> String {
        let reverse = |r: &bool| if *r { ", leaving" } else { "" };
        let profile = |p: &Profile| match p {
            Profile::Constant => "",
            Profile::FullyDeveloped => ", fully developed",
        };
        match boundary {
            Boundary::VelocityInlet {
                speed,
                profile: p,
                reverse: r,
            } => {
                let unit = self.field_unit(&velocity_key(name), Quantity::Velocity);
                format!(
                    "{VELOCITY} {}{}{}",
                    short(unit.format(*speed, 4)),
                    profile(p),
                    reverse(r)
                )
            }
            Boundary::VolumeFlowRate {
                volume_flow_m3_s,
                profile: p,
                reverse: r,
            } => {
                let unit = self.field_unit(&volume_flow_key(name), Quantity::VolumeFlow);
                format!(
                    "{VOLUME_FLOW} {}{}{}",
                    short(unit.format(*volume_flow_m3_s, 4)),
                    profile(p),
                    reverse(r)
                )
            }
            Boundary::MassFlowRate {
                mass_flow_kg_s,
                reverse: r,
            } => {
                let unit = self.field_unit(&mass_flow_key(name), Quantity::MassFlow);
                format!(
                    "{MASS_FLOW} {}{}",
                    short(unit.format(*mass_flow_kg_s, 4)),
                    reverse(r)
                )
            }
            Boundary::PressureOutlet {
                pressure_pa,
                absolute,
                total,
            } => {
                let key = domain_editor::outlet_pressure_key(name);
                let unit = self.field_unit(&key, Quantity::Pressure);
                format!(
                    "{PRESSURE} {} ({}, {})",
                    short(unit.format(*pressure_pa, 6)),
                    if *absolute { "absolute" } else { "gage" },
                    if *total { "total" } else { "static" }
                )
            }
            Boundary::Slip {} => SLIP.into(),
            Boundary::Wall {} => "No-slip wall".into(),
        }
    }

    /// Whether region `name` is listed as a condition: every region of an
    /// STL model (named in its file), and every region of a STEP model but
    /// the automatic walls.
    fn listed(&self, name: &str, boundary: &Boundary) -> bool {
        !self.faces_named() || !(name == WALL && *boundary == Boundary::Wall {})
    }

    /// The conditions the tree lists, in name order (Internal flow), or the
    /// External volume's six faces (External flow, its size set or not).
    pub(super) fn condition_rows(&self) -> Vec<ConditionRow> {
        if !self.domain.internal() {
            return (self.domain.setup.faces.iter())
                .map(|(face, boundary)| self.face_row(face, boundary))
                .collect();
        }
        let Some(flow) = &self.domain.setup.internal else {
            return Vec::new();
        };
        let waiting = self
            .domain
            .waiting()
            .into_iter()
            .map(|(name, boundary)| ConditionRow {
                subject: Subject::Region {
                    original: Some(name.clone()),
                },
                name: name.clone(),
                label: format!("{name} · {}", boundary.label()),
                description: format!(
                    "{}. {NOT_ON_FACES} Shift+F10 to edit or remove.",
                    self.condition_text(name, boundary)
                ),
            });
        (flow.boundaries.iter())
            .filter(|(name, boundary)| self.listed(name, boundary))
            .map(|(name, boundary)| {
                let faces = if self.faces_named() {
                    format!(
                        " {}.",
                        face_picking::faces_count(self.condition_faces(name).len())
                    )
                } else {
                    String::new()
                };
                ConditionRow {
                    subject: Subject::Region {
                        original: Some(name.clone()),
                    },
                    name: name.clone(),
                    label: format!("{name} · {}", boundary.label()),
                    description: format!(
                        "{}.{faces} Shift+F10 to edit or remove.",
                        self.condition_text(name, boundary)
                    ),
                }
            })
            .chain(waiting)
            .collect()
    }

    /// The row of External volume face `face`, with condition `boundary`.
    fn face_row(&self, face: Face, boundary: &Boundary) -> ConditionRow {
        let key = face.key();
        ConditionRow {
            subject: Subject::Face(face),
            name: key.into(),
            label: format!("{key} · {}", boundary.label()),
            description: format!(
                "External volume face {key}. {}. Enter or Shift+F10 to edit.",
                self.condition_text(key, boundary)
            ),
        }
    }

    /// What Solve still needs from Boundary conditions for the named
    /// conditions waiting for faces (a template's): None when there are
    /// none, or before a model gives the faces.
    pub(super) fn waiting_missing(&self) -> Option<String> {
        let names: Vec<&str> = (self.domain.waiting().into_iter())
            .map(|(name, _)| name.as_str())
            .collect();
        let has_regions =
            (self.domain.setup.internal.as_ref()).is_some_and(|flow| !flow.boundaries.is_empty());
        if names.is_empty() || !has_regions {
            return None;
        }
        let (list, them) = match names.as_slice() {
            [one] => (one.to_string(), "it"),
            [first @ .., last] => (format!("{} and {last}", first.join(", ")), "them"),
            [] => unreachable!("not empty"),
        };
        Some(format!(
            "Put {list} on faces: select {them} in the 3D view, then right-click → {BOUNDARY_CONDITION_ITEM} Or remove a condition you do not need."
        ))
    }

    /// The branch's inline text: how many conditions, or the External
    /// volume's faces that let flow in and those that hold the pressure
    /// ("x-min → x-max"), short enough for the tree. Each face that lets
    /// flow in has its value in the study's units ("x-min 0.1 m/s → x-max",
    /// #169), so a new study's inflow is always on screen.
    pub(super) fn boundary_settings(&self) -> String {
        if !self.domain.internal() {
            let faces = &self.domain.setup.faces;
            let inflow: Vec<String> = (faces.iter())
                .filter(|(_, b)| b.is_inflow())
                .map(|(f, b)| match self.inflow_value(f.key(), b) {
                    Some(value) => format!("{} {value}", f.key()),
                    None => f.key().into(),
                })
                .collect();
            let pressure: Vec<&str> = (faces.iter())
                .filter(|(_, b)| b.is_pressure())
                .map(|(f, _)| f.key())
                .collect();
            return match faces.missing() {
                Some(_) => "Incomplete".into(),
                None => format!("{} → {}", inflow.join(", "), pressure.join(", ")),
            };
        }
        let count = match self.condition_rows().len() {
            0 => "No conditions".to_string(),
            1 => "1 condition".into(),
            n => format!("{n} conditions"),
        };
        if self.boundary_warnings().is_empty() {
            count
        } else {
            format!("{count} · closed box")
        }
    }

    /// What Solve warns about without blocking (docs/adr/0010): Internal
    /// flow with conditions but none that lets fluid in or out or fixes the
    /// pressure (a closed box).
    pub(super) fn boundary_warnings(&self) -> Vec<&'static str> {
        match &self.domain.setup.internal {
            Some(flow) if self.domain.internal() && !flow.boundaries.is_empty() => flow.warnings(),
            _ => Vec::new(),
        }
    }

    /// Add Solve's warnings to the status it started with.
    pub(super) fn say_solve_warnings(&mut self) {
        for warning in self.boundary_warnings() {
            self.status = format!("{} {warning}", self.status.trim_end());
        }
    }

    /// A name no condition or region has: "inlet", "outlet", then
    /// "condition_2", "condition_3", …
    fn free_name(&self) -> String {
        let taken = |name: &str| self.face_names.iter().any(|n| n == name);
        ["inlet", "outlet", "opening"]
            .into_iter()
            .map(String::from)
            .chain((1..).map(|n| format!("condition_{n}")))
            .find(|name| !taken(name))
            .expect("an unbounded list has a free name")
    }

    /// Open Boundary condition: for `subject`, or (None) for the faces
    /// selected in the 3D view. Selected faces that all have one condition
    /// open it; otherwise a new condition with a free name. With nothing
    /// selected it opens with no face ticked: its face list is the keyboard
    /// route to choosing faces.
    pub(super) fn open_boundary_dialog(
        &mut self,
        subject: Option<Subject>,
        back: Option<egui::Id>,
    ) {
        if !self.case_editable() {
            return self.announce_unavailable("Boundary condition");
        }
        self.commit_drafts();
        let subject = match subject {
            Some(subject) => subject,
            None if !self.domain.internal() => match self.selected_face {
                Some(face) => Subject::Face(face),
                None => {
                    self.status = SELECT_A_FACE.into();
                    return;
                }
            },
            None if !self.faces_named() => {
                self.status = "This model's regions are named in its file: right-click a condition under Boundary conditions to edit it.".into();
                return;
            }
            None => {
                let names: Vec<&String> = (self.face_selection.faces().iter())
                    .filter_map(|f| self.face_names.get(*f))
                    .collect();
                let one = names.first().filter(|n| names.iter().all(|m| m == *n));
                match one {
                    Some(name) if name.as_str() != WALL => Subject::Region {
                        original: Some((*name).clone()),
                    },
                    _ => Subject::Region { original: None },
                }
            }
        };
        let flow = self.domain.setup.internal.as_ref();
        let (name, boundary, faces) = match &subject {
            Subject::Region {
                original: Some(name),
            } => {
                // A waiting condition is on no faces: its own values.
                let boundary = (self.domain.unplaced.get(name))
                    .or_else(|| flow.and_then(|f| f.boundaries.get(name)))
                    .cloned()
                    .unwrap_or_else(|| Boundary::velocity(0.1));
                // A wall opened from an STL's list starts as a velocity.
                let boundary = match boundary {
                    Boundary::Wall {} => Boundary::velocity(0.1),
                    other => other,
                };
                let mut faces = self.condition_faces(name);
                for face in self.face_selection.faces() {
                    if !faces.contains(face) {
                        faces.push(*face);
                    }
                }
                faces.sort_unstable();
                (name.clone(), boundary, faces)
            }
            Subject::Region { original: None } => {
                // A condition waiting for faces comes first, with its values.
                let waiting = (self.domain.waiting().into_iter())
                    .find(|(name, _)| !self.face_names.contains(name))
                    .map(|(name, boundary)| (name.clone(), boundary.clone()));
                let (name, boundary) = waiting.unwrap_or_else(|| {
                    let name = self.free_name();
                    let boundary = match internal_flow::guess_boundary(&name) {
                        Boundary::Wall {} => Boundary::velocity(0.1),
                        other => other,
                    };
                    (name, boundary)
                });
                (name, boundary, self.face_selection.faces().to_vec())
            }
            Subject::Face(face) => (
                face.key().into(),
                self.domain.setup.faces.get(*face).clone(),
                Vec::new(),
            ),
        };
        if let Subject::Face(face) = &subject {
            self.selected_face = Some(*face);
        }
        self.boundary_dialog = Some(BoundaryDialog {
            subject,
            name,
            boundary,
            faces,
            first: true,
            back,
        });
    }

    /// The setup a dialog's values give, or why they can't apply.
    fn applied(
        &self,
        dialog: &BoundaryDialog,
    ) -> Result<(BoundaryState, Option<Vec<String>>), String> {
        let mut state = self.boundary_state();
        match &dialog.subject {
            Subject::Face(face) => {
                (dialog.boundary)
                    .validate(face.key())
                    .map_err(|e| format!("{e}."))?;
                state.faces.set(*face, dialog.boundary.clone());
                Ok((state, None))
            }
            Subject::Region { original } => {
                let name = dialog.name.trim().to_string();
                let map = state
                    .internal
                    .as_mut()
                    .ok_or("Boundary conditions are set on Internal flow's regions.")?;
                // A condition waiting for faces, still on none: its values
                // (and name) change where it waits.
                let waiting = original
                    .as_ref()
                    .filter(|o| state.unplaced.contains_key(*o));
                if let Some(waiting) = waiting.filter(|_| dialog.faces.is_empty()) {
                    internal_flow::validate_region_name(&name).map_err(|e| e.to_string())?;
                    if name == WALL {
                        return Err(
                            "wall is the name of the automatic walls: give the condition another name."
                                .into(),
                        );
                    }
                    let taken = map.contains_key(&name) || state.unplaced.contains_key(&name);
                    if *waiting != name && taken {
                        return Err(format!(
                            "A condition named {name} exists: give this one another name."
                        ));
                    }
                    state.unplaced.remove(waiting);
                    state.unplaced.insert(name, dialog.boundary.clone());
                    return Ok((state, None));
                }
                if !self.faces_named() {
                    // An STL's regions keep their names.
                    let original = original.as_ref().ok_or(NO_FACES)?;
                    map.insert(original.clone(), dialog.boundary.clone());
                    return Ok((state, None));
                }
                internal_flow::validate_region_name(&name).map_err(|e| e.to_string())?;
                if name == WALL {
                    return Err(
                        "wall is the name of the automatic walls: give the condition another name."
                            .into(),
                    );
                }
                let taken = map.contains_key(&name)
                    || self.face_names.contains(&name)
                    || (state.unplaced.contains_key(&name) && original.as_ref() != Some(&name));
                // The waiting condition being placed is not another one.
                let placing = state.unplaced.contains_key(&name)
                    && !map.contains_key(&name)
                    && original.is_none();
                if original.as_ref() != Some(&name) && taken && !placing {
                    return Err(format!(
                        "A condition named {name} exists: give this one another name."
                    ));
                }
                if dialog.faces.is_empty() {
                    return Err(NO_FACES.into());
                }
                let mut names = self.face_names.clone();
                for (index, face) in names.iter_mut().enumerate() {
                    if dialog.faces.contains(&index) {
                        *face = name.clone();
                    } else if original.as_ref() == Some(face) || *face == name {
                        // Faces left out of the condition become walls.
                        *face = WALL.into();
                    }
                }
                let regions = fluidcraft::step_faces::region_names(&names);
                let mut next: BTreeMap<String, Boundary> = BTreeMap::new();
                for region in &regions {
                    let boundary = if *region == name {
                        dialog.boundary.clone()
                    } else {
                        (map.get(region).cloned())
                            .unwrap_or_else(|| internal_flow::guess_boundary(region))
                    };
                    next.insert(region.clone(), boundary);
                }
                *map = next;
                // On faces now, with the dialog's values: no longer waiting.
                state.unplaced.remove(&name);
                if let Some(original) = original {
                    state.unplaced.remove(original);
                }
                if let Some(sizes) = state.sizes.as_mut() {
                    *sizes = fluidcraft::mesh_sizing::carry(sizes, &self.face_names, &names);
                }
                Ok((state, Some(names)))
            }
        }
    }

    /// The named command Boundary condition: the dialog's condition on its
    /// faces. False, with the reason said, when it can't apply or changes
    /// nothing.
    pub(super) fn apply_boundary(&mut self, dialog: &BoundaryDialog) -> bool {
        let (state, names) = match self.applied(dialog) {
            Ok(applied) => applied,
            Err(why) => {
                self.status = why;
                return false;
            }
        };
        let changed = self.set_boundaries(commands::BOUNDARY_CONDITION, state, names);
        if changed {
            self.status = format!(
                "Boundary condition {}: {}.",
                dialog.name.trim(),
                self.condition_text(dialog.name.trim(), &dialog.boundary)
            );
            self.face_selection.clear();
        }
        changed
    }

    /// Record boundary values `state` and, for a STEP model, face names
    /// `names` as the one command `name`.
    fn set_boundaries(
        &mut self,
        name: &'static str,
        state: BoundaryState,
        names: Option<Vec<String>>,
    ) -> bool {
        let boundaries = commands::Change::Boundaries(Box::new(state));
        let change = match names {
            Some(names) => {
                let mut choices = self.face_name_choices.clone();
                for n in &names {
                    if !geometry_import::FACE_NAMES.contains(&n.as_str()) && !choices.contains(n) {
                        choices.push(n.clone());
                    }
                }
                commands::Change::Several(vec![
                    boundaries,
                    commands::Change::FaceNames(commands::FaceNaming { names, choices }),
                ])
            }
            None => boundaries,
        };
        self.execute(name, change)
    }

    /// The named command Remove boundary condition: condition `name`'s
    /// faces become walls (an STL's region becomes a wall).
    pub(super) fn remove_condition(&mut self, name: &str) -> bool {
        let mut state = self.boundary_state();
        // Removed is removed: a template's condition of that name does not
        // come back to wait for faces.
        let was_waiting = state.unplaced.remove(name).is_some();
        let Some(map) = state.internal.as_mut().filter(|m| m.contains_key(name)) else {
            if !was_waiting {
                return false;
            }
            let removed = self.set_boundaries(commands::REMOVE_BOUNDARY_CONDITION, state, None);
            if removed {
                self.status = format!("Boundary condition {name} removed.");
            }
            return removed;
        };
        let names = if self.faces_named() {
            let names: Vec<String> = (self.face_names.iter())
                .map(|n| if n == name { WALL.into() } else { n.clone() })
                .collect();
            map.remove(name);
            map.entry(WALL.into()).or_insert(Boundary::Wall {});
            if let Some(sizes) = state.sizes.as_mut() {
                *sizes = fluidcraft::mesh_sizing::carry(sizes, &self.face_names, &names);
            }
            Some(names)
        } else {
            map.insert(name.into(), Boundary::Wall {});
            None
        };
        let removed = self.set_boundaries(commands::REMOVE_BOUNDARY_CONDITION, state, names);
        if removed {
            self.status = format!("Boundary condition {name} removed: its faces are walls.");
        }
        removed
    }

    /// What Undo and Redo say boundary values `state` are.
    pub(super) fn describe_boundaries(&self, state: &BoundaryState) -> String {
        match &state.internal {
            Some(map) if self.domain.internal() => {
                let listed: Vec<String> = (map.iter())
                    .filter(|(name, boundary)| self.listed(name, boundary))
                    .map(|(name, boundary)| {
                        format!("{name} {}", self.condition_text(name, boundary))
                    })
                    .collect();
                if listed.is_empty() {
                    "Boundary conditions: none; every face is a wall.".into()
                } else {
                    format!("Boundary conditions: {}.", listed.join("; "))
                }
            }
            _ => {
                let faces: Vec<String> = (state.faces.iter())
                    .map(|(face, b)| {
                        format!("{} {}", face.key(), self.condition_text(face.key(), b))
                    })
                    .collect();
                format!("Boundary conditions: {}.", faces.join("; "))
            }
        }
    }

    /// The branch's right-click menu: Boundary condition… for the selected
    /// faces.
    pub(super) fn boundary_menu_items(&self) -> Vec<kit::menu::Item> {
        let mut item = kit::menu::Item::action("boundary_condition", BOUNDARY_CONDITION_ITEM, "");
        let why = if !self.domain.internal() {
            self.selected_face.is_none().then_some(SELECT_A_FACE)
        } else if !self.faces_named() {
            Some("This model's regions are named in its file: right-click a condition to edit it.")
        } else {
            None
        };
        if let Some(why) = why {
            item.enabled = false;
            item.tip = Some(why.into());
        }
        vec![item]
    }

    /// A condition row's right-click menu.
    pub(super) fn condition_menu_items(row: &ConditionRow) -> Vec<kit::menu::Item> {
        let mut items = vec![kit::menu::Item::action("edit_boundary", EDIT_ITEM, "")];
        if matches!(row.subject, Subject::Region { .. }) {
            items.push(kit::menu::Item::action("remove_boundary", REMOVE_ITEM, ""));
        }
        items
    }

    /// A condition row's menu entry, or its click.
    pub(super) fn condition_row_event(
        &mut self,
        index: u32,
        action: Option<&str>,
        back: Option<egui::Id>,
    ) {
        let Some(row) = self.condition_rows().into_iter().nth(index as usize) else {
            return;
        };
        match action {
            None => {
                if let Subject::Face(face) = row.subject {
                    self.selected_face = Some(face);
                }
                // Selecting a row selects its faces in the view.
                self.face_selection.clear();
                for face in self.condition_faces(&row.name) {
                    self.face_selection.toggle(face);
                }
                self.status = format!("{}: {}", row.name, row.description);
            }
            Some("edit_boundary") => {
                self.face_selection.clear();
                self.open_boundary_dialog(Some(row.subject), back);
            }
            Some("remove_boundary") => {
                self.remove_condition(&row.name);
            }
            Some(_) => {}
        }
    }

    /// Each face's colour on Boundary conditions and whether it is striped:
    /// a condition's faces in its colour with stripes, walls grey.
    pub(super) fn condition_colours(&self) -> Vec<(Color32, bool)> {
        let order = self.custom_region_order();
        let map = self.domain.setup.internal.as_ref().map(|f| &f.boundaries);
        self.face_names
            .iter()
            .map(|name| match map.and_then(|m| m.get(name)) {
                Some(boundary) if self.listed(name, boundary) => {
                    (face_picking::region_colour_in(name, &order), true)
                }
                _ => (face_picking::WALL_GREY, false),
            })
            .collect()
    }

    /// The legend on Boundary conditions: each condition with its type and
    /// faces, then the walls. On External flow, each type the External
    /// volume's faces have with those faces, in their order (#184).
    pub(super) fn condition_legend(&self) -> Vec<(Color32, String)> {
        if !self.domain.internal() {
            let mut legend: Vec<(Color32, &str, Vec<&str>)> = Vec::new();
            for (face, boundary) in self.domain.setup.faces.iter() {
                match legend
                    .iter_mut()
                    .find(|(_, kind, _)| *kind == boundary.label())
                {
                    Some((_, _, faces)) => faces.push(face.key()),
                    None => {
                        legend.push((face_colour(boundary).0, boundary.label(), vec![face.key()]))
                    }
                }
            }
            return (legend.into_iter())
                .map(|(colour, kind, faces)| (colour, format!("{kind} · {}", faces.join(", "))))
                .collect();
        }
        let order = self.custom_region_order();
        let mut legend: Vec<(Color32, String)> = (self.condition_rows().into_iter())
            .map(|row| {
                let count = self.condition_faces(&row.name).len();
                (
                    face_picking::region_colour_in(&row.name, &order),
                    format!("{} · {}", row.label, face_picking::faces_count(count)),
                )
            })
            .collect();
        let listed: Vec<String> = self.condition_rows().into_iter().map(|r| r.name).collect();
        let walls = (self.face_names.iter())
            .filter(|n| !listed.contains(n))
            .count();
        if walls > 0 {
            legend.push((
                face_picking::WALL_GREY,
                format!("Walls · {}", face_picking::faces_count(walls)),
            ));
        }
        legend
    }

    /// The Boundary condition dialog, while it is open.
    pub(super) fn boundary_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.boundary_dialog.clone() else {
            return;
        };
        let (reverse, tab) = material_dialogs::modal_tab(ctx);
        let title = match &dialog.subject {
            Subject::Face(face) => {
                format!("Boundary condition: External volume face {}", face.key())
            }
            Subject::Region {
                original: Some(name),
            } => format!("Boundary condition: {name}"),
            Subject::Region { original: None } => "Boundary condition".to_string(),
        };
        let fixed_name = !self.faces_named() || !matches!(dialog.subject, Subject::Region { .. });
        let face_names = self.face_names.clone();
        // Each face's short name and details ("Face 3, planar, 304 mm²").
        let unit = self.length_unit();
        let face_rows: Vec<(String, String)> = match &self.step_faces {
            Some(faces) => (faces.summaries.iter().enumerate())
                .map(|(i, f)| {
                    (
                        geometry_import::face_short_text(i, f, self.scale, unit),
                        geometry_import::face_text(i, f, self.scale, unit),
                    )
                })
                .collect(),
            None => Vec::new(),
        };
        let problem = self.applied(&dialog).err();
        let changed = self.applied(&dialog).is_ok_and(|(state, names)| {
            state != self.boundary_state() || names.is_some_and(|n| n != self.face_names)
        });
        let mut units = Vec::new();
        let (mut apply, mut close) = (false, false);
        let modal = egui::Modal::new(egui::Id::unique("boundary-condition")).show(ctx, |ui| {
            ui.set_max_width(480.0);
            ui.heading(&title);
            ui.ctx().accesskit_node_builder(ui.scope_id(), |node| {
                node.set_role(egui::accesskit::Role::Dialog);
                node.set_label(title.clone());
            });
            let mut stops = Vec::new();
            if !fixed_name {
                let field = ui
                    .horizontal(|ui| {
                        let label = ui.label("Name");
                        ui.add(egui::TextEdit::singleline(&mut dialog.name).desired_width(160.))
                            .labelled_by(label.id)
                    })
                    .inner;
                ui.ctx()
                    .accesskit_node_builder(field.id, |node| node.set_label("Name"));
                stops.push(field.id);
                ui.label("The name is the OpenFOAM patch name: a letter first, then letters, digits and underscores.");
            }
            let types: &[&str] = match &dialog.subject {
                Subject::Face(_) => &FACE_TYPES,
                Subject::Region { .. } => &TYPES,
            };
            let key_name = dialog.name.trim().to_string();
            self.condition_controls(ui, &key_name, types, &mut dialog.boundary, &mut stops, &mut units);
            if !fixed_name && !face_names.is_empty() {
                ui.separator();
                ui.label(format!(
                    "Faces: {} ticked. Faces left out are walls.",
                    dialog.faces.len()
                ));
                egui::ScrollArea::vertical()
                    .max_height(160.0)
                    .show(ui, |ui| {
                        for (index, current) in face_names.iter().enumerate() {
                            let mut on = dialog.faces.contains(&index);
                            let (short, details) = face_rows.get(index).cloned().unwrap_or_else(
                                || (format!("Face {}", index + 1), String::new()),
                            );
                            let text = format!("{short} ({current})");
                            let r = ui.checkbox(&mut on, &text).on_hover_text(&details);
                            ui.ctx().accesskit_node_builder(r.id, |node| {
                                node.set_description(details.clone())
                            });
                            stops.push(r.id);
                            if r.changed() {
                                if on {
                                    dialog.faces.push(index);
                                    dialog.faces.sort_unstable();
                                } else {
                                    dialog.faces.retain(|f| *f != index);
                                }
                            }
                        }
                    });
            }
            ui.label(match &dialog.subject {
                Subject::Face(_) => FACES_TEXT,
                Subject::Region { .. } => WALLS_TEXT,
            });
            if let Some(problem) = &problem {
                accessibility::status(ui, problem);
            }
            let (apply_button, close_button) = ui
                .horizontal(|ui| {
                    let a = ui.add_enabled(problem.is_none() && changed, egui::Button::new("Apply"));
                    let c = ui.button("Close");
                    (a, c)
                })
                .inner;
            apply = apply_button.clicked();
            close = close_button.clicked();
            if apply_button.enabled() {
                stops.push(apply_button.id);
            }
            stops.push(close_button.id);
            material_dialogs::cycle_focus(ui, &stops, std::mem::take(&mut dialog.first), tab, reverse);
        });
        for (key, quantity, unit) in units {
            self.choose_field_unit(&key, quantity, unit);
        }
        if apply && self.apply_boundary(&dialog) {
            // A new condition is now the condition edited.
            if let Subject::Region { original } = &mut dialog.subject {
                *original = Some(dialog.name.trim().to_string());
            }
        }
        if close || modal.should_close() {
            if dialog.back.is_some() {
                let inside = ctx.memory(|m| m.focused());
                self.commands_return = Some((3, inside, dialog.back));
            }
            self.boundary_dialog = None;
        } else {
            self.boundary_dialog = Some(dialog);
        }
    }

    /// The type, its options and its value, each a named control.
    fn condition_controls(
        &self,
        ui: &mut egui::Ui,
        name: &str,
        types: &[&str],
        boundary: &mut Boundary,
        stops: &mut Vec<egui::Id>,
        units: &mut Vec<(String, Quantity, fluidcraft::units::Unit)>,
    ) {
        let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
        let mut kind = boundary.label().to_string();
        let (changed, id) = accessibility::combo_with_id(ui, "Type", &mut kind, &types);
        stops.push(id);
        if changed {
            *boundary = start(&kind);
        }
        ui.label(ABOUT_TYPES);
        let mut value = |ui: &mut egui::Ui, spec: Spec<'_>, si: &mut f64| {
            let unit = self.field_unit(spec.key, spec.quantity);
            let (chosen, ids) = unit_fields::value_with_ids(ui, &spec, unit, si);
            stops.extend(ids);
            if let Some(chosen) = chosen {
                units.push((spec.key.to_string(), spec.quantity, chosen));
            }
        };
        let combo = |ui: &mut egui::Ui, label: &str, items: [&str; 2], second: &mut bool| {
            let items = items.map(String::from);
            let mut shown = items[usize::from(*second)].clone();
            let (changed, id) = accessibility::combo_with_id(ui, label, &mut shown, &items);
            if changed {
                *second = shown == items[1];
            }
            id
        };
        let mut options = Vec::new();
        match boundary {
            Boundary::VelocityInlet {
                speed,
                profile,
                reverse,
            } => {
                let key = velocity_key(name);
                value(ui, flow_spec(VELOCITY, &key, Quantity::Velocity), speed);
                let mut developed = *profile == Profile::FullyDeveloped;
                options.push(combo(
                    ui,
                    "Profile",
                    [CONSTANT, FULLY_DEVELOPED],
                    &mut developed,
                ));
                *profile = if developed {
                    Profile::FullyDeveloped
                } else {
                    Profile::Constant
                };
                options.push(ui.checkbox(reverse, "Reverse: the flow leaves").id);
            }
            Boundary::VolumeFlowRate {
                volume_flow_m3_s,
                profile,
                reverse,
            } => {
                let key = volume_flow_key(name);
                value(
                    ui,
                    flow_spec(VOLUME_FLOW, &key, Quantity::VolumeFlow),
                    volume_flow_m3_s,
                );
                let mut developed = *profile == Profile::FullyDeveloped;
                options.push(combo(
                    ui,
                    "Profile",
                    [CONSTANT, FULLY_DEVELOPED],
                    &mut developed,
                ));
                *profile = if developed {
                    Profile::FullyDeveloped
                } else {
                    Profile::Constant
                };
                options.push(ui.checkbox(reverse, "Reverse: the flow leaves").id);
            }
            Boundary::MassFlowRate {
                mass_flow_kg_s,
                reverse,
            } => {
                let key = mass_flow_key(name);
                value(
                    ui,
                    flow_spec(MASS_FLOW, &key, Quantity::MassFlow),
                    mass_flow_kg_s,
                );
                options.push(ui.checkbox(reverse, "Reverse: the flow leaves").id);
            }
            Boundary::PressureOutlet {
                pressure_pa,
                absolute,
                total,
            } => {
                options.push(combo(ui, "Gage or absolute", [GAGE, ABSOLUTE], absolute));
                options.push(combo(ui, "Static or total", [STATIC, TOTAL], total));
                let key = domain_editor::outlet_pressure_key(name);
                let label = if *absolute {
                    "Absolute pressure"
                } else {
                    "Gage pressure"
                };
                value(ui, pressure_spec(label, &key), pressure_pa);
                if !*absolute {
                    ui.label(GAGE_TEXT);
                }
            }
            Boundary::Slip {} | Boundary::Wall {} => {}
        }
        stops.extend(options);
    }
}

/// A velocity or flow rate field.
fn flow_spec<'a>(name: &'a str, key: &'a str, quantity: Quantity) -> Spec<'a> {
    let (range, speed, precision) = match quantity {
        Quantity::Velocity => (1e-4..=100., 0.01, 1e-6),
        Quantity::VolumeFlow => (1e-12..=1e3, 1e-5, 1e-9),
        _ => (1e-12..=1e6, 1e-3, 1e-9),
    };
    Spec {
        name,
        key,
        quantity,
        range: Some(range),
        speed,
        precision,
    }
}

/// A pressure field: Pa stored, shown in its unit.
fn pressure_spec<'a>(name: &'a str, key: &'a str) -> Spec<'a> {
    Spec {
        name,
        key,
        quantity: Quantity::Pressure,
        range: None,
        speed: 1.0,
        precision: 0.001,
    }
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "boundary_conditions_tests.rs"]
mod tests;

#[cfg(all(test, feature = "gui-tests"))]
impl Workspace {
    /// Tests: give the selected faces condition `name` through the dialog's
    /// command, with the type its name suggests (Slip/Symmetry when it
    /// suggests a wall).
    pub(super) fn assign_selected_faces(&mut self, name: &str) -> bool {
        self.open_boundary_dialog(None, None);
        let Some(mut dialog) = self.boundary_dialog.take() else {
            return false;
        };
        dialog.name = name.into();
        if dialog.subject == (Subject::Region { original: None }) {
            dialog.boundary = match internal_flow::guess_boundary(name) {
                Boundary::Wall {} => Boundary::Slip {},
                other => other,
            };
        }
        self.apply_boundary(&dialog)
    }
}
