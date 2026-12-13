//! Value fields with their own unit selector (#148, ADR 0007 and 0016).
//!
//! Every value is stored in SI. A field shows and takes it in its unit: the
//! one chosen in its selector, else the study's default for its quantity
//! (the **Unit system**, the fluid's phase and Preferences → Units). A
//! choice in the selector is the named command Change unit; the value
//! itself is unchanged. Conversion and formatting go through
//! `fluidcraft::units`.
//!
//! Keyboard and screen reader: the number is a Tab stop named
//! "Name [unit]" with its value, and the selector the next Tab stop, named
//! "Name unit: symbol"; Enter or Space opens it, the arrow keys walk the
//! units and Enter chooses one (#65). Up and Down step the number by the
//! field's step in its unit, Page Up and Page Down by ten steps, within its
//! range (#77, `spin`).
use super::{accessibility, egui, spin, Workspace};
use fluidcraft::units::{Quantity, Unit, Units};
use std::collections::BTreeMap;
use std::ops::RangeInclusive;

/// The units a part of the window without the Workspace (the domain
/// editor) shows its fields in, and the units chosen there this frame.
#[derive(Clone, Debug, Default)]
pub(super) struct FieldUnits {
    pub(super) units: Units,
    /// Each field's own unit, by key, as the Workspace holds them.
    pub(super) own: BTreeMap<String, Unit>,
    /// Units chosen this frame: run as Change unit after drawing.
    pub(super) chosen: Vec<(String, Quantity, Unit)>,
}

impl FieldUnits {
    /// The unit field `key` of `quantity` shows.
    pub(super) fn unit(&self, key: &str, quantity: Quantity) -> Unit {
        self.units.field(quantity, self.own.get(key).copied())
    }
}

/// One value field: its name (without a unit), key, quantity and limits.
/// Range, step and precision are in SI.
#[derive(Clone)]
pub(super) struct Spec<'a> {
    pub(super) name: &'a str,
    pub(super) key: &'a str,
    pub(super) quantity: Quantity,
    pub(super) range: Option<RangeInclusive<f64>>,
    /// How far an arrow key or a drag moves it, before rounding to a power
    /// of ten in the unit.
    pub(super) speed: f64,
    /// The smallest difference that matters: the digits shown.
    pub(super) precision: f64,
}

impl Spec<'_> {
    /// The field's accessible name: "Name [unit]", or the name alone for a
    /// value without a unit.
    pub(super) fn label(&self, unit: Unit) -> String {
        match unit.symbol() {
            "" => self.name.to_owned(),
            symbol => format!("{} [{symbol}]", self.name),
        }
    }
}

/// The keys of the number `id` of `spec` in `unit` ([`spin`]): `si` moved
/// by the field's step in `unit`, rounded to the digits it shows, within
/// the range.
fn step_keys(ui: &egui::Ui, id: egui::Id, spec: &Spec<'_>, unit: Unit, si: &mut f64) {
    let steps = spin::take_steps(ui, id);
    if steps == 0 {
        return;
    }
    let step = unit.step(spec.speed);
    let decimals = unit
        .decimals_for_step(spec.precision)
        .max(spin::decimals(step));
    let range = spec.range.as_ref().map(|range| {
        let (a, b) = (unit.from_si(*range.start()), unit.from_si(*range.end()));
        a.min(b)..=a.max(b)
    });
    let now = unit.from_si(*si);
    let next = spin::stepped(now, steps, step, decimals, range.as_ref());
    if next == now {
        return;
    }
    let mut value = unit.to_si(next);
    if let Some(range) = &spec.range {
        value = value.clamp(*range.start(), *range.end());
    }
    if value.is_finite() {
        *si = value;
    }
}

/// The number of `spec` in `unit`: typing and dragging set `si`, clamped
/// to the range.
fn drag<'a>(spec: &Spec<'_>, unit: Unit, si: &'a mut f64) -> egui::DragValue<'a> {
    let range = spec.range.clone();
    let clamp = range.clone();
    let value = egui::DragValue::from_get_set(move |typed| {
        if let Some(typed) = typed {
            let mut value = unit.to_si(typed);
            if let Some(range) = &clamp {
                value = value.clamp(*range.start(), *range.end());
            }
            if value.is_finite() {
                *si = value;
            }
        }
        unit.from_si(*si)
    })
    .speed(unit.step(spec.speed))
    .max_decimals(unit.decimals_for_step(spec.precision));
    match range {
        Some(range) => {
            let (a, b) = (unit.from_si(*range.start()), unit.from_si(*range.end()));
            value
                .range(a.min(b)..=a.max(b))
                .clamp_existing_to_range(false)
        }
        None => value,
    }
}

/// The number of `spec` alone (a table cell), named `name` for the screen
/// reader; its unit is chosen elsewhere. Returns its id.
pub(super) fn number_with_id(
    ui: &mut egui::Ui,
    spec: &Spec<'_>,
    unit: Unit,
    si: &mut f64,
    name: &str,
) -> egui::Id {
    let response = ui.add(drag(spec, unit, si));
    let name = name.to_owned();
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_label(name));
    response.id
}

/// The unit selector of a field named `name`: the units its quantity
/// offers. Returns a different unit chosen this frame, and the selector's id when
/// it is a control (for a dialog's contained Tab order). A quantity with one
/// unit shows its symbol instead.
pub(super) fn selector_with_id(
    ui: &mut egui::Ui,
    name: &str,
    quantity: Quantity,
    unit: Unit,
) -> (Option<Unit>, Option<egui::Id>) {
    let units = quantity.units();
    if units.len() < 2 {
        if !unit.symbol().is_empty() {
            ui.label(unit.symbol());
        }
        return (None, None);
    }
    let mut current = unit.symbol().to_owned();
    let items: Vec<String> = units.iter().map(|u| u.symbol().to_owned()).collect();
    let (changed, id) =
        accessibility::unit_combo(ui, &format!("{name} unit"), &mut current, &items);
    if !changed {
        return (None, Some(id));
    }
    let chosen = units
        .into_iter()
        .find(|u| u.symbol() == current)
        .filter(|chosen| *chosen != unit);
    (chosen, Some(id))
}

/// A labelled value field with its unit selector, on one wrapping row.
/// Returns a unit chosen this frame.
pub(super) fn value(ui: &mut egui::Ui, spec: &Spec<'_>, unit: Unit, si: &mut f64) -> Option<Unit> {
    value_with_ids(ui, spec, unit, si).0
}

/// [`value`], also returning the ids of its controls in Tab order: the
/// number, then the unit selector.
pub(super) fn value_with_ids(
    ui: &mut egui::Ui,
    spec: &Spec<'_>,
    unit: Unit,
    si: &mut f64,
) -> (Option<Unit>, Vec<egui::Id>) {
    ui.horizontal_wrapped(|ui| {
        let label = ui.label(spec.name);
        step_keys(ui, ui.next_auto_id(), spec, unit, si);
        let response = ui.add(drag(spec, unit, si)).labelled_by(label.id);
        let name = spec.label(unit);
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_label(name));
        let (chosen, selector) = selector_with_id(ui, spec.name, spec.quantity, unit);
        (
            chosen,
            std::iter::once(response.id).chain(selector).collect(),
        )
    })
    .inner
}

/// Three values (x, y, z) in one unit, under the name, with one selector.
pub(super) fn vector(
    ui: &mut egui::Ui,
    spec: &Spec<'_>,
    unit: Unit,
    values: &mut [f64; 3],
) -> Option<Unit> {
    vector_with_ids(ui, spec, unit, values).0
}

/// [`vector`], also returning the ids of its controls in Tab order: x, y,
/// z, then the unit selector.
pub(super) fn vector_with_ids(
    ui: &mut egui::Ui,
    spec: &Spec<'_>,
    unit: Unit,
    values: &mut [f64; 3],
) -> (Option<Unit>, Vec<egui::Id>) {
    ui.label(spec.name);
    let label = spec.label(unit);
    ui.horizontal_wrapped(|ui| {
        let mut ids = Vec::new();
        for (axis, value) in ["x: ", "y: ", "z: "].into_iter().zip(values) {
            step_keys(ui, ui.next_auto_id(), spec, unit, value);
            let response = ui.add(drag(spec, unit, value).prefix(axis));
            let name = format!("{label} {axis}");
            ui.ctx()
                .accesskit_node_builder(response.id, |node| node.set_label(name));
            ids.push(response.id);
        }
        let (chosen, selector) = selector_with_id(ui, spec.name, spec.quantity, unit);
        ids.extend(selector);
        (chosen, ids)
    })
    .inner
}

/// A value field whose default unit follows the Scenario fluid's phase:
/// pressure and volume flow in the foot and inch systems (docs/units.md,
/// ADR 0016).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct PhaseField {
    pub(super) key: String,
    pub(super) quantity: Quantity,
    /// Its value now, in SI.
    pub(super) value: f64,
    /// The value it starts with, in SI: a field still holding it has no
    /// value entered.
    pub(super) start: f64,
}

impl Workspace {
    /// Every field of the study whose default unit follows the fluid's
    /// phase (#174). A new pressure or volume-flow field (the inlet flow
    /// rates of #150) registers here with its unit key, its value and the
    /// value it starts with; Edit material then keeps its unit like the
    /// others'.
    pub(super) fn phase_fields(&self) -> Vec<PhaseField> {
        let mut fields: Vec<PhaseField> = (self.domain.outlet_pressures().into_iter())
            .map(|(key, value)| PhaseField {
                key,
                quantity: Quantity::Pressure,
                value,
                start: 0.0,
            })
            .collect();
        // Each volume flow rate (#150).
        fields.extend(
            (self.domain.volume_flows().into_iter()).map(|(key, value)| PhaseField {
                key,
                quantity: Quantity::VolumeFlow,
                value,
                start: super::domain_editor::VOLUME_FLOW_START,
            }),
        );
        // Each fluid body's initial pressure (#151).
        fields.extend(self.fluid_body_keys().into_iter().map(|body| PhaseField {
            value: self.initial_of(&body).pressure_pa,
            key: super::initial_conditions::pressure_key(&body),
            quantity: Quantity::Pressure,
            start: 0.0,
        }));
        fields.push(PhaseField {
            key: super::material_dialogs::PRESSURE.key.to_owned(),
            quantity: Quantity::Pressure,
            value: self.materials.environment.pressure_pa,
            start: fluidcraft::material_library::DEFAULT_PRESSURE_PA,
        });
        fields
    }

    /// ADR 0016: when Edit material changes the fluid to `next`, values
    /// already entered keep their unit. Each registered field that holds
    /// a value other than its start, has no unit of its own and would be
    /// shown in another default unit gets the unit it is shown in now, as
    /// Change unit steps of the same command (Undo puts both back). A field
    /// with no value entered follows the new default.
    pub(super) fn units_kept(
        &self,
        next: &fluidcraft::material_library::StudyMaterials,
    ) -> Vec<super::commands::Change> {
        let now = self.units();
        // The temperature is unchanged by the fluid (#315); only the phase.
        let then = self.prefs.units(
            self.unit_system,
            super::material_dialogs::phase_of(next),
            self.temperature,
        );
        self.phase_fields()
            .into_iter()
            .filter(|f| f.value != f.start && !self.field_units.contains_key(&f.key))
            .filter(|f| now.setup(f.quantity) != then.setup(f.quantity))
            .map(|f| super::commands::Change::FieldUnit {
                unit: Some(now.setup(f.quantity)),
                key: f.key,
            })
            .collect()
    }

    /// The study's units: its Unit system, its temperature (#315), its
    /// fluid's phase and the Default units of Preferences → Units.
    pub(super) fn units(&self) -> Units {
        self.prefs
            .units(self.unit_system, self.fluid_phase(), self.temperature)
    }

    /// Hand the study's units to the parts of the window that draw values
    /// without the Workspace, and run the units chosen there last frame as
    /// Change unit commands.
    pub(super) fn sync_field_units(&mut self) {
        for (key, quantity, unit) in std::mem::take(&mut self.domain.units.chosen) {
            self.choose_field_unit(&key, quantity, unit);
        }
        let units = self.units();
        self.fields.set_length(self.length_unit());
        self.fields.set_units(&units);
        self.domain.units.units = units;
        if self.domain.units.own != self.field_units {
            self.domain.units.own = self.field_units.clone();
        }
    }
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "unit_fields_tests.rs"]
mod gui_tests;
