//! The Solve dialog (#153, docs/adr/0013): the Solve branch has no task
//! pane, and neither has Materials. Right-click Solve → **Solve settings…**
//! (or the Ribbon's Solve) opens it, with two tabs. **Physics**: the flow
//! type, laminar or turbulent k-omega SST with the estimated Reynolds
//! number as a hint, and the inlet turbulence (ADR 0011). **Control**: the
//! ranks, the run length, the OpenFOAM in use and the start checks. Its
//! **Start simulation** is the toolbar's Solve (F8); what Solve still needs
//! is listed as links.
use super::*;
use fluidcraft::internal_flow::estimated_reynolds;

/// The Solve branch's menu item, and the dialog's name.
pub(super) const SOLVE_SETTINGS_ITEM: &str = "Solve settings…";
pub(super) const TITLE: &str = "Solve";
/// The menu action.
pub(super) const SOLVE_SETTINGS: &str = "solve_settings";
/// A pipe's laminar flow usually turns turbulent above about this
/// Reynolds number: the hint's threshold.
const TRANSITION_RE: f64 = 2300.0;
/// Standard gravity, m/s² (docs/adr/0017).
const STANDARD_GRAVITY: f64 = 9.80665;
/// Gravity's directions offered, as unit vectors.
const DIRECTIONS: [(&str, [f64; 3]); 6] = [
    ("−Z", [0.0, 0.0, -1.0]),
    ("+Z", [0.0, 0.0, 1.0]),
    ("−Y", [0.0, -1.0, 0.0]),
    ("+Y", [0.0, 1.0, 0.0]),
    ("−X", [-1.0, 0.0, 0.0]),
    ("+X", [1.0, 0.0, 0.0]),
];

/// The axis direction gravity `g` points along ("−Z"), if any.
pub(super) fn direction_name(g: [f64; 3]) -> Option<&'static str> {
    let size = (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt();
    (size > 0.0)
        .then(|| {
            DIRECTIONS
                .iter()
                .find(|(_, d)| (0..3).all(|i| (d[i] * size - g[i]).abs() < 1e-9))
        })
        .flatten()
        .map(|(name, _)| *name)
}

/// Gravity `g` with the direction `chosen` (an axis, or "Other" to keep
/// its own) and the size `magnitude` in m/s².
pub(super) fn gravity_with(g: [f64; 3], chosen: &str, magnitude: f64) -> [f64; 3] {
    let size = (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt();
    match DIRECTIONS.iter().find(|(name, _)| *name == chosen) {
        Some((_, d)) => d.map(|c| c * magnitude),
        // Another direction: keep it, at the new size.
        None if size > 0.0 => g.map(|c| c / size * magnitude),
        None => [0.0, 0.0, -magnitude],
    }
}

/// What gravity does, in the dialog.
const GRAVITY_TEXT: &str = "Gravity is applied through the pressure: each Pressure condition is converted for its height and results show the pressure including the height. Say on each Pressure condition whether the same fluid or another fluid is outside it.";
/// What the dialog says of the settings that come later.
const LATER: &str = "Steady runs, heat transfer, compressibility, the save interval, Continue from and the convergence setting come in a later version; runs are transient.";

/// The dialog's two tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum SolveTab {
    #[default]
    Physics,
    Control,
}

impl SolveTab {
    fn name(self) -> &'static str {
        match self {
            Self::Physics => "Physics",
            Self::Control => "Control",
        }
    }
}

/// The Solve dialog's state.
#[derive(Clone, Debug)]
pub(super) struct SolveDialog {
    pub(super) tab: SolveTab,
    /// The Fluid region in metres (for the Reynolds number), or why not.
    surface: Result<std::sync::Arc<fluidcraft::internal_flow::FluidRegion>, String>,
    first: bool,
    back: Option<egui::Id>,
}

/// A Reynolds number to three figures: "1,000".
fn reynolds_text(re: f64) -> String {
    mesh_sizes::cells_text(re)
}

impl Workspace {
    /// Open the Solve dialog on `tab`, with focus going back to `back`.
    pub(super) fn open_solve_dialog(&mut self, tab: SolveTab, back: Option<egui::Id>) {
        self.commit_drafts();
        let surface = if self.domain.internal() {
            (self.fluid_surface().map(std::sync::Arc::new)).map_err(|e| e.to_string())
        } else {
            Err(String::new())
        };
        self.solve_dialog = Some(SolveDialog {
            tab,
            surface,
            first: true,
            back,
        });
    }

    /// The Solve branch's right-click menu.
    pub(super) fn solve_menu_items(&self) -> Vec<kit::menu::Item> {
        vec![kit::menu::Item::action(
            SOLVE_SETTINGS,
            SOLVE_SETTINGS_ITEM,
            "",
        )]
    }

    /// "Estimated Reynolds number: 1,000 (laminar below about 2,300).", or
    /// why there is none.
    pub(super) fn reynolds_line(&self, dialog: &SolveDialog) -> String {
        let Some(flow) = self.domain.setup.internal.as_ref() else {
            return String::new();
        };
        let surface = match &dialog.surface {
            Ok(surface) => surface,
            Err(why) => return format!("Estimated Reynolds number: unavailable. {why}"),
        };
        let Some(fluid) = self.scenario_snapshot() else {
            return "Estimated Reynolds number: assign a fluid in Materials first.".into();
        };
        match estimated_reynolds(
            surface,
            flow,
            Some(fluid.density_kg_m3),
            fluid.kinematic_viscosity_m2_s,
        ) {
            Some(re) => {
                let regime = if re < TRANSITION_RE {
                    "laminar below about 2,300"
                } else {
                    "turbulent above about 2,300: consider k-omega SST"
                };
                format!(
                    "Estimated Reynolds number: {} ({regime}), from the fastest inlet's mean speed and hydraulic diameter.",
                    reynolds_text(re)
                )
            }
            None => "Estimated Reynolds number: unavailable without flow coming in.".into(),
        }
    }

    /// The Solve dialog, while it is open.
    pub(super) fn solve_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.solve_dialog.clone() else {
            return;
        };
        let (reverse, tab) = material_dialogs::modal_tab(ctx);
        let reynolds = self.reynolds_line(&dialog);
        let needs = self.solve_needs();
        let (mut solve, mut close, mut follow) = (false, false, None);
        let editable = self.case_editable();
        let modal = egui::Modal::new(egui::Id::unique("solve-dialog")).show(ctx, |ui| {
            ui.set_max_width(520.0);
            ui.heading(TITLE);
            ui.ctx().accesskit_node_builder(ui.scope_id(), |node| {
                node.set_role(egui::accesskit::Role::Dialog);
                node.set_label(TITLE);
            });
            let mut stops = Vec::new();
            ui.horizontal(|ui| {
                for tab in [SolveTab::Physics, SolveTab::Control] {
                    let on = dialog.tab == tab;
                    let r = ui.add(egui::Button::selectable(on, tab.name()));
                    ui.ctx().accesskit_node_builder(r.id, |n| {
                        n.set_role(egui::accesskit::Role::Tab);
                        n.set_selected(on);
                    });
                    stops.push(r.id);
                    if r.clicked() {
                        dialog.tab = tab;
                    }
                }
            });
            ui.separator();
            let height = ui.ctx().content_rect().height() - 220.0;
            egui::ScrollArea::vertical()
                .max_height(height.max(120.0))
                .show(ui, |ui| {
                    ui.add_enabled_ui(editable, |ui| match dialog.tab {
                        SolveTab::Physics => self.physics_tab(
                            ui,
                            &reynolds,
                            dialog.surface.as_deref().ok(),
                            &mut stops,
                        ),
                        SolveTab::Control => self.control_tab(ui, &mut stops),
                    });
                });
            ui.separator();
            for need in &needs {
                let link = ui.link(&need.text);
                stops.push(link.id);
                if link.clicked() {
                    follow = Some(need.clone());
                }
            }
            let (solve_button, close_button) = ui
                .horizontal(|ui| {
                    let s = ui.add_enabled(
                        editable && needs.is_empty(),
                        egui::Button::new("Start simulation"),
                    );
                    let c = ui.button("Close");
                    (s, c)
                })
                .inner;
            solve = solve_button.clicked();
            close = close_button.clicked();
            if solve_button.enabled() {
                stops.push(solve_button.id);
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
        let closing = close || solve || follow.is_some() || modal.should_close();
        if closing {
            if dialog.back.is_some() && follow.is_none() {
                let inside = ctx.memory(|m| m.focused());
                self.commands_return = Some((3, inside, dialog.back));
            }
            self.solve_dialog = None;
        } else {
            self.solve_dialog = Some(dialog);
        }
        if let Some(need) = follow {
            self.follow_need(&need, None);
        }
        if solve {
            self.toolbar_solve();
        }
    }

    /// Gravity (docs/adr/0017): off by default; on, a direction (−Z by
    /// default) and its size, 9.80665 m/s². Applied through the pressure.
    fn gravity_ui(&mut self, ui: &mut egui::Ui, stops: &mut Vec<egui::Id>) {
        // Edited on a copy; each change is the named command Gravity
        // (ADR 0015), recorded once a typed or dragged magnitude is left.
        let shown = self.gravity_shown();
        let mut on = shown.is_some();
        let check = ui.checkbox(&mut on, "Gravity");
        stops.push(check.id);
        if check.changed() {
            self.set_gravity(on.then_some([0.0, 0.0, -STANDARD_GRAVITY]));
            ui.label(GRAVITY_TEXT);
            return;
        }
        let Some(g) = shown else {
            ui.label(GRAVITY_TEXT);
            return;
        };
        let size = (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt();
        let directions = DIRECTIONS.map(|(name, _)| name.to_string());
        let mut chosen = direction_name(g).unwrap_or("Other").to_string();
        let (changed, id) =
            accessibility::combo_with_id(ui, "Gravity direction", &mut chosen, &directions);
        stops.push(id);
        let mut magnitude = size;
        let r = ui
            .horizontal(|ui| {
                ui.label("Gravity [m/s²]");
                let r = spin::number(ui, &mut magnitude, Some(0.0..=100.0), 0.01);
                ui.ctx()
                    .accesskit_node_builder(r.id, |n| n.set_label("Gravity [m/s²]"));
                r
            })
            .inner;
        stops.push(r.id);
        let edited = if changed || magnitude != size {
            gravity_with(g, &chosen, magnitude)
        } else {
            g
        };
        let editing = r.dragged() || (r.has_focus() && ui.ctx().text_edit_focused());
        if edited != g {
            if editing {
                self.draft_gravity(Some(edited));
            } else {
                self.set_gravity(Some(edited));
            }
        } else if !editing {
            self.commit_drafts();
        }
        ui.label(GRAVITY_TEXT);
    }

    /// Physics: the flow type, the momentum model and inlet turbulence.
    fn physics_tab(
        &mut self,
        ui: &mut egui::Ui,
        reynolds: &str,
        surface: Option<&fluidcraft::internal_flow::FluidRegion>,
        stops: &mut Vec<egui::Id>,
    ) {
        let (flow, example) = if self.domain.internal() {
            ("Internal flow", "Through a part (pipe, duct, manifold)")
        } else {
            ("External flow", "Around a part (car, wing, building)")
        };
        let mut chosen = flow.to_string();
        let flows = ["Internal flow", "External flow"].map(String::from);
        let (changed, id) = accessibility::combo_with_id(ui, "Flow type", &mut chosen, &flows);
        stops.push(id);
        if changed {
            self.set_flow_type(chosen == "Internal flow");
        }
        ui.label(example);
        ui.separator();
        if self.domain.internal() {
            if !reynolds.is_empty() {
                accessibility::status(ui, reynolds);
            }
            // Edited on a copy; each change is a named command (ADR 0015),
            // recorded once a typed or dragged value is left.
            let shown = self.momentum_shown();
            let mut edited = shown.clone();
            let ids = self.domain.momentum_settings(ui, &mut edited);
            let ctx = ui.ctx().clone();
            let editing = ids.iter().any(|id| {
                ctx.dragged_id() == Some(*id)
                    || (ctx.memory(|m| m.has_focus(*id)) && ctx.text_edit_focused())
            });
            if editing {
                if edited != shown {
                    self.draft_momentum(edited);
                }
            } else if edited != shown {
                // A choice, a tick or a step: recorded at once.
                self.set_momentum(edited);
            } else {
                self.commit_drafts();
            }
            stops.extend(ids);
            ui.separator();
            self.gravity_ui(ui, stops);
            if let Some(surface) = surface {
                for warning in self.gravity_warnings(surface) {
                    accessibility::status(ui, warning);
                }
            }
        } else {
            ui.label("Momentum: laminar. Turbulence for external flow comes in a later version.");
        }
        ui.label(LATER);
    }

    /// Control: the ranks, the run length, the OpenFOAM in use and the
    /// start checks.
    fn control_tab(&mut self, ui: &mut egui::Ui, stops: &mut Vec<egui::Id>) {
        stops.push(self.ranks_field(ui));
        let ranks = match self.ranks {
            1 => "1 rank".to_string(),
            n => format!("{n} ranks"),
        };
        ui.label(format!(
            "foamRun on CPU (OpenFOAM Foundation 14) · {ranks}. The run lasts {} flow-through times (volume over flow rate), saving twice per flow-through.",
            fluidcraft::internal_flow::FLOW_THROUGHS
        ));
        ui.label(format!("OpenFOAM: {}", self.openfoam_install().describe()));
        if let Some(solved) = self.solved_summary() {
            accessibility::status(ui, &solved);
        }
        if let Some(warning) = self.material_warning() {
            accessibility::status(ui, &warning);
        }
        ui.collapsing("Case configuration", |ui| {
            self.start_summary_ui(ui);
        });
        ui.label("A completed run is not verified or validated; mesh quality is not certified.");
    }
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "solve_dialog_tests.rs"]
mod tests;
