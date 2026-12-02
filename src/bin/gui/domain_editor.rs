//! Native controls for the shared engine contract: the Flow box (Geometry
//! stage), boundary conditions and mesh settings. Edits apply to the open case.
use super::unit_fields::{self, FieldUnits, Spec};
use eframe::egui;
use fluidcraft::{
    domain::Setup,
    internal_flow::{Boundary, InternalFlow, Momentum},
    meshing::BoundingBox,
    units::Quantity,
};
/// The start of every pressure condition's unit key.
pub(super) const OUTLET_PRESSURE_KEY: &str = "outlet_pressure";

/// The unit key of the outlet pressure field of Internal flow region `name`.
pub(super) fn outlet_pressure_key(name: &str) -> String {
    format!("{OUTLET_PRESSURE_KEY}:{name}")
}

/// The Internal flow condition table of [`Editor::condition_table`].
pub(super) type ConditionTable = std::collections::BTreeMap<String, Boundary>;

#[derive(Default)]
pub struct Editor {
    pub enabled: bool,
    pub setup: Setup,
    /// Internal-flow settings kept while External flow is selected.
    internal_draft: Option<InternalFlow>,
    /// Named regions of the imported geometry; they fill the region table.
    regions: Vec<String>,
    /// The units values are shown and typed in, and the units chosen in
    /// the field selectors this frame (#148); the setup stays in SI.
    pub units: FieldUnits,
    /// Named Internal flow conditions not on any faces (a template's,
    /// docs/adr/0023), saved as the setup's `unplaced_conditions`: each is
    /// listed under Boundary conditions and holds Solve back. A region of
    /// the same name, from an imported model or the Boundary condition
    /// dialog, takes the condition, which then no longer waits.
    pub unplaced: std::collections::BTreeMap<String, Boundary>,
    /// Fit the flow box around the next model previewed, as Fit envelope
    /// around preview bounds does (a template's `flow_box_fits_model`).
    pub fit_to_model: bool,
}

/// A length field: metres, stepping by `speed` and shown to `precision`.
fn length<'a>(
    name: &'a str,
    key: &'a str,
    range: Option<std::ops::RangeInclusive<f64>>,
    speed: f64,
    precision: f64,
) -> Spec<'a> {
    Spec {
        name,
        key,
        quantity: Quantity::Length,
        range,
        speed,
        precision,
    }
}

/// What the generated box is, when the External volume's size is not set.
const GENERATED_TEXT: &str = "The External volume is generated around the model. Its faces' conditions are under Boundary conditions.";

impl FieldUnits {
    /// Draw `spec` over `si` in its unit and note a unit chosen for it.
    fn value(&mut self, ui: &mut egui::Ui, spec: &Spec<'_>, si: &mut f64) {
        let unit = self.unit(spec.key, spec.quantity);
        if let Some(chosen) = unit_fields::value(ui, spec, unit, si) {
            self.chosen
                .push((spec.key.to_owned(), spec.quantity, chosen));
        }
    }
    /// Draw `spec` over three values and note a unit chosen for it.
    fn vector(&mut self, ui: &mut egui::Ui, spec: &Spec<'_>, values: &mut [f64; 3]) {
        let unit = self.unit(spec.key, spec.quantity);
        if let Some(chosen) = unit_fields::vector(ui, spec, unit, values) {
            self.chosen
                .push((spec.key.to_owned(), spec.quantity, chosen));
        }
    }
}
impl Editor {
    /// Restore known controls without executing or discarding unknown metadata.
    /// An older setup's kinematic outlet pressures are read in Pa
    /// ([`fluidcraft::pressure::migrate_document_setup`]); one that cannot
    /// be converted is refused.
    pub(super) fn from_metadata(metadata: &serde_json::Value) -> anyhow::Result<Self> {
        let mut migrated;
        let metadata = if metadata.get("domain_setup").is_some() {
            migrated = metadata.clone();
            fluidcraft::pressure::migrate_document_setup(&mut migrated)?;
            &migrated
        } else {
            metadata
        };
        let enabled = match metadata.get("domain_enabled") {
            None => false,
            Some(value) => value
                .as_bool()
                .ok_or_else(|| anyhow::anyhow!("invalid domain enabled flag"))?,
        };
        let mut known = serde_json::to_value(Setup::default())?;
        let mut internal = None;
        // Saved only when there are any, so not among the default's keys.
        let mut regions = Vec::new();
        let mut faces = Default::default();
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
            if let Some(value) = object.get("refinement_regions") {
                regions = serde_json::from_value(value.clone())?;
            }
            // The External volume's faces (#182): `faces` over the keys
            // saved before it (the inlet velocity, the outlet pressure and
            // #159's side groups), docs/adr/0026.
            faces = fluidcraft::domain::ExternalFaces::read(object)?;
        }
        // Read above, from the document's keys.
        known.as_object_mut().unwrap().remove("faces");
        let mut setup: Setup = serde_json::from_value(known)?;
        setup.internal = internal;
        setup.refinement_regions = regions;
        setup.faces = faces;
        let unplaced = match metadata.get(fluidcraft::template::UNPLACED_CONDITIONS) {
            None | Some(serde_json::Value::Null) => Default::default(),
            Some(value) => serde_json::from_value(value.clone())?,
        };
        let fit_to_model = match metadata.get(fluidcraft::template::FLOW_BOX_FITS_MODEL) {
            None => false,
            Some(value) => value
                .as_bool()
                .ok_or_else(|| anyhow::anyhow!("invalid External volume fit flag"))?,
        };
        Ok(Self {
            enabled,
            setup,
            unplaced,
            fit_to_model,
            ..Default::default()
        })
    }
    /// The named conditions waiting for faces (Internal flow only).
    pub fn waiting(&self) -> Vec<(&String, &Boundary)> {
        if !self.internal() {
            return Vec::new();
        }
        self.unplaced.iter().collect()
    }
    /// The flow box around a model with these bounds: half its largest size
    /// clear on every side, a tenth of it per background cell, and the kept
    /// fluid point outside the model.
    pub fn fit_around(&mut self, s: BoundingBox) {
        let margin = s.max_extent() * 0.5;
        self.setup.envelope_min = s.min.map(|v| v - margin);
        self.setup.envelope_max = s.max.map(|v| v + margin);
        self.setup.fluid_point = s.min.map(|v| v - margin * 0.5);
        self.setup.cell_size = s.max_extent() / 10.;
    }
    /// The setup as document metadata. `internal` is always present (null for
    /// External flow), so switching back to External flow is saved too.
    /// `faces` (#182) is always present too, as the older inlet and outlet
    /// were: Internal flow keeps the External volume's faces for a switch
    /// back. The document merge keeps the older keys a document has (an
    /// older build reads them), and `faces` overrides them when it is read
    /// again.
    pub(super) fn metadata_value(&self) -> serde_json::Value {
        let mut value = serde_json::to_value(&self.setup).expect("finite editor controls");
        value["internal"] =
            serde_json::to_value(&self.setup.internal).expect("typed internal flow");
        value["faces"] = serde_json::to_value(&self.setup.faces).expect("typed faces");
        value
    }

    /// The imported geometry's named regions: the internal-flow table (and
    /// the one kept while External flow is selected) gets exactly these
    /// regions, keeping the type of any region already in it and guessing
    /// the others from their names. No named regions leaves the table alone.
    ///
    /// A region named as a condition waiting for faces takes that condition,
    /// which no longer waits (docs/adr/0023): the command that brought the
    /// regions (Import geometry) keeps what waited, so its Undo puts it
    /// back. A waiting condition is on no faces, so a row of its name left
    /// in the table from an earlier model gives way to it.
    pub fn import_regions(&mut self, regions: &[String]) {
        self.regions = regions.to_vec();
        if regions.is_empty() {
            return;
        }
        let taken: std::collections::BTreeMap<String, Boundary> = (regions.iter())
            .filter_map(|name| Some((name.clone(), self.unplaced.get(name)?.clone())))
            .collect();
        let mut assigned = false;
        for flow in [&mut self.setup.internal, &mut self.internal_draft]
            .into_iter()
            .flatten()
        {
            flow.boundaries.retain(|name, _| !taken.contains_key(name));
            flow.assign_regions_with(regions, &taken);
            assigned = true;
        }
        if assigned {
            self.unplaced.retain(|name, _| !taken.contains_key(name));
        }
    }
    /// The table [`Editor::set_internal`] keeps the conditions in: Internal
    /// flow's, or the kept draft's while External flow is selected.
    fn active_flow(&mut self) -> Option<&mut InternalFlow> {
        match self.setup.internal {
            Some(ref mut flow) => Some(flow),
            None => self.internal_draft.as_mut(),
        }
    }
    /// The condition table in use: Internal flow's, or the kept draft's.
    pub(super) fn condition_table(&self) -> Option<ConditionTable> {
        (self.setup.internal.as_ref())
            .or(self.internal_draft.as_ref())
            .map(|flow| flow.boundaries.clone())
    }
    /// Put back a condition table kept with no model (Undo of the first
    /// Import geometry, docs/adr/0023) into the table in use now, wherever
    /// a flow switch since has moved it: the rows that import filled go, so
    /// a condition it took waits again in one place only. A table a flow
    /// switch built since from the model's regions loses the rows of the
    /// conditions waiting again: a waiting condition is on no faces. The
    /// model's regions go with the model.
    pub(super) fn put_condition_table(&mut self, table: Option<&ConditionTable>) {
        self.regions.clear();
        let waiting = self.unplaced.clone();
        if let Some(flow) = self.active_flow() {
            if let Some(table) = table {
                flow.boundaries = table.clone();
            }
            flow.boundaries
                .retain(|name, _| !waiting.contains_key(name));
        }
    }
    /// The internal-flow settings kept while External flow is selected.
    pub fn internal_draft(&self) -> Option<&InternalFlow> {
        self.internal_draft.as_ref()
    }
    /// Change length units: put back the kept internal-flow settings a
    /// resize set or replaced.
    pub fn set_internal_draft(&mut self, draft: Option<InternalFlow>) {
        self.internal_draft = draft;
    }
    /// The conditions the case is written with, each by the name its
    /// fields' unit keys use: Internal flow's regions, or the External
    /// volume's faces (#182), its size set or not.
    fn conditions(&self) -> Vec<(&str, &Boundary)> {
        match self.internal_flow() {
            Some(flow) => (flow.boundaries.iter())
                .map(|(name, boundary)| (name.as_str(), boundary))
                .collect(),
            None => (self.setup.faces.iter())
                .map(|(face, boundary)| (face.key(), boundary))
                .collect(),
        }
    }
    /// Internal flow's settings, when the case is an Internal flow case.
    fn internal_flow(&self) -> Option<&InternalFlow> {
        self.setup.internal.as_ref().filter(|_| self.enabled)
    }
    /// The pressure fields the setup uses, each with its unit key and value
    /// in Pa: each Pressure condition, on Internal flow's regions or the
    /// External volume's faces.
    pub(super) fn outlet_pressures(&self) -> Vec<(String, f64)> {
        (self.conditions().into_iter())
            .filter_map(|(name, boundary)| match boundary {
                Boundary::PressureOutlet { pressure_pa, .. } => {
                    Some((outlet_pressure_key(name), *pressure_pa))
                }
                _ => None,
            })
            .collect()
    }
    /// Each volume flow rate field, with its unit key and value in m³/s
    /// (#174: its default unit follows the fluid).
    pub(super) fn volume_flows(&self) -> Vec<(String, f64)> {
        (self.conditions().into_iter())
            .filter_map(|(name, boundary)| match boundary {
                Boundary::VolumeFlowRate {
                    volume_flow_m3_s, ..
                } => Some((
                    super::boundary_conditions::volume_flow_key(name),
                    *volume_flow_m3_s,
                )),
                _ => None,
            })
            .collect()
    }

    /// A mass flow rate is set: the case needs the fluid's density.
    pub(super) fn has_mass_flow(&self) -> bool {
        (self.conditions().into_iter()).any(|(_, b)| matches!(b, Boundary::MassFlowRate { .. }))
    }

    pub fn selected(&self) -> Option<Setup> {
        self.enabled.then(|| self.setup.clone())
    }
    /// Whether the case is an internal-flow case.
    pub fn internal(&self) -> bool {
        self.enabled && self.setup.internal.is_some()
    }
    /// Whether the External volume's size is usable (its faces' conditions
    /// are Boundary conditions', not Geometry's).
    pub fn valid(&self, solid: Option<BoundingBox>) -> bool {
        !self.enabled || self.setup.validate_box(solid).is_ok()
    }
    /// Geometry stage, External flow: the Flow box around the part.
    /// The flow box's controls; returns its first control, where a dialog
    /// holding them puts focus first.
    pub fn flow_box(&mut self, ui: &mut egui::Ui, solid: Option<BoundingBox>) -> egui::Id {
        ui.label("External volume");
        let first = ui.checkbox(&mut self.enabled, "Set the External volume").id;
        if !self.enabled {
            ui.label(GENERATED_TEXT);
            return first;
        }
        ui.label("Fluid region: the entire box, or the exterior of the case's one solid if it has geometry.");
        let units = &mut self.units;
        units.vector(
            ui,
            &length("Envelope minimum", "envelope_min", None, 0.01, 1e-6),
            &mut self.setup.envelope_min,
        );
        units.vector(
            ui,
            &length("Envelope maximum", "envelope_max", None, 0.01, 1e-6),
            &mut self.setup.envelope_max,
        );
        units.vector(
            ui,
            &length(
                "Retained exterior fluid point",
                "fluid_point",
                None,
                0.01,
                1e-6,
            ),
            &mut self.setup.fluid_point,
        );
        if let Some(s) = solid {
            if ui.button("Fit envelope around preview bounds").clicked() {
                self.fit_around(s);
            }
        }
        self.problem(ui, solid);
        first
    }

    /// Mesh stage: cell size and wall layers.
    pub fn mesh_settings(&mut self, ui: &mut egui::Ui, layers: &mut bool, part: bool) {
        if let Some(flow) = &mut self.setup.internal {
            ui.label("The mesh fills the fluid region from a point found inside the fluid near the inlet.");
            self.units.value(
                ui,
                &length(
                    "Internal-flow cell size",
                    "internal_cell_size",
                    Some(1e-5..=0.1),
                    0.0001,
                    1e-6,
                ),
                &mut flow.cell_size,
            );
            number(ui, "Wall layers", &mut flow.wall_layers, Some(0..=fluidcraft::internal_flow::MAX_WALL_LAYERS), 1.0);
            return;
        }
        if self.enabled {
            self.units.value(
                ui,
                &length("Background cell size", "cell_size", None, 0.001, 1e-6),
                &mut self.setup.cell_size,
            );
        } else {
            ui.label(
                "Cell size: the External volume's. Choose Set the External volume in Geometry to set it.",
            );
        }
        if part {
            ui.checkbox(layers, "Generate boundary layers");
        }
    }

    // Only what blocks generation; the Design study tree says when a branch is done.
    fn problem(&self, ui: &mut egui::Ui, solid: Option<BoundingBox>) {
        if !self.enabled {
            return;
        }
        if let Err(e) = self.setup.validate(solid) {
            ui.colored_label(egui::Color32::LIGHT_RED, e.to_string());
        }
    }
    /// Choose Internal or External flow. Internal flow starts from the
    /// imported geometry's regions, if it has named ones.
    /// Physics stage, internal flow: the momentum model and, for k-omega
    /// SST, its inlet turbulence inputs.
    pub fn momentum_settings(&mut self, ui: &mut egui::Ui) {
        if let Some(flow) = &mut self.setup.internal {
            momentum(ui, flow, &mut self.units);
        }
    }
    /// Internal flow with no table kept builds one from the model's named
    /// regions: a region named as a waiting condition takes it, which then
    /// no longer waits, as with Import geometry (docs/adr/0023). The switch
    /// is not a command (#125), so it records nothing.
    pub fn set_internal(&mut self, internal: bool) {
        if internal {
            // Internal flow is always an explicit setup.
            self.enabled = true;
            if self.setup.internal.is_none() {
                let mut flow = self.internal_draft.take().unwrap_or_default();
                if !self.regions.is_empty() {
                    flow.assign_regions_with(&self.regions, &self.unplaced);
                    (self.unplaced).retain(|name, _| !flow.boundaries.contains_key(name));
                }
                self.setup.internal = Some(flow);
            }
        } else if let Some(flow) = self.setup.internal.take() {
            self.internal_draft = Some(flow);
        }
    }
}
/// Momentum model choice and, for k-omega SST, its inlet turbulence inputs.
fn momentum(ui: &mut egui::Ui, flow: &mut InternalFlow, units: &mut FieldUnits) {
    let laminar = Momentum::default().label();
    let sst = Momentum::SST_DEFAULT.label();
    let mut current = flow.momentum.label().to_string();
    if super::accessibility::combo(
        ui,
        "Momentum model",
        &mut current,
        &[laminar, sst].map(String::from),
    ) && current != flow.momentum.label()
    {
        flow.momentum = if current == sst {
            Momentum::SST_DEFAULT
        } else {
            Momentum::default()
        };
    }
    if let Momentum::KOmegaSst {
        turbulence_intensity,
        mixing_length,
    } = &mut flow.momentum
    {
        units.value(
            ui,
            &Spec {
                name: "Inlet turbulence intensity",
                key: "turbulence_intensity",
                quantity: Quantity::TurbulenceIntensity,
                range: Some(0.001..=1.),
                speed: 0.001,
                precision: 1e-4,
            },
            turbulence_intensity,
        );
        let mut automatic = mixing_length.is_none();
        if ui
            .checkbox(
                &mut automatic,
                "Mixing length from the inlet (0.07 × hydraulic diameter)",
            )
            .changed()
        {
            // A typed length starts at a neutral 1 mm to edit; the automatic
            // length comes from the inlet's 4A/P when the case is created.
            *mixing_length = (!automatic).then_some(0.001);
        }
        if let Some(value) = mixing_length {
            units.value(
                ui,
                &Spec {
                    quantity: Quantity::TurbulenceLengthScale,
                    ..length(
                        "Inlet mixing length",
                        "mixing_length",
                        Some(1e-6..=1.),
                        0.0001,
                        1e-6,
                    )
                },
                value,
            );
        }
        ui.label("Walls use y+-insensitive wall functions (Spalding nut with blended omega), valid from the viscous sublayer to the log layer; more wall layers make the first cell finer.");
    }
}

/// Labelled numeric field: the label is drawn and is the field's accessible
/// name. Up and Down step it by `step` within `range` (#77, `spin`).
fn number<T: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut T,
    range: Option<std::ops::RangeInclusive<T>>,
    step: f64,
) {
    ui.horizontal_wrapped(|ui| {
        ui.label(label);
        let response = super::spin::number(ui, value, range, step);
        let name = label.to_owned();
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_label(name));
    });
}
/// A volume flow rate starts at 0.1 L/s.
pub(super) use super::boundary_conditions::VOLUME_FLOW_START;
#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "gui-tests")]
    impl Editor {
        /// The Mesh stage (Boundary conditions has no panel since #150).
        fn show(&mut self, ui: &mut egui::Ui, _boundaries: bool, _solid: Option<BoundingBox>) {
            self.mesh_settings(ui, &mut false, false);
        }
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn scalar_names_survive_keyboard_edit_mode() {
        for (internal, boundaries, label) in [
            (false, false, "Background cell size [mm]"),
            (true, false, "Internal-flow cell size [mm]"),
            (true, false, "Wall layers"),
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
        for (boundaries, expected) in [(
            false,
            vec![
                ("Internal-flow cell size [mm]", None),
                ("Wall layers", None),
            ],
        )] {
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
    fn physics(
        ctx: &egui::Context,
        editor: &mut Editor,
        events: Vec<egui::Event>,
    ) -> egui::accesskit::TreeUpdate {
        let mut out = ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| editor.momentum_settings(ui),
        );
        out.textures_delta.clear();
        out.platform_output.accesskit_update.unwrap()
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn momentum_model_choice_publishes_turbulence_inputs() {
        use fluidcraft::internal_flow::Momentum;
        let (ctx, mut editor) = harness();
        let act = |ctx: &egui::Context, editor: &mut Editor, label: &str| {
            let tree = physics(ctx, editor, vec![]);
            let target = node_id(&tree, label);
            physics(
                ctx,
                editor,
                vec![egui::Event::AccessKitActionRequest(
                    egui::accesskit::ActionRequest {
                        action: egui::accesskit::Action::Click,
                        target_tree: egui::accesskit::TreeId::ROOT,
                        target_node: target,
                        data: None,
                    },
                )],
            );
            physics(ctx, editor, vec![]);
            physics(ctx, editor, vec![])
        };
        physics(&ctx, &mut editor, vec![]);
        let tree = physics(&ctx, &mut editor, vec![]);
        node_id(&tree, "Momentum model: Laminar");
        let has = |tree: &egui::accesskit::TreeUpdate, label: &str| {
            tree.nodes.iter().any(|(_, n)| n.label() == Some(label))
        };
        assert!(!has(&tree, "Inlet turbulence intensity [%]"));
        act(&ctx, &mut editor, "Momentum model: Laminar");
        let tree = act(&ctx, &mut editor, "k-omega SST (RAS)");
        assert_eq!(
            editor.setup.internal.as_ref().unwrap().momentum,
            Momentum::KOmegaSst {
                turbulence_intensity: 0.05,
                mixing_length: None
            }
        );
        node_id(&tree, "Momentum model: k-omega SST (RAS)");
        let auto = "Mixing length from the inlet (0.07 × hydraulic diameter)";
        let id = node_id(&tree, auto);
        let node = &tree.nodes.iter().find(|(i, _)| *i == id).unwrap().1;
        assert_eq!(node.toggled(), Some(egui::accesskit::Toggled::True));
        assert!(!has(&tree, "Inlet mixing length [mm]"));
        let tree = act(&ctx, &mut editor, auto);
        assert!(matches!(
            editor.setup.internal.as_ref().unwrap().momentum,
            Momentum::KOmegaSst { mixing_length: Some(l), .. } if l > 0.
        ));
        for (label, min, max) in [
            ("Inlet turbulence intensity [%]", 0.1, 100.),
            ("Inlet mixing length [mm]", 1e-3, 1e3),
        ] {
            let id = node_id(&tree, label);
            let node = &tree.nodes.iter().find(|(i, _)| *i == id).unwrap().1;
            assert_eq!(node.min_numeric_value(), Some(min), "{label}");
            assert_eq!(node.max_numeric_value(), Some(max), "{label}");
            let name = label.split(" [").next().unwrap();
            assert!(
                tree.nodes
                    .iter()
                    .any(|(_, n)| n.role() == egui::accesskit::Role::Label
                        && (n.value() == Some(name) || n.label() == Some(name))),
                "no visible text {name}"
            );
        }
        let tree = act(&ctx, &mut editor, auto);
        assert!(!has(&tree, "Inlet mixing length [mm]"));
    }
    /// Every length field shows and takes the model's unit, with the unit in
    /// its name, and stores metres; no label names a second unit (#148).
    #[cfg(feature = "gui-tests")]
    #[test]
    fn length_fields_show_and_take_the_model_unit_and_store_metres() {
        use egui::accesskit::{Action, ActionData, ActionRequest, TreeId, TreeUpdate};
        type Field = fn(&Editor) -> f64;
        // Stage (0 Flow box, 1 Mesh, 2 Physics), name, internal flow, stored value.
        let fields: [(u8, &str, bool, Field); 6] = [
            (0, "Envelope minimum", false, |e| e.setup.envelope_min[0]),
            (0, "Envelope maximum", false, |e| e.setup.envelope_max[1]),
            (0, "Retained exterior fluid point", false, |e| {
                e.setup.fluid_point[2]
            }),
            (1, "Background cell size", false, |e| e.setup.cell_size),
            (1, "Internal-flow cell size", true, |e| {
                e.setup.internal.as_ref().unwrap().cell_size
            }),
            (2, "Inlet mixing length", true, |e| {
                match e.setup.internal.as_ref().unwrap().momentum {
                    Momentum::KOmegaSst { mixing_length, .. } => mixing_length.unwrap(),
                    _ => unreachable!(),
                }
            }),
        ];
        use fluidcraft::units::{LengthUnit, UnitSystem};
        for unit in [LengthUnit::Millimetre, LengthUnit::Metre, LengthUnit::Inch] {
            for (stage, name, internal, stored) in fields {
                let ctx = solidcraft_ui_kit::test_support::context();
                ctx.enable_accesskit();
                let mut editor = Editor {
                    enabled: true,
                    ..Default::default()
                };
                editor.units.units.system = UnitSystem::from_length(unit);
                if internal {
                    editor.setup.internal = Some(InternalFlow {
                        momentum: Momentum::KOmegaSst {
                            turbulence_intensity: 0.05,
                            mixing_length: Some(0.002),
                        },
                        ..Default::default()
                    });
                }
                let run = |editor: &mut Editor, events| -> TreeUpdate {
                    let mut out = ctx.run_ui(
                        egui::RawInput {
                            events,
                            ..Default::default()
                        },
                        |ui| match stage {
                            0 => {
                                editor.flow_box(ui, None);
                            }
                            1 => editor.mesh_settings(ui, &mut false, false),
                            _ => editor.momentum_settings(ui),
                        },
                    );
                    out.textures_delta.clear();
                    out.platform_output.accesskit_update.unwrap()
                };
                run(&mut editor, vec![]);
                let tree = run(&mut editor, vec![]);
                let label = format!("{name} [{}]", unit.symbol());
                let control = if stage == 0 {
                    format!("{label} x: ")
                } else {
                    label.clone()
                };
                let control = match stage {
                    0 if name == "Envelope maximum" => format!("{label} y: "),
                    0 if name == "Retained exterior fluid point" => format!("{label} z: "),
                    _ => control,
                };
                // Labels name only the selected unit.
                for (_, n) in &tree.nodes {
                    for text in [n.label(), n.value()].into_iter().flatten() {
                        if unit != LengthUnit::Metre {
                            assert!(!text.contains("[m]"), "{unit:?}: {text}");
                        }
                        assert!(!text.contains(" m)"), "{unit:?}: {text}");
                    }
                }
                // The visible name, then the value's own unit selector.
                assert!(
                    tree.nodes
                        .iter()
                        .any(|(_, n)| n.role() == egui::accesskit::Role::Label
                            && (n.value() == Some(name) || n.label() == Some(name))),
                    "{unit:?}: no visible {name}"
                );
                let selector = format!("{name} unit: {}", unit.symbol());
                assert!(
                    tree.nodes
                        .iter()
                        .any(|(_, n)| n.label() == Some(selector.as_str())),
                    "{unit:?}: no {selector}"
                );
                let id = node_id(&tree, &control);
                let node = &tree.nodes.iter().find(|(i, _)| *i == id).unwrap().1;
                let shown = node.numeric_value().unwrap();
                let close = |a: f64, b: f64| (a - b).abs() <= 1e-9 * b.abs().max(1e-9);
                assert!(
                    close(shown, unit.from_metres(stored(&editor))),
                    "{unit:?} {control}: shows {shown}"
                );
                // A typed value is in the unit and is stored in metres. It is
                // a multiple of every field's step, so a step adds exactly one.
                let typed = 3. * unit.step(0.01);
                run(
                    &mut editor,
                    vec![egui::Event::AccessKitActionRequest(ActionRequest {
                        action: Action::SetValue,
                        target_tree: TreeId::ROOT,
                        target_node: id,
                        data: Some(ActionData::NumericValue(typed)),
                    })],
                );
                assert!(
                    close(stored(&editor), unit.to_metres(typed)),
                    "{unit:?} {control}: stored {}",
                    stored(&editor)
                );
                // A step is a round value in the unit.
                run(
                    &mut editor,
                    vec![egui::Event::AccessKitActionRequest(ActionRequest {
                        action: Action::Increment,
                        target_tree: TreeId::ROOT,
                        target_node: id,
                        data: None,
                    })],
                );
                let step = unit.from_metres(stored(&editor)) - typed;
                let decade = step.log10();
                assert!(
                    step > 0. && (decade - decade.round()).abs() < 1e-6,
                    "{unit:?} {control}: step {step}"
                );
            }
        }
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
    #[test]
    fn visible_labels_match_names_and_ranges_are_published() {
        let (ctx, mut editor) = harness();
        for (boundaries, controls) in [(
            false,
            vec![
                ("Internal-flow cell size [mm]", Some(1e-2), Some(1e2)),
                ("Wall layers", Some(0.), Some(20.)),
            ],
        )] {
            frame(&ctx, &mut editor, boundaries, vec![]);
            let tree = frame(&ctx, &mut editor, boundaries, vec![]);
            for (label, min, max) in controls {
                // A value with a unit selector shows its name, and the
                // selector its unit; the control's name has both.
                let visible = |text: &str| {
                    tree.nodes.iter().any(|(_, n)| {
                        n.role() == egui::accesskit::Role::Label
                            && (n.value() == Some(text) || n.label() == Some(text))
                    })
                };
                let name = label.split(" [").next().unwrap();
                assert!(visible(label) || visible(name), "no visible text {label}");
                let id = node_id(&tree, label);
                let node = &tree.nodes.iter().find(|(i, _)| *i == id).unwrap().1;
                if min.is_some() {
                    assert_eq!(node.min_numeric_value(), min, "{label}");
                    assert_eq!(node.max_numeric_value(), max, "{label}");
                }
            }
        }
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
    /// A document saved with refinement regions (#130) opens with them and
    /// saves them again, though the app can't edit them yet.
    #[test]
    fn refinement_regions_survive_open_and_save() {
        let region = fluidcraft::domain::RefinementRegion::Box {
            name: "wake".into(),
            min: [0.2, 0.2, 0.2],
            max: [0.6, 0.4, 0.4],
            cell_size: 0.05,
        };
        let metadata = serde_json::json!({
            "domain_enabled": true,
            "domain_setup": {"refinement_regions": [region]},
        });
        let restored = Editor::from_metadata(&metadata).unwrap();
        assert_eq!(
            restored.setup.refinement_regions,
            std::slice::from_ref(&region)
        );
        assert_eq!(
            restored.metadata_value()["refinement_regions"],
            serde_json::json!([region])
        );
        for bad in [
            serde_json::json!({"domain_setup":{"refinement_regions":{"wake":1}}}),
            serde_json::json!({"domain_setup":{"refinement_regions":[{"name":"wake","shape":"cone"}]}}),
        ] {
            assert!(Editor::from_metadata(&bad).is_err(), "{bad}");
        }
    }
    /// Without Set the External volume, the External volume dialog says the
    /// box is generated and sends the faces' conditions to Boundary
    /// conditions (#182), where they are listed and set.
    #[test]
    fn the_generated_box_points_to_its_faces_conditions() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut editor = Editor::default();
        let mut texts = Vec::new();
        for _ in 0..2 {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                editor.flow_box(ui, None);
            });
            out.textures_delta.clear();
            let tree = out.platform_output.accesskit_update.unwrap();
            texts = (tree.nodes.iter())
                .filter_map(|(_, n)| n.label().or(n.value()).map(str::to_owned))
                .collect::<Vec<_>>();
        }
        assert!(texts.iter().any(|t| t == GENERATED_TEXT), "{texts:?}");
        assert!(!texts.iter().any(|t| t.contains("walls")), "{texts:?}");
    }
    /// A document saved with #159's outer faces opens with them on the
    /// faces they name, and saves every face in `faces`; one saved before
    /// them opens with the new study's faces (docs/adr/0026). A face or
    /// side group that can't be read is refused (#182).
    #[test]
    fn older_outer_faces_open_on_their_faces_and_save_as_faces() {
        use fluidcraft::domain::{ExternalFaces, Face};
        let metadata = serde_json::json!({
            "domain_enabled": true,
            "domain_setup": {"cell_size": 0.05, "outer_faces": {"lower": "wall"}},
        });
        let restored = Editor::from_metadata(&metadata).unwrap();
        let mut faces = ExternalFaces::default();
        faces.set(Face::YMin, Boundary::Wall {});
        assert_eq!(restored.setup.faces, faces);
        let saved = restored.metadata_value();
        assert_eq!(saved["faces"]["y-min"], serde_json::json!({"type": "wall"}));
        assert_eq!(saved.get("outer_faces"), None, "{saved}");
        let older =
            serde_json::json!({"domain_enabled": true, "domain_setup": {"cell_size": 0.05}});
        let older = Editor::from_metadata(&older).unwrap();
        assert_eq!(older.setup.faces, ExternalFaces::default());
        // Internal flow keeps them for a switch back to External flow.
        let mut internal = older;
        internal.setup.internal = Some(InternalFlow::default());
        internal.setup.faces.set(Face::ZMin, Boundary::Wall {});
        let saved = internal.metadata_value();
        assert_eq!(saved["faces"]["z-min"], serde_json::json!({"type": "wall"}));
        assert_eq!(
            Editor::from_metadata(
                &serde_json::json!({"domain_enabled": true, "domain_setup": saved})
            )
            .unwrap()
            .setup
            .faces,
            internal.setup.faces
        );
        for bad in [
            serde_json::json!({"domain_setup":{"outer_faces":{"inlet":"wall"}}}),
            serde_json::json!({"domain_setup":{"outer_faces":{"lower":"symmetry"}}}),
            serde_json::json!({"domain_setup":{"faces":{"front":{"type":"wall"}}}}),
            serde_json::json!({"domain_setup":{"faces":{"z-min":{"type":"door"}}}}),
        ] {
            assert!(Editor::from_metadata(&bad).is_err(), "{bad}");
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
