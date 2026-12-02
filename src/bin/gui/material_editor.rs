//! The Material Editor (#114, CONTEXT.md **Material library**): a new
//! material is made by copying one and editing it, and is kept in **My
//! Materials** (`fluidcraft::my_materials`), the user's library beside the
//! preferences. Edit material's **Copy to Material Editor…** opens it with
//! a copy of the chosen material; **Edit in Material Editor…** edits a My
//! Materials material in place. Save writes My Materials and chooses the
//! material in Edit material; assigning it stays Edit material's Apply.
//!
//! My Materials belongs to the user, not the study, so saving it is not an
//! undoable setup command, and units chosen in the editor stay in the
//! editor. Saving reads the file again under a lock and changes only the
//! saved material ([`MyMaterials::update`]), so two windows never lose each
//! other's. A study keeps its Local copy of each material it uses, so
//! editing a My Materials material later does not change it; Edit material
//! says when the library's version differs, and its Apply takes it.
use super::*;
use fluidcraft::material_library::{self as library, Library, Material, MaterialType};
use fluidcraft::materials::Sample;
use fluidcraft::my_materials::{Draft, FluidProperties, MyMaterials, Properties, MAX_ROWS};
use fluidcraft::units::Quantity;
use unit_fields::Spec;

/// Edit material's button that opens the editor with a copy.
pub(super) const COPY_ITEM: &str = "Copy to Material Editor…";
/// Edit material's button that edits a My Materials material.
pub(super) const EDIT_ITEM: &str = "Edit in Material Editor…";
const CONSTANT: &str = "Constant";
const PIECEWISE: &str = "Piecewise linear in temperature";

/// Where My Materials is written.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) enum MyStore {
    /// Kept in memory without a notice (tests).
    #[default]
    Memory,
    /// Written to this file.
    File(std::path::PathBuf),
    /// Not written this session, for this reason.
    SessionOnly(String),
}

/// The Material Editor's state.
#[derive(Clone, Debug)]
pub(super) struct MaterialEditor {
    /// The My Materials material edited in place; `None` for a new one.
    pub(super) editing: Option<String>,
    pub(super) draft: Draft,
    /// Units chosen in the editor, by field key.
    pub(super) units: std::collections::BTreeMap<&'static str, fluidcraft::units::Unit>,
    first: bool,
    back: Option<egui::Id>,
}

impl MaterialEditor {
    /// An editor on `draft`, editing the My Materials material `editing`
    /// in place, or a new one (tests and screenshot scenes).
    #[cfg(test)]
    pub(super) fn new(draft: Draft, editing: Option<String>) -> Self {
        Self {
            editing,
            draft,
            units: Default::default(),
            first: true,
            back: None,
        }
    }
}

fn spec(name: &'static str, key: &'static str, quantity: Quantity) -> Spec<'static> {
    Spec {
        name,
        key,
        quantity,
        range: match quantity {
            Quantity::Temperature => Some(0.0..=library::MAX_TEMPERATURE_K),
            _ => Some(0.0..=f64::MAX),
        },
        speed: match quantity {
            Quantity::Temperature => 1.0,
            Quantity::Density => 1.0,
            _ => 1e-5,
        },
        precision: match quantity {
            Quantity::Temperature => 0.01,
            Quantity::Density => 0.001,
            _ => 1e-9,
        },
    }
}

const DENSITY: (&str, &str) = ("Density", "editor_density");
const VISCOSITY: (&str, &str) = ("Dynamic viscosity", "editor_viscosity");
const TEMPERATURE: (&str, &str) = ("Temperature", "editor_temperature");

impl Workspace {
    /// Read My Materials from beside the preferences; returns a notice for
    /// the status area when something could not be read.
    pub(super) fn load_my_materials(&mut self) -> Option<String> {
        let path = match &self.prefs_store {
            preferences::Store::File(p) => p.with_file_name(fluidcraft::my_materials::FILE_NAME),
            preferences::Store::Memory => {
                self.my_store = MyStore::Memory;
                return None;
            }
            preferences::Store::SessionOnly(why) => {
                self.my_store = MyStore::SessionOnly(why.clone());
                return None;
            }
        };
        match MyMaterials::load(&path) {
            Ok(loaded) => {
                self.set_my_materials(loaded.library);
                self.my_store = MyStore::File(path);
                (loaded.skipped > 0).then(|| {
                    format!(
                        "My Materials: {} entries could not be read; they are kept in the file.",
                        loaded.skipped
                    )
                })
            }
            Err(e) => {
                let why = format!("My Materials could not be read ({e:#}); new materials are kept for this session only and the file is left as it is.");
                self.my_store = MyStore::SessionOnly(why.clone());
                Some(why)
            }
        }
    }

    fn set_my_materials(&mut self, my: MyMaterials) {
        library::set_my_materials(my.materials.clone());
        self.my_materials = my;
    }

    /// Open the editor: a copy of `material`, or (`edit`) a My Materials
    /// material itself.
    pub(super) fn open_material_editor(
        &mut self,
        material: &Material,
        edit: bool,
        back: Option<egui::Id>,
    ) {
        let editing =
            (edit && material.library == Library::MyMaterials).then(|| material.reference.clone());
        let draft = match editing {
            Some(_) => Draft::of(material),
            None => Draft::copy_of(material),
        };
        self.material_editor = Some(MaterialEditor {
            editing,
            draft,
            units: Default::default(),
            first: true,
            back,
        });
    }

    /// The library's version of `reference` when it differs from the
    /// study's Local copy (edited in the Material Editor since the study
    /// took it); `None` when the study has no copy or the same one.
    pub(super) fn library_version(&self, reference: &str) -> Option<Material> {
        let local = self.materials.local(reference)?;
        library::lookup(reference).filter(|m| !m.same_record(local))
    }

    /// Save the editor's material to My Materials and choose it in Edit
    /// material. Returns it, or `None` (and says why) when it could not be
    /// saved.
    pub(super) fn save_material_editor(&mut self, editor: &MaterialEditor) -> Option<Material> {
        let change = |my: &mut MyMaterials| match &editor.editing {
            Some(reference) => my.replace(reference, &editor.draft),
            None => my.add(&editor.draft),
        };
        // Checked against what this window holds first, so a problem with
        // the form is said as itself.
        let mut next = self.my_materials.clone();
        let made = match change(&mut next) {
            Ok(m) => m,
            Err(e) => {
                self.status = format!("{e:#}.");
                return None;
            }
        };
        let (next, material, kept) = match &self.my_store {
            // The file as it is now, under its lock: another window's (or
            // an outside) change is kept.
            MyStore::File(path) => match MyMaterials::update(path, change) {
                Ok((saved, material)) => (saved, material, String::new()),
                Err(e) => {
                    self.status = format!("My Materials could not be saved: {e:#}.");
                    return None;
                }
            },
            MyStore::SessionOnly(why) => {
                (next, made, format!(" Kept for this session only: {why}"))
            }
            MyStore::Memory => (next, made, String::new()),
        };
        self.set_my_materials(next);
        self.status = format!("{} saved in My Materials.{kept}", material.name);
        if let Some(dialog) = &mut self.material_dialog {
            dialog.library = Library::MyMaterials;
            dialog.kind = material.kind();
            dialog.chosen = Some(material.reference.clone());
        }
        Some(material)
    }

    /// The Material Editor, while it is open (drawn over Edit material).
    pub(super) fn material_editor(&mut self, ctx: &egui::Context) {
        let Some(mut editor) = self.material_editor.clone() else {
            return;
        };
        let (reverse, tab) = material_dialogs::modal_tab(ctx);
        let units = [DENSITY, VISCOSITY, TEMPERATURE].map(|(_, key)| key);
        let [density_unit, viscosity_unit, temperature_unit] = [
            Quantity::Density,
            Quantity::DynamicViscosity,
            Quantity::Temperature,
        ]
        .into_iter()
        .zip(units)
        .map(|(q, key)| (editor.units.get(key).copied()).unwrap_or_else(|| self.field_unit(key, q)))
        .collect::<Vec<_>>()
        .try_into()
        .expect("three units");
        let problem = editor.draft.problem();
        let title = match &editor.editing {
            Some(_) => "Material Editor: edit",
            None => "Material Editor: new material",
        };
        let mut chosen_units = Vec::new();
        let (mut save, mut close) = (false, false);
        let modal = egui::Modal::new(egui::Id::unique("material-editor")).show(ctx, |ui| {
            ui.set_max_width(560.0);
            ui.heading("Material Editor");
            ui.ctx().accesskit_node_builder(ui.scope_id(), |node| {
                node.set_role(egui::accesskit::Role::Dialog);
                node.set_label(title);
            });
            ui.label("Saved in My Materials. Values entered here are your own data.");
            let mut stops = Vec::new();
            ui.horizontal(|ui| {
                let label = ui.label("Name");
                let response = ui
                    .add(egui::TextEdit::singleline(&mut editor.draft.name).desired_width(280.0))
                    .labelled_by(label.id);
                ui.ctx()
                    .accesskit_node_builder(response.id, |node| node.set_label("Name"));
                stops.push(response.id);
            });
            // Type: a new material may change it (the values start again);
            // an edited one keeps it.
            let kinds: Vec<String> = MaterialType::ALL.iter().map(|k| k.name().into()).collect();
            if editor.editing.is_none() {
                let mut kind = editor.draft.kind().name().to_owned();
                let (changed, id) = accessibility::combo_with_id(ui, "Type", &mut kind, &kinds);
                stops.push(id);
                if changed {
                    if let Some(kind) = MaterialType::ALL.into_iter().find(|k| k.name() == kind) {
                        editor.draft = Draft::template(&editor.draft.name, kind);
                    }
                }
            } else {
                ui.label(format!("Type: {}", editor.draft.kind().name()));
            }
            ui.separator();
            match &mut editor.draft.properties {
                Properties::Fluid { phase, properties } => {
                    let phases = ["Liquid", "Gas"].map(String::from);
                    let mut shown = if phase == "gas" { "Gas" } else { "Liquid" }.to_owned();
                    let (changed, id) = accessibility::combo_with_id(ui, "Phase", &mut shown, &phases);
                    stops.push(id);
                    if changed {
                        *phase = shown.to_lowercase();
                    }
                    let modes = [CONSTANT, PIECEWISE].map(String::from);
                    let mut mode = match properties {
                        FluidProperties::Constant { .. } => CONSTANT,
                        FluidProperties::PiecewiseLinear(_) => PIECEWISE,
                    }
                    .to_owned();
                    let (changed, id) =
                        accessibility::combo_with_id(ui, "Properties", &mut mode, &modes);
                    stops.push(id);
                    if changed {
                        *properties = switch_mode(properties, &mode);
                    }
                    let density = spec(DENSITY.0, DENSITY.1, Quantity::Density);
                    let viscosity = spec(VISCOSITY.0, VISCOSITY.1, Quantity::DynamicViscosity);
                    let temperature = spec(TEMPERATURE.0, TEMPERATURE.1, Quantity::Temperature);
                    match properties {
                        FluidProperties::Constant {
                            density_kg_m3,
                            dynamic_viscosity_pa_s,
                            from_k,
                            to_k,
                        } => {
                            for (spec, unit, value, quantity) in [
                                (&density, density_unit, density_kg_m3, Quantity::Density),
                                (&viscosity, viscosity_unit, dynamic_viscosity_pa_s, Quantity::DynamicViscosity),
                            ] {
                                let (chosen, ids) = unit_fields::value_with_ids(ui, spec, unit, value);
                                stops.extend(ids);
                                if let Some(chosen) = chosen {
                                    chosen_units.push((spec.key, quantity, chosen));
                                }
                            }
                            ui.label("Held over this temperature range; outside it the same values are used and Solve warns.");
                            for (name, value) in [("Valid from", from_k), ("Valid to", to_k)] {
                                let spec = Spec { name, ..temperature.clone() };
                                let (chosen, ids) =
                                    unit_fields::value_with_ids(ui, &spec, temperature_unit, value);
                                stops.extend(ids);
                                if let Some(chosen) = chosen {
                                    chosen_units.push((TEMPERATURE.1, Quantity::Temperature, chosen));
                                }
                            }
                        }
                        FluidProperties::PiecewiseLinear(rows) => {
                            ui.label("Each row is a temperature and the values there; between rows they are interpolated linearly, outside the table the nearest row is used and Solve warns.");
                            ui.horizontal_wrapped(|ui| {
                                for (spec, unit) in [
                                    (&temperature, temperature_unit),
                                    (&density, density_unit),
                                    (&viscosity, viscosity_unit),
                                ] {
                                    ui.label(spec.name);
                                    let (chosen, id) = unit_fields::selector_with_id(
                                        ui, spec.name, spec.quantity, unit,
                                    );
                                    stops.extend(id);
                                    if let Some(chosen) = chosen {
                                        chosen_units.push((spec.key, spec.quantity, chosen));
                                    }
                                }
                            });
                            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                                for (i, row) in rows.iter_mut().enumerate() {
                                    let n = i + 1;
                                    ui.horizontal(|ui| {
                                        ui.label(format!("{n}."));
                                        for (spec, unit, value) in [
                                            (&temperature, temperature_unit, &mut row.temperature_k),
                                            (&density, density_unit, &mut row.density_kg_m3),
                                            (&viscosity, viscosity_unit, &mut row.dynamic_viscosity_pa_s),
                                        ] {
                                            let name = format!("Row {n} {} [{}]", spec.name, unit.symbol());
                                            stops.push(unit_fields::number_with_id(ui, spec, unit, value, &name));
                                        }
                                    });
                                }
                            });
                            let (add, remove) = ui
                                .horizontal(|ui| {
                                    let add = ui.add_enabled(rows.len() < MAX_ROWS, egui::Button::new("Add row"));
                                    let remove = ui.add_enabled(rows.len() > 2, egui::Button::new("Remove last row"));
                                    (add, remove)
                                })
                                .inner;
                            for b in [&add, &remove] {
                                if b.enabled() {
                                    stops.push(b.id);
                                }
                            }
                            if add.clicked() {
                                let last = rows.last().cloned().unwrap_or(Sample {
                                    temperature_k: 293.15,
                                    density_kg_m3: 1000.0,
                                    dynamic_viscosity_pa_s: 1e-3,
                                });
                                rows.push(Sample {
                                    temperature_k: last.temperature_k + 10.0,
                                    ..last
                                });
                            }
                            if remove.clicked() {
                                rows.pop();
                            }
                        }
                    }
                }
                Properties::Solid {
                    density_kg_m3,
                    conductivity_w_m_k,
                    specific_heat_j_kg_k,
                } => {
                    let density = spec(DENSITY.0, DENSITY.1, Quantity::Density);
                    let (chosen, ids) = unit_fields::value_with_ids(ui, &density, density_unit, density_kg_m3);
                    stops.extend(ids);
                    if let Some(chosen) = chosen {
                        chosen_units.push((DENSITY.1, Quantity::Density, chosen));
                    }
                    ui.label("Solids are drawn and listed but not yet part of the calculation; these values are kept for later.");
                    for (name, unit, value, start) in [
                        ("Thermal conductivity", "W/(m·K)", conductivity_w_m_k, 1.0),
                        ("Specific heat", "J/(kg·K)", specific_heat_j_kg_k, 1000.0),
                    ] {
                        ui.horizontal(|ui| {
                            let mut known = value.is_some();
                            let check = ui.checkbox(&mut known, format!("{name} known"));
                            stops.push(check.id);
                            if check.changed() {
                                *value = known.then_some(start);
                            }
                            if let Some(v) = value {
                                // Up, Down and the Page keys step it (#77).
                                let response = super::spin::number_with_suffix(
                                    ui,
                                    v,
                                    Some(0.0..=f64::MAX),
                                    0.1,
                                    &format!(" {unit}"),
                                );
                                let label = format!("{name} [{unit}]");
                                ui.ctx().accesskit_node_builder(response.id, |n| n.set_label(label));
                                stops.push(response.id);
                            }
                        });
                    }
                }
            }
            if let Some(problem) = &problem {
                accessibility::status(ui, problem);
            }
            let (save_button, close_button) = ui
                .horizontal(|ui| {
                    let s = ui.add_enabled(problem.is_none(), egui::Button::new("Save"));
                    let c = ui.button("Cancel");
                    (s, c)
                })
                .inner;
            save = save_button.clicked();
            close = close_button.clicked();
            if save_button.enabled() {
                stops.push(save_button.id);
            }
            stops.push(close_button.id);
            material_dialogs::cycle_focus(ui, &stops, std::mem::take(&mut editor.first), tab, reverse);
        });
        // A unit chosen here is the editor's, not the study's.
        for (key, _quantity, unit) in chosen_units {
            editor.units.insert(key, unit);
        }
        if save && self.save_material_editor(&editor).is_some() {
            close = true;
        }
        if close || modal.should_close() {
            if editor.back.is_some() {
                let inside = ctx.memory(|m| m.focused());
                self.commands_return = Some((3, inside, editor.back));
            }
            self.material_editor = None;
        } else {
            self.material_editor = Some(editor);
        }
    }
}

/// The fluid's properties in the other mode: a table from a constant (two
/// rows at its range's ends), or a constant from a table (its first row,
/// held over the table's range).
fn switch_mode(properties: &FluidProperties, mode: &str) -> FluidProperties {
    match (properties, mode) {
        (
            FluidProperties::Constant {
                density_kg_m3,
                dynamic_viscosity_pa_s,
                from_k,
                to_k,
            },
            PIECEWISE,
        ) => FluidProperties::PiecewiseLinear(
            [*from_k, *to_k]
                .map(|temperature_k| Sample {
                    temperature_k,
                    density_kg_m3: *density_kg_m3,
                    dynamic_viscosity_pa_s: *dynamic_viscosity_pa_s,
                })
                .to_vec(),
        ),
        (FluidProperties::PiecewiseLinear(rows), CONSTANT) if !rows.is_empty() => {
            FluidProperties::Constant {
                density_kg_m3: rows[0].density_kg_m3,
                dynamic_viscosity_pa_s: rows[0].dynamic_viscosity_pa_s,
                from_k: rows[0].temperature_k,
                to_k: rows[rows.len() - 1]
                    .temperature_k
                    .max(rows[0].temperature_k + 1.0),
            }
        }
        _ => properties.clone(),
    }
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "material_editor_tests.rs"]
mod tests;
