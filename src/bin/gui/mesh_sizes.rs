//! Mesh sizing (#29, #28, docs/adr/0012, CONTEXT.md **Mesh sizing**):
//! the Mesh branch has no task pane. Its right-click menu (and the Ribbon's
//! Mesh) holds **Mesh sizes…**, **Autosize**, **Generate
//! mesh** and **Remove all**. The **Mesh sizes** dialog shows each surface
//! with its size in the study's length unit: Automatic sizing (Autosize,
//! then a **Size adjustment** of the ticked surfaces with Apply changes,
//! Cancel and Use uniform) or Manual sizing (a size typed per surface);
//! the approximate cell count; and the **Wall layers** (number, Layer
//! factor, Layer gradation). External flow's background cell size and
//! boundary layers are set in the same dialog; there, Autosize sizes the
//! External volume's cells from the model as Fit to model does, without
//! moving the box (#220), and Remove all is not offered: External flow
//! has no surface sizes.
//!
//! Autosize, Remove all and the dialog's Apply are the named commands
//! "Autosize", "Remove all mesh sizes" and "Edit mesh sizes" (ADR 0015).
//! Generate mesh, and Solve while there is no mesh yet, run Autosize first
//! when no size is set.
use super::*;
use fluidcraft::internal_flow::{FluidRegion, InternalFlow, AUTO_LAYER_GRADATION};
use fluidcraft::mesh_sizing;
use fluidcraft::units::Quantity;
use std::collections::BTreeMap;
use unit_fields::Spec;

/// The Mesh branch's menu items.
pub(super) const MESH_SIZES_ITEM: &str = "Mesh sizes…";
pub(super) const AUTOSIZE_ITEM: &str = "Autosize";
pub(super) const GENERATE_ITEM: &str = "Generate mesh";
pub(super) const REMOVE_ALL_ITEM: &str = "Remove all";
/// The menu actions.
pub(super) mod action {
    pub(in super::super) const MESH_SIZES: &str = "mesh_sizes";
    pub(in super::super) const AUTOSIZE: &str = "autosize";
    pub(in super::super) const GENERATE: &str = "generate_mesh";
    pub(in super::super) const REMOVE_ALL: &str = "remove_all_sizes";
}
/// The dialog's sizing types (CONTEXT.md **Mesh sizing**).
const AUTOMATIC: &str = "Automatic";
const MANUAL: &str = "Manual";
/// Layer gradation's choices: Auto (1.2) or a value.
const GRADATION_AUTO: &str = "Auto (1.2)";
const GRADATION_SET: &str = "Set";
/// What Autosize does, in the dialog.
const ABOUT_AUTOSIZE: &str = "Autosize sizes every surface from the geometry: 20 cells across each opening, the walls as fine as the finest opening.";
/// What a Size adjustment does, in the dialog.
const ABOUT_ADJUSTMENT: &str = "Size adjustment: below 1 finer, above 1 coarser, for the ticked surfaces. The mesh is refined in halving steps, so a factor is rounded to the nearest step.";
/// What Manual sizing does, in the dialog.
const ABOUT_MANUAL: &str = "Manual: type each surface's size. Where sizes meet, the smallest wins; the largest is the cell size away from the surfaces.";
/// Said where a size is not set.
const NOT_SIZED: &str = "Not sized: Autosize runs before the mesh is generated.";
/// The unit key of the surface sizes and of the internal-flow background.
pub(super) const SIZE_KEY: &str = "mesh_size";
/// The unit key of External flow's background cell size.
const CELL_SIZE_KEY: &str = "cell_size";
/// The Size adjustment slider's range (typed values may go beyond it).
const SLIDER: std::ops::RangeInclusive<f64> = 0.2..=5.0;

/// Internal flow's mesh sizing, as the commands change it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct InternalSizing {
    pub(super) cell_size: f64,
    pub(super) sizes: BTreeMap<String, f64>,
    pub(super) manual: bool,
    pub(super) wall_layers: u32,
    pub(super) layer_factor: f64,
    pub(super) layer_gradation: Option<f64>,
}

impl InternalSizing {
    fn of(flow: &InternalFlow) -> Self {
        Self {
            cell_size: flow.cell_size,
            sizes: flow.sizes.clone(),
            manual: flow.manual_sizes,
            wall_layers: flow.wall_layers,
            layer_factor: flow.layer_factor,
            layer_gradation: flow.layer_gradation,
        }
    }
    fn put(&self, flow: &mut InternalFlow) {
        flow.cell_size = self.cell_size;
        flow.sizes = self.sizes.clone();
        flow.manual_sizes = self.manual;
        flow.wall_layers = self.wall_layers;
        flow.layer_factor = self.layer_factor;
        flow.layer_gradation = self.layer_gradation;
    }
    /// These sizes on `flow`'s settings, for the checks and the estimate.
    fn on(&self, flow: &InternalFlow) -> InternalFlow {
        let mut flow = flow.clone();
        self.put(&mut flow);
        flow
    }
}

/// Every mesh setting the Mesh branch changes.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct MeshState {
    /// Internal flow's (None with no internal-flow settings).
    pub(super) internal: Option<InternalSizing>,
    /// External flow's background cell size, metres.
    pub(super) cell_size: f64,
    /// External flow's boundary layers.
    pub(super) layers: bool,
    /// Whether the External volume is explicit (#169): an External flow
    /// cell size edit makes it so, and Undo and Redo keep it.
    pub(super) enabled: bool,
}

/// The Mesh sizes dialog's state.
#[derive(Clone, Debug)]
pub(super) struct MeshDialog {
    pub(super) draft: MeshState,
    /// The surfaces ticked for a Size adjustment or Use uniform.
    pub(super) chosen: Vec<String>,
    /// The Size adjustment on the slider; 1 is none.
    pub(super) adjustment: f64,
    /// The Fluid region in metres, read when the dialog opened (for
    /// Autosize and the cell count), or why it could not be.
    surface: Result<std::sync::Arc<FluidRegion>, String>,
    first: bool,
    back: Option<egui::Id>,
}

/// A count of cells to three significant figures with thousands
/// separators: "265,000".
pub(super) fn cells_text(cells: f64) -> String {
    if !(cells.is_finite() && cells >= 1.0) {
        return "0".into();
    }
    let digits = cells.log10().floor() as i32;
    let step = 10f64.powi((digits - 2).max(0));
    let rounded = ((cells / step).round() * step) as u64;
    let text = rounded.to_string();
    let mut out = String::new();
    for (i, c) in text.chars().enumerate() {
        if i > 0 && (text.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

impl Workspace {
    /// The mesh settings now.
    pub(super) fn mesh_state(&self) -> MeshState {
        MeshState {
            internal: (self.domain.setup.internal.as_ref()).map(InternalSizing::of),
            cell_size: self.domain.setup.cell_size,
            layers: self.layers,
            enabled: self.domain.enabled,
        }
    }

    /// Put back mesh settings `state` (the commands, Undo and Redo).
    pub(super) fn put_mesh(&mut self, state: &MeshState) {
        if let (Some(flow), Some(sizing)) = (&mut self.domain.setup.internal, &state.internal) {
            sizing.put(flow);
        }
        self.domain.setup.cell_size = state.cell_size;
        self.layers = state.layers;
        self.domain.enabled = state.enabled;
    }

    /// A length in the mesh sizes' unit: "0.5 mm".
    pub(super) fn size_text(&self, metres: f64) -> String {
        let unit = self.field_unit(SIZE_KEY, Quantity::Length);
        initial_conditions::short(unit.format(metres, 3))
    }

    /// What Undo and Redo say mesh settings `state` are.
    pub(super) fn describe_mesh(&self, state: &MeshState) -> String {
        match &state.internal {
            Some(sizing) if self.domain.internal() => {
                let sizes = if sizing.sizes.is_empty() {
                    NOT_SIZED.to_string()
                } else {
                    let listed: Vec<String> = (sizing.sizes.iter())
                        .map(|(name, size)| format!("{name} {}", self.size_text(*size)))
                        .collect();
                    format!("Mesh sizes: {}.", listed.join(", "))
                };
                format!("{sizes} {}", self.layers_text(sizing))
            }
            _ => format!(
                "Cell size {}; boundary layers {}.",
                self.size_text(state.cell_size),
                if state.layers { "on" } else { "off" }
            ),
        }
    }

    /// "Wall layers: 3, Layer factor 0.45, Layer gradation Auto (1.2)."
    fn layers_text(&self, sizing: &InternalSizing) -> String {
        if sizing.wall_layers == 0 {
            return "Wall layers: off.".into();
        }
        let gradation = match sizing.layer_gradation {
            None => GRADATION_AUTO.to_string(),
            Some(g) => format!("{g}"),
        };
        format!(
            "Wall layers: {}, Layer factor {}, Layer gradation {gradation}.",
            sizing.wall_layers, sizing.layer_factor
        )
    }

    /// The Mesh branch's inline text: the size range, or that nothing is
    /// sized yet; External flow's background cell size.
    pub(super) fn mesh_settings_text(&self) -> String {
        match &self.domain.setup.internal {
            Some(flow) if self.domain.internal() => {
                let low = flow.sizes.values().copied().fold(f64::INFINITY, f64::min);
                let high = flow.sizes.values().copied().fold(0.0, f64::max);
                if flow.sizes.is_empty() {
                    "Not sized".into()
                } else if (high - low).abs() <= high * 1e-9 {
                    format!("Sized {}", self.size_text(high))
                } else {
                    format!("Sized {} to {}", self.size_text(low), self.size_text(high))
                }
            }
            _ => format!("Cell size {}", self.size_text(self.domain.setup.cell_size)),
        }
    }

    /// The Fluid region of the previewed model, in metres: a STEP model's
    /// faces by their names, or the named-region STL.
    pub(super) fn fluid_surface(&self) -> anyhow::Result<FluidRegion> {
        anyhow::ensure!(
            !self.geometry.is_empty() && self.preview_ready(),
            "Import and preview a model in Geometry first."
        );
        let surface = match &self.step_faces {
            Some(faces) => fluidcraft::step_faces::named_region(&faces.faces, &self.face_names)?,
            None => {
                let staged = (self.preview_source.as_ref())
                    .map(|s| s.staged.clone())
                    .ok_or_else(|| anyhow::anyhow!("The geometry preview is missing."))?;
                FluidRegion::read(&staged)?
            }
        };
        surface.scaled(f64::from(self.scale))
    }

    /// Internal flow's settings with Autosize's sizes, or why not.
    fn autosized(&self) -> Result<InternalSizing, String> {
        let flow = (self.domain.setup.internal.as_ref())
            .filter(|_| self.domain.internal())
            .ok_or("Autosize can't read Internal flow's settings.")?;
        let surface = self.fluid_surface().map_err(|e| e.to_string())?;
        let sized = flow.autosized(&surface, 1.0).map_err(|e| e.to_string())?;
        let mut sizing = InternalSizing::of(&sized);
        sizing.manual = false;
        Ok(sizing)
    }

    /// The named command Autosize. False, with the reason said, when it
    /// can't run or changes nothing.
    pub(super) fn autosize(&mut self) -> bool {
        if !self.case_editable() {
            self.announce_unavailable("Autosize");
            return false;
        }
        if !self.domain.internal() {
            return self.autosize_external();
        }
        let sizing = match self.autosized() {
            Ok(sizing) => sizing,
            Err(why) => {
                self.status = why;
                return false;
            }
        };
        let mut state = self.mesh_state();
        state.internal = Some(sizing);
        let changed = self.execute(commands::AUTOSIZE, commands::Change::Mesh(Box::new(state)));
        self.status = format!("Autosize: {}", self.describe_mesh(&self.mesh_state()));
        changed
    }

    /// Autosize in External flow (#220): the External volume's cell size
    /// and Fit's refinement region near the model from the model's size
    /// ([`fluidcraft::external_volume::autosize`]), the box left where it
    /// is. Like a cell size typed in Mesh sizes, it makes the box explicit
    /// (#169).
    fn autosize_external(&mut self) -> bool {
        let Some(model) = self.preview_bounds() else {
            self.status = "Import and preview a model in Geometry first.".into();
            return false;
        };
        self.commit_drafts();
        let mut sized = self.domain.setup.clone();
        fluidcraft::external_volume::autosize(&mut sized, &model);
        let mut after = self.volume_state();
        after.enabled = true;
        after.size = commands::VolumeSize::of(&sized);
        let changed = self.execute(commands::AUTOSIZE, commands::Change::Volume(after));
        let unit = self.field_unit(CELL_SIZE_KEY, Quantity::Length);
        self.status = fluidcraft::external_volume::autosized_text(&self.domain.setup, unit);
        if let Some(warning) = self.domain.cell_warning(Some(model)) {
            self.status = format!("{} {warning}", self.status);
        }
        changed
    }

    /// Internal flow with no size set: the mesh is generated after Autosize.
    pub(super) fn needs_autosize(&self) -> bool {
        self.domain.internal()
            && (self.domain.setup.internal.as_ref()).is_some_and(|f| f.sizes.is_empty())
    }

    /// The named command Remove all mesh sizes.
    pub(super) fn remove_all_sizes(&mut self) -> bool {
        if !self.domain.internal() {
            self.status = "External flow has no surface sizes to remove.".into();
            return false;
        }
        let mut state = self.mesh_state();
        let Some(sizing) = state.internal.as_mut().filter(|s| !s.sizes.is_empty()) else {
            self.status = "No mesh size is set.".into();
            return false;
        };
        sizing.sizes.clear();
        sizing.manual = false;
        let removed = self.execute(
            commands::REMOVE_ALL_SIZES,
            commands::Change::Mesh(Box::new(state)),
        );
        if removed {
            self.status = format!("Mesh sizes removed. {NOT_SIZED}");
        }
        removed
    }

    /// The Mesh branch's right-click menu.
    pub(super) fn mesh_menu_items(&self) -> Vec<kit::menu::Item> {
        let autosize = kit::menu::Item::action(action::AUTOSIZE, AUTOSIZE_ITEM, "");
        let mut remove = kit::menu::Item::action(action::REMOVE_ALL, REMOVE_ALL_ITEM, "");
        let mut generate = kit::menu::Item::action(action::GENERATE, GENERATE_ITEM, "");
        if self.needs_autosize() {
            remove.enabled = false;
            remove.tip = Some("No mesh size is set.".into());
        }
        if !self.mesh_ready() {
            generate.enabled = false;
            generate.tip = Some(toolbar::MESH_FIRST.into());
        }
        let mut items = vec![
            kit::menu::Item::action(action::MESH_SIZES, MESH_SIZES_ITEM, ""),
            autosize,
            generate,
        ];
        // #220: External flow has no surface sizes to remove.
        if self.domain.internal() {
            items.push(remove);
        }
        items
    }

    /// An item of the Mesh branch's menu.
    pub(super) fn mesh_action(&mut self, action: &str, back: Option<egui::Id>) {
        match action {
            action::MESH_SIZES => self.open_mesh_dialog(back),
            action::AUTOSIZE => {
                self.autosize();
            }
            action::GENERATE => self.generate_mesh(),
            action::REMOVE_ALL => {
                self.remove_all_sizes();
            }
            _ => {}
        }
    }

    /// Generate mesh: Autosize first when no size is set, then mesh.
    pub(super) fn generate_mesh(&mut self) {
        if !self.case_editable() {
            return self.announce(toolbar::BUILD_BUSY);
        }
        if !self.mesh_ready() {
            return self.announce(toolbar::MESH_FIRST);
        }
        // Autosize is part of the request. When it can't read the model (a
        // study whose preview is missing), the mesh is made at the cell
        // size, and the status says why.
        let mut not_sized = None;
        if self.needs_autosize() && !self.autosize() {
            not_sized = Some(format!(
                "Not autosized ({}): meshing at the cell size.",
                self.status.trim_end_matches('.')
            ));
        }
        self.start(self.mesh_command());
        if let Some(not_sized) = not_sized.filter(|_| self.job.is_some()) {
            self.status = format!("{} {not_sized}", self.status);
        }
    }

    /// Open Mesh sizes, with focus going back to `back` when it closes.
    pub(super) fn open_mesh_dialog(&mut self, back: Option<egui::Id>) {
        if !self.case_editable() {
            return self.announce_unavailable("Mesh sizes");
        }
        self.commit_drafts();
        let surface = if self.domain.internal() {
            self.fluid_surface()
                .map(std::sync::Arc::new)
                .map_err(|e| e.to_string())
        } else {
            Err(String::new())
        };
        self.mesh_dialog = Some(MeshDialog {
            draft: self.mesh_state(),
            chosen: Vec::new(),
            adjustment: 1.0,
            surface,
            first: true,
            back,
        });
    }

    /// The dialog's cell count: "About 265,000 cells", or why there is none.
    fn cells_line(&self, dialog: &MeshDialog) -> String {
        let (Some(sizing), Some(flow)) = (&dialog.draft.internal, &self.domain.setup.internal)
        else {
            return String::new();
        };
        if sizing.sizes.is_empty() {
            return NOT_SIZED.into();
        }
        match &dialog.surface {
            Ok(surface) => {
                let flow = sizing.on(flow);
                let cells = mesh_sizing::estimate_cells(
                    surface,
                    &flow.boundaries,
                    &flow.sizes,
                    flow.wall_layers,
                );
                format!("About {} cells.", cells_text(cells))
            }
            Err(why) => format!("No cell count: {why}"),
        }
    }

    /// What the draft can't be, or None when it can apply.
    fn mesh_problem(&self, draft: &MeshState) -> Option<String> {
        match (&draft.internal, &self.domain.setup.internal) {
            (Some(sizing), Some(flow)) if self.domain.internal() => {
                sizing.on(flow).validate().err().map(|e| e.to_string())
            }
            _ => (!(draft.cell_size.is_finite() && draft.cell_size > 0.0))
                .then(|| "The cell size must be positive.".into()),
        }
    }

    /// The named command Edit mesh sizes: the dialog's draft.
    pub(super) fn apply_mesh_dialog(&mut self, dialog: &MeshDialog) -> bool {
        if let Some(problem) = self.mesh_problem(&dialog.draft) {
            self.status = problem;
            return false;
        }
        let mut draft = dialog.draft.clone();
        // #169: an External flow cell size edit makes the box explicit,
        // as the External volume's own settings do; Undo puts the
        // generated box back.
        if !self.domain.internal() && draft.cell_size != self.domain.setup.cell_size {
            draft.enabled = true;
        }
        let changed = self.execute(
            commands::EDIT_MESH_SIZES,
            commands::Change::Mesh(Box::new(draft)),
        );
        if changed {
            self.status = format!("Mesh sizes: {}", self.describe_mesh(&dialog.draft));
        }
        changed
    }

    /// The Mesh sizes dialog, while it is open.
    pub(super) fn mesh_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.mesh_dialog.clone() else {
            return;
        };
        let (reverse, tab) = material_dialogs::modal_tab(ctx);
        let title = "Mesh sizes";
        let problem = self.mesh_problem(&dialog.draft);
        let changed = dialog.draft != self.mesh_state();
        let cells = self.cells_line(&dialog);
        let size_unit = self.field_unit(SIZE_KEY, Quantity::Length);
        let mut units = Vec::new();
        let (mut apply, mut close, mut autosize) = (false, false, false);
        let modal = egui::Modal::new(egui::Id::unique("mesh-sizes")).show(ctx, |ui| {
            ui.set_max_width(480.0);
            ui.heading(title);
            ui.ctx().accesskit_node_builder(ui.scope_id(), |node| {
                node.set_role(egui::accesskit::Role::Dialog);
                node.set_label(title);
            });
            let mut stops = Vec::new();
            egui::ScrollArea::vertical()
                .max_height(ui.ctx().content_rect().height() - 160.0)
                .show(ui, |ui| match dialog.draft.internal.as_mut() {
                    Some(sizing) if self.domain.internal() => {
                        let types = [AUTOMATIC, MANUAL].map(String::from);
                        let mut kind = types[usize::from(sizing.manual)].clone();
                        let (_, id) = accessibility::combo_with_id(ui, "Sizing", &mut kind, &types);
                        stops.push(id);
                        sizing.manual = kind == MANUAL;
                        if sizing.manual {
                            ui.label(ABOUT_MANUAL);
                        } else {
                            ui.label(ABOUT_AUTOSIZE);
                            let button = ui
                                .add_enabled(dialog.surface.is_ok(), egui::Button::new("Autosize"));
                            if button.enabled() {
                                stops.push(button.id);
                            }
                            autosize = button.clicked();
                        }
                        if let Err(why) = &dialog.surface {
                            accessibility::status(ui, why);
                        }
                        ui.separator();
                        self.surfaces_ui(
                            ui,
                            sizing,
                            &mut dialog.chosen,
                            &mut stops,
                            &mut units,
                            size_unit,
                        );
                        if !sizing.manual {
                            adjustment_ui(
                                ui,
                                sizing,
                                &mut dialog.chosen,
                                &mut dialog.adjustment,
                                &mut stops,
                            );
                        }
                        accessibility::status(ui, &cells);
                        ui.separator();
                        layers_ui(ui, sizing, &mut stops);
                    }
                    _ => {
                        let spec = Spec {
                            name: "Cell size",
                            key: CELL_SIZE_KEY,
                            quantity: Quantity::Length,
                            range: None,
                            speed: 0.001,
                            precision: 1e-6,
                        };
                        let unit = self.field_unit(CELL_SIZE_KEY, Quantity::Length);
                        let (chosen, ids) = unit_fields::value_with_ids(
                            ui,
                            &spec,
                            unit,
                            &mut dialog.draft.cell_size,
                        );
                        stops.extend(ids);
                        if let Some(chosen) = chosen {
                            units.push((CELL_SIZE_KEY.to_string(), chosen));
                        }
                        if !self.geometry.is_empty() {
                            stops.push(
                                ui.checkbox(&mut dialog.draft.layers, "Generate boundary layers")
                                    .id,
                            );
                        }
                    }
                });
            if let Some(problem) = &problem {
                accessibility::status(ui, problem);
            }
            let (apply_button, close_button) = ui
                .horizontal(|ui| {
                    let a =
                        ui.add_enabled(problem.is_none() && changed, egui::Button::new("Apply"));
                    let c = ui.button("Close");
                    (a, c)
                })
                .inner;
            apply = apply_button.clicked();
            close = close_button.clicked();
            if apply_button.enabled() {
                stops.push(apply_button.id);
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
        for (key, unit) in units {
            self.choose_field_unit(&key, Quantity::Length, unit);
        }
        if autosize {
            match self.autosized() {
                Ok(mut sized) => {
                    if let Some(sizing) = &dialog.draft.internal {
                        // Autosize sets the sizes; the wall layers stay.
                        sized.wall_layers = sizing.wall_layers;
                        sized.layer_factor = sizing.layer_factor;
                        sized.layer_gradation = sizing.layer_gradation;
                    }
                    dialog.draft.internal = Some(sized);
                    self.status = format!(
                        "Autosize: {} Apply to keep it.",
                        self.describe_mesh(&dialog.draft)
                    );
                }
                Err(why) => self.status = why,
            }
        }
        if apply {
            self.apply_mesh_dialog(&dialog);
        }
        if close || modal.should_close() {
            if dialog.back.is_some() {
                let inside = ctx.memory(|m| m.focused());
                self.commands_return = Some((3, inside, dialog.back));
            }
            self.mesh_dialog = None;
        } else {
            self.mesh_dialog = Some(dialog);
        }
    }

    /// Each surface with its size: a check box (Automatic; ticked for an
    /// adjustment) or a size field (Manual).
    fn surfaces_ui(
        &self,
        ui: &mut egui::Ui,
        sizing: &mut InternalSizing,
        chosen: &mut Vec<String>,
        stops: &mut Vec<egui::Id>,
        units: &mut Vec<(String, fluidcraft::units::Unit)>,
        unit: fluidcraft::units::Unit,
    ) {
        let names: Vec<String> = (self.domain.setup.internal.as_ref())
            .map(|f| f.boundaries.keys().cloned().collect())
            .unwrap_or_default();
        ui.label(if sizing.manual {
            "Surfaces:"
        } else {
            "Surfaces (tick them for a Size adjustment):"
        });
        let background = mesh_sizing::background(&sizing.sizes);
        for name in names {
            let size = sizing.sizes.get(&name).copied();
            if sizing.manual {
                let mut value = size.unwrap_or(sizing.cell_size);
                let label = format!("Size for {name}");
                let spec = Spec {
                    name: &label,
                    key: SIZE_KEY,
                    quantity: Quantity::Length,
                    range: Some(1e-7..=10.0),
                    speed: 0.0001,
                    precision: 1e-7,
                };
                let (chosen_unit, ids) = unit_fields::value_with_ids(ui, &spec, unit, &mut value);
                stops.extend(ids);
                if let Some(chosen_unit) = chosen_unit {
                    units.push((SIZE_KEY.to_string(), chosen_unit));
                }
                if size != Some(value) && (size.is_some() || value != sizing.cell_size) {
                    sizing.sizes.insert(name.clone(), value);
                    if let Some(largest) = mesh_sizing::background(&sizing.sizes) {
                        sizing.cell_size = largest;
                    }
                }
            } else {
                let text = match (size, background) {
                    (Some(size), Some(background)) => {
                        let meshed = mesh_sizing::effective_size(background, size);
                        if (meshed - size).abs() > size * 1e-6 {
                            format!(
                                "{name}: {} (meshed at {})",
                                self.size_text(size),
                                self.size_text(meshed)
                            )
                        } else {
                            format!("{name}: {}", self.size_text(size))
                        }
                    }
                    _ => format!("{name}: not sized"),
                };
                let mut on = chosen.contains(&name);
                let r = ui.checkbox(&mut on, &text);
                stops.push(r.id);
                if r.changed() {
                    if on {
                        chosen.push(name.clone());
                        chosen.sort();
                    } else {
                        chosen.retain(|c| *c != name);
                    }
                }
            }
        }
    }
}

/// The Size adjustment slider and its buttons.
fn adjustment_ui(
    ui: &mut egui::Ui,
    sizing: &mut InternalSizing,
    chosen: &mut [String],
    adjustment: &mut f64,
    stops: &mut Vec<egui::Id>,
) {
    ui.label(ABOUT_ADJUSTMENT);
    let slider = ui
        .horizontal(|ui| {
            ui.label("Fine");
            let r = ui.add(
                egui::Slider::new(adjustment, SLIDER)
                    .logarithmic(true)
                    .clamping(egui::SliderClamping::Never)
                    .max_decimals(3),
            );
            ui.label("Coarse");
            r
        })
        .inner;
    *adjustment = adjustment.clamp(mesh_sizing::MIN_ADJUSTMENT, mesh_sizing::MAX_ADJUSTMENT);
    ui.ctx()
        .accesskit_node_builder(slider.id, |node| node.set_label("Size adjustment"));
    stops.push(slider.id);
    let sized = !sizing.sizes.is_empty() && !chosen.is_empty();
    let (apply, cancel, uniform) = ui
        .horizontal(|ui| {
            let apply = ui.add_enabled(
                sized && *adjustment != 1.0,
                egui::Button::new("Apply changes"),
            );
            let cancel = ui.add_enabled(*adjustment != 1.0, egui::Button::new("Cancel"));
            let uniform =
                ui.add_enabled(sized && chosen.len() > 1, egui::Button::new("Use uniform"));
            (apply, cancel, uniform)
        })
        .inner;
    for button in [&apply, &cancel, &uniform] {
        if button.enabled() {
            stops.push(button.id);
        }
    }
    if apply.clicked() && mesh_sizing::adjust(&mut sizing.sizes, chosen, *adjustment).is_ok() {
        if let Some(largest) = mesh_sizing::background(&sizing.sizes) {
            sizing.cell_size = largest;
        }
        *adjustment = 1.0;
    }
    if cancel.clicked() {
        *adjustment = 1.0;
    }
    if uniform.clicked() {
        mesh_sizing::use_uniform(&mut sizing.sizes, chosen);
        if let Some(largest) = mesh_sizing::background(&sizing.sizes) {
            sizing.cell_size = largest;
        }
    }
}

/// The Wall layers settings.
fn layers_ui(ui: &mut egui::Ui, sizing: &mut InternalSizing, stops: &mut Vec<egui::Id>) {
    let mut on = sizing.wall_layers > 0;
    let r = ui.checkbox(&mut on, "Wall layers");
    stops.push(r.id);
    if r.changed() {
        sizing.wall_layers = if on { 3 } else { 0 };
    }
    if sizing.wall_layers == 0 {
        return;
    }
    let max = fluidcraft::internal_flow::MAX_WALL_LAYERS;
    labelled(ui, "Number of layers", stops, |ui| {
        spin::number(ui, &mut sizing.wall_layers, Some(1..=max), 1.0)
    });
    let (low, high) = fluidcraft::internal_flow::LAYER_FACTOR_RANGE;
    labelled(ui, "Layer factor", stops, |ui| {
        spin::number(ui, &mut sizing.layer_factor, Some(low..=high), 0.01)
    });
    let items = [GRADATION_AUTO, GRADATION_SET].map(String::from);
    let mut kind = items[usize::from(sizing.layer_gradation.is_some())].clone();
    let (changed, id) = accessibility::combo_with_id(ui, "Layer gradation", &mut kind, &items);
    stops.push(id);
    if changed {
        sizing.layer_gradation = (kind == GRADATION_SET).then_some(AUTO_LAYER_GRADATION);
    }
    if let Some(gradation) = sizing.layer_gradation.as_mut() {
        let (low, high) = fluidcraft::internal_flow::LAYER_GRADATION_RANGE;
        labelled(ui, "Layer gradation value", stops, |ui| {
            spin::number(ui, gradation, Some(low..=high), 0.05)
        });
    }
    ui.label("Layer factor: the height of the whole stack of layers as a fraction of the local cell size. Layer gradation: the growth from one layer to the next.");
}

/// A number field after its label, which is its accessible name.
fn labelled(
    ui: &mut egui::Ui,
    label: &str,
    stops: &mut Vec<egui::Id>,
    add: impl FnOnce(&mut egui::Ui) -> egui::Response,
) {
    ui.horizontal(|ui| {
        ui.label(label);
        let r = add(ui);
        let name = label.to_owned();
        ui.ctx()
            .accesskit_node_builder(r.id, |node| node.set_label(name));
        stops.push(r.id);
    });
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "mesh_sizes_tests.rs"]
mod tests;
