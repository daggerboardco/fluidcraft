//! Named alternatives for custom-painted controls; no separate reduced workflow.
use super::*;

pub(super) fn status(ui: &mut egui::Ui, text: &str) {
    let response = ui.label(text);
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_role(egui::accesskit::Role::Status);
        node.set_label(text);
        node.set_live(egui::accesskit::Live::Polite);
    });
}

impl Workspace {
    pub(super) fn accessibility_shortcuts(&mut self, ctx: &egui::Context) {
        // Modified navigation shortcuts never steal unmodified text-editing keys.
        let focused = ctx.memory(|m| m.focused());
        let mut moved = false;
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowLeft)) {
            self.go_back();
            moved = true;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::ALT, egui::Key::Home)) {
            self.navigate(Route::Home);
            moved = true;
        }
        // The focused control usually vanishes with the page it was on; land on
        // the persistent Workspace commands trigger unless a confirmation or
        // another control takes focus first.
        if moved {
            self.commands_return = Some((2, focused));
        }
    }

    pub(super) fn accessibility_menu(&mut self, ui: &mut egui::Ui) {
        let menu = ui.menu_button("Workspace commands", |ui| {
            ui.set_max_width(340.0);
            egui::ScrollArea::vertical().max_height(480.0).show(ui, |ui| {
            ui.label("Tab / Shift+Tab: move focus; Enter / Space: activate. Alt+Left: Back; Alt+Home: Home.");
            ui.add_enabled_ui(self.navigation_enabled(), |ui| {
                for (name, action) in [
                    ("Home", HomeAction::Start), ("New setup", HomeAction::New),
                    ("Open document…", HomeAction::Open), ("Import geometry…", HomeAction::Import),
                    ("Templates", HomeAction::Templates), ("Box baseline example / template", HomeAction::Box),
                    ("Resume current setup", HomeAction::Resume),
                ] {
                    if ui.button(name).clicked() { self.choose_home(action, ui.ctx()); ui.close(); }
                }
                ui.menu_button("Recent cases", |ui| {
                for index in 0..self.recent.len() {
                    if ui.button(format!("Open recent: {}", self.recent[index])).clicked() {
                        self.choose_home(HomeAction::Recent(index), ui.ctx()); ui.close();
                    }
                }
                });
                ui.separator();
                for (index, stage) in STAGES.iter().enumerate() {
                    if ui.selectable_label(!self.home_page && self.stage == index, *stage).clicked() {
                        self.navigate(Route::Setup(index)); ui.close();
                    }
                }
            });
            ui.separator();
            if ui.add_enabled(self.case_editable(), egui::Button::new("Check OpenFOAM tools")).clicked() {
                self.start(Command::Check); ui.close();
            }
            if ui.add_enabled(self.case_editable(), egui::Button::new("Load generated surface")).clicked() {
                self.load_surface(); ui.close();
            }
            if ui.add_enabled(self.job.is_some(), egui::Button::new("Cancel operation")).clicked() {
                if let Some(job) = &self.job { job.cancel(); }
                ui.close();
            }
            ui.menu_button("Camera and surface", |ui| {
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| self.camera_controls(ui));
            });
            ui.menu_button("Status and workflow help", |ui| {
                status(ui, &self.status);
                if let Some(message) = &self.recovery { ui.label(message); }
                ui.label("Geometry, domain, boundary and material inputs precede case creation. Mesh and Solve are explicit operations. Results inspects saved fields without launching a solver. Supported domain controls generate a box or the exterior of one solid; arbitrary patch roles and internal-volume extraction are unsupported.");
                ui.label(&self.detail);
            });
            });
        });
        self.commands_focus = Some(menu.response.id);
        // Choosing an item (or Escape) closes the menu and egui drops focus
        // with the vanished item. Return it to the trigger unless the action
        // or the user has focused something else in the meantime.
        let open = menu.inner.is_some();
        let focused = ui.ctx().memory(|m| m.focused());
        if self.commands_open && !open {
            self.commands_return = Some((2, focused.filter(|id| *id != menu.response.id)));
        }
        self.commands_open = open;
        if let Some((frames, item)) = self.commands_return.take() {
            // Drop the return if the menu reopened or another control took focus.
            let moved_on = open || (focused.is_some() && focused != item);
            if !moved_on && frames > 1 {
                self.commands_return = Some((frames - 1, item));
                ui.ctx().request_repaint();
            } else if !moved_on {
                menu.response.request_focus();
            }
        }
        if self.restore_commands_focus > 0 {
            self.restore_commands_focus -= 1;
            if self.restore_commands_focus == 0 {
                menu.response.request_focus();
            }
            ui.ctx().request_repaint();
        }
    }

    fn camera_controls(&mut self, ui: &mut egui::Ui) {
        ui.checkbox(&mut self.visible, "Show surface");
        if ui.button("Fit view").clicked() {
            self.fit();
        }
        for (label, direction) in [
            ("View +X", [1.0_f64, 0.0, 0.0]),
            ("View −X", [-1.0, 0.0, 0.0]),
            ("View +Y", [0.0, 1.0, 0.0]),
            ("View −Y", [0.0, -1.0, 0.0]),
            ("View +Z", [0.0, 0.0, 1.0]),
            ("View −Z", [0.0, 0.0, -1.0]),
        ] {
            if ui.button(label).clicked() {
                self.yaw = (-direction[0]).atan2(-direction[1]);
                self.pitch = direction[2].asin();
            }
        }
        for (label, key) in [
            ("Orbit left", egui::Key::ArrowLeft),
            ("Orbit right", egui::Key::ArrowRight),
            ("Orbit up", egui::Key::ArrowUp),
            ("Orbit down", egui::Key::ArrowDown),
            ("Zoom in", egui::Key::Plus),
            ("Zoom out", egui::Key::Minus),
        ] {
            if ui.button(label).clicked() {
                self.camera_key(key, false);
            }
        }
        for (label, key) in [
            ("Pan left", egui::Key::ArrowLeft),
            ("Pan right", egui::Key::ArrowRight),
            ("Pan up", egui::Key::ArrowUp),
            ("Pan down", egui::Key::ArrowDown),
        ] {
            if ui.button(label).clicked() {
                self.camera_key(key, true);
            }
        }
        ui.label(self.surface_description());
    }

    fn surface_description(&self) -> String {
        match self.display_mesh() {
            Some(mesh) => {
                let (lo, hi) = mesh.bounding_box();
                format!("Surface wireframe: {} triangles; dimensions in metres: {:.6} × {:.6} × {:.6}. Visibility: {}. Surface preview is not volume-mesh or accuracy qualification.", mesh.triangles.len(),hi[0]-lo[0],hi[1]-lo[1],hi[2]-lo[2],self.visible)
            }
            None => {
                "No current surface loaded. Create or open a case, then load its generated surface."
                    .into()
            }
        }
    }

    fn camera_key(&mut self, key: egui::Key, shift: bool) {
        use egui::Key::*;
        match (key, shift) {
            (ArrowLeft, true) => self.pan.x -= 10.0,
            (ArrowRight, true) => self.pan.x += 10.0,
            (ArrowUp, true) => self.pan.y -= 10.0,
            (ArrowDown, true) => self.pan.y += 10.0,
            (ArrowLeft, false) => self.yaw -= 0.1,
            (ArrowRight, false) => self.yaw += 0.1,
            (ArrowUp, false) => self.pitch = (self.pitch + 0.1).clamp(-1.55, 1.55),
            (ArrowDown, false) => self.pitch = (self.pitch - 0.1).clamp(-1.55, 1.55),
            (Plus | Equals, _) => self.zoom = (self.zoom * 1.1).min(30.0),
            (Minus, _) => self.zoom = (self.zoom / 1.1).max(0.05),
            (Home, _) => self.fit(),
            _ => {}
        }
    }

    pub(super) fn viewport_accessibility(&mut self, ui: &egui::Ui, response: &egui::Response) {
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), "Surface camera")
        });
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_description(format!("{} Focus camera: arrows orbit, Shift+arrows pan, plus/minus zoom, Home fits. Named controls also available in Workspace commands.", self.surface_description()));
        });
        if response.clicked() {
            response.request_focus();
        }
        if response.has_focus() {
            ui.memory_mut(|memory| {
                memory.set_focus_lock_filter(
                    response.id,
                    egui::EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        ..Default::default()
                    },
                )
            });
            ui.painter().rect_stroke(
                response.rect.shrink(2.0),
                0,
                egui::Stroke::new(2.0, Color32::WHITE),
                egui::StrokeKind::Inside,
            );
            let keys = ui.input(|i| {
                if i.modifiers.alt || i.modifiers.ctrl || i.modifiers.command {
                    return Vec::new();
                }
                [
                    egui::Key::ArrowLeft,
                    egui::Key::ArrowRight,
                    egui::Key::ArrowUp,
                    egui::Key::ArrowDown,
                    egui::Key::Plus,
                    egui::Key::Equals,
                    egui::Key::Minus,
                    egui::Key::Home,
                ]
                .into_iter()
                .filter(|key| i.key_pressed(*key))
                .map(|key| (key, i.modifiers.shift))
                .collect::<Vec<_>>()
            });
            for (key, shift) in keys {
                self.camera_key(key, shift);
            }
        }
    }
}

// egui combo boxes publish only their label, keep the popup open after a
// keyboard choice and drop focus when Escape closes the popup. Publish the
// selected value, close on choice and return focus to the combo button.
pub(super) fn combo(
    ui: &mut egui::Ui,
    label: &str,
    current: &mut String,
    items: &[String],
) -> bool {
    let mut changed = false;
    let mut item_focus = None;
    let inner = egui::ComboBox::from_label(label)
        .selected_text(current.as_str())
        .show_ui(ui, |ui| {
            for item in items {
                let response = ui.selectable_value(current, item.clone(), item);
                if response.has_focus() {
                    item_focus = Some(response.id);
                }
                if response.clicked() {
                    changed = true;
                    ui.close();
                }
            }
        });
    let id = inner.response.id;
    // Orca on the pinned AT-SPI bridge speaks a combo box's name but not its
    // value, so the name carries the selection too.
    // TODO: drop the value from the name once the pinned AccessKit AT-SPI
    // bridge exposes combo-box values; readers may then hear it twice.
    let value = current.clone();
    let name = if value.is_empty() {
        label.to_owned()
    } else {
        format!("{label}: {value}")
    };
    ui.ctx().accesskit_node_builder(id, |node| {
        node.set_value(value);
        node.set_label(name);
    });
    // Remember which popup item (or the open combo) held focus; when the popup
    // closes, return focus only if it was lost there, never if the user moved on.
    let open = inner.inner.is_some();
    let tracked = item_focus.or((open && inner.response.has_focus()).then_some(id));
    let key = id.with("fluidcraft-combo-item-focus");
    let previous = ui.ctx().data_mut(|d| {
        let previous = d.get_temp::<Option<egui::Id>>(key).flatten();
        // Escape clears focus a frame before the popup closes; keep the owner.
        d.insert_temp(key, if open { tracked.or(previous) } else { None });
        previous
    });
    if !open {
        let focused = ui.ctx().memory(|m| m.focused());
        if previous.is_some() && (focused.is_none() || focused == previous) {
            inner.response.request_focus();
        }
    }
    changed
}

// Pinned SolidCraft browser rows and ribbon group labels are focus stops that
// publish no name, so readers announce nothing. Name the focused one from the
// host's knowledge of what it drew there; labelled widgets are untouched.
pub(super) fn name_unlabeled_focus(
    ctx: &egui::Context,
    name: impl FnOnce(egui::Rect) -> Option<String>,
) {
    let Some(id) = ctx.memory(|m| m.focused()) else {
        return;
    };
    let Some(rect) = ctx.read_response(id).map(|r| r.rect) else {
        return;
    };
    let unnamed = ctx
        .accesskit_node_builder(id, |n| {
            n.label().is_none() && n.role() == egui::accesskit::Role::Unknown
        })
        .unwrap_or(false);
    if !unnamed {
        return;
    }
    if let Some(label) = name(rect) {
        ctx.accesskit_node_builder(id, |n| {
            n.set_role(egui::accesskit::Role::Button);
            n.set_label(label);
        });
    }
}

// Some widgets (collapsing headers among them) do not scroll their enclosing
// area when Tab focuses them, leaving keyboard focus below the visible pane.
// Scroll a newly focused control of this scroll area into view once; later
// pointer scrolling is left alone.
pub(super) fn reveal_new_focus(ui: &egui::Ui, last: Option<egui::Id>) -> Option<egui::Id> {
    let focused = ui.ctx().memory(|m| m.focused());
    if focused != last {
        if let Some(rect) = focused
            .and_then(|id| ui.ctx().read_response(id))
            .map(|r| r.rect)
        {
            let clip = ui.clip_rect();
            let mine = rect.min.x >= clip.min.x - 1.0
                && rect.max.x <= clip.max.x + 1.0
                && ui.min_rect().contains_rect(rect);
            if mine && !clip.contains_rect(rect) {
                ui.scroll_to_rect(rect, None);
            }
        }
    }
    focused
}

// The pinned AccessKit AT-SPI bridge does not map `expanded`, so readers
// announce a collapsing header as "toggle button not pressed" even when open.
// Mirror openness as the toggled state the bridge does publish.
pub(super) fn disclosure_state<R>(ui: &egui::Ui, response: &egui::CollapsingResponse<R>) {
    let id = response.header_response.id;
    let open = egui::collapsing_header::CollapsingState::load(ui.ctx(), id)
        .is_some_and(|state| state.is_open());
    ui.ctx().accesskit_node_builder(id, |node| {
        node.set_toggled(if open {
            egui::accesskit::Toggled::True
        } else {
            egui::accesskit::Toggled::False
        })
    });
}

#[cfg(all(test, feature = "gui-tests"))]
mod tests {
    use super::*;
    fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }
    fn frame(
        app: &mut Workspace,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1280.0, 800.0))),
                events,
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        output.textures_delta.clear();
        output
    }
    fn focus_label(output: egui::FullOutput) -> Option<String> {
        let tree = output.platform_output.accesskit_update.unwrap();
        tree.nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .and_then(|(_, node)| node.label().map(str::to_owned))
    }
    #[test]
    fn stage_buttons_keep_focus_at_first_and_last_stage() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        for (start, button, expected) in [
            (1, "Previous", "Next"),
            (STAGES.len() - 2, "Next", "Previous"),
        ] {
            let mut app = Workspace::default();
            app.navigate(Route::Setup(start));
            frame(&mut app, &ctx, vec![]);
            let mut found = false;
            for _ in 0..80 {
                frame(
                    &mut app,
                    &ctx,
                    vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
                );
                if focus_label(frame(&mut app, &ctx, vec![])).as_deref() == Some(button) {
                    found = true;
                    break;
                }
            }
            assert!(found, "{button}");
            frame(
                &mut app,
                &ctx,
                vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
            );
            frame(&mut app, &ctx, vec![]);
            assert_ne!(app.stage, start);
            assert_eq!(
                focus_label(frame(&mut app, &ctx, vec![])).as_deref(),
                Some(expected)
            );
        }
    }
    #[test]
    fn collapsing_sections_publish_open_state() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut toggled = Vec::new();
        for open in [false, true] {
            let mut output = ctx.run_ui(Default::default(), |ui| {
                let id = ui.make_persistent_id("Advanced mesh options");
                egui::collapsing_header::CollapsingState::load_with_default_open(
                    ui.ctx(),
                    id,
                    false,
                )
                .store(ui.ctx());
                let response = egui::CollapsingHeader::new("Advanced mesh options")
                    .open(Some(open))
                    .show(ui, |ui| ui.label("body"));
                disclosure_state(ui, &response);
            });
            output.textures_delta.clear();
            let tree = output.platform_output.accesskit_update.unwrap();
            let (_, node) = tree
                .nodes
                .iter()
                .find(|(_, n)| n.label() == Some("Advanced mesh options"))
                .unwrap();
            toggled.push(node.toggled());
        }
        assert_eq!(
            toggled,
            [
                Some(egui::accesskit::Toggled::False),
                Some(egui::accesskit::Toggled::True)
            ]
        );
    }
    #[test]
    fn keyboard_cancel_hands_focus_to_commands_when_operation_ends() -> anyhow::Result<()> {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(5));
        // A joined job stays owned (never polled again) until lifecycle consumes it.
        let mut job = fluidcraft::workspace::Job::start(Command::Check)?;
        job.shutdown_and_join().ok();
        app.job = Some(job);
        frame(&mut app, &ctx, vec![]);
        let mut found = false;
        for _ in 0..80 {
            frame(
                &mut app,
                &ctx,
                vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
            );
            if focus_label(frame(&mut app, &ctx, vec![])).as_deref() == Some("Cancel operation") {
                found = true;
                break;
            }
        }
        assert!(found);
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        assert!(app.status.starts_with("Cancellation requested"));
        app.lifecycle(
            &ctx,
            Some(Err(fluidcraft::workspace::JobFailure::Cancelled)),
        );
        assert!(app.job.is_none());
        let mut label = None;
        for _ in 0..4 {
            label = focus_label(frame(&mut app, &ctx, vec![]));
        }
        assert_eq!(label.as_deref(), Some("Workspace commands"));
        Ok(())
    }
    #[test]
    fn keyboard_combo_publishes_value_closes_on_choice_and_keeps_focus() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let items: Vec<String> = ["0", "0.0001", "0.0002"].map(String::from).into();
        let mut current = "0.0002".to_owned();
        let run = |events: Vec<egui::Event>, current: &mut String| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    combo(ui, "Saved time", current, &items);
                },
            );
            output.textures_delta.clear();
            output.platform_output.accesskit_update.unwrap()
        };
        let focused = |tree: &egui::accesskit::TreeUpdate| {
            tree.nodes
                .iter()
                .find(|(id, _)| *id == tree.focus)
                .map(|(_, n)| (n.role(), n.value().map(str::to_owned)))
        };
        run(vec![], &mut current);
        run(
            vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
            &mut current,
        );
        let tree = run(vec![], &mut current);
        assert_eq!(
            focused(&tree),
            Some((egui::accesskit::Role::ComboBox, Some("0.0002".into())))
        );
        assert!(tree
            .nodes
            .iter()
            .any(|(id, n)| *id == tree.focus && n.label() == Some("Saved time: 0.0002")));
        for escape in [false, true] {
            run(
                vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
                &mut current,
            );
            run(vec![], &mut current);
            if escape {
                run(
                    vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
                    &mut current,
                );
            } else {
                run(
                    vec![key(egui::Key::ArrowDown, egui::Modifiers::NONE)],
                    &mut current,
                );
                run(
                    vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
                    &mut current,
                );
            }
            run(vec![], &mut current);
            let tree = run(vec![], &mut current);
            assert!(
                !tree.nodes.iter().any(|(_, n)| n.label() == Some("0.0001")),
                "popup closed"
            );
            let (role, value) = focused(&tree).unwrap();
            assert_eq!(role, egui::accesskit::Role::ComboBox, "escape={escape}");
            assert_eq!(value.as_deref(), Some(current.as_str()));
        }
        assert_ne!(current, "0.0002");
    }
    #[test]
    fn cancelled_step_picker_returns_focus_to_import() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        frame(&mut app, &ctx, vec![]);
        let mut found = false;
        for _ in 0..30 {
            frame(
                &mut app,
                &ctx,
                vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
            );
            if focus_label(frame(&mut app, &ctx, vec![])).as_deref() == Some("Import geometry…") {
                found = true;
                break;
            }
        }
        assert!(found);
        // Stand in for the native chooser that Enter starts on this control.
        let (sender, receiver) = std::sync::mpsc::channel();
        app.geometry_picker = true;
        app.folder_pick = Some(receiver);
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![]);
        sender.send(Ok(None)).unwrap();
        frame(&mut app, &ctx, vec![]);
        assert!(app.folder_pick.is_none());
        assert_eq!(
            focus_label(frame(&mut app, &ctx, vec![])).as_deref(),
            Some("Import geometry…")
        );
    }
    #[test]
    fn small_home_reverse_tab_reveals_example_card() {
        small_home_tab_reveals_example_card(true);
    }

    #[test]
    fn small_home_forward_tab_reveals_example_card() {
        small_home_tab_reveals_example_card(false);
    }

    fn small_home_tab_reveals_example_card(reverse: bool) {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        let mut draw = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(900.0, 600.0))),
                    events,
                    ..Default::default()
                },
                |ui| app.render(ui),
            );
            output.textures_delta.clear();
            output
        };
        draw(vec![]);
        draw(vec![]);
        draw(vec![key(egui::Key::Tab, egui::Modifiers::NONE)]);
        let mut release = key(egui::Key::Tab, egui::Modifiers::NONE);
        if let egui::Event::Key { pressed, .. } = &mut release {
            *pressed = false;
        }
        draw(vec![release]);
        if reverse {
            draw(vec![key(egui::Key::Tab, egui::Modifiers::SHIFT)]);
        } else {
            // Traverse real keyboard order rather than requesting the target ID.
            let mut found = false;
            for _ in 0..32 {
                let output = draw(vec![key(egui::Key::Tab, egui::Modifiers::NONE)]);
                let tree = output.platform_output.accesskit_update.unwrap();
                found = tree.nodes.iter().any(|(id, node)| {
                    *id == tree.focus && node.label() == Some("Box baseline walkthrough")
                });
                let mut release = key(egui::Key::Tab, egui::Modifiers::NONE);
                if let egui::Event::Key { pressed, .. } = &mut release {
                    *pressed = false;
                }
                draw(vec![release]);
                if found {
                    break;
                }
            }
            assert!(found, "forward Tab must reach the example card");
        }
        let mut output = draw(vec![]);
        for _ in 0..30 {
            output = draw(vec![]);
        }
        let tree = output.platform_output.accesskit_update.unwrap();
        let node = tree.nodes.iter().find(|(id, _)| *id == tree.focus).unwrap();
        assert_eq!(node.1.label(), Some("Box baseline walkthrough"));
        let focused = ctx.memory(|m| m.focused()).unwrap();
        let response = ctx.read_response(focused).unwrap();
        assert!(
            response.rect.bottom() <= 600.0,
            "focused card remains clipped: {:?}",
            response.rect
        );
        assert!(response.rect.top() >= 0.0);
    }

    #[test]
    fn setup_inputs_have_accessible_names_and_status_is_live() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace {
            home_page: false,
            ..Default::default()
        };
        for (stage, label) in [
            (0, "Scale to metres"),
            (3, "Operating temperature [K]"),
            (5, "Ranks"),
        ] {
            app.stage = stage;
            frame(&mut app, &ctx, vec![]);
            let output = frame(&mut app, &ctx, vec![]);
            let tree = output.platform_output.accesskit_update.unwrap();
            assert!(
                tree.nodes
                    .iter()
                    .any(|(_, n)| n.label().is_some_and(|name| name.contains(label))
                        || (!n.labelled_by().is_empty()
                            && n.labelled_by().iter().any(|id| tree.nodes.iter().any(
                                |(other, label_node)| other == id
                                    && (label_node
                                        .value()
                                        .is_some_and(|value| value.contains(label))
                                        || label_node.children().iter().any(|child| tree
                                            .nodes
                                            .iter()
                                            .any(|(other, text)| other == child
                                                && text
                                                    .value()
                                                    .is_some_and(|value| value.contains(label)))))
                            )))),
                "missing {label}: {:?}",
                tree.nodes
                    .iter()
                    .map(|(_, n)| (n.role(), n.label(), n.labelled_by()))
                    .collect::<Vec<_>>()
            );
            assert!(tree
                .nodes
                .iter()
                .any(|(_, n)| n.role() == egui::accesskit::Role::Status
                    && n.live() == Some(egui::accesskit::Live::Polite)));
            assert!(tree
                .nodes
                .iter()
                .any(|(_, n)| n.label() == Some("Surface camera")));
        }
    }
    #[test]
    fn keyboard_back_preserves_setup_and_respects_confirmation() {
        let ctx = kit::test_support::context();
        let mut app = Workspace::default();
        app.navigate(Route::New);
        frame(&mut app, &ctx, vec![]);
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::ArrowLeft, egui::Modifiers::ALT)],
        );
        assert_eq!(app.route(), Route::Home);
        app.navigate(Route::New);
        app.pending_box = true;
        frame(&mut app, &ctx, vec![]);
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::ArrowLeft, egui::Modifiers::ALT)],
        );
        assert_eq!(app.route(), Route::New);
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
        );
        assert!(!app.pending_box);
        assert_eq!(app.route(), Route::New);
    }
    #[test]
    fn confirmation_starts_on_safe_action_and_tab_stays_in_dialog() {
        confirmation_tab_cycle(false);
        confirmation_tab_cycle(true);
    }

    fn confirmation_tab_cycle(multipass: bool) {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace {
            pending_box: true,
            ..Default::default()
        };
        frame(&mut app, &ctx, vec![]);
        let initial = frame(&mut app, &ctx, vec![]);
        let tree = initial.platform_output.accesskit_update.unwrap();
        assert!(tree
            .nodes
            .iter()
            .any(|(id, node)| *id == tree.focus
                && node.label() == Some("Cancel — keep current setup")));
        for index in 0..8 {
            let modifiers = if index < 4 {
                egui::Modifiers::NONE
            } else {
                egui::Modifiers::SHIFT
            };
            let expected = if index % 2 == 0 {
                "Use in a new setup"
            } else {
                "Cancel — keep current setup"
            };
            let press = key(egui::Key::Tab, modifiers);
            let mut release = press.clone();
            if let egui::Event::Key { pressed, .. } = &mut release {
                *pressed = false;
            }
            for events in [vec![press], vec![release], vec![], vec![]] {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(
                            egui::Pos2::ZERO,
                            vec2(1280.0, 800.0),
                        )),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        app.render(ui);
                        if multipass && ui.ctx().current_pass_index() == 0 {
                            ui.ctx().request_discard("exercise native layout retry");
                        }
                    },
                );
                output.textures_delta.clear();
                assert_eq!(
                    output.platform_output.num_completed_passes,
                    if multipass { 2 } else { 1 }
                );
                let tree = output.platform_output.accesskit_update.unwrap();
                let focused = tree
                    .nodes
                    .iter()
                    .find(|(id, _)| *id == tree.focus)
                    .and_then(|(_, n)| n.label());
                assert_eq!(
                    focused,
                    Some(expected),
                    "tap {index} must move once and retain focus"
                );
            }
        }
    }

    #[test]
    fn command_menu_opens_by_tab_and_enter_without_pointer() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        frame(&mut app, &ctx, vec![]);
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
        );
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        let output = frame(&mut app, &ctx, vec![]);
        let tree = output.platform_output.accesskit_update.unwrap();
        assert!(tree
            .nodes
            .iter()
            .any(|(_, n)| n.label() == Some("New setup")));
    }

    #[test]
    fn home_status_and_modal_name_and_return_focus() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        frame(&mut app, &ctx, vec![]);
        app.status = "Operation failed: fixture".into();
        let output = frame(&mut app, &ctx, vec![]);
        assert!(output
            .platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .iter()
            .any(|(_, n)| n.role() == egui::accesskit::Role::Status
                && n.label() == Some("Operation failed: fixture")));
        app.pending_box = true;
        frame(&mut app, &ctx, vec![]);
        let output = frame(&mut app, &ctx, vec![]);
        assert!(output
            .platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .iter()
            .any(|(_, n)| n.role() == egui::accesskit::Role::Dialog
                && n.label() == Some("Create a new setup?")));
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
        );
        frame(&mut app, &ctx, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), app.commands_focus);
    }

    #[test]
    fn camera_keys_are_bounded_and_do_not_change_setup() {
        let mut app = Workspace {
            case: "case-fixture".into(),
            ..Default::default()
        };
        for _ in 0..1000 {
            app.camera_key(egui::Key::Plus, false);
            app.camera_key(egui::Key::ArrowUp, false);
        }
        assert_eq!(app.zoom, 30.0);
        assert_eq!(app.pitch, 1.55);
        app.camera_key(egui::Key::ArrowLeft, true);
        assert_eq!(app.pan.x, -10.0);
        app.camera_key(egui::Key::Home, false);
        assert_eq!(app.zoom, 1.0);
        assert_eq!(app.pan, egui::Vec2::ZERO);
        assert_eq!(app.case, "case-fixture");
    }
    #[test]
    fn workspace_command_choice_and_escape_return_focus_to_trigger() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        for escape in [false, true] {
            let mut app = Workspace::default();
            app.navigate(Route::Setup(1));
            frame(&mut app, &ctx, vec![]);
            let mut found = false;
            for _ in 0..80 {
                frame(
                    &mut app,
                    &ctx,
                    vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
                );
                if focus_label(frame(&mut app, &ctx, vec![])).as_deref()
                    == Some("Workspace commands")
                {
                    found = true;
                    break;
                }
            }
            assert!(found);
            frame(
                &mut app,
                &ctx,
                vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
            );
            frame(&mut app, &ctx, vec![]);
            assert!(app.commands_open, "menu opened");
            if escape {
                frame(
                    &mut app,
                    &ctx,
                    vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
                );
            } else {
                let mut reached = false;
                for _ in 0..40 {
                    frame(
                        &mut app,
                        &ctx,
                        vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
                    );
                    if focus_label(frame(&mut app, &ctx, vec![])).as_deref() == Some("Results") {
                        reached = true;
                        break;
                    }
                }
                assert!(reached);
                frame(
                    &mut app,
                    &ctx,
                    vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
                );
                assert_eq!(app.stage, 6);
            }
            let mut label = None;
            for _ in 0..4 {
                label = focus_label(frame(&mut app, &ctx, vec![]));
            }
            assert!(!app.commands_open, "escape={escape}");
            assert_eq!(
                label.as_deref(),
                Some("Workspace commands"),
                "escape={escape}"
            );
        }
    }
    #[test]
    fn every_stage_tab_stop_publishes_a_name() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut bad = Vec::new();
        for stage in 0..STAGES.len() {
            let mut app = Workspace::default();
            app.navigate(Route::Setup(stage));
            frame(&mut app, &ctx, vec![]);
            for (dir, mods) in [
                ("fwd", egui::Modifiers::NONE),
                ("rev", egui::Modifiers::SHIFT),
            ] {
                let mut prev = None;
                for i in 0..120 {
                    frame(&mut app, &ctx, vec![key(egui::Key::Tab, mods)]);
                    let tree = frame(&mut app, &ctx, vec![])
                        .platform_output
                        .accesskit_update
                        .unwrap();
                    // Label-associated fields are named through labelled_by on the bridge.
                    let label = tree
                        .nodes
                        .iter()
                        .find(|(id, _)| *id == tree.focus)
                        .and_then(|(_, n)| {
                            n.label().map(str::to_owned).or_else(|| {
                                (!n.labelled_by().is_empty()).then(|| "<labelled>".to_owned())
                            })
                        });
                    if label.is_none() || ctx.memory(|m| m.focused()).is_none() {
                        bad.push(format!("stage {stage} {dir} {i} after {prev:?}"));
                    }
                    prev = label;
                }
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
    #[test]
    fn tab_scrolls_task_pane_controls_into_view() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut bad = Vec::new();
        let mut sections = 0;
        for stage in 0..STAGES.len() {
            let mut app = Workspace::default();
            app.navigate(Route::Setup(stage));
            frame(&mut app, &ctx, vec![]);
            for _ in 0..70 {
                frame(
                    &mut app,
                    &ctx,
                    vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
                );
                frame(&mut app, &ctx, vec![]);
                let tree = frame(&mut app, &ctx, vec![])
                    .platform_output
                    .accesskit_update
                    .unwrap();
                let (_, node) = tree.nodes.iter().find(|(id, _)| *id == tree.focus).unwrap();
                let Some(b) = node.bounds() else { continue };
                // Task pane: right of its splitter, above the bottom workflow panel.
                if b.x0 >= 924.0 && b.y0 >= 240.0 {
                    sections += usize::from(node.label().is_some_and(|l| l.contains(" — ")));
                    if b.y1 > 722.0 {
                        bad.push(format!("stage {stage}: {:?} {b:?}", node.label()));
                    }
                }
            }
        }
        assert!(sections >= 5, "dictionary sections reached: {sections}");
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
    #[test]
    fn navigation_shortcuts_land_on_workspace_commands() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        for shortcut in [egui::Key::Home, egui::Key::ArrowLeft] {
            let mut app = Workspace::default();
            app.navigate(Route::Home);
            app.navigate(Route::Setup(6));
            frame(&mut app, &ctx, vec![]);
            for _ in 0..3 {
                frame(
                    &mut app,
                    &ctx,
                    vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
                );
            }
            frame(
                &mut app,
                &ctx,
                vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
            );
            frame(&mut app, &ctx, vec![key(shortcut, egui::Modifiers::ALT)]);
            let mut label = None;
            for _ in 0..4 {
                label = focus_label(frame(&mut app, &ctx, vec![]));
            }
            assert!(app.home_page, "{shortcut:?}");
            assert_eq!(label.as_deref(), Some("Workspace commands"), "{shortcut:?}");
        }
    }
}
