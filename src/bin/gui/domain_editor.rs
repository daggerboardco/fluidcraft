//! Native controls for the shared engine contract; edits affect new cases only.
use eframe::egui;
use fluidcraft::{domain::Setup, meshing::BoundingBox};
#[derive(Default)]
pub struct Editor {
    pub enabled: bool,
    pub setup: Setup,
}
impl Editor {
    pub fn selected(&self) -> Option<Setup> {
        self.enabled.then(|| self.setup.clone())
    }
    pub fn valid(&self, solid: Option<BoundingBox>) -> bool {
        !self.enabled || self.setup.validate(solid).is_ok()
    }
    pub fn show(&mut self, ui: &mut egui::Ui, boundaries: bool, solid: Option<BoundingBox>) {
        ui.checkbox(
            &mut self.enabled,
            "Explicit domain and boundary setup for next new case",
        );
        ui.label(
            "Existing case dictionaries and saved results are never modified by these controls.",
        );
        ui.add_enabled_ui(self.enabled, |ui| {
            if boundaries {
                ui.label("inlet = x-min: fixed velocity [m/s], pressure zeroGradient");
                vector(ui, "Inlet velocity", &mut self.setup.inlet_velocity);
                ui.label("outlet = x-max: velocity zeroGradient, fixed kinematic pressure [m²/s²] (not Pa)");
                ui.add(egui::DragValue::new(&mut self.setup.outlet_pressure).prefix("Outlet pressure: ").speed(0.01));
                ui.label("lowerWall = y-min; upperWall = y-max; sideWalls = both z faces; imported surface = solid wall. All use noSlip velocity / zeroGradient pressure. Other patch roles are unsupported.");
            } else {
                ui.label("Fluid region: entire box, or exterior of one imported solid. Internal-volume extraction and arbitrary topology are unsupported.");
                vector(ui, "Envelope minimum [m]", &mut self.setup.envelope_min);
                vector(ui, "Envelope maximum [m]", &mut self.setup.envelope_max);
                vector(ui, "Retained exterior fluid point [m]", &mut self.setup.fluid_point);
                ui.label("Background cell size [m]");
                ui.add(egui::DragValue::new(&mut self.setup.cell_size).prefix("Cell size [m]: ").speed(0.001));
                if let Some(s) = solid {
                    if ui.button("Fit envelope around preview bounds").clicked() {
                        let margin = s.max_extent() * 0.5;
                        self.setup.envelope_min = s.min.map(|v| v - margin);
                        self.setup.envelope_max = s.max.map(|v| v + margin);
                        self.setup.fluid_point = s.min.map(|v| v - margin * 0.5);
                        self.setup.cell_size = s.max_extent() / 10.;
                    }
                }
            }
            match self.setup.validate(solid) {
                Ok(()) => { ui.label("Ready for generation; geometry quality and numerical accuracy still need review."); }
                Err(e) => { ui.colored_label(egui::Color32::LIGHT_RED, format!("Needs input — {e}")); }
            }
        });
    }
}
fn vector(ui: &mut egui::Ui, label: &str, values: &mut [f64; 3]) {
    ui.label(label);
    ui.horizontal(|ui| {
        for (axis, value) in ["x: ", "y: ", "z: "].into_iter().zip(values) {
            let response = ui.add(egui::DragValue::new(value).prefix(axis).speed(0.01));
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.set_label(format!("{label} {axis}"));
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_is_owned_and_validation_blocks_generation() {
        let mut editor = Editor::default();
        assert!(editor.selected().is_none());
        editor.enabled = true;
        let selected = editor.selected().unwrap();
        editor.setup.cell_size = 0.;
        assert!(!editor.valid(None));
        assert!(selected.validate(None).is_ok());
        editor.enabled = false;
        assert!(editor.valid(None));
    }
}
