//! Native controls for the shared engine contract; edits affect new cases only.
use eframe::egui;
use fluidcraft::{
    domain::Setup,
    internal_flow::{Boundary, InternalFlow},
    meshing::BoundingBox,
};
const EXTERNAL: &str = "External flow (box)";
const INTERNAL: &str = "Internal flow (fluid region)";
const VELOCITY_INLET: &str = "Velocity inlet";
const PRESSURE_OUTLET: &str = "Pressure outlet";
const WALL: &str = "No-slip wall";
#[derive(Default)]
pub struct Editor {
    pub enabled: bool,
    pub setup: Setup,
    /// Internal-flow settings kept while External flow is selected.
    internal_draft: Option<InternalFlow>,
    /// Region name typed for "Add region".
    new_region: String,
    /// Control to focus next frame after Remove or Add in the region table.
    focus: Option<Focus>,
    /// Named regions of the imported geometry; they fill the region table.
    regions: Vec<String>,
}
#[derive(Clone, Debug, PartialEq)]
enum Focus {
    /// The boundary-type combo of this region.
    Region(String),
    NewRegion,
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
        let mut internal = None;
        if let Some(value) = metadata.get("domain_setup") {
            let object = value
                .as_object()
                .ok_or_else(|| anyhow::anyhow!("invalid domain setup shape"))?;
            for (key, field) in known.as_object_mut().unwrap() {
                if let Some(value) = object.get(key) {
                    *field = value.clone();
                }
            }
            if let Some(value) = object.get("internal") {
                internal = serde_json::from_value::<Option<InternalFlow>>(value.clone())?;
            }
        }
        let mut setup: Setup = serde_json::from_value(known)?;
        setup.internal = internal;
        Ok(Self {
            enabled,
            setup,
            ..Default::default()
        })
    }
    /// The setup as document metadata. `internal` is always present (null for
    /// External flow), so switching back to External flow is saved too.
    pub(super) fn metadata_value(&self) -> serde_json::Value {
        let mut value = serde_json::to_value(&self.setup).expect("finite editor controls");
        value["internal"] =
            serde_json::to_value(&self.setup.internal).expect("typed internal flow");
        value
    }

    /// The imported geometry's named regions: the internal-flow table (and
    /// the one kept while External flow is selected) gets exactly these
    /// regions, keeping the type of any region already in it and guessing
    /// the others from their names. No named regions leaves the table alone.
    pub fn import_regions(&mut self, regions: &[String]) {
        self.regions = regions.to_vec();
        if regions.is_empty() {
            return;
        }
        for flow in [&mut self.setup.internal, &mut self.internal_draft]
            .into_iter()
            .flatten()
        {
            flow.assign_regions(regions);
        }
    }
    pub fn selected(&self) -> Option<Setup> {
        self.enabled.then(|| self.setup.clone())
    }
    /// Whether the next new case is an internal-flow case.
    pub fn internal(&self) -> bool {
        self.enabled && self.setup.internal.is_some()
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
            self.mode(ui);
            if let Some(flow) = &mut self.setup.internal {
                if boundaries {
                    if !self.regions.is_empty() {
                        ui.label(format!(
                            "Regions from the imported geometry: {}. Types are guessed from the names; check each one.",
                            self.regions.join(", ")
                        ));
                    }
                    boundary_table(ui, flow, &mut self.new_region, &mut self.focus);
                } else {
                    ui.label("Fluid region: the inside of the imported closed geometry, whose named faces (STEP) or named solids (STL) are its boundary regions (for a pipe: inlet, outlet, wall). The mesh fills it from a point found inside the fluid near the inlet.");
                    // Visible text and accessible name are the same words.
                    number(
                        ui,
                        "Internal-flow cell size [m]",
                        egui::DragValue::new(&mut flow.cell_size)
                            .range(1e-5..=0.1)
                            .clamp_existing_to_range(false)
                            .speed(0.0001)
                            .max_decimals(6),
                    );
                    number(
                        ui,
                        "Wall layers",
                        egui::DragValue::new(&mut flow.wall_layers)
                            .range(0..=10)
                            .clamp_existing_to_range(false),
                    );
                }
            } else if boundaries {
                ui.label("inlet = x-min: fixed velocity [m/s], pressure zeroGradient");
                vector(ui, "Inlet velocity", &mut self.setup.inlet_velocity);
                ui.label("outlet = x-max: velocity zeroGradient, fixed kinematic pressure [m²/s²] (not Pa)");
                let response = ui.add(egui::DragValue::new(&mut self.setup.outlet_pressure).prefix("Outlet pressure: ").speed(0.01));
                ui.ctx().accesskit_node_builder(response.id, |node| node.set_label("Outlet kinematic pressure [m²/s²]"));
                ui.label("lowerWall = y-min; upperWall = y-max; sideWalls = both z faces; any solid surface = wall. All use noSlip velocity / zeroGradient pressure. Other patch roles are unsupported.");
            } else {
                ui.label("Fluid region: the entire box, or the exterior of the case's one solid if it has geometry.");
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
            // Only what blocks generation; the Geometry stage says when it is ready.
            if let Err(e) = self.setup.validate(solid) {
                ui.colored_label(egui::Color32::LIGHT_RED, e.to_string());
            }
        });
    }
    /// External (box) or Internal (fluid region) flow; switching keeps the other's settings.
    fn mode(&mut self, ui: &mut egui::Ui) {
        let mut mode = if self.setup.internal.is_some() {
            INTERNAL
        } else {
            EXTERNAL
        }
        .to_string();
        let modes = [EXTERNAL, INTERNAL].map(String::from);
        if super::accessibility::combo(ui, "Flow mode", &mut mode, &modes) {
            self.set_internal(mode == INTERNAL);
        }
    }
    /// Choose Internal or External flow. Internal flow starts from the
    /// imported geometry's regions, if it has named ones.
    pub fn set_internal(&mut self, internal: bool) {
        if internal {
            if self.setup.internal.is_none() {
                let mut flow = self.internal_draft.take().unwrap_or_default();
                if !self.regions.is_empty() {
                    flow.assign_regions(&self.regions);
                }
                self.setup.internal = Some(flow);
            }
        } else if let Some(flow) = self.setup.internal.take() {
            self.internal_draft = Some(flow);
        }
    }
}
/// Labelled numeric field: the label is drawn and is the field's accessible name.
fn number(ui: &mut egui::Ui, label: &str, value: egui::DragValue<'_>) {
    ui.horizontal_wrapped(|ui| {
        ui.label(label);
        let response = ui.add(value);
        let name = label.to_owned();
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_label(name));
    });
}
/// Region → boundary type table for internal flow. Region names must match the
/// fluid region STL's solids; case creation reports any missing or unknown one.
/// After Remove, focus moves to the next row's type (or the new-region field);
/// after Add, to the new row's type.
fn boundary_table(
    ui: &mut egui::Ui,
    flow: &mut InternalFlow,
    new_region: &mut String,
    focus: &mut Option<Focus>,
) {
    ui.label("Each named region of the fluid region STL becomes a patch. Velocity inlet: fixed velocity along the region's inward normal, pressure zeroGradient. Pressure outlet: velocity zeroGradient (zero where flow would enter), fixed kinematic pressure [m²/s²] (not Pa). No-slip wall: noSlip velocity, pressure zeroGradient.");
    let types = [VELOCITY_INLET, PRESSURE_OUTLET, WALL].map(String::from);
    let names: Vec<String> = flow.boundaries.keys().cloned().collect();
    let pending = focus.take();
    let mut remove = None;
    // Each region stacks its type, value and Remove, so the table fits a
    // narrow task pane; Tab order is type, value, Remove.
    for name in &names {
        ui.separator();
        let boundary = flow.boundaries.get_mut(name).expect("listed region");
        let mut kind = boundary.label().to_string();
        let (changed, combo) = super::accessibility::combo_with_id(
            ui,
            &format!("Boundary type for {name}"),
            &mut kind,
            &types,
        );
        if pending.as_ref() == Some(&Focus::Region(name.clone())) {
            ui.memory_mut(|m| m.request_focus(combo));
        }
        if changed {
            *boundary = match kind.as_str() {
                VELOCITY_INLET => Boundary::VelocityInlet { speed: 0.1 },
                PRESSURE_OUTLET => Boundary::PressureOutlet { pressure: 0. },
                _ => Boundary::Wall {},
            };
        }
        match boundary {
            Boundary::VelocityInlet { speed } => number(
                ui,
                &format!("Inlet speed for {name} [m/s]"),
                egui::DragValue::new(speed)
                    .range(1e-4..=100.)
                    .clamp_existing_to_range(false)
                    .speed(0.01),
            ),
            Boundary::PressureOutlet { pressure } => number(
                ui,
                &format!("Outlet kinematic pressure for {name} [m²/s²]"),
                egui::DragValue::new(pressure).speed(0.01),
            ),
            Boundary::Wall {} => {}
        }
        if ui.button(format!("Remove {name}")).clicked() {
            remove = Some(name.clone());
        }
    }
    ui.separator();
    if let Some(name) = remove {
        flow.boundaries.remove(&name);
        *focus = Some(
            names
                .iter()
                .skip_while(|n| **n != name)
                .nth(1)
                .map_or(Focus::NewRegion, |next| Focus::Region(next.clone())),
        );
    }
    ui.horizontal_wrapped(|ui| {
        let label = ui.label("New region name");
        let field = ui
            .add(egui::TextEdit::singleline(new_region).desired_width(120.))
            .labelled_by(label.id);
        ui.ctx()
            .accesskit_node_builder(field.id, |node| node.set_label("New region name"));
        if pending == Some(Focus::NewRegion) {
            field.request_focus();
        }
        let name = new_region.trim().to_string();
        if ui
            .add_enabled(
                !name.is_empty() && !flow.boundaries.contains_key(&name),
                egui::Button::new("Add region"),
            )
            .clicked()
        {
            flow.boundaries.insert(name.clone(), Boundary::Wall {});
            new_region.clear();
            *focus = Some(Focus::Region(name));
        }
    });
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
        for (internal, boundaries, label) in [
            (false, true, "Outlet kinematic pressure [m²/s²]"),
            (false, false, "Background cell size [m]"),
            (true, false, "Internal-flow cell size [m]"),
            (true, false, "Wall layers"),
            (true, true, "Inlet speed for inlet [m/s]"),
            (true, true, "Outlet kinematic pressure for outlet [m²/s²]"),
        ] {
            let ctx = solidcraft_ui_kit::test_support::context();
            ctx.enable_accesskit();
            let mut editor = Editor {
                enabled: true,
                ..Default::default()
            };
            editor.setup.internal = internal.then(InternalFlow::default);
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
    #[cfg(feature = "gui-tests")]
    #[test]
    fn internal_flow_controls_publish_names_and_values() {
        let ctx = solidcraft_ui_kit::test_support::context();
        ctx.enable_accesskit();
        let mut editor = Editor {
            enabled: true,
            ..Default::default()
        };
        editor.setup.internal = Some(InternalFlow::default());
        for (boundaries, expected) in [
            (
                false,
                vec![
                    (
                        "Flow mode: Internal flow (fluid region)",
                        Some("Internal flow (fluid region)"),
                    ),
                    ("Internal-flow cell size [m]", None),
                    ("Wall layers", None),
                ],
            ),
            (
                true,
                vec![
                    (
                        "Boundary type for inlet: Velocity inlet",
                        Some("Velocity inlet"),
                    ),
                    (
                        "Boundary type for outlet: Pressure outlet",
                        Some("Pressure outlet"),
                    ),
                    ("Boundary type for wall: No-slip wall", Some("No-slip wall")),
                    ("Inlet speed for inlet [m/s]", None),
                    ("Outlet kinematic pressure for outlet [m²/s²]", None),
                    ("Remove wall", None),
                    ("New region name", None),
                    ("Add region", None),
                ],
            ),
        ] {
            let mut tree = None;
            for _ in 0..2 {
                let mut out =
                    ctx.run_ui(Default::default(), |ui| editor.show(ui, boundaries, None));
                out.textures_delta.clear();
                tree = out.platform_output.accesskit_update;
            }
            let tree = tree.unwrap();
            for (label, value) in expected {
                let node = tree
                    .nodes
                    .iter()
                    .map(|(_, n)| n)
                    .find(|n| n.label() == Some(label) && n.role() != egui::accesskit::Role::Label)
                    .unwrap_or_else(|| panic!("missing named control {label}"));
                if let Some(value) = value {
                    assert_eq!(node.value(), Some(value), "{label}");
                }
            }
            // Numeric fields publish their current values.
            if boundaries {
                assert!(tree.nodes.iter().any(|(_, n)| {
                    n.label() == Some("Inlet speed for inlet [m/s]")
                        && n.numeric_value() == Some(0.1)
                }));
            }
        }
    }
    #[cfg(feature = "gui-tests")]
    fn harness() -> (egui::Context, Editor) {
        let ctx = solidcraft_ui_kit::test_support::context();
        ctx.enable_accesskit();
        let mut editor = Editor {
            enabled: true,
            ..Default::default()
        };
        editor.setup.internal = Some(InternalFlow::default());
        (ctx, editor)
    }
    #[cfg(feature = "gui-tests")]
    fn frame(
        ctx: &egui::Context,
        editor: &mut Editor,
        boundaries: bool,
        events: Vec<egui::Event>,
    ) -> egui::accesskit::TreeUpdate {
        let mut out = ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| editor.show(ui, boundaries, None),
        );
        out.textures_delta.clear();
        out.platform_output.accesskit_update.unwrap()
    }
    #[cfg(feature = "gui-tests")]
    fn node_id(tree: &egui::accesskit::TreeUpdate, label: &str) -> egui::accesskit::NodeId {
        tree.nodes
            .iter()
            .find(|(_, n)| n.label() == Some(label) && n.role() != egui::accesskit::Role::Label)
            .unwrap_or_else(|| panic!("no control {label}"))
            .0
    }
    #[cfg(feature = "gui-tests")]
    fn focused_label(tree: &egui::accesskit::TreeUpdate) -> Option<String> {
        tree.nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .and_then(|(_, n)| n.label().map(str::to_owned))
    }
    #[cfg(feature = "gui-tests")]
    fn click(ctx: &egui::Context, editor: &mut Editor, label: &str) -> egui::accesskit::TreeUpdate {
        let tree = frame(ctx, editor, true, vec![]);
        let target = node_id(&tree, label);
        frame(
            ctx,
            editor,
            true,
            vec![egui::Event::AccessKitActionRequest(
                egui::accesskit::ActionRequest {
                    action: egui::accesskit::Action::Click,
                    target_tree: egui::accesskit::TreeId::ROOT,
                    target_node: target,
                    data: None,
                },
            )],
        );
        frame(ctx, editor, true, vec![]);
        frame(ctx, editor, true, vec![])
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn remove_and_add_keep_keyboard_focus_in_the_table() {
        let (ctx, mut editor) = harness();
        frame(&ctx, &mut editor, true, vec![]);
        // Removing a row focuses the next row's type.
        let tree = click(&ctx, &mut editor, "Remove inlet");
        assert!(!editor
            .setup
            .internal
            .as_ref()
            .unwrap()
            .boundaries
            .contains_key("inlet"));
        assert_eq!(
            focused_label(&tree).as_deref(),
            Some("Boundary type for outlet: Pressure outlet")
        );
        // Removing the last row focuses the new-region field.
        let tree = click(&ctx, &mut editor, "Remove wall");
        assert_eq!(focused_label(&tree).as_deref(), Some("New region name"));
        // Adding a region focuses its type.
        editor.new_region = "side".into();
        let tree = click(&ctx, &mut editor, "Add region");
        assert!(editor
            .setup
            .internal
            .as_ref()
            .unwrap()
            .boundaries
            .contains_key("side"));
        assert_eq!(
            focused_label(&tree).as_deref(),
            Some("Boundary type for side: No-slip wall")
        );
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn visible_labels_match_names_and_ranges_are_published() {
        let (ctx, mut editor) = harness();
        for (boundaries, controls) in [
            (
                false,
                vec![
                    ("Internal-flow cell size [m]", Some(1e-5), Some(0.1)),
                    ("Wall layers", Some(0.), Some(10.)),
                ],
            ),
            (
                true,
                vec![
                    ("Inlet speed for inlet [m/s]", Some(1e-4), Some(100.)),
                    ("Outlet kinematic pressure for outlet [m²/s²]", None, None),
                ],
            ),
        ] {
            frame(&ctx, &mut editor, boundaries, vec![]);
            let tree = frame(&ctx, &mut editor, boundaries, vec![]);
            for (label, min, max) in controls {
                assert!(
                    tree.nodes
                        .iter()
                        .any(|(_, n)| n.role() == egui::accesskit::Role::Label
                            && n.value() == Some(label)
                            || n.role() == egui::accesskit::Role::Label
                                && n.label() == Some(label)),
                    "no visible text {label}"
                );
                let id = node_id(&tree, label);
                let node = &tree.nodes.iter().find(|(i, _)| *i == id).unwrap().1;
                if min.is_some() {
                    assert_eq!(node.min_numeric_value(), min, "{label}");
                    assert_eq!(node.max_numeric_value(), max, "{label}");
                }
            }
        }
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn region_table_fits_a_narrow_task_pane() {
        let (ctx, mut editor) = harness();
        let width = 240.;
        let mut tree = None;
        for _ in 0..3 {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 900.),
                    )),
                    ..Default::default()
                },
                |ui| editor.show(ui, true, None),
            );
            out.textures_delta.clear();
            tree = out.platform_output.accesskit_update;
        }
        let tree = tree.unwrap();
        let mut checked = 0;
        for (_, node) in &tree.nodes {
            if node.role() == egui::accesskit::Role::Label {
                continue;
            }
            if let (Some(label), Some(bounds)) = (node.label(), node.bounds()) {
                checked += 1;
                assert!(
                    bounds.x1 <= f64::from(width) + 0.5,
                    "{label} ends at {}",
                    bounds.x1
                );
            }
        }
        assert!(checked >= 9, "{checked}");
    }
    #[test]
    fn internal_flow_metadata_round_trips_and_switching_back_is_saved() {
        let mut editor = Editor {
            enabled: true,
            ..Default::default()
        };
        assert_eq!(editor.metadata_value()["internal"], serde_json::Value::Null);
        let flow = InternalFlow {
            cell_size: 0.001,
            ..Default::default()
        };
        editor.setup.internal = Some(flow.clone());
        assert!(editor.internal());
        let metadata =
            serde_json::json!({"domain_enabled": true, "domain_setup": editor.metadata_value()});
        let restored = Editor::from_metadata(&metadata).unwrap();
        assert_eq!(restored.setup.internal, Some(flow));
        assert!(restored.internal() && restored.valid(None));
        // Saved External flow (null) restores External flow.
        editor.setup.internal = None;
        let metadata = serde_json::json!({"domain_setup": editor.metadata_value()});
        assert_eq!(
            Editor::from_metadata(&metadata).unwrap().setup.internal,
            None
        );
        for bad in [
            serde_json::json!({"domain_setup":{"internal":{"cell_size":"x"}}}),
            serde_json::json!({"domain_setup":{"internal":{"cell_size":0.001,"wall_layers":3,"boundaries":{"inlet":{"type":"jet"}}}}}),
        ] {
            assert!(Editor::from_metadata(&bad).is_err());
        }
        // Invalid internal settings block case creation.
        let mut invalid = InternalFlow::default();
        invalid.boundaries.remove("outlet");
        editor.setup.internal = Some(invalid);
        assert!(!editor.valid(None));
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
