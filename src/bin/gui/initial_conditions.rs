//! Initial conditions (#151, CONTEXT.md **Initial condition**): the fluid
//! starts at rest at 0 Pa unless a fluid body is given a starting velocity
//! or pressure. Right-click a body (or the Initial conditions branch, or
//! the Ribbon's Initial Conditions) → Initial condition… opens a short
//! dialog; Apply is the named command "Edit initial condition" (ADR 0015).
//! The branch shows "Defaults" or how many values are set.
//!
//! The case gets one starting value for its fluid (the `internalField` of
//! `0/U` and `0/p`), so until it can be written per body the dialog sets
//! one initial condition for every fluid body. Fluid bodies that start
//! differently (a document saved before that) are reported and the case
//! is not written until they agree. A saved entry that cannot be read is
//! kept as saved and written back; while a fluid body's entry cannot be
//! read the case is not written. Continuing from earlier results is not an
//! initial condition (Continue from, in Solve).
use super::*;
use fluidcraft::initial::Initial;
use fluidcraft::units::Quantity;
use std::collections::BTreeMap;
use unit_fields::Spec;

/// The menu item and button that open the dialog.
pub(super) const INITIAL_CONDITION_ITEM: &str = "Initial condition…";
/// The branch's text while every value is the default.
pub(super) const DEFAULTS: &str = "Defaults";
/// What the dialog and the branch say the defaults are.
pub(super) const DEFAULTS_TEXT: &str = "By default the fluid starts at rest at 0 Pa.";
/// Why no dialog opens without a fluid body.
pub(super) const NEEDS_FLUID_BODY: &str =
    "Initial conditions are set on a fluid body: assign a fluid in Materials first.";
/// What the dialog says about the bodies it sets.
pub(super) const SHARED_TEXT: &str =
    "Applies to every fluid body: the case is written with one initial condition for its fluid.";
/// The most saved conditions read from a document.
const MAX_ENTRIES: usize = 64;

/// Each body's starting values, by body key; a body at the defaults has
/// no entry. An entry that cannot be read is kept as it was saved.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Conditions {
    /// Readable entries off the defaults.
    pub(super) set: BTreeMap<String, Initial>,
    /// Saved entries that could not be read (unknown fields, a value that
    /// is not a number), written back unchanged.
    pub(super) unreadable: BTreeMap<String, serde_json::Value>,
}

impl Conditions {
    /// Forget every entry (readable or not) whose key `of` picks: #39's
    /// renumbered bodies, whose saved `body:N` may name another body now.
    /// Returns whether any was.
    pub(super) fn forget_where(&mut self, of: impl Fn(&str) -> bool) -> bool {
        let before = self.set.len() + self.unreadable.len();
        self.set.retain(|key, _| !of(key));
        self.unreadable.retain(|key, _| !of(key));
        self.set.len() + self.unreadable.len() != before
    }

    /// Move body `from`'s starting values (readable or kept unreadable) to
    /// the bodies `to` that have none of their own, and forget `from`: a
    /// study saved before a model's bodies were pieces (#147, an STL's
    /// shells #40) set the whole model's values under `body`, which has
    /// no row once the model reads as several bodies. False when `from`
    /// has none or `to` is empty.
    pub(super) fn migrate_key(&mut self, from: &str, to: &[String]) -> bool {
        if to.is_empty() {
            return false;
        }
        let mut moved = false;
        if let Some(initial) = self.set.remove(from) {
            for key in to {
                if !self.unreadable.contains_key(key) {
                    self.set.entry(key.clone()).or_insert(initial);
                }
            }
            moved = true;
        }
        if let Some(entry) = self.unreadable.remove(from) {
            for key in to {
                if !self.set.contains_key(key) {
                    self.unreadable
                        .entry(key.clone())
                        .or_insert_with(|| entry.clone());
                }
            }
            moved = true;
        }
        moved
    }

    /// Every body at the defaults, and nothing unreadable kept.
    #[cfg(test)]
    pub(super) fn is_empty(&self) -> bool {
        self.set.is_empty() && self.unreadable.is_empty()
    }
}

/// Why a saved entry cannot be read.
fn unreadable_reason(entry: &serde_json::Value) -> String {
    match serde_json::from_value::<Initial>(entry.clone()) {
        Ok(initial) => match initial.validate() {
            Ok(()) => "unreadable".into(),
            Err(e) => e.to_string(),
        },
        Err(e) => e.to_string(),
    }
}

/// The unit key of body `body`'s initial velocity field.
pub(super) fn velocity_key(body: &str) -> String {
    format!("initial_velocity:{body}")
}

/// The unit key of body `body`'s initial pressure field.
pub(super) fn pressure_key(body: &str) -> String {
    format!("initial_pressure:{body}")
}

fn velocity_spec(key: &str) -> Spec<'_> {
    Spec {
        name: "Velocity",
        key,
        quantity: Quantity::Velocity,
        range: None,
        speed: 0.01,
        precision: 0.0001,
    }
}

fn pressure_spec(key: &str) -> Spec<'_> {
    Spec {
        name: "Gage pressure",
        key,
        quantity: Quantity::Pressure,
        range: None,
        speed: 1.0,
        precision: 0.001,
    }
}

/// The saved form: `{"<body key>": {"velocity": [..], "pressure_pa": ..}}`
/// with only bodies off the defaults, and the entries that could not be
/// read as they were saved.
pub(super) fn value(conditions: &Conditions) -> serde_json::Value {
    let mut object = serde_json::Map::new();
    for (key, entry) in &conditions.unreadable {
        object.insert(key.clone(), entry.clone());
    }
    for (key, initial) in &conditions.set {
        object.insert(
            key.clone(),
            serde_json::to_value(initial).expect("initial conditions are plain data"),
        );
    }
    serde_json::Value::Object(object)
}

/// Read saved conditions: an entry at the defaults is left out; one that
/// is not valid (unknown keys, a value that is not a finite number) is kept
/// as saved, in [`Conditions::unreadable`]; at most [`MAX_ENTRIES`] are
/// read.
pub(super) fn load(value: &serde_json::Value) -> Conditions {
    let mut conditions = Conditions::default();
    let Some(object) = value.as_object() else {
        return conditions;
    };
    for (key, entry) in object
        .iter()
        .filter(|(key, _)| key.len() <= 256)
        .take(MAX_ENTRIES)
    {
        match serde_json::from_value::<Initial>(entry.clone()) {
            Ok(initial) if initial.validate().is_ok() => {
                if initial != Initial::AT_REST {
                    conditions.set.insert(key.clone(), initial);
                }
            }
            _ => {
                conditions.unreadable.insert(key.clone(), entry.clone());
            }
        }
    }
    conditions
}

/// A formatted value without trailing zeros: "0.2000 m/s" → "0.2 m/s",
/// "0.000 Pa" → "0 Pa"; an exponent is kept as it is.
pub(super) fn short(text: String) -> String {
    let (number, unit) = text.split_once(' ').unwrap_or((&text, ""));
    if !number.contains('.') || number.contains(['e', 'E']) {
        return text;
    }
    let number = number.trim_end_matches('0').trim_end_matches('.');
    let number = if number == "-0" { "0" } else { number };
    if unit.is_empty() {
        number.to_owned()
    } else {
        format!("{number} {unit}")
    }
}

/// The Initial condition dialog's state: the body it was opened for, the
/// values being typed and the units chosen in it, which become the study's
/// only with Apply.
#[derive(Clone, Debug)]
pub(super) struct InitialDialog {
    pub(super) body: String,
    pub(super) initial: Initial,
    /// Units chosen in the dialog, by quantity.
    pub(super) units: BTreeMap<Quantity, fluidcraft::units::Unit>,
    first: bool,
    back: Option<egui::Id>,
}

impl Workspace {
    /// The fluid bodies, by key, in tree order.
    pub(super) fn fluid_body_keys(&self) -> Vec<String> {
        let keys: Vec<String> = (self.material_pieces().iter())
            .map(|p| p.key.text())
            .collect();
        self.materials
            .fluid_bodies(&keys)
            .into_iter()
            .cloned()
            .collect()
    }

    /// Body `key`'s starting values.
    pub(super) fn initial_of(&self, key: &str) -> Initial {
        self.initial_conditions
            .set
            .get(key)
            .copied()
            .unwrap_or(Initial::AT_REST)
    }

    /// The fluid bodies with a value set, in tree order.
    pub(super) fn set_conditions(&self) -> Vec<(String, Initial)> {
        (self.fluid_body_keys().into_iter())
            .map(|key| {
                let initial = self.initial_of(&key);
                (key, initial)
            })
            .filter(|(_, initial)| initial.set_count() > 0)
            .collect()
    }

    /// The branch's inline text: "Defaults", or how many values are set
    /// (the shared condition counted once).
    pub(super) fn initial_settings(&self) -> String {
        let mut distinct: Vec<Initial> = Vec::new();
        for (_, initial) in self.set_conditions() {
            if !distinct.contains(&initial) {
                distinct.push(initial);
            }
        }
        let count: usize = distinct.iter().map(Initial::set_count).sum();
        match count {
            0 => DEFAULTS.into(),
            1 => "1 condition".into(),
            n => format!("{n} conditions"),
        }
    }

    /// The starting values the case is written with: the fluid bodies'.
    /// Fluid bodies that start differently are refused, as the case has one
    /// fluid region.
    pub(super) fn case_initial(&self) -> Result<Initial, String> {
        let bodies = self.fluid_body_keys();
        let Some(first) = bodies.first() else {
            return Ok(Initial::AT_REST);
        };
        if let Some((body, entry)) =
            (bodies.iter()).find_map(|b| self.initial_conditions.unreadable.get(b).map(|e| (b, e)))
        {
            return Err(format!(
                "Initial conditions: {}'s saved initial condition could not be read ({}); set it again with {INITIAL_CONDITION_ITEM} before the case is written.",
                self.body_label(body),
                unreadable_reason(entry)
            ));
        }
        let initial = self.initial_of(first);
        if let Some(other) = bodies.iter().find(|b| self.initial_of(b) != initial) {
            return Err(format!(
                "Initial conditions: {} and {} start differently; give the fluid bodies the same initial condition.",
                self.body_label(first),
                self.body_label(other)
            ));
        }
        Ok(initial)
    }

    /// What the Initial conditions branch needs before the case is written:
    /// fluid bodies that agree, and a fluid for a pressure.
    pub(super) fn initial_needs(&self) -> Option<String> {
        match self.case_initial() {
            Err(why) => Some(why),
            Ok(initial) if initial.pressure_pa != 0.0 && self.scenario_snapshot().is_none() => {
                Some(super::NO_FLUID_FOR_PRESSURE.into())
            }
            Ok(_) => None,
        }
    }

    /// What the open status says about saved entries that could not be
    /// read; `None` when every entry was read.
    pub(super) fn initial_unreadable_notice(&self) -> Option<String> {
        let unreadable = &self.initial_conditions.unreadable;
        if unreadable.is_empty() {
            return None;
        }
        let entries: Vec<String> = (unreadable.iter())
            .map(|(key, entry)| format!("{} ({})", self.body_label(key), unreadable_reason(entry)))
            .collect();
        Some(format!(
            "Initial conditions: the saved initial condition of {} could not be read; it is kept as saved. While a fluid body's initial condition cannot be read, the case is not written until it is set again ({INITIAL_CONDITION_ITEM}).",
            entries.join(", ")
        ))
    }

    /// The fluid bodies' names, for the dialog's title.
    fn fluid_body_names(&self) -> String {
        (self.fluid_body_keys().iter())
            .map(|key| self.body_label(key))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Open Initial condition for `body`, or for the first fluid body.
    pub(super) fn open_initial_dialog(&mut self, body: Option<String>, back: Option<egui::Id>) {
        if !self.case_editable() {
            return self.announce_unavailable("Initial condition");
        }
        self.commit_drafts();
        let fluid = self.fluid_body_keys();
        let body = match body {
            Some(body) if fluid.contains(&body) => body,
            Some(body) => {
                self.status = format!(
                    "{} is not a fluid body: initial conditions are set on a fluid body. Give it a fluid with Edit material first.",
                    self.body_label(&body)
                );
                return;
            }
            None => match fluid.into_iter().next() {
                Some(body) => body,
                None => {
                    self.status = NEEDS_FLUID_BODY.into();
                    return;
                }
            },
        };
        self.initial_dialog = Some(InitialDialog {
            initial: self.initial_of(&body),
            body,
            units: BTreeMap::new(),
            first: true,
            back,
        });
    }

    /// Edit initial condition: set every fluid body's starting values as
    /// one named command (the case has one initial condition for its
    /// fluid). A fluid body's entry that could not be read is replaced;
    /// Undo puts it back. Returns false, recording nothing, when nothing
    /// changes or a value is not a finite number.
    pub(super) fn apply_initial(&mut self, initial: Initial) -> bool {
        if initial.validate().is_err() {
            self.status = "The initial velocity and pressure must be numbers.".into();
            return false;
        }
        let mut next = self.initial_conditions.clone();
        for body in self.fluid_body_keys() {
            next.unreadable.remove(&body);
            if initial == Initial::AT_REST {
                next.set.remove(&body);
            } else {
                next.set.insert(body, initial);
            }
        }
        let changed = self.execute(
            commands::EDIT_INITIAL,
            commands::Change::Initial(Box::new(next)),
        );
        if changed {
            self.status = self.describe_initial(&self.initial_conditions);
            if let Some(needs) = self.initial_needs() {
                self.status.push(' ');
                self.status.push_str(&needs);
            }
        }
        changed
    }

    /// One body's starting values in their fields' units: "Fluid region:
    /// velocity x 0.1 m/s, y 0 m/s, z 0 m/s; 0 Pa gage."
    pub(super) fn describe_body(&self, key: &str, initial: &Initial) -> String {
        let velocity = self.field_unit(&velocity_key(key), Quantity::Velocity);
        let pressure = self.field_unit(&pressure_key(key), Quantity::Pressure);
        let [x, y, z] = initial.velocity.map(|v| short(velocity.format(v, 4)));
        format!(
            "{}: velocity x {x}, y {y}, z {z}; {} gage.",
            self.body_label(key),
            short(pressure.format(initial.pressure_pa, 6))
        )
    }

    /// What Undo and Redo say a set of conditions is.
    pub(super) fn describe_initial(&self, conditions: &Conditions) -> String {
        let set: Vec<String> = (self.fluid_body_keys().iter())
            .filter_map(|key| conditions.set.get(key).map(|i| self.describe_body(key, i)))
            .collect();
        if set.is_empty() {
            format!("Initial conditions: {}. {DEFAULTS_TEXT}", DEFAULTS)
        } else {
            format!("Initial conditions: {}", set.join(" "))
        }
    }

    /// The Initial conditions branch's right-click menu.
    pub(super) fn initial_menu_items(&self) -> Vec<kit::menu::Item> {
        vec![kit::menu::Item::action(
            "initial_condition",
            INITIAL_CONDITION_ITEM,
            "",
        )]
    }

    /// The Initial conditions branch's pane: what is set, and the button
    /// that opens the dialog (the keyboard route to it).
    pub(super) fn initial_conditions_pane(&mut self, ui: &mut egui::Ui) {
        ui.label(DEFAULTS_TEXT);
        let set = self.set_conditions();
        if set.is_empty() {
            ui.label("Every fluid body starts at the defaults.");
        }
        for (key, initial) in &set {
            ui.label(self.describe_body(key, initial));
        }
        if let Some(needs) = self.initial_needs() {
            accessibility::status(ui, &needs);
        }
        ui.label("Continuing from earlier results is not an initial condition: it is Continue from, in Solve.");
        let button = ui.button(INITIAL_CONDITION_ITEM);
        if button.clicked() {
            self.open_initial_dialog(None, Some(button.id));
        }
    }

    /// The Initial condition dialog, while it is open.
    pub(super) fn initial_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.initial_dialog.clone() else {
            return;
        };
        let (reverse, tab) = material_dialogs::modal_tab(ctx);
        let (vkey, pkey) = (velocity_key(&dialog.body), pressure_key(&dialog.body));
        let velocity_unit = (dialog.units.get(&Quantity::Velocity).copied())
            .unwrap_or_else(|| self.field_unit(&vkey, Quantity::Velocity));
        let pressure_unit = (dialog.units.get(&Quantity::Pressure).copied())
            .unwrap_or_else(|| self.field_unit(&pkey, Quantity::Pressure));
        let valid = dialog.initial.validate().is_ok();
        let bodies = self.fluid_body_keys();
        let changed = !dialog.units.is_empty()
            || bodies.iter().any(|b| {
                self.initial_of(b) != dialog.initial
                    || self.initial_conditions.unreadable.contains_key(b)
            });
        let needs_fluid = dialog.initial.pressure_pa != 0.0 && self.scenario_snapshot().is_none();
        let unreadable: Vec<String> = (bodies.iter())
            .filter(|b| self.initial_conditions.unreadable.contains_key(*b))
            .map(|b| self.body_label(b))
            .collect();
        let title = format!("Initial condition: {}", self.fluid_body_names());
        let (mut apply, mut close) = (false, false);
        let modal = egui::Modal::new(egui::Id::unique("initial-condition")).show(ctx, |ui| {
            ui.set_max_width(460.0);
            ui.heading(&title);
            ui.ctx().accesskit_node_builder(ui.scope_id(), |node| {
                node.set_role(egui::accesskit::Role::Dialog);
                node.set_label(title.clone());
            });
            ui.label(format!(
                "{DEFAULTS_TEXT} The pressure is a static gage pressure, relative to the Environment pressure."
            ));
            ui.label(SHARED_TEXT);
            if !unreadable.is_empty() {
                accessibility::status(
                    ui,
                    &format!(
                        "The saved initial condition of {} could not be read; Apply replaces it.",
                        unreadable.join(", ")
                    ),
                );
            }
            let mut stops = Vec::new();
            let (unit, ids) = unit_fields::vector_with_ids(
                ui,
                &velocity_spec(&vkey),
                velocity_unit,
                &mut dialog.initial.velocity,
            );
            stops.extend(ids);
            if let Some(unit) = unit {
                dialog.units.insert(Quantity::Velocity, unit);
            }
            let (unit, ids) = unit_fields::value_with_ids(
                ui,
                &pressure_spec(&pkey),
                pressure_unit,
                &mut dialog.initial.pressure_pa,
            );
            stops.extend(ids);
            if let Some(unit) = unit {
                dialog.units.insert(Quantity::Pressure, unit);
            }
            if !valid {
                accessibility::status(ui, "The velocity and pressure must be numbers.");
            }
            if needs_fluid {
                accessibility::status(ui, super::NO_FLUID_FOR_PRESSURE);
            }
            let (reset, apply_button, close_button) = ui
                .horizontal(|ui| {
                    let r = ui.add_enabled(
                        dialog.initial != Initial::AT_REST,
                        egui::Button::new("Reset to defaults"),
                    );
                    let a = ui.add_enabled(valid && changed, egui::Button::new("Apply"));
                    let c = ui.button("Close");
                    (r, a, c)
                })
                .inner;
            if reset.clicked() {
                dialog.initial = Initial::AT_REST;
            }
            apply = apply_button.clicked();
            close = close_button.clicked();
            for button in [&reset, &apply_button] {
                if button.enabled() {
                    stops.push(button.id);
                }
            }
            stops.push(close_button.id);
            material_dialogs::cycle_focus(
                ui,
                &stops,
                std::mem::take(&mut dialog.first),
                tab,
                reverse,
            );
        });
        if apply {
            dialog = self.finish_initial_dialog(dialog, false);
        }
        if close || modal.should_close() {
            if dialog.back.is_some() {
                let inside = ctx.memory(|m| m.focused());
                self.commands_return = Some((3, inside, dialog.back));
            }
            self.initial_dialog = None;
        } else {
            self.initial_dialog = Some(dialog);
        }
    }

    /// Apply in the Initial condition dialog: the units chosen in it become
    /// every fluid body's field units, then Edit initial condition. Returns
    /// the dialog with nothing pending; `close` closes it.
    pub(super) fn finish_initial_dialog(
        &mut self,
        mut dialog: InitialDialog,
        close: bool,
    ) -> InitialDialog {
        let units = std::mem::take(&mut dialog.units);
        for body in self.fluid_body_keys() {
            for (quantity, unit) in &units {
                let key = match quantity {
                    Quantity::Velocity => velocity_key(&body),
                    _ => pressure_key(&body),
                };
                self.choose_field_unit(&key, *quantity, *unit);
            }
        }
        self.apply_initial(dialog.initial);
        if close {
            self.initial_dialog = None;
        }
        dialog
    }
}

#[cfg(test)]
mod format_tests {
    #[test]
    fn values_are_written_without_trailing_zeros() {
        assert_eq!(super::short("0.2000 m/s".into()), "0.2 m/s");
        assert_eq!(super::short("0.00000 Pa".into()), "0 Pa");
        assert_eq!(super::short("-0.000 Pa".into()), "0 Pa");
        assert_eq!(super::short("101325 Pa".into()), "101325 Pa");
        assert_eq!(super::short("1.500e-5 m/s".into()), "1.500e-5 m/s");
    }
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "initial_conditions_tests.rs"]
mod tests;
