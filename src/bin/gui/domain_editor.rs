//! Native controls for the shared engine contract: the Flow box (Geometry
//! stage), boundary conditions and mesh settings. Edits apply to the open case.
use super::unit_fields::{self, FieldUnits, Spec};
use eframe::egui;
use fluidcraft::{
    domain::Setup,
    internal_flow::{Boundary, InternalFlow, Momentum, Profile},
    meshing::BoundingBox,
    units::Quantity,
};
const VELOCITY: &str = "Velocity";
const VOLUME_FLOW: &str = "Volume flow rate";
const MASS_FLOW: &str = "Mass flow rate";
const PRESSURE: &str = "Pressure";
const SLIP: &str = "Slip/Symmetry";
const WALL: &str = "No-slip wall";
const CONSTANT: &str = "Constant";
const FULLY_DEVELOPED: &str = "Fully developed";
const GAGE: &str = "Gage";
const ABSOLUTE: &str = "Absolute";
const STATIC: &str = "Static";
const TOTAL: &str = "Total";
/// The External flow outlet's pressure field: its name and unit key.
pub(super) const OUTLET_PRESSURE: &str = "Outlet gage pressure";
pub(super) const OUTLET_PRESSURE_KEY: &str = "outlet_pressure";
/// What every outlet pressure is (CONTEXT.md, **Environment**).
const GAGE_NOTE: &str = "Outlet pressures are static gage pressures, relative to the Environment pressure (Materials → Edit scenario environment).";

/// The unit key of the outlet pressure field of Internal flow region `name`.
pub(super) fn outlet_pressure_key(name: &str) -> String {
    format!("{OUTLET_PRESSURE_KEY}:{name}")
}

/// An outlet's gage pressure field (#171): Pa stored, shown in its unit.
fn outlet_pressure<'a>(name: &'a str, key: &'a str) -> Spec<'a> {
    Spec {
        name,
        key,
        quantity: Quantity::Pressure,
        range: None,
        speed: 1.0,
        precision: 0.001,
    }
}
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
    /// The internal-flow settings kept while External flow is selected.
    pub fn internal_draft(&self) -> Option<&InternalFlow> {
        self.internal_draft.as_ref()
    }
    /// Change length units: put back the kept internal-flow settings a
    /// resize set or replaced.
    pub fn set_internal_draft(&mut self, draft: Option<InternalFlow>) {
        self.internal_draft = draft;
    }
    /// The outlet pressure fields the setup uses, each with its unit key
    /// and value in Pa: the flow box outlet (External flow, Set the flow
    /// box) or each Internal flow pressure outlet.
    pub(super) fn outlet_pressures(&self) -> Vec<(String, f64)> {
        if !self.enabled {
            return Vec::new();
        }
        match &self.setup.internal {
            None => vec![(
                OUTLET_PRESSURE_KEY.to_owned(),
                self.setup.outlet_pressure_pa,
            )],
            Some(flow) => (flow.boundaries.iter())
                .filter_map(|(name, boundary)| match boundary {
                    Boundary::PressureOutlet { pressure_pa, .. } => {
                        Some((outlet_pressure_key(name), *pressure_pa))
                    }
                    _ => None,
                })
                .collect(),
        }
    }
    /// Each Internal flow volume flow rate field, with its unit key and
    /// value in m³/s (#174: its default unit follows the fluid).
    pub(super) fn volume_flows(&self) -> Vec<(String, f64)> {
        match (&self.setup.internal, self.enabled) {
            (Some(flow), true) => (flow.boundaries.iter())
                .filter_map(|(name, boundary)| match boundary {
                    Boundary::VolumeFlowRate {
                        volume_flow_m3_s, ..
                    } => Some((volume_flow_key(name), *volume_flow_m3_s)),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// A mass flow rate is set: the case needs the fluid's density.
    pub(super) fn has_mass_flow(&self) -> bool {
        self.enabled
            && (self.setup.internal.iter())
                .flat_map(|f| f.boundaries.values())
                .any(|b| matches!(b, Boundary::MassFlowRate { .. }))
    }

    pub fn selected(&self) -> Option<Setup> {
        self.enabled.then(|| self.setup.clone())
    }
    /// Whether the case is an internal-flow case.
    pub fn internal(&self) -> bool {
        self.enabled && self.setup.internal.is_some()
    }
    pub fn valid(&self, solid: Option<BoundingBox>) -> bool {
        !self.enabled || self.setup.validate(solid).is_ok()
    }
    /// Geometry stage, External flow: the Flow box around the part.
    /// The flow box's controls; returns its first control, where a dialog
    /// holding them puts focus first.
    pub fn flow_box(&mut self, ui: &mut egui::Ui, solid: Option<BoundingBox>) -> egui::Id {
        ui.label("Flow box");
        let first = ui.checkbox(&mut self.enabled, "Set the flow box").id;
        if !self.enabled {
            ui.label(
                "The baseline box: inlet at x-min, outlet at x-max, walls on the other faces.",
            );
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
                let margin = s.max_extent() * 0.5;
                self.setup.envelope_min = s.min.map(|v| v - margin);
                self.setup.envelope_max = s.max.map(|v| v + margin);
                self.setup.fluid_point = s.min.map(|v| v - margin * 0.5);
                self.setup.cell_size = s.max_extent() / 10.;
            }
        }
        self.problem(ui, solid);
        first
    }

    /// Boundary conditions stage: the condition on each region named on the
    /// Geometry stage (Internal flow), or on the flow box's faces (External).
    pub fn boundary_conditions(&mut self, ui: &mut egui::Ui, solid: Option<BoundingBox>) {
        if let Some(flow) = &mut self.setup.internal {
            if flow.boundaries.is_empty() {
                ui.label("No boundary regions yet. Name the faces of the model in Geometry (for example inlet, outlet, wall).");
                return;
            }
            if !self.regions.is_empty() {
                ui.label(format!(
                    "Regions named in Geometry: {}. Types are guessed from the names; check each one.",
                    self.regions.join(", ")
                ));
            }
            boundary_table(ui, flow, &mut self.units);
        } else if self.enabled {
            ui.label("inlet = x-min: fixed velocity, pressure zeroGradient");
            self.units.vector(
                ui,
                &Spec {
                    name: "Inlet velocity",
                    key: "inlet_velocity",
                    quantity: Quantity::Velocity,
                    range: None,
                    speed: 0.01,
                    precision: 1e-6,
                },
                &mut self.setup.inlet_velocity,
            );
            ui.label("outlet = x-max: velocity zeroGradient, fixed static gage pressure");
            self.units.value(
                ui,
                &outlet_pressure(OUTLET_PRESSURE, OUTLET_PRESSURE_KEY),
                &mut self.setup.outlet_pressure_pa,
            );
            ui.label(GAGE_NOTE);
            ui.label("lowerWall = y-min; upperWall = y-max; sideWalls = both z faces; any solid surface = wall. All use noSlip velocity / zeroGradient pressure. Other patch roles are unsupported.");
        } else {
            ui.label("The baseline box: velocity inlet at x-min, pressure outlet at x-max, no-slip walls elsewhere and on the part. To set the inlet velocity and outlet pressure, choose Set the flow box in Geometry.");
        }
        self.problem(ui, solid);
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
            number(ui, "Wall layers", &mut flow.wall_layers, Some(0..=10), 1.0);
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
                "Cell size: the baseline box's. Choose Set the flow box in Geometry to set it.",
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
    pub fn set_internal(&mut self, internal: bool) {
        if internal {
            // Internal flow is always an explicit setup.
            self.enabled = true;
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
/// The condition types the table offers, in order (docs/adr/0010).
pub(super) const TYPES: [&str; 6] = [VELOCITY, VOLUME_FLOW, MASS_FLOW, PRESSURE, SLIP, WALL];
/// A volume flow rate starts at 0.1 L/s.
pub(super) const VOLUME_FLOW_START: f64 = 1e-4;
/// A mass flow rate starts at 0.1 kg/s.
const MASS_FLOW_START: f64 = 0.1;

/// The condition a type name starts as.
fn start(kind: &str) -> Boundary {
    match kind {
        VELOCITY => Boundary::velocity(0.1),
        VOLUME_FLOW => Boundary::VolumeFlowRate {
            volume_flow_m3_s: VOLUME_FLOW_START,
            profile: Profile::Constant,
            reverse: false,
        },
        MASS_FLOW => Boundary::MassFlowRate {
            mass_flow_kg_s: MASS_FLOW_START,
            reverse: false,
        },
        PRESSURE => Boundary::pressure(0.),
        SLIP => Boundary::Slip {},
        _ => Boundary::Wall {},
    }
}

/// The unit key of the volume flow field of region `name`.
pub(super) fn volume_flow_key(name: &str) -> String {
    format!("volume_flow:{name}")
}

/// Region → boundary condition table for internal flow: one row per region
/// named on the Geometry stage, each with its type, its value and its
/// options (docs/adr/0010).
fn boundary_table(ui: &mut egui::Ui, flow: &mut InternalFlow, units: &mut FieldUnits) {
    ui.label("Each named region becomes a patch. Velocity and flow rates are positive into the fluid; Reverse makes the flow leave. Fully developed: the value is the mean over a flat surface. Pressure: Static fixes the pressure on the surface whichever way the flow crosses it; Total is the pressure of still fluid outside it, for openings. Slip/Symmetry: no friction. No-slip wall: insulated wall.");
    ui.label(GAGE_NOTE);
    let types = TYPES.map(String::from);
    // Each region stacks its type, value and options, so the table fits a
    // narrow task pane; Tab order follows.
    for (name, boundary) in flow.boundaries.iter_mut() {
        ui.separator();
        let mut kind = boundary.label().to_string();
        let label = format!("Boundary type for {name}");
        if super::accessibility::combo(ui, &label, &mut kind, &types) {
            *boundary = start(&kind);
        }
        let profile_combo = |ui: &mut egui::Ui, profile: &mut Profile| {
            let items = [CONSTANT, FULLY_DEVELOPED].map(String::from);
            let mut shown = match profile {
                Profile::Constant => CONSTANT,
                Profile::FullyDeveloped => FULLY_DEVELOPED,
            }
            .to_owned();
            if super::accessibility::combo(ui, &format!("Profile for {name}"), &mut shown, &items) {
                *profile = if shown == FULLY_DEVELOPED {
                    Profile::FullyDeveloped
                } else {
                    Profile::Constant
                };
            }
        };
        let reverse_box = |ui: &mut egui::Ui, reverse: &mut bool| {
            ui.checkbox(reverse, format!("Reverse: flow leaves through {name}"));
        };
        match boundary {
            Boundary::VelocityInlet {
                speed,
                profile,
                reverse,
            } => {
                let label = format!("Velocity for {name}");
                let key = format!("inlet_speed:{name}");
                units.value(
                    ui,
                    &Spec {
                        name: &label,
                        key: &key,
                        quantity: Quantity::Velocity,
                        range: Some(1e-4..=100.),
                        speed: 0.01,
                        precision: 1e-6,
                    },
                    speed,
                );
                profile_combo(ui, profile);
                reverse_box(ui, reverse);
            }
            Boundary::VolumeFlowRate {
                volume_flow_m3_s,
                profile,
                reverse,
            } => {
                let label = format!("Volume flow rate for {name}");
                let key = volume_flow_key(name);
                units.value(
                    ui,
                    &Spec {
                        name: &label,
                        key: &key,
                        quantity: Quantity::VolumeFlow,
                        range: Some(1e-12..=1e3),
                        speed: 1e-5,
                        precision: 1e-9,
                    },
                    volume_flow_m3_s,
                );
                profile_combo(ui, profile);
                reverse_box(ui, reverse);
            }
            Boundary::MassFlowRate {
                mass_flow_kg_s,
                reverse,
            } => {
                let label = format!("Mass flow rate for {name}");
                let key = format!("mass_flow:{name}");
                units.value(
                    ui,
                    &Spec {
                        name: &label,
                        key: &key,
                        quantity: Quantity::MassFlow,
                        range: Some(1e-12..=1e6),
                        speed: 1e-3,
                        precision: 1e-9,
                    },
                    mass_flow_kg_s,
                );
                reverse_box(ui, reverse);
            }
            Boundary::PressureOutlet {
                pressure_pa,
                absolute,
                total,
            } => {
                let kinds = [GAGE, ABSOLUTE].map(String::from);
                let mut shown = if *absolute { ABSOLUTE } else { GAGE }.to_owned();
                if super::accessibility::combo(
                    ui,
                    &format!("Gage or absolute for {name}"),
                    &mut shown,
                    &kinds,
                ) {
                    *absolute = shown == ABSOLUTE;
                }
                let kinds = [STATIC, TOTAL].map(String::from);
                let mut shown = if *total { TOTAL } else { STATIC }.to_owned();
                if super::accessibility::combo(
                    ui,
                    &format!("Static or total for {name}"),
                    &mut shown,
                    &kinds,
                ) {
                    *total = shown == TOTAL;
                }
                let label = if *absolute {
                    format!("Outlet absolute pressure for {name}")
                } else {
                    format!("{OUTLET_PRESSURE} for {name}")
                };
                let key = outlet_pressure_key(name);
                units.value(ui, &outlet_pressure(&label, &key), pressure_pa);
            }
            Boundary::Slip {} | Boundary::Wall {} => {}
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "gui-tests")]
    impl Editor {
        /// Boundary conditions stage, or (`boundaries` false) the Mesh stage.
        fn show(&mut self, ui: &mut egui::Ui, boundaries: bool, solid: Option<BoundingBox>) {
            if boundaries {
                self.boundary_conditions(ui, solid);
            } else {
                self.mesh_settings(ui, &mut false, false);
            }
        }
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn scalar_names_survive_keyboard_edit_mode() {
        for (internal, boundaries, label) in [
            (false, true, "Outlet gage pressure [Pa]"),
            (false, false, "Background cell size [mm]"),
            (true, false, "Internal-flow cell size [mm]"),
            (true, false, "Wall layers"),
            (true, true, "Velocity for inlet [m/s]"),
            (true, true, "Outlet gage pressure for outlet [Pa]"),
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
                    ("Internal-flow cell size [mm]", None),
                    ("Wall layers", None),
                ],
            ),
            (
                true,
                vec![
                    ("Boundary type for inlet: Velocity", Some("Velocity")),
                    ("Boundary type for outlet: Pressure", Some("Pressure")),
                    ("Boundary type for wall: No-slip wall", Some("No-slip wall")),
                    ("Velocity for inlet [m/s]", None),
                    ("Outlet gage pressure for outlet [Pa]", None),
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
                    n.label() == Some("Velocity for inlet [m/s]") && n.numeric_value() == Some(0.1)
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
    /// Boundary conditions apply to the regions named on the Geometry
    /// stage: there is no second region table to add or remove regions in.
    #[cfg(feature = "gui-tests")]
    #[test]
    fn boundary_conditions_list_only_the_regions_named_on_geometry() {
        let (ctx, mut editor) = harness();
        editor.import_regions(&["inlet".into(), "outlet".into(), "wall".into()]);
        frame(&ctx, &mut editor, true, vec![]);
        let tree = frame(&ctx, &mut editor, true, vec![]);
        let labels: Vec<&str> = tree
            .nodes
            .iter()
            .flat_map(|(_, n)| [n.label(), n.value()])
            .flatten()
            .collect();
        for gone in [
            "Add region",
            "New region name",
            "Remove inlet",
            "Remove wall",
        ] {
            assert!(!labels.contains(&gone), "{gone} in {labels:?}");
        }
        assert!(labels
            .iter()
            .any(|l| l.starts_with("Regions named in Geometry: inlet, outlet, wall.")));
        // No named regions: the stage says where they are named.
        editor.setup.internal.as_mut().unwrap().boundaries.clear();
        frame(&ctx, &mut editor, true, vec![]);
        let tree = frame(&ctx, &mut editor, true, vec![]);
        assert!(tree.nodes.iter().any(|(_, n)| [n.label(), n.value()]
            .into_iter()
            .flatten()
            .any(|l| l.starts_with("No boundary regions yet. Name the faces"))));
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn visible_labels_match_names_and_ranges_are_published() {
        let (ctx, mut editor) = harness();
        for (boundaries, controls) in [
            (
                false,
                vec![
                    ("Internal-flow cell size [mm]", Some(1e-2), Some(1e2)),
                    ("Wall layers", Some(0.), Some(10.)),
                ],
            ),
            (
                true,
                vec![
                    ("Velocity for inlet [m/s]", Some(1e-4), Some(100.)),
                    ("Outlet gage pressure for outlet [Pa]", None, None),
                ],
            ),
        ] {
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
        assert!(checked >= 5, "{checked}");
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
