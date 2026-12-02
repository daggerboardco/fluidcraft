//! Materials (#149, #133, docs/adr/0009): the bodies that take a material,
//! the Edit material and Edit scenario environment dialogs, the Materials
//! branch's rows, the Materials panel's summary, what Solve needs from
//! Materials, and each body's colour in the 3D view.
//!
//! Every body starts Unassigned. A body is given a material with
//! right-click → Edit material… (on a geometry piece, on the Materials
//! branch or its rows), the Materials panel's button or the Ribbon's
//! Materials tool. The dialog has Material DB Name (Default, My Materials),
//! Type (Fluid or Solid) and Name, a short summary of the chosen material at
//! the Environment, Apply and Close; Apply is the named command Edit
//! material. A Scenario has one fluid: a fluid assigned to some bodies goes
//! to every other fluid body too, and the dialog says so before Apply.
//!
//! The bodies are the geometry pieces that take a material and, for
//! External flow until the External volume is a piece (#101), the flow box
//! around the model, which holds the fluid. A suppressed body, when
//! Suppress exists (Mesh Sizes dialog, #152), will need no material.
//!
//! Keyboard and screen reader: Shift+F10 or the Menu key on the Materials
//! branch, a material row, an Unassigned row or a body row under them opens
//! Edit material for those bodies; on a geometry piece it selects the piece
//! and goes to the Geometry task pane's Edit material… button. Each dialog
//! is a modal: Tab and Shift+Tab stay inside, Escape and Close close it, and
//! focus returns to where it was opened from.
use super::unit_fields::Spec;
use super::*;
use fluidcraft::geometry_tree::{Key, Kind, MaterialClass, Piece};
use fluidcraft::material_library::{
    self as library, Environment, Library, Material, MaterialType, StudyMaterials,
};
use fluidcraft::units::{Quantity, TemperatureUnit};

/// The menu item and button that open Edit material.
pub(super) const EDIT_MATERIAL_ITEM: &str = "Edit material…";
/// The menu item and button that open Edit scenario environment.
pub(super) const EDIT_ENVIRONMENT_ITEM: &str = "Edit scenario environment…";
/// What the dialog says while My Materials is empty.
pub(super) const MY_MATERIALS_EMPTY: &str =
    "My Materials has no materials yet: choose one in Default and Copy to Material Editor….";
/// The row and word for a body with no material.
pub(super) const UNASSIGNED: &str = "Unassigned";
/// What Materials needs when no body is a fluid.
pub(super) const NEEDS_FLUID: &str = "assign a fluid to at least one body.";
/// The label of the flow box around the model in External flow.
pub(super) const FLOW_BOX: &str = "Flow box";

/// The Environment pressure field: absolute, in its own unit.
pub(super) const PRESSURE: Spec<'static> = Spec {
    name: "Pressure (absolute)",
    key: "environment_pressure",
    quantity: Quantity::Pressure,
    range: Some(0.0..=library::MAX_PRESSURE_PA),
    speed: 100.0,
    precision: 1.0,
};

/// The Environment temperature field: never below absolute zero. Its key
/// is the older operating temperature's, so a unit chosen for it stays.
pub(super) const TEMPERATURE: Spec<'static> = Spec {
    name: "Temperature",
    key: "temperature",
    quantity: Quantity::Temperature,
    range: Some(0.0..=library::MAX_TEMPERATURE_K),
    speed: 0.1,
    precision: 0.01,
};

/// Whether the Scenario fluid of `materials` is a gas or a liquid; with no
/// fluid, a liquid (water was the default fluid).
pub(super) fn phase_of(materials: &library::StudyMaterials) -> fluidcraft::units::Phase {
    match materials.scenario_fluid().and_then(Material::fluid) {
        Some(d) if d.phase == "gas" => fluidcraft::units::Phase::Gas,
        _ => fluidcraft::units::Phase::Liquid,
    }
}

/// The Edit material dialog's state.
#[derive(Clone, Debug)]
pub(super) struct MaterialDialog {
    /// The bodies it assigns to, by key text.
    pub(super) bodies: Vec<String>,
    pub(super) library: Library,
    pub(super) kind: MaterialType,
    /// The chosen material's reference.
    pub(super) chosen: Option<String>,
    /// Apply takes the library's version of the chosen material when it
    /// differs from the study's Local copy (the dialog's check box).
    pub(super) take_newer: bool,
    first: bool,
    back: Option<egui::Id>,
}

/// The Edit scenario environment dialog's state: the values being typed.
#[derive(Clone, Debug)]
pub(super) struct EnvironmentDialog {
    pub(super) environment: Environment,
    first: bool,
    back: Option<egui::Id>,
}

/// A temperature as the Materials texts write it: up to two decimals,
/// without trailing zeros ("20 °C", "278.15 K").
pub(super) fn temperature_text(unit: TemperatureUnit, kelvin: f64) -> String {
    let text = unit.format(kelvin, 2);
    match text.split_once(' ') {
        Some((number, symbol)) if number.contains('.') => {
            let number = number.trim_end_matches('0').trim_end_matches('.');
            format!("{number} {symbol}")
        }
        _ => text,
    }
}

/// Significant figures for a property value.
fn figures(value: f64) -> String {
    if value != 0. && !(1e-3..1e4).contains(&value.abs()) {
        format!("{value:.4e}")
    } else {
        let digits = (3 - value.abs().log10().floor() as i32).clamp(0, 6) as usize;
        format!("{value:.digits$}")
    }
}

/// One colour per material in the 3D view; Unassigned bodies are grey.
const PALETTE: [Color32; 8] = [
    Color32::from_rgb(86, 156, 214),
    Color32::from_rgb(214, 157, 86),
    Color32::from_rgb(120, 190, 120),
    Color32::from_rgb(200, 110, 160),
    Color32::from_rgb(160, 140, 220),
    Color32::from_rgb(220, 200, 90),
    Color32::from_rgb(90, 200, 200),
    Color32::from_rgb(230, 120, 100),
];
/// The colour of a body with no material.
pub(super) const UNASSIGNED_COLOUR: Color32 = Color32::from_rgb(128, 128, 128);

/// The summary lines of `material` at the Environment temperature: a
/// fluid's properties (taken at the nearest end of its data outside it), a
/// solid's values, each with its unit; a value the source lacks is said.
pub(super) fn summary_lines(
    material: &Material,
    environment_k: f64,
    unit: TemperatureUnit,
) -> Vec<String> {
    match &material.data {
        library::MaterialData::Fluid(definition) => {
            let mut lines = vec![format!(
                "{} ({}), {} at {} kPa",
                material.name,
                definition.composition,
                definition.phase,
                definition.pressure_pa / 1000.
            )];
            if let Some((low, high)) = definition.data_range_k() {
                lines.push(format!(
                    "Data from {} to {}",
                    temperature_text(unit, low),
                    temperature_text(unit, high)
                ));
            }
            match definition.evaluate_clamped(environment_k) {
                Ok(s) => {
                    lines.push(format!("At {}:", temperature_text(unit, s.temperature_k)));
                    lines.push(format!("Density: {} kg/m³", figures(s.density_kg_m3)));
                    lines.push(format!(
                        "Dynamic viscosity: {} Pa·s",
                        figures(s.dynamic_viscosity_pa_s)
                    ));
                    lines.push(format!(
                        "Kinematic viscosity: {} m²/s",
                        figures(s.kinematic_viscosity_m2_s)
                    ));
                }
                Err(error) => lines.push(format!("{}: {error}", material.name)),
            }
            lines
        }
        library::MaterialData::Solid(solid) => {
            let value = |name: &str, v: &Option<library::SolidValue>, unit: &str| match v {
                Some(v) => format!("{name}: {}", solid_value(v, unit)),
                None => format!("{name}: not in the source table"),
            };
            vec![
                format!("{} ({}, {})", solid.name, solid.group, solid.grade).replace(", )", ")"),
                format!("Density: {}", solid_value(&solid.density_kg_m3, "kg/m³")),
                value("Thermal conductivity", &solid.conductivity_w_m_k, "W/(m·K)"),
                value("Specific heat", &solid.specific_heat_j_kg_k, "J/(kg·K)"),
                "Solids are drawn and listed but not part of the calculation yet.".into(),
            ]
        }
    }
}

/// A Default solid's value as its table writes it, with its unit, its
/// words and its source: "121 W/(m·K) at 25 °C (source H694)".
fn solid_value(v: &library::SolidValue, unit: &str) -> String {
    let number: String = v
        .text
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let mut source = format!("source {}", v.source);
    if !v.source_note.is_empty() {
        source.push_str(&format!(", {}", v.source_note));
    }
    if v.check {
        source.push_str(", to be cross-checked");
    }
    let words = if v.qualifier.is_empty() {
        String::new()
    } else {
        format!(" {}", v.qualifier.trim_start_matches(", "))
    };
    format!("{number} {unit}{words} ({source})")
}

/// A material in use: its reference, name, type and bodies (key text, label).
pub(super) type InUseMaterial = (String, String, MaterialType, Vec<(String, String)>);

/// The materials in use, in body order, each with its bodies; then the
/// bodies with none.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct InUse {
    /// Reference, name, type and the bodies (key text, label).
    pub(super) materials: Vec<InUseMaterial>,
    pub(super) unassigned: Vec<(String, String)>,
}

impl Workspace {
    /// The bodies that take a material, in tree order: each geometry piece
    /// that takes one and, in External flow, the flow box around the model
    /// until it is a geometry piece of its own (#101).
    pub(super) fn material_pieces(&self) -> Vec<Piece> {
        let mut pieces: Vec<Piece> = self
            .geometry_pieces()
            .into_iter()
            .filter(|p| p.kind.material().is_some())
            .collect();
        if !self.domain.internal() && !pieces.iter().any(|p| p.key == Key::FlowBox) {
            pieces.push(Piece {
                key: Key::FlowBox,
                label: FLOW_BOX.into(),
                kind: Kind::FlowBox,
                depth: 1,
            });
        }
        pieces
    }

    fn material_keys(&self) -> Vec<String> {
        self.material_pieces()
            .iter()
            .map(|p| p.key.text())
            .collect()
    }

    /// The label of body `key`.
    pub(super) fn body_label(&self, key: &str) -> String {
        self.material_pieces()
            .into_iter()
            .find(|p| p.key.text() == key)
            .map_or_else(|| key.to_owned(), |p| p.label)
    }

    /// The materials in use and the Unassigned bodies.
    pub(super) fn materials_in_use(&self) -> InUse {
        let mut out = InUse::default();
        for piece in self.material_pieces() {
            let key = piece.key.text();
            let body = (key.clone(), piece.label.clone());
            match self.materials.material_of(&key) {
                Some(material) => {
                    match out
                        .materials
                        .iter_mut()
                        .find(|(r, ..)| *r == material.reference)
                    {
                        Some((.., bodies)) => bodies.push(body),
                        None => out.materials.push((
                            material.reference.clone(),
                            material.name.clone(),
                            material.kind(),
                            vec![body],
                        )),
                    }
                }
                None => out.unassigned.push(body),
            }
        }
        out
    }

    /// The Scenario fluid's library id ("water").
    #[cfg(test)]
    pub(super) fn scenario_fluid_id(&self) -> Option<&str> {
        self.materials.legacy_fluid_id()
    }

    /// The fluid's phase, which the foot and inch systems' pressure and
    /// volume flow units follow (#148); a liquid while no fluid is assigned.
    pub(super) fn fluid_phase(&self) -> fluidcraft::units::Phase {
        phase_of(&self.materials)
    }

    /// The Scenario fluid's properties at the Environment, as the case
    /// files take them; None while no fluid is assigned.
    pub(super) fn scenario_snapshot(&self) -> Option<fluidcraft::materials::Snapshot> {
        self.materials
            .scenario_fluid()?
            .fluid_at(self.materials.environment.temperature_k)?
            .ok()
    }

    /// The unit the Environment temperature is shown in: its field's own
    /// unit, else the study's default (#148).
    pub(super) fn temperature_unit(&self) -> TemperatureUnit {
        let unit = self.field_unit(TEMPERATURE.key, Quantity::Temperature);
        TemperatureUnit::of(unit).unwrap_or_default()
    }

    /// "20 °C" in the Environment temperature's unit.
    pub(super) fn environment_temperature_text(&self, kelvin: f64) -> String {
        temperature_text(self.temperature_unit(), kelvin)
    }

    /// What Materials needs before Solve, each with the body it is for:
    /// a material for every Unassigned body, then a fluid for at least one.
    /// A suppressed body (Mesh Sizes, #152) will be left out of this.
    pub(super) fn material_needs(&self) -> Vec<(Option<String>, String)> {
        let keys = self.material_keys();
        if keys.is_empty() {
            return Vec::new();
        }
        let mut needs: Vec<(Option<String>, String)> = self
            .materials
            .unassigned(&keys)
            .into_iter()
            .map(|key| {
                (
                    Some(key.clone()),
                    format!("assign a material to {}.", self.body_label(key)),
                )
            })
            .collect();
        if needs.is_empty() && self.materials.fluid_bodies(&keys).is_empty() {
            needs.push((None, NEEDS_FLUID.into()));
        }
        needs
    }

    /// What the Materials branch misses, in one line; None when complete.
    pub(super) fn materials_missing(&self) -> Option<String> {
        let needs = self.material_needs();
        let unassigned = needs.iter().filter(|(k, _)| k.is_some()).count();
        let first = needs.first()?;
        let text = if unassigned > 1 {
            format!("Assign a material to {unassigned} bodies.")
        } else {
            first.1.clone()
        };
        let mut chars = text.chars();
        Some(chars.next().map_or_else(String::new, |c| {
            c.to_uppercase().collect::<String>() + chars.as_str()
        }))
    }

    /// The warning for a Scenario fluid whose data does not reach the
    /// Environment temperature; Solve is not blocked by it.
    pub(super) fn material_warning(&self) -> Option<String> {
        let environment = self.materials.environment.temperature_k;
        let outside = self.materials.scenario_fluid()?.outside_data(environment)?;
        Some(self.outside_text(&outside))
    }

    fn outside_text(&self, outside: &library::OutsideData) -> String {
        let t = |k| self.environment_temperature_text(k);
        format!(
            "{}: the Environment ({}) is outside its data ({} to {}); properties at {} are used.",
            outside.name,
            t(outside.environment_k),
            t(outside.low_k),
            t(outside.high_k),
            t(outside.used_k)
        )
    }

    /// The Materials branch's inline settings: the fluid and the
    /// Environment temperature, or how many bodies have no material.
    pub(super) fn materials_settings(&self) -> String {
        let temperature =
            self.environment_temperature_text(self.materials.environment.temperature_k);
        let keys = self.material_keys();
        let unassigned = self.materials.unassigned(&keys).len();
        let outside = if self.material_warning().is_some() {
            " · outside its data"
        } else {
            ""
        };
        match (unassigned, self.materials.scenario_fluid()) {
            (1, _) => "1 body unassigned".into(),
            (n, _) if n > 1 => format!("{n} bodies unassigned"),
            (_, Some(fluid)) => format!("{} · {temperature}{outside}", fluid.name),
            (_, None) if keys.is_empty() => temperature,
            (_, None) => format!("No fluid · {temperature}"),
        }
    }

    /// Body `key`'s colour in the 3D view: its material's, or grey.
    pub(super) fn body_colour(&self, key: &Key) -> Color32 {
        let in_use = self.materials_in_use();
        let text = key.text();
        in_use
            .materials
            .iter()
            .position(|(.., bodies)| bodies.iter().any(|(k, _)| *k == text))
            .map_or(UNASSIGNED_COLOUR, |i| PALETTE[i % PALETTE.len()])
    }

    /// The colour of each material in use, with its name and bodies, and
    /// of the Unassigned bodies: the 3D view's legend.
    pub(super) fn material_legend(&self) -> Vec<(Color32, String)> {
        let in_use = self.materials_in_use();
        let names = |bodies: &[(String, String)]| {
            bodies
                .iter()
                .map(|(_, label)| label.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut out: Vec<(Color32, String)> = in_use
            .materials
            .iter()
            .enumerate()
            .map(|(i, (_, name, _, bodies))| {
                (
                    PALETTE[i % PALETTE.len()],
                    format!("{name} · {}", names(bodies)),
                )
            })
            .collect();
        if !in_use.unassigned.is_empty() {
            out.push((
                UNASSIGNED_COLOUR,
                format!("{UNASSIGNED} · {}", names(&in_use.unassigned)),
            ));
        }
        out
    }

    /// The 3D view's legend of body colours, at its bottom left above the
    /// hint line, as the region legend is drawn.
    pub(super) fn paint_material_legend(
        &self,
        ui: &egui::Ui,
        rect: Rect,
        hint: face_picking::Hint,
    ) {
        let t = Tokens::get();
        let legend = self.material_legend();
        let row = 18.0;
        let hint = face_picking::viewport_hint(ui, rect, hint).size().y;
        let top = rect.bottom() - 20.0 - hint - row * legend.len() as f32;
        let painter = ui.painter().with_clip_rect(rect);
        for (i, (colour, text)) in legend.into_iter().enumerate() {
            let y = top + row * i as f32;
            painter.rect_filled(
                Rect::from_min_size(pos2(rect.left() + 12.0, y + 3.0), vec2(12.0, 12.0)),
                2,
                colour,
            );
            painter.text(
                pos2(rect.left() + 30.0, y + 9.0),
                egui::Align2::LEFT_CENTER,
                text,
                egui::FontId::proportional(13.0),
                t.text,
            );
        }
    }

    /// The 3D view colours each body by its material on this branch: every
    /// Setup branch but Boundary conditions, whose colours are the regions
    /// the conditions go on, and Geometry's face picking.
    pub(super) fn colours_by_material(&self) -> bool {
        self.selected_branch() != study_tree::Branch::BoundaryConditions
    }

    /// The bodies Edit material acts on when opened without a body: the
    /// selected one if it takes a material, else every Unassigned body,
    /// else every body.
    pub(super) fn default_material_bodies(&self) -> Vec<String> {
        let keys = self.material_keys();
        if let Some(selected) = self.geometry_tree.selected.as_ref().map(Key::text) {
            if keys.contains(&selected) {
                return vec![selected];
            }
        }
        let unassigned: Vec<String> = self
            .materials
            .unassigned(&keys)
            .into_iter()
            .cloned()
            .collect();
        if unassigned.is_empty() {
            keys
        } else {
            unassigned
        }
    }

    /// Open Edit material for `bodies` (none: [`Self::default_material_bodies`]),
    /// with focus returning to `back` when it closes.
    pub(super) fn open_material_dialog(&mut self, bodies: Vec<String>, back: Option<egui::Id>) {
        if !self.case_editable() {
            return self.announce_unavailable("Edit material");
        }
        self.commit_drafts();
        let keys = self.material_keys();
        let mut bodies: Vec<String> = bodies.into_iter().filter(|b| keys.contains(b)).collect();
        if bodies.is_empty() {
            bodies = self.default_material_bodies();
        }
        if bodies.is_empty() {
            self.status = "There is no body to give a material: import a model in Geometry.".into();
            return;
        }
        let current: Vec<Option<&Material>> = bodies
            .iter()
            .map(|b| self.materials.material_of(b))
            .collect();
        let shared = current.first().copied().flatten().filter(|m| {
            current
                .iter()
                .all(|c| c.map(|c| &c.reference) == Some(&m.reference))
        });
        let kind = match shared.or(current.iter().flatten().next().copied()) {
            Some(material) => material.kind(),
            None => {
                let class = self
                    .material_pieces()
                    .into_iter()
                    .find(|p| p.key.text() == bodies[0])
                    .and_then(|p| p.kind.material());
                match class {
                    Some(MaterialClass::Solid) => MaterialType::Solid,
                    _ => MaterialType::Fluid,
                }
            }
        };
        let library = shared.map_or(Library::Default, |m| m.library);
        let chosen = shared
            .map(|m| m.reference.clone())
            .or_else(|| library::first_choice(library, kind));
        self.material_dialog = Some(MaterialDialog {
            take_newer: true,
            bodies,
            library,
            kind,
            chosen,
            first: true,
            back,
        });
    }

    /// Open Edit scenario environment with the current values.
    pub(super) fn open_environment_dialog(&mut self, back: Option<egui::Id>) {
        if !self.case_editable() {
            return self.announce_unavailable("Edit scenario environment");
        }
        self.commit_drafts();
        self.environment_dialog = Some(EnvironmentDialog {
            environment: self.materials.environment,
            first: true,
            back,
        });
    }

    /// The material `reference` as Edit material assigns it: the study's
    /// own Local copy when it has one, else the library's.
    fn material_for(&self, reference: &str) -> Option<Material> {
        self.materials
            .local(reference)
            .cloned()
            .or_else(|| library::lookup(reference))
    }

    /// Edit material: assign `reference` to `bodies` as one named command,
    /// keeping the study's Local copy of it. Returns false, recording
    /// nothing, when nothing changes.
    #[cfg(test)]
    pub(super) fn apply_material(&mut self, bodies: &[String], reference: &str) -> bool {
        self.apply_material_with(bodies, reference, false)
    }

    /// [`Self::apply_material`]; with `take_newer`, when the library's
    /// version differs from the study's Local copy
    /// ([`Self::library_version`]), the copy is replaced by it, for every
    /// body that uses it, in the same command.
    pub(super) fn apply_material_with(
        &mut self,
        bodies: &[String],
        reference: &str,
        take_newer: bool,
    ) -> bool {
        let newer = self.library_version(reference).filter(|_| take_newer);
        let Some(material) = newer.clone().or_else(|| self.material_for(reference)) else {
            self.status = "That material is not in the library.".into();
            return false;
        };
        let mut next = self.materials.clone();
        let assigned = next.assign(bodies, &material);
        if newer.is_some() {
            next.take_version(&material);
        }
        // Fields holding a value keep the unit they are shown in when the
        // fluid's phase changes their default (#174), in the same command.
        let kept = self.units_kept(&next);
        let materials = commands::Change::Materials(Box::new(next));
        let change = if kept.is_empty() {
            materials
        } else {
            commands::Change::Several(std::iter::once(materials).chain(kept).collect())
        };
        let changed = self.execute(commands::EDIT_MATERIAL, change);
        if changed {
            let names: Vec<String> = bodies.iter().map(|b| self.body_label(b)).collect();
            let mut status = format!("{}: {}.", names.join(", "), material.name);
            if !assigned.also.is_empty() {
                let also: Vec<String> = assigned.also.iter().map(|b| self.body_label(b)).collect();
                status.push_str(&format!(
                    " {} also changed to {}: a Scenario has one fluid.",
                    also.join(", "),
                    material.name
                ));
            }
            if newer.is_some() {
                status.push_str(&format!(
                    " The study now uses the library's current {}.",
                    material.name
                ));
            }
            self.status = status;
        }
        changed
    }

    /// Edit scenario environment: set it as one named command.
    pub(super) fn apply_environment(&mut self, environment: Environment) -> bool {
        if !environment.valid() {
            self.status =
                "The Environment needs a pressure above 0 and a temperature above absolute zero."
                    .into();
            return false;
        }
        let mut next = self.materials.clone();
        next.environment = environment;
        let changed = self.execute(
            commands::EDIT_ENVIRONMENT,
            commands::Change::Materials(Box::new(next)),
        );
        if changed {
            self.status = self.describe_environment();
            if let Some(warning) = self.material_warning() {
                self.status.push(' ');
                self.status.push_str(&warning);
            }
        }
        changed
    }

    /// "Environment: 101325 Pa, 20 °C." in the fields' units.
    pub(super) fn describe_environment(&self) -> String {
        let pressure = self.field_unit(PRESSURE.key, Quantity::Pressure);
        format!(
            "Environment: {}, {}.",
            pressure.format(self.materials.environment.pressure_pa, 6),
            self.environment_temperature_text(self.materials.environment.temperature_k)
        )
    }

    /// What Undo and Redo say a materials state is: each body's material,
    /// then the Environment.
    pub(super) fn describe_materials(&self, materials: &StudyMaterials) -> String {
        let mut parts: Vec<String> = self
            .material_pieces()
            .iter()
            .map(|p| {
                let name = materials
                    .material_of(&p.key.text())
                    .map_or(UNASSIGNED, |m| m.name.as_str());
                format!("{}: {name}.", p.label)
            })
            .collect();
        let pressure = self.field_unit(PRESSURE.key, Quantity::Pressure);
        parts.push(format!(
            "Environment: {}, {}.",
            pressure.format(materials.environment.pressure_pa, 6),
            self.environment_temperature_text(materials.environment.temperature_k)
        ));
        parts.join(" ")
    }

    /// The Materials branch's right-click menu.
    pub(super) fn materials_menu_items(&self) -> Vec<kit::menu::Item> {
        vec![
            kit::menu::Item::action("edit_material", EDIT_MATERIAL_ITEM, ""),
            kit::menu::Item::action("edit_environment", EDIT_ENVIRONMENT_ITEM, ""),
        ]
    }

    /// The Materials panel: the flow type, then a read-only summary (the
    /// materials in use, the Environment and the fluid's properties) and
    /// the two dialogs' buttons.
    pub(super) fn materials_summary(&mut self, ui: &mut egui::Ui) {
        let unit = self.temperature_unit();
        let in_use = self.materials_in_use();
        ui.label("Materials in use:");
        if in_use.materials.is_empty() && in_use.unassigned.is_empty() {
            ui.label("No bodies yet: import a model in Geometry.");
        }
        let labels = |bodies: &[(String, String)]| {
            bodies
                .iter()
                .map(|(_, l)| l.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        for (_, name, kind, bodies) in &in_use.materials {
            ui.label(format!("{name} ({}): {}", kind.name(), labels(bodies)));
        }
        if !in_use.unassigned.is_empty() {
            ui.label(format!("{UNASSIGNED}: {}", labels(&in_use.unassigned)));
        }
        ui.label(self.describe_environment());
        if let Some(warning) = self.material_warning() {
            accessibility::status(ui, &warning);
        }
        let button = ui.button(EDIT_MATERIAL_ITEM);
        if button.clicked() {
            self.open_material_dialog(Vec::new(), Some(button.id));
        }
        let button = ui.button(EDIT_ENVIRONMENT_ITEM);
        if button.clicked() {
            self.open_environment_dialog(Some(button.id));
        }
        if let Some(fluid) = self.materials.scenario_fluid().cloned() {
            ui.separator();
            ui.label("The fluid:");
            for line in summary_lines(&fluid, self.materials.environment.temperature_k, unit) {
                ui.label(line);
            }
            if let Some(definition) = fluid.fluid() {
                let details = ui.collapsing("Details", |ui| {
                    ui.label("Model: isothermal Newtonian; properties interpolated linearly between tabulated samples; outside the data, the nearest end of the data is used.");
                    ui.label(format!("Source: {}", definition.source));
                    ui.label(format!("Licence: {}", definition.redistribution));
                    ui.label("This study keeps its own Local copy of the material.");
                });
                accessibility::disclosure_state(ui, &details);
            }
        }
        ui.label("Isothermal properties: heat transfer is not solved.");
    }

    /// The Edit material dialog, while it is open.
    pub(super) fn material_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.material_dialog.clone() else {
            return;
        };
        // The Material Editor, open over it, takes the keys.
        let editor_open = self.material_editor.is_some();
        let (reverse, tab) = if editor_open {
            (false, false)
        } else {
            modal_tab(ctx)
        };
        let unit = self.temperature_unit();
        let environment = self.materials.environment.temperature_k;
        let all = self.material_keys();
        let labels: Vec<String> = dialog.bodies.iter().map(|b| self.body_label(b)).collect();
        let choices = library::materials(dialog.library, dialog.kind);
        let chosen = dialog
            .chosen
            .as_ref()
            .and_then(|r| choices.iter().find(|m| &m.reference == r))
            .cloned();
        let newer = chosen
            .as_ref()
            .and_then(|m| self.library_version(&m.reference));
        let current_same = (newer.is_none() || !dialog.take_newer)
            && chosen.as_ref().is_some_and(|m| {
                dialog
                    .bodies
                    .iter()
                    .all(|b| self.materials.reference_of(b) == Some(m.reference.as_str()))
            });
        let also: Vec<String> = chosen
            .as_ref()
            .map(|m| self.materials.would_reassign(m, &dialog.bodies, &all))
            .unwrap_or_default()
            .iter()
            .map(|b| self.body_label(b))
            .collect();
        let shown = chosen
            .as_ref()
            .map(|m| self.material_for(&m.reference).unwrap_or_else(|| m.clone()));
        let (mut apply, mut close) = (false, false);
        let mut open_editor = None;
        let modal = egui::Modal::new(egui::Id::unique("edit-material")).show(ctx, |ui| {
            ui.set_max_width(460.0);
            ui.heading("Edit material");
            ui.ctx().accesskit_node_builder(ui.scope_id(), |node| {
                node.set_role(egui::accesskit::Role::Dialog);
                node.set_label("Edit material");
            });
            ui.label(format!("Bodies: {}", labels.join(", ")));
            let libraries: Vec<String> = Library::ALL.iter().map(|l| l.name().to_owned()).collect();
            let mut name = dialog.library.name().to_owned();
            let (changed, library_combo) =
                accessibility::combo_with_id(ui, "Material DB Name", &mut name, &libraries);
            if changed {
                if let Some(library) = Library::ALL.into_iter().find(|l| l.name() == name) {
                    dialog.library = library;
                    dialog.chosen = library::first_choice(library, dialog.kind);
                }
            }
            let kinds: Vec<String> = MaterialType::ALL
                .iter()
                .map(|k| k.name().to_owned())
                .collect();
            let mut kind = dialog.kind.name().to_owned();
            let (changed, type_combo) = accessibility::combo_with_id(ui, "Type", &mut kind, &kinds);
            if changed {
                if let Some(kind) = MaterialType::ALL.into_iter().find(|k| k.name() == kind) {
                    dialog.kind = kind;
                    dialog.chosen = library::first_choice(dialog.library, kind);
                }
            }
            let mut stops = vec![library_combo, type_combo];
            if choices.is_empty() {
                let text = match dialog.library {
                    Library::MyMaterials => MY_MATERIALS_EMPTY,
                    Library::Default => "This library has no materials of this type.",
                };
                accessibility::status(ui, text);
            } else {
                let mut name = chosen.as_ref().map(|m| m.name.clone()).unwrap_or_default();
                let groups = library::grouped(&choices);
                let (changed, name_combo) = if groups.iter().any(|(g, _)| g.is_some()) {
                    // The Default fluids under their groups' names (#66).
                    let groups: Vec<(&str, Vec<String>)> = groups
                        .into_iter()
                        .map(|(group, list)| {
                            let names = list.iter().map(|m| m.name.clone()).collect();
                            (group.unwrap_or_default(), names)
                        })
                        .collect();
                    accessibility::grouped_combo(ui, "Name", &mut name, &groups)
                } else {
                    let names: Vec<String> = choices.iter().map(|m| m.name.clone()).collect();
                    accessibility::combo_with_id(ui, "Name", &mut name, &names)
                };
                if changed {
                    dialog.chosen = choices
                        .iter()
                        .find(|m| m.name == name)
                        .map(|m| m.reference.clone());
                }
                stops.push(name_combo);
            }
            if let Some(material) = &shown {
                ui.separator();
                for line in summary_lines(material, environment, unit) {
                    ui.label(line);
                }
                if let Some(outside) = material.outside_data(environment) {
                    accessibility::status(ui, &self.outside_text(&outside));
                }
            }
            if let Some(newer) = &newer {
                accessibility::status(
                    ui,
                    &format!(
                        "{} in {} differs from the study's copy (it was edited since the study took it).",
                        newer.name,
                        newer.library.name()
                    ),
                );
                let check = ui.checkbox(
                    &mut dialog.take_newer,
                    "Use the library's version (replaces the study's copy for every body that uses it)",
                );
                stops.push(check.id);
            }
            if !also.is_empty() {
                if let Some(material) = &chosen {
                    accessibility::status(
                        ui,
                        &format!(
                            "{} will also change to {}: a Scenario has one fluid.",
                            also.join(", "),
                            material.name
                        ),
                    );
                }
            }
            // New materials: copy the chosen one into the Material Editor
            // (#114); a My Materials material can be edited there too.
            let (copy_button, edit_button) = ui
                .horizontal(|ui| {
                    let copy = ui.add_enabled(
                        shown.is_some(),
                        egui::Button::new(material_editor::COPY_ITEM),
                    );
                    let edit = (dialog.library == Library::MyMaterials && chosen.is_some())
                        .then(|| ui.button(material_editor::EDIT_ITEM));
                    (copy, edit)
                })
                .inner;
            if copy_button.enabled() {
                stops.push(copy_button.id);
            }
            if copy_button.clicked() {
                open_editor = shown.clone().map(|m| (m, false, copy_button.id));
            }
            if let Some(edit) = &edit_button {
                stops.push(edit.id);
                if edit.clicked() {
                    open_editor = chosen.clone().map(|m| (m, true, edit.id));
                }
            }
            let (apply_button, close_button) = ui
                .horizontal(|ui| {
                    let a = ui.add_enabled(
                        chosen.is_some() && !current_same,
                        egui::Button::new("Apply"),
                    );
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
            cycle_focus(ui, &stops, std::mem::take(&mut dialog.first), tab, reverse);
        });
        if apply {
            if let Some(material) = &chosen {
                self.apply_material_with(
                    &dialog.bodies.clone(),
                    &material.reference.clone(),
                    dialog.take_newer,
                );
            }
        }
        // The editor (and its Escape) is over this dialog: this one stays.
        if editor_open {
            if self.material_dialog.is_some() {
                // The editor may have chosen its saved material here.
                let saved = self.material_dialog.take().expect("open");
                dialog.library = saved.library;
                dialog.kind = saved.kind;
                dialog.chosen = saved.chosen;
            }
            self.material_dialog = Some(dialog);
            return;
        }
        if let Some((material, edit, back)) = open_editor {
            self.material_dialog = Some(dialog);
            self.open_material_editor(&material, edit, Some(back));
            return;
        }
        if close || modal.should_close() {
            if dialog.back.is_some() {
                let inside = ctx.memory(|m| m.focused());
                self.commands_return = Some((3, inside, dialog.back));
            }
            self.material_dialog = None;
        } else {
            self.material_dialog = Some(dialog);
        }
    }

    /// The Edit scenario environment dialog, while it is open.
    pub(super) fn environment_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.environment_dialog.clone() else {
            return;
        };
        let (reverse, tab) = modal_tab(ctx);
        let pressure_unit = self.field_unit(PRESSURE.key, Quantity::Pressure);
        let temperature_unit = self.field_unit(TEMPERATURE.key, Quantity::Temperature);
        let mut chosen_units = Vec::new();
        let valid = dialog.environment.valid();
        let changed = dialog.environment != self.materials.environment;
        let outside = self
            .materials
            .scenario_fluid()
            .and_then(|f| f.outside_data(dialog.environment.temperature_k))
            .map(|o| self.outside_text(&o));
        let (mut apply, mut close) = (false, false);
        let modal = egui::Modal::new(egui::Id::unique("edit-environment")).show(ctx, |ui| {
            ui.set_max_width(460.0);
            ui.heading("Edit scenario environment");
            ui.ctx().accesskit_node_builder(ui.scope_id(), |node| {
                node.set_role(egui::accesskit::Role::Dialog);
                node.set_label("Edit scenario environment");
            });
            ui.label("Material properties are worked out at this pressure and temperature and held fixed.");
            let mut stops = Vec::new();
            let (unit, ids) = unit_fields::value_with_ids(
                ui,
                &PRESSURE,
                pressure_unit,
                &mut dialog.environment.pressure_pa,
            );
            stops.extend(ids);
            if let Some(unit) = unit {
                chosen_units.push((PRESSURE.key, Quantity::Pressure, unit));
            }
            let (unit, ids) = unit_fields::value_with_ids(
                ui,
                &TEMPERATURE,
                temperature_unit,
                &mut dialog.environment.temperature_k,
            );
            stops.extend(ids);
            if let Some(unit) = unit {
                chosen_units.push((TEMPERATURE.key, Quantity::Temperature, unit));
            }
            if !valid {
                accessibility::status(
                    ui,
                    "The pressure must be above 0 and the temperature above absolute zero.",
                );
            }
            if let Some(outside) = &outside {
                accessibility::status(ui, outside);
            }
            let (apply_button, close_button) = ui
                .horizontal(|ui| {
                    let a = ui.add_enabled(valid && changed, egui::Button::new("Apply"));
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
            cycle_focus(ui, &stops, std::mem::take(&mut dialog.first), tab, reverse);
        });
        for (key, quantity, unit) in chosen_units {
            self.choose_field_unit(key, quantity, unit);
        }
        if apply {
            self.apply_environment(dialog.environment);
        }
        if close || modal.should_close() {
            if dialog.back.is_some() {
                let inside = ctx.memory(|m| m.focused());
                self.commands_return = Some((3, inside, dialog.back));
            }
            self.environment_dialog = None;
        } else {
            self.environment_dialog = Some(dialog);
        }
    }

    /// The rows under the Materials branch: each material in use with its
    /// bodies, then Unassigned with its bodies.
    pub(super) fn material_rows(&self) -> Vec<MaterialRow> {
        let in_use = self.materials_in_use();
        let pieces = self.material_pieces();
        let index = |key: &str| pieces.iter().position(|p| p.key.text() == key).unwrap_or(0) as u32;
        let mut rows = Vec::new();
        let groups = in_use
            .materials
            .iter()
            .map(|(r, name, kind, bodies)| {
                (format!("material-{r}"), name.clone(), Some(*kind), bodies)
            })
            .chain((!in_use.unassigned.is_empty()).then(|| {
                (
                    "material-unassigned".to_owned(),
                    UNASSIGNED.to_owned(),
                    None,
                    &in_use.unassigned,
                )
            }));
        for (group, (key, label, kind, bodies)) in groups.enumerate() {
            let count = match bodies.len() {
                1 => "1 body".to_owned(),
                n => format!("{n} bodies"),
            };
            let what = match kind {
                Some(kind) => format!("{}. {count}", kind.name()),
                None => format!("No material. {count}"),
            };
            rows.push(MaterialRow {
                id: group as u32,
                key,
                label,
                depth: 1,
                bodies: bodies.iter().map(|(k, _)| k.clone()).collect(),
                description: format!("{what}. Shift+F10 for {EDIT_MATERIAL_ITEM}"),
                parent: None,
            });
            for (body, body_label) in bodies {
                let material = self
                    .materials
                    .material_of(body)
                    .map_or(UNASSIGNED.to_owned(), |m| m.name.clone());
                rows.push(MaterialRow {
                    id: BODY_ROW | index(body),
                    key: format!("material-body-{body}"),
                    label: body_label.clone(),
                    depth: 2,
                    bodies: vec![body.clone()],
                    description: format!(
                        "Body. Material: {material}. Shift+F10 for {EDIT_MATERIAL_ITEM}"
                    ),
                    parent: Some(group as u32),
                });
            }
        }
        rows
    }
}

/// Body rows under the Materials branch have this bit in their id.
pub(super) const BODY_ROW: u32 = 1 << 31;

/// One row under the Materials branch.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct MaterialRow {
    /// The row's id within the branch.
    pub(super) id: u32,
    /// The row's key (its fold state is kept under it).
    pub(super) key: String,
    pub(super) label: String,
    /// 1 for a material or Unassigned, 2 for a body under it.
    pub(super) depth: usize,
    /// The bodies Edit material acts on from this row.
    pub(super) bodies: Vec<String>,
    pub(super) description: String,
    /// The material row a body row sits under.
    pub(super) parent: Option<u32>,
}

/// Tab and Shift+Tab this frame, taken from egui so the modal's own cycle
/// owns them.
pub(super) fn modal_tab(ctx: &egui::Context) -> (bool, bool) {
    let reverse = ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab));
    let tab = reverse || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab));
    if tab {
        ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
    }
    (reverse, tab)
}

/// Move focus along `stops`: the first on the dialog's first frame, the
/// next or previous on Tab or Shift+Tab, wrapping.
pub(super) fn cycle_focus(
    ui: &egui::Ui,
    stops: &[egui::Id],
    first: bool,
    tab: bool,
    reverse: bool,
) {
    if stops.is_empty() {
        return;
    }
    if first {
        ui.memory_mut(|m| m.request_focus(stops[0]));
        return;
    }
    if !tab {
        return;
    }
    let focused = ui.memory(|m| m.focused());
    let at = stops.iter().position(|s| Some(*s) == focused);
    let n = stops.len();
    let next = match (at, reverse) {
        (Some(i), false) => (i + 1) % n,
        (Some(i), true) => (i + n - 1) % n,
        (None, _) => 0,
    };
    ui.memory_mut(|m| m.request_focus(stops[next]));
}

#[cfg(test)]
mod test_support {
    use super::*;

    impl Workspace {
        /// Tests: water on every body, the fluid region and the flow box
        /// alike, set directly (not a command), as a study set up before.
        pub(in super::super) fn give_water(&mut self) {
            let mut keys = self.material_keys();
            keys.extend([Key::Body.text(), Key::FlowBox.text()]);
            let water = library::lookup("default/fluid/water").expect("water");
            self.materials.assign(&keys, &water);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temperatures_are_written_without_trailing_zeros() {
        assert_eq!(temperature_text(TemperatureUnit::Celsius, 293.15), "20 °C");
        assert_eq!(
            temperature_text(TemperatureUnit::Kelvin, 278.15),
            "278.15 K"
        );
        assert_eq!(temperature_text(TemperatureUnit::Celsius, 368.15), "95 °C");
        assert_eq!(
            temperature_text(TemperatureUnit::Fahrenheit, 293.15),
            "68 °F"
        );
        assert_eq!(
            temperature_text(TemperatureUnit::Celsius, 300.0),
            "26.85 °C"
        );
    }

    #[test]
    fn a_solid_value_keeps_its_number_words_and_source() {
        let solid = |id: &str| {
            library::lookup(&format!("default/solid/{id}"))
                .unwrap()
                .solid()
                .cloned()
                .unwrap()
        };
        let al = solid("aluminium-7075-t6");
        assert_eq!(
            solid_value(al.conductivity_w_m_k.as_ref().unwrap(), "W/(m·K)"),
            "121 W/(m·K) at 25 °C (source H694)"
        );
        let foam = solid("polyurethane-foam-rigid");
        assert_eq!(
            solid_value(foam.conductivity_w_m_k.as_ref().unwrap(), "W/(m·K)"),
            "0.039 W/(m·K) CO2-blown (source N)"
        );
        let pc = solid("polycarbonate");
        assert_eq!(
            solid_value(pc.conductivity_w_m_k.as_ref().unwrap(), "W/(m·K)"),
            "0.20 W/(m·K) (source F)"
        );
        let zinc = solid("zinc");
        assert_eq!(
            solid_value(zinc.specific_heat_j_kg_k.as_ref().unwrap(), "J/(kg·K)"),
            "388 J/(kg·K) (source D, to be cross-checked)"
        );
        let fr4 = solid("fr-4-laminate-bare-no-copper");
        assert_eq!(
            solid_value(fr4.conductivity_w_m_k.as_ref().unwrap(), "W/(m·K)"),
            "0.60 W/(m·K) through the board, 0.85 in-plane (source N, G-10 data)"
        );
    }
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "material_dialogs_tests.rs"]
pub(super) mod gui_tests;
