//! The top toolbar over the viewport (#105), the same on every setup stage:
//! Solve with its readiness list and, on Results, the Slice tool, which adds a
//! slice (#106), and the Animation controls, led by Animate, at the right end (#139). The view is navigated on the view itself (mouse, compass and
//! keys) and from View → Camera and surface, not from the toolbar (#131).
use super::*;

/// The Solve shortcut (F8). F7 builds the current
/// stage. Neither key is used by the menus or egui.
pub(super) const SOLVE_SHORTCUT: &str = "F8";
/// The build-the-current-stage shortcut.
pub(super) const BUILD_SHORTCUT: &str = "F7";
/// Solve's accessible name. The visible label is "Solve"; the name says
/// more so it is not a second "Solve" next to the Design study tree's Solve row.
pub(super) const SOLVE_NAME: &str = "Solve case";
/// Solve's icon: Fluidcraft's lightning bolt (`icons.rs`), not the media
/// play icon, which means Play on an Animation (#138).
pub(super) const SOLVE_ICON: &str = "solve";
/// Icon button side, as the Home button and the Geometry viewport's tools.
const SIZE: f32 = 28.0;
const GAP: f32 = 4.0;

/// What Solve still needs, named by the stage that provides it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Need {
    /// The stage that provides it; None when it is not a stage's (an
    /// operation is running).
    pub(super) stage: Option<usize>,
    /// "Materials: assign a material to Fluid region.", as listed and spoken.
    pub(super) text: String,
    /// Some for a Materials need: its link opens Edit material for these
    /// bodies (none: the dialog's default bodies) instead of the branch.
    pub(super) material: Option<Vec<String>>,
}

impl Need {
    /// A need its stage provides; its link goes to the stage.
    pub(super) fn of(stage: Option<usize>, text: String) -> Self {
        Self {
            stage,
            text,
            material: None,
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

/// The re-solve confirmation while results from an earlier setup are kept
/// (#202): what deleting them would remove, named before anything is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct StalePrompt {
    /// How many saved times above `0/` would be deleted.
    pub(super) times: usize,
    /// The latest saved time, as its directory name.
    pub(super) latest: String,
}

/// The confirmation's message: the count and the latest time, named.
pub(super) fn stale_prompt_message(prompt: &StalePrompt) -> String {
    format!(
        "{} saved results, latest t = {} s, will be deleted.",
        prompt.times, prompt.latest
    )
}

impl Workspace {
    /// The kept results come from an earlier setup (#202): the same test
    /// the Solve stage's Rerun state uses.
    pub(super) fn results_stale(&self) -> bool {
        let mesh_stale = self.marks.mesh_stale && self.disk.mesh;
        (self.marks.results_stale || mesh_stale) && self.disk.results
    }

    /// The confirmation's data from the case directory: the saved times
    /// above `0/` and their latest. None when there is nothing to delete;
    /// `Err` when the case directory cannot be listed, which the caller
    /// says rather than letting the solve pass over results it cannot see
    /// (#202).
    pub(super) fn stale_solve_prompt(&self) -> Result<Option<StalePrompt>, String> {
        let times = fluidcraft::reports::stale_times(std::path::Path::new(&self.case))
            .map_err(|error| format!("Cannot check the saved results: {error:#}"))?;
        let Some(latest) = times.last() else {
            return Ok(None);
        };
        Ok(Some(StalePrompt {
            times: times.len(),
            latest: latest.clone(),
        }))
    }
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
    /// The delete-results confirmation, while a Solve waits on it (#202).
    pub(super) stale_prompt: Option<StalePrompt>,
    /// Whether the confirmation's safe control has taken its first focus
    /// yet, as in the history confirmation (#202).
    pub(super) stale_prompt_focused: bool,
}

impl Workspace {
    /// What Solve still needs, one item per missing thing, in stage order.
    /// It uses each stage's own completion check (the Design study tree's), so the
    /// list says what the stages say. Geometry's checks gate creating the
    /// case: once the case files exist, a geometry change shows as a mesh to
    /// generate again (Mesh's Rerun, which blocks Solve), so only a Geometry
    /// review still holds Solve back there.
    pub(super) fn solve_needs(&self) -> Vec<Need> {
        let mut needs: Vec<Need> = Vec::new();
        for (stage, name) in STAGES.iter().enumerate().take(MESH + 1).skip(GEOMETRY) {
            match self.stage_state(stage) {
                stages::State::Missing(_) if stage == GEOMETRY && self.disk.created => {}
                // Materials: one need per body with no material, each a link
                // that opens Edit material for it.
                stages::State::Missing(_) if stage == PHYSICS => {
                    needs.extend(self.material_needs().into_iter().map(|(body, why)| Need {
                        stage: Some(PHYSICS),
                        text: format!("{name}: {why}"),
                        material: Some(body.into_iter().collect()),
                    }));
                }
                stages::State::Missing(why) | stages::State::Review(why) => {
                    needs.push(Need::of(Some(stage), format!("{name}: {why}")));
                }
                stages::State::Rerun(why) if stage == MESH => {
                    needs.push(Need::of(Some(stage), format!("{name}: {why}")));
                }
                _ => {}
            }
        }
        if needs.is_empty() && !self.case_editable() {
            needs.push(Need::of(
                None,
                "Wait for the current operation to finish.".into(),
            ));
        }
        needs
    }

    /// The Solve stage's own start checks, read from the case files: only
    /// when Solve is pressed, not every frame.
    pub(super) fn solve_start_need(&self) -> Option<Need> {
        let case = std::path::Path::new(&self.case);
        let need = |text: &str| Some(Need::of(Some(SOLVE), format!("{}: {text}", STAGES[SOLVE])));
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

    /// F7: build the selected branch through its panel's own button path:
    /// Geometry previews the geometry or creates the case, Mesh generates the
    /// mesh, Solve opens the Solve dialog as every request for a solve does
    /// (#221); focus returns to `back` when it closes. Other branches, and a
    /// branch with no panel selected over one, build nothing.
    pub(super) fn build_stage(&mut self, back: Option<egui::Id>) {
        let Some(panel) = self.selected_branch().panel() else {
            self.announce(NOTHING_TO_BUILD);
            return;
        };
        match panel {
            SOLVE => self.open_solve_dialog(back),
            _ if !matches!(panel, GEOMETRY | MESH) => self.announce(NOTHING_TO_BUILD),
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
                if let Some(why) = self.bodies_blocker() {
                    self.announce(&why);
                } else {
                    // Generate mesh, after Autosize when no size is set (#29).
                    self.generate_mesh();
                }
            }
        }
    }

    /// The time the status pacer goes by: the clock, or a test's chosen time.
    pub(super) fn status_now(&self) -> std::time::Instant {
        #[cfg(test)]
        if let Some(now) = self.status_clock {
            return now;
        }
        std::time::Instant::now()
    }

    /// Set the status from a key press: the same text again is said again.
    pub(super) fn announce(&mut self, text: &str) {
        if self.status == text {
            let now = self.status_now();
            self.status_pacer.repeat(now);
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

    /// The Solve dialog's Solve (#221): start the Solve stage's solve when
    /// ready, otherwise list (under the toolbar's Solve) and announce what it
    /// needs and start nothing. Every request for a solve (the toolbar's
    /// Solve, F8, F7 on Solve, the Solve row's Solve…) opens the dialog
    /// instead, through [`Self::open_solve_dialog`].
    pub(super) fn start_solve(&mut self) {
        if self.job.is_some() {
            return;
        }
        // A value being typed (Ranks) is the one the run uses.
        self.commit_drafts();
        if !self.case_editable() {
            // Nothing in a list could be acted on: say so only.
            self.toolbar.readiness_open = false;
            self.announce(BUSY);
            return;
        }
        // Solve before there is a mesh runs Autosize first when no size is
        // set (CONTEXT.md **Solve**, #29): the mesh it then needs is sized.
        // When it can't (no model yet), the readiness list says why.
        if !self.disk.mesh && self.needs_autosize() && self.fluid_surface().is_ok() {
            self.autosize();
        }
        // Pending edits first, so a mesh they make stale is seen now.
        if let Err(error) = self.flush_case_files() {
            self.status = error.to_string();
            return;
        }
        let needs = self.all_solve_needs();
        if needs.is_empty() {
            self.toolbar.readiness_open = false;
            // The case files are written first (the pre-solve flush).
            self.start(self.solve_command());
            return;
        }
        // Solve meshes first (#48): when the only thing Solve needs is the
        // mesh — missing or out of date — the mesh is generated, and the
        // solve starts by itself when it finishes (CONTEXT.md **Solve**).
        // Anything else still lists what is needed.
        if needs.iter().all(|need| need.stage == Some(MESH)) {
            self.toolbar.readiness_open = false;
            self.start(self.mesh_command());
            // The mesh runs behind the document capture: say what happens
            // next only once it is really queued, replacing the capture
            // notice as the continue message does. A refused start keeps
            // its own status and starts nothing later.
            if matches!(self.capture_dispatch(), Some(Command::Mesh { .. })) {
                self.solve_after_mesh = true;
                self.announce(MESH_THEN_SOLVE);
            }
            return;
        }
        self.toolbar.readiness_open = true;
        self.toolbar.focus_readiness = true;
        self.announce(&readiness_announcement(&needs));
        self.toolbar.needs = needs;
    }

    /// The confirmation's Delete (#202): delete the kept results and the
    /// run report, then start the solve, which now begins at 0. A failed
    /// deletion starts nothing and says why.
    pub(super) fn confirm_stale_solve(&mut self) {
        self.toolbar.stale_prompt = None;
        let case = std::path::Path::new(&self.case);
        match fluidcraft::reports::delete_saved_times(case) {
            Ok(times) => {
                self.marks.results_stale = false;
                self.recheck_disk();
                self.announce(&format!(
                    "Deleted {times} stale results; the solve starts at 0."
                ));
                self.start(self.solve_command());
            }
            Err(error) => {
                self.status = format!("Cannot delete the stale results: {error:#}");
            }
        }
    }

    /// The delete-results confirmation while a Solve waits on it (#202):
    /// what deleting would remove, named before anything is. Cancel deletes
    /// nothing and starts nothing.
    pub(super) fn stale_solve_modal(&mut self, ctx: &egui::Context) {
        let Some(prompt) = self.toolbar.stale_prompt.clone() else {
            return;
        };
        let mut action = None;
        let modal =
            egui::Modal::new(egui::Id::unique("stale-solve-confirmation")).show(ctx, |ui| {
                ui.heading("Delete results?");
                ctx.accesskit_node_builder(ui.scope_id(), |node| {
                    node.set_role(egui::accesskit::Role::Dialog);
                    node.set_label("Delete results?");
                });
                ui.label(stale_prompt_message(&prompt));
                ui.label(
                    "The mesh, the initial fields in 0/ and every setup file are kept; \
                 the solve starts at 0.",
                );
                let delete = ui.button("Delete results and solve");
                if delete.clicked() {
                    action = Some(true);
                }
                let cancel = ui.button("Cancel");
                if cancel.clicked() {
                    action = Some(false);
                }
                // The safe control takes focus first, as in the other
                // confirmations: Enter must not delete by accident. The
                // first frame forces it even when the Solve button still
                // holds focus; later frames only take it when nothing is
                // focused.
                if self.toolbar.stale_prompt_focused || ctx.memory(|m| m.focused().is_none()) {
                    cancel.request_focus();
                }
                self.toolbar.stale_prompt_focused = true;
            });
        match action {
            Some(true) => {
                self.toolbar.stale_prompt_focused = false;
                self.confirm_stale_solve();
            }
            Some(false) => {
                self.toolbar.stale_prompt_focused = false;
                self.toolbar.stale_prompt = None;
            }
            None => {
                if modal.should_close() {
                    self.toolbar.stale_prompt_focused = false;
                    self.toolbar.stale_prompt = None;
                }
            }
        }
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
                self.status = "Load a saved field first, then add a plane.".into();
            }
            Slice::Full => {
                self.status = format!(
                    "{} planes at most; remove one first.",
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

    /// The toolbar: Solve, and on Results the Slice tool and the Animation
    /// controls. It wraps at
    /// narrow widths.
    pub(super) fn viewport_toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(GAP, GAP);
            self.solve_tool(ui);
            if self.stage == RESULTS {
                ui.separator();
                let (rect, _) = ui.allocate_exact_size(vec2(SIZE, SIZE), Sense::hover());
                // While the Global panel is open, the saved results cannot be
                // modified (#326): no new Plane.
                let read_only = self.fields.global_active();
                ui.add_enabled_ui(!read_only, |ui| {
                    let response = kit::icon_button_at(ui, rect, "section", "Plane");
                    if response.clicked() {
                        self.toolbar_slice();
                    }
                    if read_only {
                        response.on_disabled_hover_text(fields::GLOBAL_MODE_ON);
                    }
                });
                // The Animation controls, led by Animate, at the right end
                // (#139, #137).
                let locked = !self.case_editable();
                self.fields.animate_tool(ui, locked, SIZE);
            }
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
        let solve = kit::icon_label_action(ui, "Solve", Some(SOLVE_ICON), true, ready);
        let description = if ready {
            "Opens the Solve dialog; its Solve runs the simulation.".to_owned()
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
        // The same dialog as the Solve row's Solve… and F8 (#221): only its
        // own Solve starts the run.
        if solve.clicked() {
            self.open_solve_dialog(Some(solve.id));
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
        if let Some(index) = chosen {
            self.toolbar.readiness_open = false;
            self.follow_need(&needs[index], Some(solve.id));
        }
    }

    /// A readiness link chosen: open Edit material for a Materials need,
    /// else go to the need's branch.
    pub(super) fn follow_need(&mut self, need: &Need, back: Option<egui::Id>) {
        match (&need.material, need.stage) {
            (Some(bodies), _) => {
                self.navigate(Route::Setup(PHYSICS));
                self.open_material_dialog(bodies.clone(), back);
            }
            (None, Some(stage)) => self.navigate(Route::Setup(stage)),
            (None, None) => {}
        }
    }
}

/// What F7 says while another operation holds the case.
pub(super) const BUILD_BUSY: &str = "Unavailable: wait for the current operation to finish.";
/// What F7 says when the last preview of this geometry failed.
pub(super) const PREVIEW_FAILED: &str =
    "The last preview of this geometry failed; see Diagnostics.";
/// Why Mesh cannot build yet.
pub(super) const MESH_FIRST: &str = "Create the case in Geometry first.";
/// What F7 says on a stage that builds nothing.
pub(super) const NOTHING_TO_BUILD: &str = "Nothing to build for this branch";

/// What the Solve dialog's Solve says while another operation holds the case.
pub(super) const BUSY: &str = "Solve is unavailable: wait for the current operation to finish.";
/// What Solve says while it generates the mesh before the run (#48).
pub(super) const MESH_THEN_SOLVE: &str = "Meshing first, then solving.";

/// The readiness list, spoken through the status area.
pub(super) fn readiness_announcement(needs: &[Need]) -> String {
    let items: Vec<&str> = needs.iter().map(|n| n.text.as_str()).collect();
    format!("Solve needs: {}", items.join(" "))
}

/// The open readiness list: a heading and one button per need that goes to
/// its stage (or, for a body with no material, opens Edit material). Returns
/// the index of the need chosen.
fn readiness_list(ui: &mut egui::Ui, needs: &[Need], focus_first: bool) -> Option<usize> {
    ui.label("Before Solve can start:");
    let mut chosen = None;
    for (i, need) in needs.iter().enumerate() {
        let response = match need.stage {
            Some(stage) => {
                let tip = match need.material {
                    Some(_) => format!("Open {}", material_dialogs::EDIT_MATERIAL_ITEM),
                    None => format!("Go to {}", STAGES[stage]),
                };
                let response = ui.button(&need.text).on_hover_text(tip);
                if response.clicked() {
                    chosen = Some(i);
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

#[cfg(all(test, feature = "gui-tests"))]
mod tests {
    use super::super::stage_layout_tests::{context, frame_at, key, SIZES};
    use super::*;
    use egui::accesskit::Role;

    const PHYSICS_NEED: &str = "Materials: assign a material to External volume.";
    const MESH_NEED: &str = "Mesh: Create the case in Geometry.";

    /// A new case with its flow box Unassigned, an Environment outside
    /// every fluid's data and no case files yet.
    fn blocked() -> Workspace {
        let mut app = Workspace {
            case: "case".into(),
            ..Default::default()
        };
        app.materials.environment.temperature_k = 400.;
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

    /// Ask for a solve with F8 or a click on the toolbar's Solve: the
    /// Solve dialog opens and nothing starts (#221). Then press the
    /// dialog's own Solve, the one control that starts the run.
    fn solve_through_dialog(
        app: &mut Workspace,
        ctx: &egui::Context,
        size: egui::Vec2,
        press: &str,
    ) {
        use super::super::geometry_import::gui_tests::{click_at, node_centre};
        let none = egui::Modifiers::NONE;
        if press == "F8" {
            frame_at(app, ctx, size, vec![key(egui::Key::F8, none)]);
        } else {
            let at = node_centre(frame_at(app, ctx, size, vec![]), SOLVE_NAME);
            click_at(app, ctx, size, at, egui::PointerButton::Primary, none);
        }
        assert!(
            app.solve_dialog.is_some(),
            "{size:?} {press}: the Solve dialog opens: {}",
            app.status
        );
        assert!(app.job.is_none() && app.capture_dispatch().is_none());
        assert!(!app.toolbar.readiness_open, "{size:?} {press}");
        // A modal's first frame lays it out unseen.
        frame_at(app, ctx, size, vec![]);
        let at = node_centre(
            frame_at(app, ctx, size, vec![]),
            super::super::solve_dialog::SOLVE_BUTTON_NAME,
        );
        click_at(app, ctx, size, at, egui::PointerButton::Primary, none);
        assert!(app.solve_dialog.is_none(), "{size:?} {press}: closed");
    }

    #[test]
    fn solve_needs_name_each_stage_and_clear_when_ready() {
        let mut app = blocked();
        let needs = app.solve_needs();
        assert!(
            needs.contains(&Need {
                stage: Some(PHYSICS),
                text: PHYSICS_NEED.into(),
                material: Some(vec!["flow_box".into()]),
            }),
            "{needs:?}"
        );
        assert!(
            needs.contains(&Need::of(Some(MESH), MESH_NEED.into())),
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
        app.disk.mesh = true;
        // Water on the flow box: the Environment outside its data warns
        // but does not hold Solve back.
        app.give_water();
        assert_eq!(app.solve_needs(), vec![]);
        assert!(app
            .material_warning()
            .is_some_and(|w| w.starts_with("Water: the Environment (126.85 °C)")));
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
                solve_through_dialog(&mut app, &ctx, size, press);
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
                // Activating the Materials item opens Edit material for the
                // Unassigned body, on Materials, and closes the list.
                frame_at(
                    &mut app,
                    &ctx,
                    size,
                    vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
                );
                frame_at(&mut app, &ctx, size, vec![]);
                assert_eq!(app.stage, PHYSICS, "{size:?} {press}");
                assert_eq!(
                    app.material_dialog.as_ref().map(|d| d.bodies.clone()),
                    Some(vec!["flow_box".to_owned()]),
                    "{size:?} {press}"
                );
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
        app.start_solve();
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
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, case) = super::super::stages::tests::open_case(dir.path());
        let ctx = context();
        frame_at(&mut app, &ctx, SIZES[0], vec![]);
        assert_eq!(app.solve_needs(), vec![], "{}", app.status);
        // An edit not yet written that keeps the mesh: Solve writes it first.
        let before = std::fs::read_to_string(case.join("constant/transportProperties")).unwrap();
        app.materials.environment.temperature_k = 313.15;
        solve_through_dialog(&mut app, &ctx, SIZES[0], "F8");
        assert!(!app.toolbar.readiness_open, "{}", app.status);
        // The edit made the kept results stale: #202 asks before deleting
        // them, and starts nothing until then.
        assert!(app.toolbar.stale_prompt.is_some(), "{}", app.status);
        assert!(app.capture_dispatch().is_none(), "{}", app.status);
        app.confirm_stale_solve();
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

    /// #48: Solve meshes first when the mesh is out of date: the mesh is
    /// generated first, and the solve waits for it. Driven through
    /// `start_solve` without a frame: the document capture worker finishes
    /// on its own thread, and a frame in between would let the queued mesh
    /// start before the assertion reads it (the race CI caught).
    #[test]
    fn a_mesh_setting_changed_after_meshing_meshes_first() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, _case, _ctx) = ready_case(dir.path());
        // Not yet written to the case: Solve writes it, then sees the mesh is stale.
        app.domain.setup.internal.as_mut().unwrap().wall_layers = 2;
        app.start_solve();
        // The mesh is generated first, and the solve waits for it.
        assert!(
            matches!(app.capture_dispatch(), Some(Command::Mesh { .. })),
            "{}",
            app.status
        );
        assert!(app.solve_after_mesh);
        assert!(!app.toolbar.readiness_open);
        assert_eq!(app.status, MESH_THEN_SOLVE);
    }

    /// #48: the solve that waited for the mesh starts by itself once the
    /// mesh finishes well. Driven from the finished-mesh state directly:
    /// simulating completion through the capture worker above would need
    /// the worker joined first, which is the capture's own concern.
    #[test]
    fn a_finished_mesh_starts_the_waiting_solve() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, case, ctx) = ready_case(dir.path());
        // The mesh has finished and the solve is waiting for it. A fresh
        // mesh clears the marks the old results would otherwise carry
        // (#202), so the solve starts without the delete confirmation;
        // the fixture's fake saved result is removed to match.
        std::fs::remove_dir_all(case.join("0.5")).unwrap();
        app.disk.results = false;
        app.solve_after_mesh = true;
        app.disk.mesh = true;
        app.marks.mesh_stale = false;
        app.marks.results_stale = false;
        app.finish_terminal(&ctx, Ok(()));
        assert!(
            matches!(app.capture_dispatch(), Some(Command::Solve { .. })),
            "{}",
            app.status
        );
        assert!(!app.solve_after_mesh);
    }

    /// #221: the Solve branch's pane lists what Solve needs, and none of its
    /// controls starts a run: its Solve… opens the Solve dialog.
    #[test]
    fn the_solve_pane_lists_the_needs_and_starts_no_run() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, _case, ctx) = ready_case(dir.path());
        app.navigate(Route::Setup(SOLVE));
        app.menu_bar.task_pane = true;
        app.marks.mesh_stale = true;
        let mut labels = Vec::new();
        for _ in 0..3 {
            labels = texts(&tree(frame_at(&mut app, &ctx, SIZES[0], vec![])));
        }
        assert!(
            labels.iter().any(|t| t.contains("generate the mesh again")),
            "{labels:?}"
        );
        assert!(
            !labels.iter().any(|t| t == "Start simulation"),
            "no direct start in the pane: {labels:?}"
        );
        assert!(
            labels.iter().any(|t| t == solve_dialog::SOLVE_ITEM),
            "{labels:?}"
        );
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
        app.navigate(Route::Setup(SOLVE));
        assert!(super::super::stage_layout_tests::tab_to(
            &mut app, &ctx, "Ranks"
        ));
        frame_at(&mut app, &ctx, SIZES[0], vec![]);
        assert!(ctx.text_edit_focused(), "the value is being edited");
        f8(&mut app, &ctx);
        assert!(app.solve_dialog.is_none());
        assert!(!app.toolbar.readiness_open);
        assert!(!app.status.starts_with("Solve needs"), "{}", app.status);
    }

    #[test]
    fn solve_while_busy_announces_the_wait_and_opens_no_list() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, _case, ctx) = ready_case(dir.path());
        let (_keep, pick) = std::sync::mpsc::channel();
        app.folder_pick = Some(pick);
        // F8 opens no dialog while the case is held, and says so.
        f8(&mut app, &ctx);
        assert!(app.solve_dialog.is_none());
        assert!(!app.toolbar.readiness_open);
        assert!(app.capture_dispatch().is_none());
        assert_eq!(
            app.status,
            "Solve dialog unavailable while an operation runs"
        );
        // The dialog's Solve, should the case become held while it is
        // open, starts nothing either.
        app.start_solve();
        assert!(!app.toolbar.readiness_open);
        assert!(app.capture_dispatch().is_none());
        assert_eq!(app.status, BUSY);
    }

    #[test]
    fn solve_start_checks_refuse_a_case_without_its_dictionaries() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, case, ctx) = ready_case(dir.path());
        // fvSolution is a generated dictionary (#48): the pre-solve flush
        // writes it again, so deleting it would be repaired and Solve would
        // start. momentumTransport is read by the configuration summary but
        // never written by the case update, so deleting it is what makes the
        // summary unavailable.
        std::fs::remove_file(case.join("constant/momentumTransport")).unwrap();
        solve_through_dialog(&mut app, &ctx, SIZES[0], "F8");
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
        app.start_solve();
        assert!(app.capture_dispatch().is_none());
        assert!(
            app.status.contains("Mesh: Create the case in Geometry."),
            "{}",
            app.status
        );
    }

    #[test]
    fn f8_on_home_does_nothing() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, _case, ctx) = ready_case(dir.path());
        app.navigate(Route::Home);
        assert!(app.home_page);
        f8(&mut app, &ctx);
        assert!(app.capture_dispatch().is_none() && app.job.is_none());
        assert!(app.solve_dialog.is_none());
        assert!(!app.toolbar.readiness_open);
    }

    #[test]
    fn the_open_list_keeps_the_needs_it_opened_with() {
        let ctx = context();
        let mut app = blocked();
        frame_at(&mut app, &ctx, SIZES[0], vec![]);
        app.start_solve();
        for _ in 0..3 {
            frame_at(&mut app, &ctx, SIZES[0], vec![]);
        }
        app.materials.environment.temperature_k = 293.15;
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
        // Runs until cancelled: a real Check could end, and be collected,
        // before a slow machine draws the frames below (#162).
        app.job = Some(fluidcraft::workspace::Job::until_cancelled().unwrap());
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
        app.start_solve();
        assert!(
            !app.toolbar.readiness_open,
            "Solve does nothing during a run"
        );
        if let Some(job) = app.job.take() {
            job.cancel();
        }
    }

    /// The icons a frame drew, by the name asked for, as the kit resolved them.
    fn icons_drawn(
        app: &mut Workspace,
        ctx: &egui::Context,
        size: egui::Vec2,
    ) -> Vec<kit::icons::audit::Requested> {
        kit::icons::audit::start();
        frame_at(app, ctx, size, vec![]);
        let drawn = kit::icons::audit::take();
        kit::icons::audit::stop();
        drawn
    }

    /// Solve draws Fluidcraft's own lightning bolt, never the media play
    /// icon, which is Play's on an Animation only (#138).
    fn assert_bolt_not_play(drawn: &[kit::icons::audit::Requested], state: &str) {
        let bolt = drawn.iter().find(|r| r.name == SOLVE_ICON);
        assert!(
            bolt.is_some_and(|r| r.master == SOLVE_ICON && !r.placeholder),
            "{state}: {drawn:?}"
        );
        assert!(
            !drawn.iter().any(|r| r.name == "play"),
            "{state}: {drawn:?}"
        );
    }

    #[test]
    fn solve_draws_the_lightning_bolt_and_never_the_play_icon() {
        let dir = crate::test_dirs::tempdir().unwrap();
        for size in SIZES {
            let ctx = context();
            // Not ready, then with its readiness list open.
            let mut app = blocked();
            frame_at(&mut app, &ctx, size, vec![]);
            assert_bolt_not_play(&icons_drawn(&mut app, &ctx, size), "not ready");
            app.start_solve();
            assert!(app.toolbar.readiness_open);
            frame_at(&mut app, &ctx, size, vec![]);
            assert_bolt_not_play(&icons_drawn(&mut app, &ctx, size), "list open");
            // While a run holds the case, Cancel stands in its place.
            app.toolbar.readiness_open = false;
            app.job = Some(fluidcraft::workspace::Job::until_cancelled().unwrap());
            app.operation = Some(Operation::Solve);
            let running = icons_drawn(&mut app, &ctx, size);
            assert!(!running.iter().any(|r| r.name == "play"), "{running:?}");
            assert!(running.iter().any(|r| r.name == "stop"), "{running:?}");
            if let Some(job) = app.job.take() {
                job.cancel();
            }
        }
        // Ready.
        let (mut app, _case, ctx) = ready_case(dir.path());
        for size in SIZES {
            frame_at(&mut app, &ctx, size, vec![]);
            assert_bolt_not_play(&icons_drawn(&mut app, &ctx, size), "ready");
        }
    }

    #[test]
    fn every_stage_shows_solve_and_no_view_buttons_and_results_adds_slice() {
        use super::super::stage_layout_tests::REMOVED_VIEW_BUTTONS;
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
                for removed in REMOVED_VIEW_BUTTONS {
                    assert!(!has_button(&bar, removed), "{size:?} {stage}: {removed}");
                }
                assert_eq!(
                    has_button(&bar, "Plane"),
                    stage == RESULTS,
                    "{size:?} {stage}"
                );
            }
        }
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
        let dir = crate::test_dirs::tempdir().unwrap();
        let ctx = context();
        // No study: the stage's own blocker is announced.
        let mut app = Workspace::default();
        app.documents.last_recovery = Some(std::time::Instant::now());
        app.navigate(Route::Setup(GEOMETRY));
        f7(&mut app, &ctx);
        assert_eq!(app.status, "Start a study with File → New.");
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
        let dir = crate::test_dirs::tempdir().unwrap();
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
        assert_eq!(app.status, "Create the case in Geometry first.");
        assert!(app.capture_dispatch().is_none());
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, case, ctx) = ready_case(dir.path());
        app.navigate(Route::Setup(MESH));
        f7(&mut app, &ctx);
        assert!(
            matches!(app.capture_dispatch(), Some(Command::Mesh { path }) if *path == case),
            "{}",
            app.status
        );
        // The Mesh button's own check: the mesh dictionaries.
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, case, ctx) = ready_case(dir.path());
        app.navigate(Route::Setup(MESH));
        std::fs::remove_file(case.join("system/blockMeshDict")).unwrap();
        f7(&mut app, &ctx);
        assert_eq!(app.status, MESH_FIRST);
        assert!(app.capture_dispatch().is_none());
    }

    /// F7 builds the selected branch, not the panel hidden behind it: a
    /// branch with no panel (the Note, Design, Scenario, Initial conditions)
    /// selected over Mesh or Geometry has nothing to build.
    #[test]
    fn f7_on_a_branch_with_no_panel_builds_nothing_behind_it() {
        use crate::study_tree::Branch;
        for branch in [
            Branch::Note,
            Branch::Design,
            Branch::Scenario,
            Branch::InitialConditions,
        ] {
            for stage in [GEOMETRY, MESH] {
                // A case with nothing to wait for: Mesh would generate it.
                let dir = crate::test_dirs::tempdir().unwrap();
                let (mut app, _case, ctx) = ready_case(dir.path());
                app.navigate(Route::Setup(stage));
                app.select_branch(branch);
                assert_eq!(app.selected_branch(), branch);
                f7(&mut app, &ctx);
                assert_eq!(app.status, NOTHING_TO_BUILD, "{branch:?} over {stage}");
                assert!(app.capture_dispatch().is_none(), "{branch:?} over {stage}");
                // A study with no case: Mesh would say to create it first.
                let ctx = context();
                let mut app = blocked();
                app.navigate(Route::Setup(stage));
                app.select_branch(branch);
                f7(&mut app, &ctx);
                assert_eq!(app.status, NOTHING_TO_BUILD, "{branch:?} over {stage}");
            }
        }
        // Selecting Mesh again builds the mesh.
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, _case, ctx) = ready_case(dir.path());
        app.navigate(Route::Setup(MESH));
        app.select_branch(Branch::Note);
        app.select_branch(Branch::Mesh);
        f7(&mut app, &ctx);
        assert!(
            matches!(app.capture_dispatch(), Some(Command::Mesh { .. })),
            "{}",
            app.status
        );
    }

    #[test]
    fn f7_on_solve_opens_the_solve_dialog() {
        let ctx = context();
        let mut app = blocked();
        app.navigate(Route::Setup(SOLVE));
        f7(&mut app, &ctx);
        assert!(app.solve_dialog.is_some(), "{}", app.status);
        assert!(!app.toolbar.readiness_open);
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, case, ctx) = ready_case(dir.path());
        // No saved results: a run would start at once without asking
        // (#202 only guards a re-solve over kept results).
        std::fs::remove_dir_all(case.join("0.5")).unwrap();
        app.navigate(Route::Setup(SOLVE));
        f7(&mut app, &ctx);
        assert!(app.solve_dialog.is_some(), "{}", app.status);
        assert!(
            app.capture_dispatch().is_none(),
            "only the dialog's Solve runs"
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
        app.domain.enabled = true;
        app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
        app.open_boundary_dialog(
            Some(super::super::boundary_conditions::Subject::Face(
                fluidcraft::domain::Face::XMax,
            )),
            None,
        );
        assert!(super::super::stage_layout_tests::tab_to(
            &mut app,
            &ctx,
            "Gage pressure [Pa]"
        ));
        frame_at(&mut app, &ctx, SIZES[0], vec![]);
        assert!(ctx.text_edit_focused());
        f7(&mut app, &ctx);
        assert_ne!(app.status, NOTHING_TO_BUILD);
        let dir = crate::test_dirs::tempdir().unwrap();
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
                let dir = crate::test_dirs::tempdir().unwrap();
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
        let dir = crate::test_dirs::tempdir().unwrap();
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

    /// A case with saved results from an earlier setup: the marks say the
    /// results are stale, and the case directory holds the saved times and
    /// the run report (#202).
    fn stale_results_case(dir: &std::path::Path) -> (Workspace, std::path::PathBuf, egui::Context) {
        let (mut app, case) = super::super::stages::tests::open_case(dir);
        let ctx = context();
        frame_at(&mut app, &ctx, SIZES[0], vec![]);
        std::fs::create_dir(case.join("0.004")).unwrap();
        std::fs::write(case.join("fluidcraft-run.json"), "{}").unwrap();
        app.marks.results_stale = true;
        app.refresh_disk();
        (app, case, ctx)
    }

    #[test]
    fn solving_with_stale_results_asks_before_deleting_anything() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, case, _ctx) = stale_results_case(dir.path());
        app.start_solve();
        assert!(app.capture_dispatch().is_none(), "{}", app.status);
        let prompt = app.toolbar.stale_prompt.as_ref().expect("the confirmation");
        // open_case saved 0.5; the test adds 0.004.
        assert_eq!(prompt.times, 2);
        assert_eq!(prompt.latest, "0.5");
        assert!(
            app.status
                .contains("2 saved results, latest t = 0.5 s, will be deleted."),
            "{}",
            app.status
        );
        // Nothing was deleted: the saved times and the report are all there.
        assert!(case.join("0.004").is_dir() && case.join("0.5").is_dir());
        assert!(case.join("fluidcraft-run.json").is_file());
        assert!(case.join("0").is_dir());
    }

    #[test]
    fn a_solve_that_continues_saved_results_says_from_where_it_continues() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, case, _ctx) = stale_results_case(dir.path());
        // The same saved results, but the marks are current: the solve
        // continues from them instead of deleting them (#202's other path),
        // and says from where before it starts (#213).
        app.flush_case_files().unwrap();
        app.marks = Default::default();
        app.refresh_disk();
        app.start_solve();
        assert!(app.toolbar.stale_prompt.is_none());
        assert!(
            app.status.contains("The run continues from t = 0.5 s"),
            "{}",
            app.status
        );
        assert!(
            matches!(app.capture_dispatch(), Some(Command::Solve { .. })),
            "{}",
            app.status
        );
        assert!(case.join("0.5").is_dir(), "the saved time is kept");
    }

    #[test]
    fn confirming_deletes_the_stale_results_and_starts_the_solve() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, case, _ctx) = stale_results_case(dir.path());
        app.start_solve();
        assert!(app.toolbar.stale_prompt.is_some());
        app.confirm_stale_solve();
        assert!(!case.join("0.004").exists(), "the stale time is deleted");
        assert!(!case.join("0.5").exists(), "the stale time is deleted");
        assert!(case.join("0").is_dir(), "0/ is kept");
        assert!(
            !case.join("fluidcraft-run.json").exists(),
            "the report is deleted"
        );
        assert!(
            matches!(app.capture_dispatch(), Some(Command::Solve { .. })),
            "{}",
            app.status
        );
        assert!(!app.marks.results_stale);
    }

    #[test]
    fn the_confirmation_names_what_will_be_deleted_and_cancels_safely() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, case, ctx) = stale_results_case(dir.path());
        app.start_solve();
        // The modal takes a frame to appear and focus its safe control.
        let mut modal_tree = tree(frame_at(&mut app, &ctx, SIZES[0], vec![]));
        for _ in 0..3 {
            modal_tree = tree(frame_at(&mut app, &ctx, SIZES[0], vec![]));
        }
        let labels = texts(&modal_tree);
        assert!(labels.iter().any(|t| t == "Delete results?"), "{labels:?}");
        assert!(
            labels
                .iter()
                .any(|t| t.contains("2 saved results, latest t = 0.5 s, will be deleted.")),
            "{labels:?}"
        );
        assert!(
            has_button(&modal_tree, "Delete results and solve"),
            "{labels:?}"
        );
        assert!(has_button(&modal_tree, "Cancel"), "{labels:?}");
        // The safe control takes focus first: Enter must not delete.
        assert_eq!(
            focused(&modal_tree).as_deref(),
            Some("Cancel"),
            "{labels:?}"
        );
        frame_at(
            &mut app,
            &ctx,
            SIZES[0],
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        frame_at(&mut app, &ctx, SIZES[0], vec![]);
        assert!(app.toolbar.stale_prompt.is_none());
        assert!(app.capture_dispatch().is_none(), "{}", app.status);
        // Cancel deleted nothing and started nothing.
        assert!(case.join("0.004").is_dir() && case.join("0.5").is_dir());
        assert!(case.join("fluidcraft-run.json").is_file());
    }

    #[test]
    fn solving_with_current_results_starts_without_asking() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, case, _ctx) = stale_results_case(dir.path());
        // The same saved results, but the setup has not changed since: the
        // marks are current, so Solve starts as before (#202). Write the
        // case files once so the solve's own flush changes nothing and the
        // marks stay current.
        app.flush_case_files().unwrap();
        app.marks = Default::default();
        app.refresh_disk();
        app.start_solve();
        assert!(app.toolbar.stale_prompt.is_none(), "{}", app.status);
        assert!(
            matches!(app.capture_dispatch(), Some(Command::Solve { .. })),
            "{}",
            app.status
        );
        assert!(case.join("0.004").is_dir(), "nothing was deleted");
    }
}
