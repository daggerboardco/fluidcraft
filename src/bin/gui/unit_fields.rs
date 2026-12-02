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
use super::{accessibility, egui, kit, spin, Workspace};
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
    value_with_info(ui, spec, unit, si, None)
}

/// [`value_with_ids`] with an Info button for the glossary entry `info`
/// after the unit selector; the entry's sentence describes the value field.
pub(super) fn value_with_info(
    ui: &mut egui::Ui,
    spec: &Spec<'_>,
    unit: Unit,
    si: &mut f64,
    info: Option<crate::glossary::Term>,
) -> (Option<Unit>, Vec<egui::Id>) {
    ui.horizontal_wrapped(|ui| {
        let label = ui.label(spec.name);
        step_keys(ui, ui.next_auto_id(), spec, unit, si);
        let response = ui.add(drag(spec, unit, si)).labelled_by(label.id);
        let name = spec.label(unit);
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_label(name));
        let (chosen, selector) = selector_with_id(ui, spec.name, spec.quantity, unit);
        if let Some(term) = info {
            crate::glossary::info(ui, response.id, term);
        }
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
    vector_with_info(ui, spec, unit, values, None)
}

/// [`vector_with_ids`] with an Info button for the glossary entry `info`;
/// its sentence describes each of x, y and z.
pub(super) fn vector_with_info(
    ui: &mut egui::Ui,
    spec: &Spec<'_>,
    unit: Unit,
    values: &mut [f64; 3],
    info: Option<crate::glossary::Term>,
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
        if let Some(term) = info {
            for id in &ids {
                crate::glossary::describe(ui, *id, term);
            }
            crate::glossary::info(ui, ids[0], term);
        }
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
        let then = self
            .prefs
            .units(self.unit_system, super::material_dialogs::phase_of(next));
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

    /// The study's units: its Unit system, its fluid's phase and the
    /// Default units of Preferences → Units.
    pub(super) fn units(&self) -> Units {
        self.prefs.units(self.unit_system, self.fluid_phase())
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

/// The Change length units dialog, opened from the Geometry branch's menu
/// (right-click → Change length units to, or Shift+F10 on its row).
#[derive(Clone, Debug)]
pub(super) struct LengthUnitsDialog {
    /// The system to change to.
    pub(super) to: fluidcraft::units::UnitSystem,
    pub(super) resize: fluidcraft::units::Resize,
    /// Focus goes into the dialog on its first frame.
    first: bool,
    /// Where focus returns when the dialog closes.
    back: Option<egui::Id>,
}

/// The dialog's title and the menu's heading.
pub(super) const CHANGE_LENGTH_UNITS_TO: &str = "Change length units to";

/// What a length of one metre becomes in `to` when the study changes from
/// `from`, for each choice: kept in size ("1 m becomes 1000 mm") or kept
/// in number ("1 m becomes 1 mm").
pub(super) fn resize_examples(
    from: fluidcraft::units::UnitSystem,
    to: fluidcraft::units::UnitSystem,
) -> [String; 2] {
    let (old, new) = (from.length(), to.length());
    let kept = fluidcraft::units::significant(new.from_metres(old.metres()), 4);
    let kept = if kept.contains('.') {
        kept.trim_end_matches('0').trim_end_matches('.')
    } else {
        &kept
    };
    [
        format!(
            "Keep the size: the numbers are converted (1 {} becomes {kept} {})",
            old.symbol(),
            new.symbol()
        ),
        format!(
            "Resize the model: the numbers stay (1 {} becomes 1 {})",
            old.symbol(),
            new.symbol()
        ),
    ]
}

impl Workspace {
    /// Open Change length units, choosing `to` first, with focus returning
    /// to `back` when it closes.
    pub(super) fn open_length_units(
        &mut self,
        to: fluidcraft::units::UnitSystem,
        back: Option<egui::Id>,
    ) {
        if !self.case_editable() {
            return self.announce_unavailable("Change length units");
        }
        self.commit_drafts();
        self.length_units = Some(LengthUnitsDialog {
            to,
            resize: Default::default(),
            first: true,
            back,
        });
    }

    /// The Geometry branch's menu entries Change length units to: each
    /// system; the current one, or all of them once a Scenario has results,
    /// offered but not available, saying why.
    pub(super) fn length_units_items(&self) -> Vec<kit::menu::Item> {
        use kit::menu::Item;
        let locked = self.length_units_locked();
        // Each row names the action: a screen reader reads a menu item on
        // its own, and the kit's rows take their accessible name from the
        // label, so a heading over bare unit names would be read as "cm".
        let mut items = Vec::new();
        for system in fluidcraft::units::UnitSystem::ALL {
            let current = system == self.unit_system;
            let label = if current {
                format!("{CHANGE_LENGTH_UNITS_TO} {} (current)", system.label())
            } else {
                format!("{CHANGE_LENGTH_UNITS_TO} {}", system.label())
            };
            let why = if locked {
                Some(super::commands::LENGTH_UNITS_LOCKED.to_owned())
            } else if current {
                Some("The study is in these units.".to_owned())
            } else {
                None
            };
            items.push(
                Item::action("length_units", &label, "")
                    .with(serde_json::json!({ "system": system }))
                    .on(why.is_none())
                    .off_because(why),
            );
        }
        items
    }

    /// The Change length units dialog, while it is open. Tab and Shift+Tab
    /// stay inside it; Escape or Cancel closes it; focus returns to where
    /// it was opened from.
    pub(super) fn length_units_dialog(&mut self, ctx: &egui::Context) {
        use fluidcraft::units::{Resize, UnitSystem};
        let Some(mut dialog) = self.length_units.clone() else {
            return;
        };
        let reverse = ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab));
        let tab =
            reverse || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab));
        if tab {
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        }
        let locked = self.length_units_locked();
        let from = self.unit_system;
        let (mut apply, mut cancel) = (false, false);
        let modal = egui::Modal::new(egui::Id::unique("change-length-units")).show(ctx, |ui| {
            ui.set_max_width(480.0);
            ui.heading("Change length units");
            ui.ctx().accesskit_node_builder(ui.scope_id(), |node| {
                node.set_role(egui::accesskit::Role::Dialog);
                node.set_label("Change length units");
            });
            ui.label(format!("The study is in {}.", from.label()));
            let labels: Vec<String> = UnitSystem::ALL
                .iter()
                .map(|s| s.label().to_owned())
                .collect();
            let mut chosen = dialog.to.label().to_owned();
            let (changed, combo) =
                accessibility::combo_with_id(ui, CHANGE_LENGTH_UNITS_TO, &mut chosen, &labels);
            if changed {
                if let Some(system) = UnitSystem::ALL.into_iter().find(|s| s.label() == chosen) {
                    dialog.to = system;
                }
            }
            let [keep, resize] = resize_examples(from, dialog.to);
            let keep = ui.radio_value(&mut dialog.resize, Resize::KeepSize, keep);
            let resize = ui.radio_value(&mut dialog.resize, Resize::KeepNumbers, resize);
            if locked {
                accessibility::status(ui, super::commands::LENGTH_UNITS_LOCKED);
            }
            let (cancel_button, apply_button) = ui
                .horizontal(|ui| {
                    let c = ui.button("Cancel");
                    let a =
                        ui.add_enabled(!locked && dialog.to != from, egui::Button::new("Apply"));
                    (c, a)
                })
                .inner;
            cancel = cancel_button.clicked();
            apply = apply_button.clicked();
            let combo_focused = ui.memory(|m| m.has_focus(combo));
            let order: Vec<(egui::Id, bool)> = vec![
                (combo, combo_focused),
                (keep.id, keep.has_focus()),
                (resize.id, resize.has_focus()),
                (cancel_button.id, cancel_button.has_focus()),
                (apply_button.id, apply_button.has_focus()),
            ]
            .into_iter()
            .zip([true, true, true, true, apply_button.enabled()])
            .filter(|(_, enabled)| *enabled)
            .map(|(stop, _)| stop)
            .collect();
            let at = order.iter().position(|(_, focused)| *focused);
            if std::mem::take(&mut dialog.first) {
                ui.memory_mut(|m| m.request_focus(combo));
            } else if tab {
                let n = order.len();
                let next = match (at, reverse) {
                    (Some(i), false) => (i + 1) % n,
                    (Some(i), true) => (i + n - 1) % n,
                    (None, _) => 0,
                };
                ui.memory_mut(|m| m.request_focus(order[next].0));
            }
        });
        if apply {
            self.change_length_units(dialog.to, dialog.resize);
        }
        if apply || cancel || modal.should_close() {
            // Focus goes back once the modal has gone: a control under it
            // cannot take focus while egui still holds the modal's layer
            // on top (the frame it closes and the next).
            if dialog.back.is_some() {
                let inside = ctx.memory(|m| m.focused());
                self.commands_return = Some((3, inside, dialog.back));
            }
            self.length_units = None;
        } else {
            self.length_units = Some(dialog);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fluidcraft::units::UnitSystem;

    #[test]
    fn the_examples_say_what_one_length_becomes() {
        assert_eq!(
            resize_examples(UnitSystem::Metre, UnitSystem::Millimetre),
            [
                "Keep the size: the numbers are converted (1 m becomes 1000 mm)",
                "Resize the model: the numbers stay (1 m becomes 1 mm)",
            ]
        );
        assert_eq!(
            resize_examples(UnitSystem::Millimetre, UnitSystem::InchCelsius)[0],
            "Keep the size: the numbers are converted (1 mm becomes 0.03937 in)"
        );
    }

    #[test]
    fn the_geometry_menu_offers_every_system_and_says_why_one_is_not_available() {
        let mut app = Workspace::default();
        let items = app.length_units_items();
        // Each row names the action, as a screen reader reads it alone.
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Change length units to mm (current)",
                "Change length units to cm",
                "Change length units to metre",
                "Change length units to foot",
                "Change length units to inch, °F",
                "Change length units to inch, °C"
            ]
        );
        assert!(!items[0].enabled && items[1..].iter().all(|i| i.enabled));
        // Once a Scenario has results, every choice is off and says why.
        app.disk.study_results = true;
        let items = app.length_units_items();
        assert!(items
            .iter()
            .all(|i| !i.enabled && i.tip.as_deref() == Some(crate::commands::LENGTH_UNITS_LOCKED)));
    }
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "unit_fields_tests.rs"]
mod gui_tests;
