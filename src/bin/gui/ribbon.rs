//! The Ribbon (#146, CONTEXT.md): the tool strip under the menu bar, with a
//! Setup and a Results tab. Each button opens the same panel as the matching
//! row of the Design study tree, or runs the same action as its right-click
//! menu (Import geometry, #147); tools not built yet are shown greyed out
//! with a tooltip saying so. The tab switches to Results on its own once the
//! case has results. The Ribbon holds tools, not navigation: the tree is
//! where the study is walked (docs/adr/0004).
use super::study_tree::Branch;
use super::*;

/// The Ribbon's accessible name (its tab list).
pub(super) const NAME: &str = "Ribbon";
/// The tooltip of a tool that is not built yet.
pub(super) const LATER: &str = "Coming in a later version";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Tab {
    #[default]
    Setup,
    Results,
}

impl Tab {
    pub(super) fn name(self) -> &'static str {
        match self {
            Tab::Setup => "Setup",
            Tab::Results => "Results",
        }
    }
}

/// One Ribbon button: the tree row it opens, or None while its tool is not
/// built (greyed out), with what the tooltip says then; or the tree row
/// whose menu action it runs (`action`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Tool {
    pub(super) label: &'static str,
    pub(super) opens: Option<Branch>,
    pub(super) later: &'static str,
    /// The action of `opens`'s right-click menu the button runs, if it
    /// runs one rather than selecting the row.
    pub(super) action: Option<&'static str>,
}

const fn tool(label: &'static str, opens: Branch) -> Tool {
    Tool {
        label,
        opens: Some(opens),
        later: "",
        action: None,
    }
}

const fn action(label: &'static str, row: Branch, action: &'static str) -> Tool {
    Tool {
        label,
        opens: Some(row),
        later: "",
        action: Some(action),
    }
}

const fn later(label: &'static str, later: &'static str) -> Tool {
    Tool {
        label,
        opens: None,
        later,
        action: None,
    }
}

/// The Setup tab, in study order; Import geometry beside Geometry.
pub(super) const SETUP: [Tool; 9] = [
    tool("Geometry", Branch::Geometry),
    action(
        "Import geometry",
        Branch::Geometry,
        super::geometry_dialogs::action::IMPORT,
    ),
    // External flow's External volume, not behind a right-click (#169).
    action(
        "External volume",
        Branch::Geometry,
        super::geometry_dialogs::action::EXTERNAL_VOLUME,
    ),
    tool("Materials", Branch::Materials),
    tool("Boundary Conditions", Branch::BoundaryConditions),
    tool("Initial Conditions", Branch::InitialConditions),
    tool("Mesh", Branch::Mesh),
    // Setup › Mesh › Autosize (CONTEXT.md **Autosize**, #29).
    action(
        "Autosize",
        Branch::Mesh,
        super::mesh_sizes::action::AUTOSIZE,
    ),
    tool("Solve", Branch::Solve),
];

/// The Results tab.
pub(super) const RESULTS_TOOLS: [Tool; 6] = [
    later("Global", LATER),
    tool("Planes", Branch::Results),
    later("Iso Surfaces", LATER),
    later("Traces", LATER),
    later("Parts", LATER),
    later("Summary", LATER),
];

pub(super) fn tools(tab: Tab) -> &'static [Tool] {
    match tab {
        Tab::Setup => &SETUP,
        Tab::Results => &RESULTS_TOOLS,
    }
}

#[derive(Default)]
pub(super) struct State {
    pub(super) tab: Tab,
    /// The case had results last frame: the tab switches to Results once
    /// when they appear, and the user may switch back.
    had_results: bool,
}

impl Workspace {
    /// The Ribbon's tab row and the current tab's buttons.
    pub(super) fn ribbon(&mut self, ui: &mut egui::Ui) {
        let results = self.disk.results;
        if results && !self.ribbon.had_results {
            self.ribbon.tab = Tab::Results;
        }
        self.ribbon.had_results = results;
        let enabled = self.navigation_enabled();
        let selected = self.selected_branch();
        let mut chosen = None;
        let mut run: Option<(Branch, &str)> = None;
        ui.horizontal(|ui| {
            // Nine Setup tools plus the two tabs must stay on the one row
            // down to a 900 px window (stage_layout_tests), so the gaps
            // are tighter than the default.
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.scope_builder(
                egui::UiBuilder::new()
                    .id_salt("ribbon_tabs")
                    .accessibility_role(egui::accesskit::Role::TabList),
                |ui| {
                    ui.ctx()
                        .accesskit_node_builder(ui.unique_id(), |n| n.set_label(NAME));
                    ui.horizontal(|ui| {
                        for tab in [Tab::Setup, Tab::Results] {
                            let on = self.ribbon.tab == tab;
                            let response = ui.add(egui::Button::selectable(on, tab.name()));
                            response.widget_info(|| {
                                egui::WidgetInfo::selected(egui::Role::Tab, true, on, tab.name())
                            });
                            ui.ctx().accesskit_node_builder(response.id, |n| {
                                n.set_role(egui::accesskit::Role::Tab);
                                n.set_selected(on);
                            });
                            if response.clicked() {
                                self.ribbon.tab = tab;
                            }
                        }
                    });
                },
            );
            ui.separator();
            for tool in tools(self.ribbon.tab) {
                let on = tool.action.is_none() && tool.opens.is_some_and(|b| b == selected);
                // Internal flow has no External volume.
                let applies = tool.action != Some(super::geometry_dialogs::action::EXTERNAL_VOLUME)
                    || !self.domain.internal();
                let response = ui.add_enabled(
                    enabled && applies && tool.opens.is_some(),
                    egui::Button::selectable(on, tool.label),
                );
                let response = if applies {
                    response
                } else {
                    response.on_disabled_hover_text(
                        "External flow only: Internal flow has no External volume.",
                    )
                };
                let response = match (tool.opens, tool.action) {
                    (Some(branch), Some(_)) => response.on_hover_text(format!(
                        "{}… (also right-click {})",
                        tool.label,
                        branch.title()
                    )),
                    (Some(branch), None) => {
                        response.on_hover_text(format!("Open {}", branch.title()))
                    }
                    (None, _) => response.on_disabled_hover_text(tool.later),
                };
                let description = match (tool.opens, tool.action) {
                    (Some(branch), Some(_)) => format!(
                        "The same as right-click {} → {}…",
                        branch.title(),
                        tool.label
                    ),
                    (Some(branch), None) => {
                        format!("Opens {} in the Design study tree", branch.title())
                    }
                    (None, _) => tool.later.to_owned(),
                };
                ui.ctx().accesskit_node_builder(response.id, |n| {
                    n.set_description(description);
                });
                if response.clicked() {
                    match tool.action {
                        Some(action) => run = tool.opens.map(|branch| (branch, action)),
                        None => chosen = tool.opens.map(|branch| (branch, response.id)),
                    }
                }
            }
        });
        if let Some((branch, button)) = chosen {
            self.select_branch(branch);
            // Materials opens its dialog, as right-click → Edit material…
            // on the Materials branch does.
            if branch == Branch::Materials && self.selected_branch() == Branch::Materials {
                self.open_material_dialog(Vec::new(), Some(button));
            }
            // Initial Conditions opens Initial condition… for the fluid
            // body, as the branch's right-click does (#151).
            if branch == Branch::InitialConditions
                && self.selected_branch() == Branch::InitialConditions
            {
                self.open_initial_dialog(None, Some(button));
            }
            // Solve opens the Solve dialog, as right-click → Solve… on the
            // Solve branch does (#183).
            if branch == Branch::Solve && self.selected_branch() == Branch::Solve {
                self.open_solve_dialog(Some(button));
            }
            // Mesh opens Mesh sizes…, as the branch's right-click does (#29).
            if branch == Branch::Mesh && self.selected_branch() == Branch::Mesh {
                self.open_mesh_dialog(Some(button));
            }
        }
        match run {
            Some((Branch::Mesh, action)) => {
                // As the Mesh branch's menu runs it.
                self.select_branch(Branch::Mesh);
                self.mesh_action(action, None);
            }
            Some((_, action)) => {
                // As the menu runs it; focus returns to the Geometry row.
                self.select_branch(Branch::Geometry);
                let back = self.geometry_menu_return();
                self.geometry_action(ui.ctx(), action, back);
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tabs_hold_the_tools_named_in_context_md() {
        let names = |tab| tools(tab).iter().map(|t| t.label).collect::<Vec<_>>();
        assert_eq!(
            names(Tab::Setup),
            [
                "Geometry",
                "Import geometry",
                "External volume",
                "Materials",
                "Boundary Conditions",
                "Initial Conditions",
                "Mesh",
                "Autosize",
                "Solve"
            ]
        );
        assert_eq!(
            names(Tab::Results),
            [
                "Global",
                "Planes",
                "Iso Surfaces",
                "Traces",
                "Parts",
                "Summary"
            ]
        );
        // Every tool not built yet says so.
        for tool in SETUP.iter().chain(&RESULTS_TOOLS) {
            assert_eq!(tool.opens.is_none(), !tool.later.is_empty(), "{tool:?}");
        }
    }
}
