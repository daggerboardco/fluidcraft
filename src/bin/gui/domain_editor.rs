//! Native controls for the shared engine contract; edits affect new cases only.
use eframe::egui;
use fluidcraft::{domain::Setup, meshing::BoundingBox};
#[derive(Default)]
pub struct Editor {
    pub enabled: bool,
    pub setup: Setup,
}
impl Editor {
    /// Restore known controls without executing or discarding unknown metadata.
    pub(super) fn from_metadata(metadata: &serde_json::Value) -> anyhow::Result<Self> {
        let enabled = match metadata.get("domain_enabled") {
            None => false,
            Some(value) => value
                .as_bool()
                .ok_or_else(|| anyhow::anyhow!("invalid domain enabled flag"))?,
        };
        let mut known = serde_json::to_value(Setup::default())?;
        if let Some(value) = metadata.get("domain_setup") {
            let object = value
                .as_object()
                .ok_or_else(|| anyhow::anyhow!("invalid domain setup shape"))?;
            for (key, field) in known.as_object_mut().unwrap() {
                if let Some(value) = object.get(key) {
                    *field = value.clone();
                }
            }
        }
        let setup = serde_json::from_value(known)?;
        Ok(Self { enabled, setup })
    }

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
                let response = ui.add(egui::DragValue::new(&mut self.setup.outlet_pressure).prefix("Outlet pressure: ").speed(0.01));
                ui.ctx().accesskit_node_builder(response.id, |node| node.set_label("Outlet kinematic pressure [m²/s²]"));
                ui.label("lowerWall = y-min; upperWall = y-max; sideWalls = both z faces; imported surface = solid wall. All use noSlip velocity / zeroGradient pressure. Other patch roles are unsupported.");
            } else {
                ui.label("Fluid region: entire box, or exterior of one imported solid. Internal-volume extraction and arbitrary topology are unsupported.");
                vector(ui, "Envelope minimum [m]", &mut self.setup.envelope_min);
                vector(ui, "Envelope maximum [m]", &mut self.setup.envelope_max);
                vector(ui, "Retained exterior fluid point [m]", &mut self.setup.fluid_point);
                ui.label("Background cell size [m]");
                let response = ui.add(egui::DragValue::new(&mut self.setup.cell_size).prefix("Cell size [m]: ").speed(0.001));
                ui.ctx().accesskit_node_builder(response.id, |node| node.set_label("Background cell size [m]"));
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
    #[cfg(feature = "gui-tests")]
    #[test]
    fn scalar_names_survive_keyboard_edit_mode() {
        for (boundaries, label) in [
            (true, "Outlet kinematic pressure [m²/s²]"),
            (false, "Background cell size [m]"),
        ] {
            let ctx = solidcraft_ui_kit::test_support::context();
            ctx.enable_accesskit();
            let mut editor = Editor {
                enabled: true,
                ..Default::default()
            };
            let mut frame = |events| {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| editor.show(ui, boundaries, None),
                );
                out.textures_delta.clear();
                out.platform_output.accesskit_update.unwrap()
            };
            frame(vec![]);
            let tree = frame(vec![]);
            let (id, _) = tree
                .nodes
                .iter()
                .find(|(_, n)| n.label() == Some(label) && n.role() != egui::accesskit::Role::Label)
                .unwrap();
            frame(vec![egui::Event::AccessKitActionRequest(
                egui::accesskit::ActionRequest {
                    action: egui::accesskit::Action::Focus,
                    target_tree: egui::accesskit::TreeId::ROOT,
                    target_node: *id,
                    data: None,
                },
            )]);
            let tree = frame(vec![]);
            assert!(tree.nodes.iter().any(|(_, n)| n.label() == Some(label)));
            let tree = frame(vec![]);
            assert!(ctx.text_edit_focused());
            assert!(tree.nodes.iter().any(|(_, n)| n.label() == Some(label)));
        }
    }
    #[test]
    fn metadata_admission_preserves_drafts_and_rejects_bad_types() {
        let old = Editor::from_metadata(&serde_json::Value::Null).unwrap();
        assert!(!old.enabled);
        assert_eq!(old.setup, Setup::default());
        let draft = Editor::from_metadata(&serde_json::json!({
            "domain_enabled": true,
            "domain_setup": {"cell_size": 0.0, "future": ["inert"]}
        }))
        .unwrap();
        assert!(draft.enabled);
        assert_eq!(draft.setup.cell_size, 0.0);
        assert!(!draft.valid(None));
        for bad in [
            serde_json::json!({"domain_enabled":"yes"}),
            serde_json::json!({"domain_setup":[]}),
            serde_json::json!({"domain_setup":{"envelope_max":[1,2]}}),
            serde_json::json!({"domain_setup":{"cell_size":"run something"}}),
        ] {
            assert!(Editor::from_metadata(&bad).is_err());
        }
    }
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
