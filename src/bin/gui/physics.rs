//! The Physics stage (#100, #103): flow type, fluid, operating temperature in
//! a chosen unit, and a readable view of the fluid's properties.
use super::unit_fields::Spec;
use super::{accessibility, Workspace, BOUNDARY_CONDITIONS, GEOMETRY};
use eframe::egui;
use fluidcraft::units::{Quantity, TemperatureUnit};

/// A kelvin temperature as the material view shows it: two decimals and the unit.
fn show(unit: TemperatureUnit, kelvin: f64) -> String {
    unit.format(kelvin, 2)
}

/// The built-in fluids: id and the name shown.
pub(super) const FLUIDS: [(&str, &str); 3] = [
    ("water", "Water"),
    ("dry_air", "Dry air"),
    ("liquid_sodium", "Liquid sodium"),
];

/// Whether fluid `id` is a gas or a liquid, from its material data: in the
/// foot and inch systems pressure and volume flow follow it (#148). An
/// unknown fluid counts as a liquid, the default fluid's phase.
pub(super) fn phase(id: &str) -> fluidcraft::units::Phase {
    static PHASES: std::sync::OnceLock<Vec<(&'static str, bool)>> = std::sync::OnceLock::new();
    let gas = PHASES
        .get_or_init(|| {
            FLUIDS
                .iter()
                .map(|(id, _)| {
                    let gas = fluidcraft::materials::builtin(id).is_ok_and(|d| d.phase == "gas");
                    (*id, gas)
                })
                .collect()
        })
        .iter()
        .any(|(fluid, gas)| *fluid == id && *gas);
    if gas {
        fluidcraft::units::Phase::Gas
    } else {
        fluidcraft::units::Phase::Liquid
    }
}

pub(super) fn fluid_name(id: &str) -> &str {
    FLUIDS
        .iter()
        .find(|(fluid, _)| *fluid == id)
        .map_or(id, |(_, name)| name)
}

pub(super) const INTERNAL_FLOW: &str = "Internal flow — through a part (pipe, duct, manifold)";
pub(super) const EXTERNAL_FLOW: &str = "External flow — around a part (car, wing, building)";

/// Significant figures for a property value.
fn figures(value: f64) -> String {
    if value != 0. && !(1e-3..1e4).contains(&value.abs()) {
        format!("{value:.4e}")
    } else {
        let digits = (3 - value.abs().log10().floor() as i32).clamp(0, 6) as usize;
        format!("{value:.digits$}")
    }
}

/// The readable lines of a fluid at an operating temperature (#103):
/// name and composition, phase, valid range and the properties with units.
pub(super) fn material_lines(
    definition: &fluidcraft::materials::Definition,
    kelvin: f64,
    unit: TemperatureUnit,
) -> (Vec<String>, Result<Vec<String>, String>) {
    let name = fluid_name(&definition.id);
    let about = vec![
        format!("{name} ({})", definition.composition),
        format!(
            "Phase: {} at {} kPa",
            definition.phase,
            definition.pressure_pa / 1000.
        ),
        format!(
            "Valid range: {} to {}",
            show(unit, definition.single_phase_min_k),
            show(unit, definition.single_phase_max_k)
        ),
    ];
    let at = match definition.evaluate(kelvin, None) {
        Ok(s) => Ok(vec![
            format!("At {}:", show(unit, kelvin)),
            format!("Density: {} kg/m³", figures(s.density_kg_m3)),
            format!(
                "Dynamic viscosity: {} Pa·s",
                figures(s.dynamic_viscosity_pa_s)
            ),
            format!(
                "Kinematic viscosity: {} m²/s",
                figures(s.kinematic_viscosity_m2_s)
            ),
        ]),
        Err(_)
            if !(definition.single_phase_min_k..=definition.single_phase_max_k)
                .contains(&kelvin) =>
        {
            Err(format!(
                "{} is outside the valid range of {name}.",
                show(unit, kelvin)
            ))
        }
        Err(error) => Err(format!("{name} at {}: {error}", show(unit, kelvin))),
    };
    (about, at)
}

impl Workspace {
    /// Internal or External flow. A change updates the Geometry and Boundary
    /// conditions stages, which the Design study tree then marks for review.
    pub(super) fn set_flow_type(&mut self, internal: bool) {
        let before = self.domain.internal();
        if before == internal {
            return;
        }
        self.domain.set_internal(internal);
        if self.marks.flow_before_review.get_or_insert(before) == &internal {
            // Back to what the stages were set up for: nothing to review.
            self.marks.review.remove(&GEOMETRY);
            self.marks.review.remove(&BOUNDARY_CONDITIONS);
            self.marks.flow_before_review = None;
        } else {
            self.marks.review.insert(GEOMETRY);
            self.marks.review.insert(BOUNDARY_CONDITIONS);
        }
    }

    pub(super) fn physics_stage(&mut self, ui: &mut egui::Ui) {
        // Short names in the combo, so it fits beside its label in the setup
        // panel; the example is the line below.
        let (flow, example) = if self.domain.internal() {
            ("Internal flow", "Through a part (pipe, duct, manifold)")
        } else {
            ("External flow", "Around a part (car, wing, building)")
        };
        let mut chosen = flow.to_string();
        let flows = ["Internal flow", "External flow"].map(String::from);
        if accessibility::combo(ui, "Flow type", &mut chosen, &flows) {
            self.set_flow_type(chosen == "Internal flow");
        }
        ui.label(example);
        ui.separator();
        let mut fluid = fluid_name(&self.fluid).to_string();
        let names = FLUIDS.map(|(_, name)| name.to_string());
        if accessibility::combo(ui, "Fluid", &mut fluid, &names) {
            if let Some((id, _)) = FLUIDS.iter().find(|(_, name)| *name == fluid) {
                self.execute(
                    super::commands::EDIT_MATERIAL,
                    super::commands::Change::Material((*id).into()),
                );
            }
        }
        self.temperature_ui(ui);
        let definition = fluidcraft::materials::builtin(&self.fluid);
        match definition {
            Ok(definition) => {
                let unit = self.temperature_unit();
                let (about, at) = material_lines(&definition, self.temperature, unit);
                for line in about {
                    ui.label(line);
                }
                match at {
                    Ok(lines) => {
                        for line in lines {
                            ui.label(line);
                        }
                    }
                    Err(problem) => {
                        let response = ui.colored_label(egui::Color32::LIGHT_RED, &problem);
                        ui.ctx().accesskit_node_builder(response.id, |node| {
                            node.set_role(egui::accesskit::Role::Alert);
                            node.set_label(problem);
                        });
                    }
                }
                let details = ui.collapsing("Details", |ui| {
                    ui.label("Model: isothermal Newtonian; properties interpolated linearly between tabulated samples, never extrapolated.");
                    ui.label(format!("Source: {}", definition.source));
                    ui.label(format!("Licence: {}", definition.redistribution));
                });
                accessibility::disclosure_state(ui, &details);
            }
            Err(error) => {
                let problem = error.to_string();
                let response = ui.colored_label(egui::Color32::LIGHT_RED, &problem);
                ui.ctx().accesskit_node_builder(response.id, |node| {
                    node.set_role(egui::accesskit::Role::Alert);
                    node.set_label(problem);
                });
            }
        }
        ui.label("Isothermal properties: heat transfer is not solved.");
        ui.separator();
        if self.domain.internal() {
            self.domain.momentum_settings(ui);
        } else {
            ui.label(
                "Momentum: laminar. Turbulence models for external flow are not available yet.",
            );
        }
    }

    /// The unit the operating temperature is shown in: its field's own
    /// unit, else the study's default (#148).
    pub(super) fn temperature_unit(&self) -> TemperatureUnit {
        let unit = self.field_unit(TEMPERATURE.key, Quantity::Temperature);
        TemperatureUnit::of(unit).unwrap_or_default()
    }

    /// Operating temperature with its own unit selector. Switching the unit
    /// converts what is shown; the temperature is unchanged.
    fn temperature_ui(&mut self, ui: &mut egui::Ui) {
        let mut kelvin = self.temperature;
        self.unit_value(ui, &TEMPERATURE, &mut kelvin);
        // Never below absolute zero, in whatever unit it was typed.
        self.temperature = kelvin.max(0.0);
    }
}

/// The operating temperature field: kelvin, never below absolute zero.
pub(super) const TEMPERATURE: Spec<'static> = Spec {
    name: "Operating temperature",
    key: "temperature",
    quantity: Quantity::Temperature,
    range: Some(0.0..=1e6),
    speed: 0.1,
    precision: 0.01,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn celsius_is_the_default_and_listed_first() {
        assert_eq!(TemperatureUnit::default(), TemperatureUnit::Celsius);
        assert_eq!(
            TemperatureUnit::ALL.map(TemperatureUnit::symbol),
            ["°C", "K", "°F"]
        );
    }

    #[test]
    fn a_unit_switch_keeps_the_physical_temperature() {
        let kelvin = 293.15;
        assert_eq!(show(TemperatureUnit::Kelvin, kelvin), "293.15 K");
        assert_eq!(show(TemperatureUnit::Celsius, kelvin), "20.00 °C");
        assert_eq!(show(TemperatureUnit::Fahrenheit, kelvin), "68.00 °F");
        for unit in TemperatureUnit::ALL {
            let back = unit.to_kelvin(unit.from_kelvin(kelvin));
            assert!((back - kelvin).abs() < 1e-9, "{unit:?}: {back}");
        }
        assert_eq!(TemperatureUnit::default(), TemperatureUnit::Celsius);
    }

    #[test]
    fn the_material_view_is_readable_with_units() {
        let water = fluidcraft::materials::builtin("water").unwrap();
        let (about, at) = material_lines(&water, 293.15, TemperatureUnit::Celsius);
        assert_eq!(about[0], "Water (H2O)");
        assert_eq!(about[1], "Phase: liquid at 101.325 kPa");
        assert_eq!(about[2], "Valid range: 0.01 °C to 99.85 °C");
        let at = at.unwrap();
        assert_eq!(at[0], "At 20.00 °C:");
        assert!(
            at[1].starts_with("Density: 998.") && at[1].ends_with(" kg/m³"),
            "{at:?}"
        );
        assert!(at[2].starts_with("Dynamic viscosity: ") && at[2].ends_with(" Pa·s"));
        assert!(at[3].ends_with(" m²/s"));
        // No raw JSON: no braces, keys or sample arrays.
        for line in about.iter().chain(&at) {
            assert!(!line.contains('{') && !line.contains("_kg_m3"), "{line}");
        }
        let (_, outside) = material_lines(&water, 400., TemperatureUnit::Fahrenheit);
        assert_eq!(
            outside.unwrap_err(),
            "260.33 °F is outside the valid range of Water."
        );
    }
}

#[cfg(all(test, feature = "gui-tests"))]
mod gui_tests {
    use super::super::stage_layout_tests::{context, frame, key, labels, tab_to};
    use super::super::{Route, PHYSICS};
    use super::*;

    fn temperature_node(app: &mut Workspace, ctx: &egui::Context) -> (String, Option<f64>) {
        let tree = frame(app, ctx, vec![])
            .platform_output
            .accesskit_update
            .unwrap();
        tree.nodes
            .iter()
            .find(|(_, n)| {
                n.label()
                    .is_some_and(|l| l.starts_with("Operating temperature ["))
                    && n.role() != egui::accesskit::Role::Label
            })
            .map(|(_, n)| (n.label().unwrap().to_owned(), n.numeric_value()))
            .unwrap()
    }

    #[test]
    fn the_temperature_field_stops_at_absolute_zero_in_every_unit() {
        let ctx = context();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(PHYSICS));
        frame(&mut app, &ctx, vec![]);
        for unit in TemperatureUnit::ALL {
            app.choose_field_unit("temperature", Quantity::Temperature, unit.into());
            let tree = frame(&mut app, &ctx, vec![])
                .platform_output
                .accesskit_update
                .unwrap();
            let min = tree
                .nodes
                .iter()
                .find(|(_, n)| {
                    n.label()
                        .is_some_and(|l| l.starts_with("Operating temperature ["))
                        && n.role() != egui::accesskit::Role::Label
                })
                .and_then(|(_, n)| n.min_numeric_value());
            assert_eq!(min, Some(unit.absolute_zero()), "{unit:?}");
        }
    }

    #[test]
    fn switching_the_unit_converts_the_shown_temperature_only() {
        let ctx = context();
        ctx.enable_accesskit();
        let mut app = Workspace {
            temperature: 293.15,
            ..Default::default()
        };
        app.navigate(Route::Setup(PHYSICS));
        frame(&mut app, &ctx, vec![]);
        let (name, value) = temperature_node(&mut app, &ctx);
        assert_eq!(name, "Operating temperature [°C]");
        assert!((value.unwrap() - 20.).abs() < 1e-9, "{value:?}");
        for target in [TemperatureUnit::Fahrenheit, TemperatureUnit::Kelvin] {
            let before = app.temperature_unit();
            let combo = format!("Operating temperature unit: {}", before.symbol());
            assert!(tab_to(&mut app, &ctx, &combo), "{combo}");
            frame(
                &mut app,
                &ctx,
                vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
            );
            // Arrow to the unit in the open list, then choose it.
            assert!(
                (0..6).any(|_| {
                    let focused = super::super::stage_layout_tests::focus_label(frame(
                        &mut app,
                        &ctx,
                        vec![],
                    ));
                    focused.as_deref() == Some(target.symbol()) || {
                        frame(
                            &mut app,
                            &ctx,
                            vec![key(egui::Key::ArrowDown, egui::Modifiers::NONE)],
                        );
                        false
                    }
                }),
                "{target:?} in the list"
            );
            frame(
                &mut app,
                &ctx,
                vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
            );
            frame(&mut app, &ctx, vec![]);
            assert_eq!(app.temperature_unit(), target);
            let unit = app.temperature_unit();
            assert_eq!(
                app.history.undo_name(),
                Some(super::super::commands::CHANGE_UNIT),
                "a named, undoable command"
            );
            assert_ne!(unit, before, "a keyboard choice changed the unit");
            // The same physical temperature, shown in the new unit.
            assert_eq!(app.temperature, 293.15);
            let (name, value) = temperature_node(&mut app, &ctx);
            assert_eq!(name, format!("Operating temperature [{}]", unit.symbol()));
            let expected = unit.from_kelvin(293.15);
            assert!(
                (value.unwrap() - expected).abs() < 1e-9,
                "{unit:?} {value:?}"
            );
        }
    }

    #[test]
    fn the_flow_type_combo_is_short_and_its_example_is_a_line_below() {
        // A long combo value squeezed the "Flow type" label into one letter
        // per line in the 1280 px setup panel.
        let ctx = context();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(PHYSICS));
        frame(&mut app, &ctx, vec![]);
        let names = labels(frame(&mut app, &ctx, vec![]));
        for expected in [
            "Flow type: External flow",
            "Around a part (car, wing, building)",
        ] {
            assert!(
                names.iter().any(|n| n == expected),
                "{expected} in {names:?}"
            );
        }
        app.set_flow_type(true);
        let names = labels(frame(&mut app, &ctx, vec![]));
        for expected in [
            "Flow type: Internal flow",
            "Through a part (pipe, duct, manifold)",
        ] {
            assert!(
                names.iter().any(|n| n == expected),
                "{expected} in {names:?}"
            );
        }
    }

    #[test]
    fn an_unknown_fluid_is_an_alert() {
        let ctx = context();
        let mut app = Workspace {
            fluid: "no_such_fluid".into(),
            ..Default::default()
        };
        app.navigate(Route::Setup(PHYSICS));
        frame(&mut app, &ctx, vec![]);
        let tree = frame(&mut app, &ctx, vec![])
            .platform_output
            .accesskit_update
            .unwrap();
        let error = fluidcraft::materials::builtin("no_such_fluid")
            .unwrap_err()
            .to_string();
        assert!(
            tree.nodes
                .iter()
                .any(|(_, n)| n.role() == egui::accesskit::Role::Alert
                    && n.label().is_some_and(|l| l == error)),
            "{error}"
        );
    }

    #[test]
    fn a_temperature_outside_the_fluid_table_is_an_alert() {
        let ctx = context();
        let mut app = Workspace {
            temperature: 400.0, // water's table ends at 99.85 °C
            ..Default::default()
        };
        app.navigate(Route::Setup(PHYSICS));
        frame(&mut app, &ctx, vec![]);
        let tree = frame(&mut app, &ctx, vec![])
            .platform_output
            .accesskit_update
            .unwrap();
        let alerts: Vec<_> = tree
            .nodes
            .iter()
            .filter(|(_, n)| n.role() == egui::accesskit::Role::Alert)
            .filter_map(|(_, n)| n.label().map(str::to_owned))
            .collect();
        assert!(
            alerts.iter().any(|l| l.contains("126.85 °C")),
            "the out-of-range temperature is announced: {alerts:?}"
        );
    }

    #[test]
    fn the_physics_stage_reads_as_text_not_json() {
        let ctx = context();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(PHYSICS));
        frame(&mut app, &ctx, vec![]);
        let names = labels(frame(&mut app, &ctx, vec![]));
        for expected in [
            "Water (H2O)",
            "Valid range: 0.01 °C to 99.85 °C",
            "At 20.00 °C:",
            "Details",
        ] {
            assert!(
                names.iter().any(|n| n == expected),
                "{expected} in {names:?}"
            );
        }
        for gone in ["schema_version", "samples", "next new case", "Source: "] {
            assert!(
                !names.iter().any(|n| n.contains(gone)),
                "{gone} in {names:?}"
            );
        }
    }
}
