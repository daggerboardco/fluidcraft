//! The top toolbar over the viewport (#105), the same on every setup stage:
//! Solve with its readiness list, the view's orbit, zoom and fit icons, and on
//! Results the Slice tool, which adds a slice (#106).
//! Every button is a kit icon with an accessible name and a tooltip.
use super::*;

/// The Solve shortcut (F8). F7 builds the current
/// stage. Neither key is used by the menus or egui.
pub(super) const SOLVE_SHORTCUT: &str = "F8";
/// The build-the-current-stage shortcut.
pub(super) const BUILD_SHORTCUT: &str = "F7";
/// Solve's accessible name. The visible label is "Solve"; the name says
/// more so it is not a second "Solve" next to the Stage list's row.
pub(super) const SOLVE_NAME: &str = "Solve case";
/// Icon button side, as the Home button and the Geometry viewport's tools.
const SIZE: f32 = 28.0;
const GAP: f32 = 4.0;

/// What Solve still needs, named by the stage that provides it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Need {
    /// The stage that provides it; None when it is not a stage's (an
    /// operation is running).
    pub(super) stage: Option<usize>,
    /// "Physics: Choose a fluid …", as listed and spoken.
    pub(super) text: String,
}

/// The view's tools: the same on Geometry and on Results.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ViewTool {
    OrbitLeft,
    OrbitRight,
    OrbitUp,
    OrbitDown,
    ZoomIn,
    ZoomOut,
    Fit,
}

impl ViewTool {
    pub(super) const ALL: [ViewTool; 7] = [
        ViewTool::OrbitLeft,
        ViewTool::OrbitRight,
        ViewTool::OrbitUp,
        ViewTool::OrbitDown,
        ViewTool::ZoomIn,
        ViewTool::ZoomOut,
        ViewTool::Fit,
    ];

    /// The accessible name and tooltip. Apart from the menus' "Orbit left"
    /// (View → Camera and surface) and "Zoom in" (the interface zoom).
    pub(super) fn name(self) -> &'static str {
        match self {
            ViewTool::OrbitLeft => "Orbit view left",
            ViewTool::OrbitRight => "Orbit view right",
            ViewTool::OrbitUp => "Orbit view up",
            ViewTool::OrbitDown => "Orbit view down",
            ViewTool::ZoomIn => "Zoom view in",
            ViewTool::ZoomOut => "Zoom view out",
            ViewTool::Fit => "Fit view",
        }
    }

    /// The kit icon master it draws.
    pub(super) fn icon(self) -> &'static str {
        match self {
            ViewTool::OrbitLeft
            | ViewTool::OrbitRight
            | ViewTool::OrbitUp
            | ViewTool::OrbitDown => "orbit",
            ViewTool::ZoomIn | ViewTool::ZoomOut => "zoom",
            ViewTool::Fit => "fit",
        }
    }
}

/// What the Slice tool did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Slice {
    /// No saved field is loaded, so there is nothing to slice yet.
    NothingLoaded,
    /// A new slice was added, selected and its controls focused.
    Created,
    /// The list is full (`MAX_SLICES`); nothing was added.
    Full,
}

#[derive(Default)]
pub(super) struct State {
    /// The readiness list is open (Solve was pressed while not ready).
    pub(super) readiness_open: bool,
    /// Focus the first item of the readiness list on the next frame.
    focus_readiness: bool,
    /// Give focus back to Solve when the list closes by keyboard.
    focus_solve: bool,
    /// The needs the open list shows, as they were when it opened.
    needs: Vec<Need>,
}

impl Workspace {
    /// What Solve still needs, one item per missing thing, in stage order.
    /// It uses each stage's own completion check (the Stage list's), so the
    /// list says what the stages say. Geometry's checks gate creating the
    /// case: once the case files exist, a geometry change shows as a mesh to
    /// generate again (Mesh's Rerun, which blocks Solve), so only a Geometry
    /// review still holds Solve back there.
    pub(super) fn solve_needs(&self) -> Vec<Need> {
        let mut needs: Vec<Need> = (GEOMETRY..=MESH)
            .filter_map(|stage| match self.stage_state(stage) {
                stages::State::Missing(_) if stage == GEOMETRY && self.disk.created => None,
                stages::State::Missing(why) | stages::State::Review(why) => Some(Need {
                    stage: Some(stage),
                    text: format!("{}: {why}", STAGES[stage]),
                }),
                stages::State::Rerun(why) if stage == MESH => Some(Need {
                    stage: Some(stage),
                    text: format!("{}: {why}", STAGES[stage]),
                }),
                _ => None,
            })
            .collect();
        if needs.is_empty() && !self.case_editable() {
            needs.push(Need {
                stage: None,
                text: "Wait for the current operation to finish.".into(),
            });
        }
        needs
    }

    /// The Solve stage's own start checks, read from the case files: only
    /// when Solve is pressed, not every frame.
    pub(super) fn solve_start_need(&self) -> Option<Need> {
        let case = std::path::Path::new(&self.case);
        let need = |text: &str| {
            Some(Need {
                stage: Some(SOLVE),
                text: format!("{}: {text}", STAGES[SOLVE]),
            })
        };
        if !case.join("system/controlDict").is_file() {
            return need("The case has no controlDict; create the case again.");
        }
        if !start_summary::available(case) {
            return need(
                "The configuration summary is unavailable; restore readable case dictionaries.",
            );
        }
        None
    }

    /// F7: build the current stage through the stage's own button path:
    /// Geometry previews the geometry or creates the case, Mesh generates the
    /// mesh, Solve is the guarded solve. Other stages build nothing.
    pub(super) fn build_stage(&mut self) {
        match self.stage {
            SOLVE => self.toolbar_solve(),
            _ if !matches!(self.stage, GEOMETRY | MESH) => self.announce(NOTHING_TO_BUILD),
            _ if !self.case_editable() => self.announce(BUILD_BUSY),
            GEOMETRY => {
                let failed = self.preview_failed.as_ref()
                    == Some(&(self.geometry.clone(), self.scale.to_bits()));
                if self.case_created() {
                    self.announce(&format!("{NOTHING_TO_BUILD}: the case is created."));
                } else if !self.geometry.is_empty() && !self.preview_ready() && !failed {
                    self.preview_geometry();
                } else if let Some(blocker) = self.creation_blocker() {
                    let text = if failed {
                        format!("{PREVIEW_FAILED} {blocker}")
                    } else {
                        blocker
                    };
                    self.announce(&text);
                } else {
                    self.start(self.create_command());
                }
            }
            _ => {
                if self.mesh_ready() {
                    self.start(self.mesh_command());
                } else {
                    self.announce(MESH_FIRST);
                }
            }
        }
    }

    /// Set the status from a key press: the same text again is said again.
    pub(super) fn announce(&mut self, text: &str) {
        if self.status == text {
            self.status_pacer.repeat(std::time::Instant::now());
        }
        self.status = text.to_owned();
    }

    /// Mesh → Generate mesh can run: the case has its mesh dictionaries.
    pub(super) fn mesh_ready(&self) -> bool {
        std::path::Path::new(&self.case)
            .join("system/blockMeshDict")
            .is_file()
    }

    pub(super) fn mesh_command(&self) -> Command {
        Command::Mesh {
            path: self.case.clone().into(),
        }
    }

    /// Toolbar Solve (and F8): start the Solve stage's solve when ready,
    /// otherwise list and announce what it needs and start nothing.
    pub(super) fn toolbar_solve(&mut self) {
        if self.job.is_some() {
            return;
        }
        if !self.case_editable() {
            // Nothing in a list could be acted on: say so only.
            self.toolbar.readiness_open = false;
            self.announce(BUSY);
            return;
        }
        // Pending edits first, so a mesh they make stale is seen now.
        if let Err(error) = self.flush_case_files() {
            self.status = error.to_string();
            return;
        }
        let needs = self.all_solve_needs();
        if needs.is_empty() {
            self.toolbar.readiness_open = false;
            // The same start as Solve → Start simulation, so the case files
            // are written first (the pre-solve flush).
            self.start(self.solve_command());
            return;
        }
        self.toolbar.readiness_open = true;
        self.toolbar.focus_readiness = true;
        self.announce(&readiness_announcement(&needs));
        self.toolbar.needs = needs;
    }

    /// [`Self::solve_needs`] and, when those are met, the start checks.
    pub(super) fn all_solve_needs(&self) -> Vec<Need> {
        let mut needs = self.solve_needs();
        if needs.is_empty() {
            needs.extend(self.solve_start_need());
        }
        needs
    }

    /// Results → Slice: add a slice, select it and focus its controls.
    pub(super) fn toolbar_slice(&mut self) -> Slice {
        let slice = self.fields.slice();
        match slice {
            Slice::NothingLoaded => {
                self.status = "Load a saved field first, then slice it.".into();
            }
            Slice::Full => {
                self.status = format!(
                    "{} slices at most; remove one first.",
                    fluidcraft::slices::MAX_SLICES
                );
            }
            Slice::Created => {
                // The slice's controls are in the task pane.
                self.menu_bar.task_pane = true;
            }
        }
        slice
    }

    pub(super) fn apply_view_tool(&mut self, tool: ViewTool) {
        if self.stage == RESULTS {
            self.fields.view_tool(tool);
            return;
        }
        match tool {
            ViewTool::OrbitLeft => self.yaw -= 0.1,
            ViewTool::OrbitRight => self.yaw += 0.1,
            ViewTool::OrbitUp => self.pitch = (self.pitch + 0.1).clamp(-1.55, 1.55),
            ViewTool::OrbitDown => self.pitch = (self.pitch - 0.1).clamp(-1.55, 1.55),
            ViewTool::ZoomIn => self.zoom = (self.zoom * 1.1).min(30.0),
            ViewTool::ZoomOut => self.zoom = (self.zoom / 1.1).max(0.05),
            ViewTool::Fit => self.fit(),
        }
    }

    /// The toolbar: Solve, then the view's tools, then the stage's own tool
    /// (Show surface, or Slice on Results). It wraps at narrow widths.
    pub(super) fn viewport_toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(GAP, GAP);
            self.solve_tool(ui);
            ui.separator();
            for tool in ViewTool::ALL {
                if view_tool_button(ui, tool).clicked() {
                    self.apply_view_tool(tool);
                }
            }
            ui.separator();
            if self.stage == RESULTS {
                let (rect, _) = ui.allocate_exact_size(vec2(SIZE, SIZE), Sense::hover());
                if kit::icon_button_at(ui, rect, "section", "Slice").clicked() {
                    self.toolbar_slice();
                }
            } else {
                self.surface_toggle(ui);
            }
        });
    }

    /// Show surface: "eye" when shown, "suppress" when hidden.
    fn surface_toggle(&mut self, ui: &mut egui::Ui) {
        let (rect, _) = ui.allocate_exact_size(vec2(SIZE, SIZE), Sense::hover());
        let icon = |visible: bool| if visible { "eye" } else { "suppress" };
        let toggle = kit::icon_button_at(ui, rect, icon(self.visible), "Show surface");
        if toggle.clicked() {
            self.visible = !self.visible;
            // The kit keys the button by its icon; keep focus on the toggle.
            if toggle.has_focus() {
                let next =
                    ui.make_persistent_id(("icon_button", icon(self.visible), "Show surface"));
                ui.memory_mut(|m| m.request_focus(next));
            }
        }
        let visible = self.visible;
        ui.ctx().accesskit_node_builder(toggle.id, |node| {
            node.set_toggled(if visible {
                egui::accesskit::Toggled::True
            } else {
                egui::accesskit::Toggled::False
            });
        });
    }

    /// Solve, or while an operation runs its progress and Cancel.
    fn solve_tool(&mut self, ui: &mut egui::Ui) {
        if let Some(job) = &self.job {
            let doing = match self.operation {
                Some(Operation::Create) => ("Creating the case", "Cancel case creation"),
                Some(Operation::Mesh) => ("Meshing", "Cancel meshing"),
                _ => ("Solving", "Cancel solve"),
            };
            let progress = job.progress();
            ui.add(egui::Spinner::new());
            let text = match &progress.time {
                Some(time) => format!("{}… Time = {time}", doing.0),
                None => format!("{}…", doing.0),
            };
            // Not a live region: the status area announces each step.
            ui.label(text);
            let (rect, _) = ui.allocate_exact_size(vec2(SIZE, SIZE), Sense::hover());
            let cancel = kit::icon_button_at(ui, rect, "stop", doing.1);
            if cancel.clicked() {
                job.cancel();
                self.status = "Cancellation requested; waiting for cleanup".into();
                if cancel.has_focus() {
                    self.cancel_return = Some(cancel.id);
                }
            }
            self.toolbar.readiness_open = false;
            return;
        }
        let needs = self.solve_needs();
        let ready = needs.is_empty();
        let solve = kit::icon_label_action(ui, "Solve", Some("play"), true, ready);
        let description = if ready {
            "Runs the simulation, as Solve → Start simulation.".to_owned()
        } else {
            readiness_announcement(&needs)
        };
        ui.ctx().accesskit_node_builder(solve.id, |node| {
            node.set_label(SOLVE_NAME);
            node.set_keyboard_shortcut(SOLVE_SHORTCUT);
            node.set_description(description);
        });
        if self.toolbar.focus_solve {
            self.toolbar.focus_solve = false;
            solve.request_focus();
        }
        let solve = if self.toolbar.readiness_open {
            solve
        } else if ready {
            solve.on_hover_text(format!("Solve ({SOLVE_SHORTCUT})"))
        } else {
            solve.on_hover_ui(|ui| {
                ui.label("Before Solve can start:");
                for need in &needs {
                    ui.label(&need.text);
                }
            })
        };
        if solve.clicked() {
            self.toolbar_solve();
        }
        if !self.toolbar.readiness_open {
            return;
        }
        // The list shows the needs as they were when it opened, until it
        // closes, so its items do not move under the keyboard.
        let needs = self.toolbar.needs.clone();
        let mut open = true;
        let focus_first = std::mem::take(&mut self.toolbar.focus_readiness);
        let chosen = egui::Popup::from_response(&solve)
            .id(ui.make_persistent_id("solve_readiness"))
            .accessible_name("What Solve needs")
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .open_bool(&mut open)
            .show(|ui| {
                let chosen = readiness_list(ui, &needs, focus_first);
                let escape =
                    ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
                (chosen, escape)
            })
            .map(|r| r.inner);
        let (chosen, escape) = chosen.unwrap_or((None, false));
        if escape {
            open = false;
            self.toolbar.focus_solve = true;
        }
        if !open || needs.is_empty() {
            self.toolbar.readiness_open = false;
        }
        if let Some(stage) = chosen {
            self.toolbar.readiness_open = false;
            self.navigate(Route::Setup(stage));
        }
    }
}

/// What F7 says while another operation holds the case.
pub(super) const BUILD_BUSY: &str = "Unavailable: wait for the current operation to finish.";
/// What F7 says when the last preview of this geometry failed.
pub(super) const PREVIEW_FAILED: &str =
    "The last preview of this geometry failed; see Diagnostics.";
/// Why Mesh cannot build yet.
pub(super) const MESH_FIRST: &str = "Create the case on the Geometry stage first.";
/// What F7 says on a stage that builds nothing.
pub(super) const NOTHING_TO_BUILD: &str = "Nothing to build on this stage";

/// What toolbar Solve says while another operation holds the case.
pub(super) const BUSY: &str = "Solve is unavailable: wait for the current operation to finish.";

/// The readiness list, spoken through the status area.
pub(super) fn readiness_announcement(needs: &[Need]) -> String {
    let items: Vec<&str> = needs.iter().map(|n| n.text.as_str()).collect();
    format!("Solve needs: {}", items.join(" "))
}

/// The open readiness list: a heading and one button per need that goes to
/// its stage. Returns the stage chosen.
fn readiness_list(ui: &mut egui::Ui, needs: &[Need], focus_first: bool) -> Option<usize> {
    ui.label("Before Solve can start:");
    let mut chosen = None;
    for (i, need) in needs.iter().enumerate() {
        let response = match need.stage {
            Some(stage) => {
                let response = ui
                    .button(&need.text)
                    .on_hover_text(format!("Go to {}", STAGES[stage]));
                if response.clicked() {
                    chosen = Some(stage);
                }
                response
            }
            None => ui.label(&need.text),
        };
        if focus_first && i == 0 {
            response.request_focus();
        }
    }
    chosen
}

/// One view tool: the kit's icon, with a small painted direction or sign so
/// the four orbit buttons and the two zoom buttons tell apart at a glance.
fn view_tool_button(ui: &mut egui::Ui, tool: ViewTool) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(vec2(SIZE, SIZE), Sense::hover());
    let response = if tool == ViewTool::OrbitLeft {
        kit::mirrored_icon_button_at(ui, rect, tool.icon(), tool.name())
    } else {
        kit::icon_button_at(ui, rect, tool.icon(), tool.name())
    };
    let t = Tokens::get();
    let ink = if response.hovered() || response.has_focus() {
        t.form_ink
    } else {
        t.form_dim
    };
    let painter = ui.painter();
    let stroke = egui::Stroke::new(1.6, ink);
    // A small mark in the corner: an arrowhead for orbit, + or − for zoom.
    let mark = rect.right_bottom() - vec2(7.0, 7.0);
    let arrow = |dir: egui::Vec2| {
        let side = vec2(-dir.y, dir.x) * 3.0;
        let tip = mark + dir * 3.5;
        let back = mark - dir * 2.0;
        painter.add(egui::Shape::convex_polygon(
            vec![tip, back + side, back - side],
            ink,
            egui::Stroke::NONE,
        ));
    };
    match tool {
        ViewTool::OrbitLeft => arrow(vec2(-1.0, 0.0)),
        ViewTool::OrbitRight => arrow(vec2(1.0, 0.0)),
        ViewTool::OrbitUp => arrow(vec2(0.0, -1.0)),
        ViewTool::OrbitDown => arrow(vec2(0.0, 1.0)),
        ViewTool::ZoomIn | ViewTool::ZoomOut => {
            painter.line_segment([mark - vec2(3.5, 0.0), mark + vec2(3.5, 0.0)], stroke);
            if tool == ViewTool::ZoomIn {
                painter.line_segment([mark - vec2(0.0, 3.5), mark + vec2(0.0, 3.5)], stroke);
            }
        }
        ViewTool::Fit => {}
    }
    response
}

#[cfg(all(test, feature = "gui-tests"))]
mod tests {
    use super::super::stage_layout_tests::{context, frame_at, key, SIZES};
    use super::*;
    use egui::accesskit::Role;

    const PHYSICS_NEED: &str = "Physics: Choose a fluid and a temperature in its valid range.";
    const MESH_NEED: &str = "Mesh: Create the case on the Geometry stage.";

    /// A new case with an out-of-range temperature and no case files yet.
    fn blocked() -> Workspace {
        let mut app = Workspace {
            case: "case".into(),
            ..Default::default()
        };
        app.temperature = 400.;
        app.documents.last_recovery = Some(std::time::Instant::now());
        app.navigate(Route::Setup(GEOMETRY));
        app
    }

    fn tree(output: egui::FullOutput) -> egui::accesskit::TreeUpdate {
        output.platform_output.accesskit_update.unwrap()
    }

    fn focused(tree: &egui::accesskit::TreeUpdate) -> Option<String> {
        tree.nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .and_then(|(_, n)| n.label().map(str::to_owned))
    }

    fn has_button(tree: &egui::accesskit::TreeUpdate, name: &str) -> bool {
        tree.nodes
            .iter()
            .any(|(_, n)| n.role() == Role::Button && n.label() == Some(name))
    }

    /// The toolbar's Solve, by its name and shortcut.
    fn solve_node(tree: &egui::accesskit::TreeUpdate) -> Option<&egui::accesskit::Node> {
        tree.nodes.iter().map(|(_, n)| n).find(|n| {
            n.label() == Some(SOLVE_NAME) && n.keyboard_shortcut() == Some(SOLVE_SHORTCUT)
        })
    }

    #[test]
    fn solve_needs_name_each_stage_and_clear_when_ready() {
        let mut app = blocked();
        let needs = app.solve_needs();
        assert!(
            needs.contains(&Need {
                stage: Some(PHYSICS),
                text: PHYSICS_NEED.into()
            }),
            "{needs:?}"
        );
        assert!(
            needs.contains(&Need {
                stage: Some(MESH),
                text: MESH_NEED.into()
            }),
            "{needs:?}"
        );
        // Stage order: Physics before Mesh.
        let at = |text: &str| needs.iter().position(|n| n.text == text);
        assert!(at(PHYSICS_NEED) < at(MESH_NEED));
        app.set_flow_type(true);
        assert!(app.solve_needs().iter().any(|n| n.stage == Some(GEOMETRY)));
        app.disk.created = true;
        let created = app.solve_needs();
        assert!(created.iter().any(|n| n.text == "Mesh: Generate the mesh."));
        // Once the case exists, Geometry holds Solve back only for a review.
        app.marks.review.clear();
        assert!(!app.solve_needs().iter().any(|n| n.stage == Some(GEOMETRY)));
        app.set_flow_type(false);
        app.temperature = 293.15;
        app.disk.mesh = true;
        assert_eq!(app.solve_needs(), vec![]);
        assert_eq!(
            readiness_announcement(&needs[..1]),
            format!("Solve needs: {}", needs[0].text)
        );
    }

    #[test]
    fn solve_while_not_ready_lists_and_announces_what_it_needs_and_starts_nothing() {
        for size in SIZES {
            for press in ["F8", "click"] {
                let ctx = context();
                let mut app = blocked();
                frame_at(&mut app, &ctx, size, vec![]);
                let solve = tree(frame_at(&mut app, &ctx, size, vec![]));
                assert!(solve_node(&solve).is_some(), "{size:?}");
                if press == "F8" {
                    frame_at(
                        &mut app,
                        &ctx,
                        size,
                        vec![key(egui::Key::F8, egui::Modifiers::NONE)],
                    );
                } else {
                    app.toolbar_solve();
                }
                assert!(app.job.is_none() && app.capture_dispatch().is_none());
                assert!(app.toolbar.readiness_open, "{size:?} {press}");
                assert!(
                    app.status.starts_with("Solve needs: ")
                        && app.status.contains(PHYSICS_NEED)
                        && app.status.contains(MESH_NEED),
                    "{}",
                    app.status
                );
                let mut list = tree(frame_at(&mut app, &ctx, size, vec![]));
                for _ in 0..3 {
                    list = tree(frame_at(&mut app, &ctx, size, vec![]));
                }
                for need in [PHYSICS_NEED, MESH_NEED] {
                    assert!(has_button(&list, need), "{size:?} {press}: {need}");
                }
                // The list takes keyboard focus at its first item.
                assert_eq!(focused(&list).as_deref(), Some(PHYSICS_NEED), "{size:?}");
                // Activating an item goes to its stage and closes the list.
                frame_at(
                    &mut app,
                    &ctx,
                    size,
                    vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
                );
                frame_at(&mut app, &ctx, size, vec![]);
                assert_eq!(app.stage, PHYSICS, "{size:?} {press}");
                assert!(!app.toolbar.readiness_open);
                assert!(app.job.is_none() && app.capture_dispatch().is_none());
            }
        }
    }

    #[test]
    fn escape_closes_the_readiness_list_back_to_solve() {
        let ctx = context();
        let mut app = blocked();
        frame_at(&mut app, &ctx, SIZES[0], vec![]);
        app.toolbar_solve();
        for _ in 0..3 {
            frame_at(&mut app, &ctx, SIZES[0], vec![]);
        }
        frame_at(
            &mut app,
            &ctx,
            SIZES[0],
            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
        );
        let mut after = None;
        for _ in 0..3 {
            after = focused(&tree(frame_at(&mut app, &ctx, SIZES[0], vec![])));
        }
        assert!(!app.toolbar.readiness_open);
        assert_eq!(after.as_deref(), Some(SOLVE_NAME));
        assert_eq!(app.stage, GEOMETRY);
    }

    #[test]
    fn solve_names_its_shortcut_and_needs_and_its_tooltip_lists_them() {
        let ctx = context();
        ctx.global_style_mut(|s| s.interaction.tooltip_delay = 0.0);
        let mut app = blocked();
        frame_at(&mut app, &ctx, SIZES[0], vec![]);
        let first = tree(frame_at(&mut app, &ctx, SIZES[0], vec![]));
        let solve = solve_node(&first).expect("toolbar Solve with its shortcut");
        assert_eq!(solve.role(), Role::Button);
        let description = solve.description().unwrap_or_default();
        assert!(
            description.contains(PHYSICS_NEED) && description.contains(MESH_NEED),
            "{description}"
        );
        // F8 is listed and bound to nothing else.
        assert!(super::super::menu_bar::SHORTCUTS
            .iter()
            .any(|(what, keys)| what.starts_with("Solve") && *keys == "F8"));
        assert_eq!(
            super::super::menu_bar::SHORTCUTS
                .iter()
                .filter(|(_, keys)| keys.split(", ").any(|k| k == "F8"))
                .count(),
            1
        );
        // Hovering Solve shows the list without opening it.
        let bounds = solve.bounds().unwrap();
        let at = egui::pos2(
            ((bounds.x0 + bounds.x1) / 2.0) as f32,
            ((bounds.y0 + bounds.y1) / 2.0) as f32,
        );
        let mut hovered = Vec::new();
        for _ in 0..6 {
            let output = frame_at(
                &mut app,
                &ctx,
                SIZES[0],
                vec![egui::Event::PointerMoved(at)],
            );
            hovered = tree(output)
                .nodes
                .iter()
                .filter_map(|(_, n)| n.label().or(n.value()).map(str::to_owned))
                .collect();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(!app.toolbar.readiness_open);
        assert!(app.job.is_none());
        for need in [PHYSICS_NEED, MESH_NEED] {
            assert!(hovered.iter().any(|l| l == need), "{need}: {hovered:?}");
        }
    }

    #[test]
    fn solve_when_ready_starts_the_solve_after_writing_the_case_files() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, case) = super::super::stages::tests::open_case(dir.path());
        let ctx = context();
        frame_at(&mut app, &ctx, SIZES[0], vec![]);
        assert_eq!(app.solve_needs(), vec![], "{}", app.status);
        // An edit not yet written that keeps the mesh: Solve writes it first.
        let before = std::fs::read_to_string(case.join("constant/transportProperties")).unwrap();
        app.temperature = 313.15;
        frame_at(
            &mut app,
            &ctx,
            SIZES[0],
            vec![key(egui::Key::F8, egui::Modifiers::NONE)],
        );
        assert!(!app.toolbar.readiness_open, "{}", app.status);
        assert!(
            matches!(
                app.capture_dispatch(),
                Some(Command::Solve { path, solver, .. })
                    if *path == case && solver == "foamRun"
            ),
            "{}",
            app.status
        );
        let after = std::fs::read_to_string(case.join("constant/transportProperties")).unwrap();
        assert_ne!(before, after, "the edit is written before the solve");
    }

    fn ready_case(dir: &std::path::Path) -> (Workspace, std::path::PathBuf, egui::Context) {
        let (mut app, case) = super::super::stages::tests::open_case(dir);
        let ctx = context();
        frame_at(&mut app, &ctx, SIZES[0], vec![]);
        assert_eq!(app.solve_needs(), vec![], "{}", app.status);
        (app, case, ctx)
    }

    fn f8(app: &mut Workspace, ctx: &egui::Context) {
        frame_at(
            app,
            ctx,
            SIZES[0],
            vec![key(egui::Key::F8, egui::Modifiers::NONE)],
        );
    }

    #[test]
    fn a_mesh_setting_changed_after_meshing_blocks_solve_until_the_mesh_is_generated_again() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _case, ctx) = ready_case(dir.path());
        // Not yet written to the case: Solve writes it, then sees the mesh is stale.
        app.domain.setup.internal.as_mut().unwrap().wall_layers = 2;
        f8(&mut app, &ctx);
        assert!(app.capture_dispatch().is_none(), "{}", app.status);
        assert!(app.toolbar.readiness_open);
        let again = "Mesh: The mesh settings or geometry changed: generate the mesh again.";
        assert!(app.status.contains(again), "{}", app.status);
        assert!(app
            .solve_needs()
            .iter()
            .any(|n| n.text == again && n.stage == Some(MESH)));
    }

    #[test]
    fn start_simulation_on_the_solve_stage_follows_the_same_needs() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _case, ctx) = ready_case(dir.path());
        app.navigate(Route::Setup(SOLVE));
        app.marks.mesh_stale = true;
        let mut start = None;
        for _ in 0..3 {
            let t = tree(frame_at(&mut app, &ctx, SIZES[0], vec![]));
            start = t
                .nodes
                .iter()
                .find(|(_, n)| n.label() == Some("Start simulation"))
                .map(|(_, n)| n.is_disabled());
        }
        assert_eq!(
            start,
            Some(true),
            "Start simulation is disabled while Solve needs something"
        );
        assert!(texts(&tree(frame_at(&mut app, &ctx, SIZES[0], vec![])))
            .iter()
            .any(|t| t.contains("generate the mesh again")));
        // The start itself refuses too.
        app.start(app.solve_command());
        assert!(app.capture_dispatch().is_none());
        assert!(app.status.starts_with("Solve needs: "), "{}", app.status);
    }

    fn texts(tree: &egui::accesskit::TreeUpdate) -> Vec<String> {
        tree.nodes
            .iter()
            .filter_map(|(_, n)| n.label().or(n.value()).map(str::to_owned))
            .collect()
    }

    #[test]
    fn f8_does_nothing_while_a_value_is_being_edited() {
        let ctx = context();
        let mut app = blocked();
        app.navigate(Route::Setup(PHYSICS));
        assert!(super::super::stage_layout_tests::tab_to(
            &mut app,
            &ctx,
            "Operating temperature [°C]"
        ));
        frame_at(&mut app, &ctx, SIZES[0], vec![]);
        assert!(ctx.text_edit_focused(), "the value is being edited");
        f8(&mut app, &ctx);
        assert!(!app.toolbar.readiness_open);
        assert!(!app.status.starts_with("Solve needs"), "{}", app.status);
    }

    #[test]
    fn solve_while_busy_announces_the_wait_and_opens_no_list() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _case, ctx) = ready_case(dir.path());
        let (_keep, pick) = std::sync::mpsc::channel();
        app.folder_pick = Some(pick);
        f8(&mut app, &ctx);
        assert!(!app.toolbar.readiness_open);
        assert!(app.capture_dispatch().is_none());
        assert_eq!(
            app.status,
            "Solve is unavailable: wait for the current operation to finish."
        );
    }

    #[test]
    fn solve_start_checks_refuse_a_case_without_its_dictionaries() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, case, ctx) = ready_case(dir.path());
        std::fs::remove_file(case.join("system/fvSolution")).unwrap();
        f8(&mut app, &ctx);
        assert!(app.capture_dispatch().is_none());
        assert!(
            app.status
                .contains("Solve: The configuration summary is unavailable"),
            "{}",
            app.status
        );
        // Without controlDict the case is no longer created: Mesh says so.
        std::fs::remove_file(case.join("system/controlDict")).unwrap();
        app.recheck_disk();
        app.toolbar_solve();
        assert!(app.capture_dispatch().is_none());
        assert!(
            app.status
                .contains("Mesh: Create the case on the Geometry stage."),
            "{}",
            app.status
        );
    }

    #[test]
    fn f8_on_home_does_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _case, ctx) = ready_case(dir.path());
        app.navigate(Route::Home);
        assert!(app.home_page);
        f8(&mut app, &ctx);
        assert!(app.capture_dispatch().is_none() && app.job.is_none());
        assert!(!app.toolbar.readiness_open);
    }

    #[test]
    fn the_open_list_keeps_the_needs_it_opened_with() {
        let ctx = context();
        let mut app = blocked();
        frame_at(&mut app, &ctx, SIZES[0], vec![]);
        app.toolbar_solve();
        for _ in 0..3 {
            frame_at(&mut app, &ctx, SIZES[0], vec![]);
        }
        app.temperature = 293.15;
        let mut list = tree(frame_at(&mut app, &ctx, SIZES[0], vec![]));
        for _ in 0..2 {
            list = tree(frame_at(&mut app, &ctx, SIZES[0], vec![]));
        }
        assert!(app.toolbar.readiness_open);
        assert!(
            has_button(&list, PHYSICS_NEED),
            "the item does not move away"
        );
    }

    #[test]
    fn a_run_shows_progress_and_cancel_in_place_of_solve() {
        let ctx = context();
        let mut app = blocked();
        frame_at(&mut app, &ctx, SIZES[1], vec![]);
        app.job = Some(fluidcraft::workspace::Job::start(Command::Check).unwrap());
        app.operation = Some(Operation::Solve);
        let mut running = tree(frame_at(&mut app, &ctx, SIZES[1], vec![]));
        for _ in 0..2 {
            running = tree(frame_at(&mut app, &ctx, SIZES[1], vec![]));
        }
        assert!(has_button(&running, "Cancel solve"));
        assert!(solve_node(&running).is_none());
        assert!(running.nodes.iter().any(|(_, n)| n
            .label()
            .or(n.value())
            .is_some_and(|l| l.starts_with("Solving…"))));
        app.toolbar_solve();
        assert!(
            !app.toolbar.readiness_open,
            "Solve does nothing during a run"
        );
        if let Some(job) = app.job.take() {
            job.cancel();
        }
    }

    #[test]
    fn every_stage_shows_the_same_toolbar_with_named_icon_tools() {
        for size in SIZES {
            for stage in [GEOMETRY, PHYSICS, MESH, SOLVE, RESULTS] {
                let ctx = context();
                let mut app = blocked();
                app.navigate(Route::Setup(stage));
                frame_at(&mut app, &ctx, size, vec![]);
                let bar = tree(frame_at(&mut app, &ctx, size, vec![]));
                assert!(
                    solve_node(&bar).is_some_and(|n| n.role() == Role::Button),
                    "{size:?} {stage}"
                );
                for tool in ViewTool::ALL {
                    assert!(has_button(&bar, tool.name()), "{size:?} {stage}: {tool:?}");
                }
                let own = if stage == RESULTS {
                    "Slice"
                } else {
                    "Show surface"
                };
                assert!(has_button(&bar, own), "{size:?} {stage}");
            }
        }
    }

    #[test]
    fn geometry_view_tools_move_the_surface_camera() {
        let ctx = context();
        let mut app = blocked();
        frame_at(&mut app, &ctx, SIZES[0], vec![]);
        let (yaw, pitch, zoom) = (app.yaw, app.pitch, app.zoom);
        app.apply_view_tool(ViewTool::OrbitLeft);
        assert!((app.yaw - (yaw - 0.1)).abs() < 1e-12);
        app.apply_view_tool(ViewTool::OrbitUp);
        assert!((app.pitch - (pitch + 0.1).clamp(-1.55, 1.55)).abs() < 1e-12);
        app.apply_view_tool(ViewTool::ZoomIn);
        assert!(app.zoom > zoom);
        app.apply_view_tool(ViewTool::Fit);
        assert_eq!((app.yaw, app.zoom), (0.65, 1.0));
    }

    fn f7(app: &mut Workspace, ctx: &egui::Context) {
        frame_at(
            app,
            ctx,
            SIZES[0],
            vec![key(egui::Key::F7, egui::Modifiers::NONE)],
        );
    }

    #[test]
    fn f5_no_longer_solves_and_f8_is_named_on_solve() {
        let ctx = context();
        let mut app = blocked();
        frame_at(&mut app, &ctx, SIZES[0], vec![]);
        frame_at(
            &mut app,
            &ctx,
            SIZES[0],
            vec![key(egui::Key::F5, egui::Modifiers::NONE)],
        );
        assert!(!app.toolbar.readiness_open);
        assert!(!app.status.starts_with("Solve needs"), "{}", app.status);
        assert_eq!(SOLVE_SHORTCUT, "F8");
        assert!(!super::super::menu_bar::SHORTCUTS
            .iter()
            .any(|(_, keys)| keys.split(", ").any(|k| k == "F5")));
    }

    #[test]
    fn f7_on_geometry_previews_then_creates_or_says_what_blocks_it() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = context();
        // No case directory: the stage's own blocker is announced.
        let mut app = Workspace::default();
        app.documents.last_recovery = Some(std::time::Instant::now());
        app.navigate(Route::Setup(GEOMETRY));
        f7(&mut app, &ctx);
        assert_eq!(app.status, "Choose a case directory with File → New.");
        assert!(app.job.is_none());
        // Geometry chosen, not previewed: F7 previews it.
        let stl = dir.path().join("part.stl");
        std::fs::write(
            &stl,
            fluidcraft::internal_flow::fixtures::cylinder(5., 30., 16).to_ascii(),
        )
        .unwrap();
        app.case = dir.path().join("case").to_string_lossy().into_owned();
        app.geometry = stl.to_string_lossy().into_owned();
        f7(&mut app, &ctx);
        assert!(app.preview_read.is_some(), "{}", app.status);
        // Nothing left to build once the case exists.
        let (mut made, _case, ctx) = ready_case(dir.path());
        made.navigate(Route::Setup(GEOMETRY));
        f7(&mut made, &ctx);
        assert!(made.job.is_none() && made.capture_dispatch().is_none());
        assert!(made.status.starts_with(NOTHING_TO_BUILD), "{}", made.status);
    }

    #[test]
    fn f7_on_geometry_creates_the_case_when_ready() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = context();
        let mut app = Workspace {
            case: dir.path().join("case").to_string_lossy().into_owned(),
            ..Default::default()
        };
        app.documents.last_recovery = Some(std::time::Instant::now());
        app.navigate(Route::Setup(GEOMETRY));
        assert_eq!(app.creation_blocker(), None);
        f7(&mut app, &ctx);
        assert!(
            matches!(app.operation, Some(Operation::Create)),
            "{}",
            app.status
        );
        if let Some(job) = app.job.take() {
            job.cancel();
        }
    }

    #[test]
    fn f7_on_mesh_generates_the_mesh_or_says_to_create_the_case() {
        let ctx = context();
        let mut app = blocked();
        app.navigate(Route::Setup(MESH));
        f7(&mut app, &ctx);
        assert_eq!(app.status, "Create the case on the Geometry stage first.");
        assert!(app.capture_dispatch().is_none());
        let dir = tempfile::tempdir().unwrap();
        let (mut app, case, ctx) = ready_case(dir.path());
        app.navigate(Route::Setup(MESH));
        f7(&mut app, &ctx);
        assert!(
            matches!(app.capture_dispatch(), Some(Command::Mesh { path }) if *path == case),
            "{}",
            app.status
        );
        // The Mesh button's own check: the mesh dictionaries.
        let dir = tempfile::tempdir().unwrap();
        let (mut app, case, ctx) = ready_case(dir.path());
        app.navigate(Route::Setup(MESH));
        std::fs::remove_file(case.join("system/blockMeshDict")).unwrap();
        f7(&mut app, &ctx);
        assert_eq!(app.status, MESH_FIRST);
        assert!(app.capture_dispatch().is_none());
    }

    #[test]
    fn f7_on_solve_is_the_guarded_solve() {
        let ctx = context();
        let mut app = blocked();
        app.navigate(Route::Setup(SOLVE));
        f7(&mut app, &ctx);
        assert!(app.toolbar.readiness_open);
        assert!(app.status.starts_with("Solve needs: "), "{}", app.status);
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _case, ctx) = ready_case(dir.path());
        app.navigate(Route::Setup(SOLVE));
        f7(&mut app, &ctx);
        assert!(
            matches!(app.capture_dispatch(), Some(Command::Solve { .. })),
            "{}",
            app.status
        );
    }

    #[test]
    fn f7_elsewhere_has_nothing_to_build_and_never_fires_while_editing_or_on_home() {
        for stage in [PHYSICS, BOUNDARY_CONDITIONS, RESULTS] {
            let ctx = context();
            let mut app = blocked();
            app.navigate(Route::Setup(stage));
            f7(&mut app, &ctx);
            assert_eq!(app.status, NOTHING_TO_BUILD, "{}", STAGES[stage]);
        }
        let ctx = context();
        let mut app = blocked();
        app.navigate(Route::Setup(PHYSICS));
        assert!(super::super::stage_layout_tests::tab_to(
            &mut app,
            &ctx,
            "Operating temperature [°C]"
        ));
        frame_at(&mut app, &ctx, SIZES[0], vec![]);
        assert!(ctx.text_edit_focused());
        f7(&mut app, &ctx);
        assert_ne!(app.status, NOTHING_TO_BUILD);
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _case, ctx) = ready_case(dir.path());
        app.navigate(Route::Setup(MESH));
        app.navigate(Route::Home);
        f7(&mut app, &ctx);
        assert!(app.capture_dispatch().is_none() && app.job.is_none());
    }

    #[test]
    fn help_lists_f7_and_f8() {
        let list = super::super::menu_bar::SHORTCUTS;
        assert!(list
            .iter()
            .any(|(what, keys)| what.starts_with("Build") && *keys == "F7"));
        assert!(list
            .iter()
            .any(|(what, keys)| what.starts_with("Solve") && *keys == "F8"));
    }

    #[test]
    fn f7_while_a_job_or_a_preview_runs_announces_the_wait_and_dispatches_nothing() {
        for stage in [GEOMETRY, MESH] {
            for kind in ["job", "preview"] {
                let dir = tempfile::tempdir().unwrap();
                let (mut app, _case, ctx) = ready_case(dir.path());
                app.navigate(Route::Setup(stage));
                let (_keep, read) = std::sync::mpsc::channel();
                if kind == "job" {
                    app.job = Some(fluidcraft::workspace::Job::start(Command::Check).unwrap());
                } else {
                    app.preview_read = Some(read);
                }
                f7(&mut app, &ctx);
                assert_eq!(app.status, BUILD_BUSY, "{} {kind}", STAGES[stage]);
                assert!(app.capture_dispatch().is_none());
                assert!(!matches!(
                    app.operation,
                    Some(Operation::Create | Operation::Mesh)
                ));
                if let Some(job) = app.job.take() {
                    job.cancel();
                }
            }
        }
    }

    fn wait_preview(app: &mut Workspace, ctx: &egui::Context) {
        for _ in 0..500 {
            frame_at(app, ctx, SIZES[0], vec![]);
            if app.preview_read.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the preview did not end");
    }

    #[test]
    fn f7_does_not_rerun_a_preview_that_failed() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = context();
        let mut app = Workspace {
            case: dir.path().join("case").to_string_lossy().into_owned(),
            ..Default::default()
        };
        app.documents.last_recovery = Some(std::time::Instant::now());
        app.navigate(Route::Setup(GEOMETRY));
        // Fails before reading: an unsupported kind.
        app.geometry = dir.path().join("part.xyz").to_string_lossy().into_owned();
        f7(&mut app, &ctx);
        assert!(app.status.starts_with("Cannot import"), "{}", app.status);
        f7(&mut app, &ctx);
        assert!(app.status.starts_with(PREVIEW_FAILED), "{}", app.status);
        assert!(app.preview_read.is_none());
        // Fails while reading: a broken STL.
        let stl = dir.path().join("broken.stl");
        std::fs::write(&stl, "solid broken\n facet nonsense\n").unwrap();
        app.geometry = stl.to_string_lossy().into_owned();
        f7(&mut app, &ctx);
        assert!(app.preview_read.is_some(), "{}", app.status);
        wait_preview(&mut app, &ctx);
        assert!(
            app.status.starts_with("Preview unavailable"),
            "{}",
            app.status
        );
        f7(&mut app, &ctx);
        assert!(app.preview_read.is_none(), "not previewed again");
        assert!(app.status.starts_with(PREVIEW_FAILED), "{}", app.status);
        // Another geometry is previewed again.
        app.geometry = dir.path().join("other.xyz").to_string_lossy().into_owned();
        f7(&mut app, &ctx);
        assert!(app.status.starts_with("Cannot import"), "{}", app.status);
    }

    /// The status region's text, as published this frame.
    fn status_region(tree: &egui::accesskit::TreeUpdate) -> Vec<String> {
        tree.nodes
            .iter()
            .filter(|(_, n)| n.role() == Role::Status)
            .filter_map(|(_, n)| n.label().map(str::to_owned))
            .collect()
    }

    #[test]
    fn a_repeated_key_press_announces_the_same_status_again() {
        let ctx = context();
        let mut app = blocked();
        app.navigate(Route::Setup(PHYSICS));
        f7(&mut app, &ctx);
        std::thread::sleep(std::time::Duration::from_millis(200));
        let shown = status_region(&tree(frame_at(&mut app, &ctx, SIZES[0], vec![])));
        assert!(shown.iter().any(|t| t == NOTHING_TO_BUILD), "{shown:?}");
        frame_at(
            &mut app,
            &ctx,
            SIZES[0],
            vec![key(egui::Key::F7, egui::Modifiers::NONE)],
        );
        // Cleared for a moment, then said again.
        let cleared = status_region(&tree(frame_at(&mut app, &ctx, SIZES[0], vec![])));
        assert!(
            !cleared.iter().any(|t| t == NOTHING_TO_BUILD),
            "{cleared:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(200));
        let again = status_region(&tree(frame_at(&mut app, &ctx, SIZES[0], vec![])));
        assert!(again.iter().any(|t| t == NOTHING_TO_BUILD), "{again:?}");
    }
}
