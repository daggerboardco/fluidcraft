//! Named alternatives for custom-painted controls; no separate reduced workflow.
use super::*;

/// The focus indicator of a 3D view, drawn inside its edge.
pub(super) const FOCUS_RING: egui::Stroke = egui::Stroke {
    width: 2.0,
    color: Color32::WHITE,
};

/// How a 3D view got its keyboard focus, so it draws its focus ring only
/// when focus arrived by keyboard (Tab), never after a click or drag (#131).
#[derive(Debug, Default)]
pub(super) struct ViewFocus {
    /// The view has focus because the pointer pressed on it.
    by_pointer: bool,
}

impl ViewFocus {
    /// A press of any pointer button on the view (a click or the start of
    /// a drag) gives it focus without its ring; focus that leaves the view
    /// forgets that, so the next arrival by keyboard shows the ring again.
    /// Only a real pointer counts: Space, Enter or an accessibility Click on
    /// the focused view keep its ring. Focus is taken once, on the press, so
    /// Tab still moves on while a button is held. Returns whether to draw
    /// the ring this frame.
    pub(super) fn update(&mut self, ui: &egui::Ui, response: &egui::Response) -> bool {
        let pressed = response.is_pointer_button_down_on() && ui.input(|i| i.pointer.any_pressed());
        let clicked = [
            egui::PointerButton::Primary,
            egui::PointerButton::Secondary,
            egui::PointerButton::Middle,
        ]
        .into_iter()
        .any(|button| response.clicked_by(button));
        if pressed || clicked {
            if !response.has_focus() {
                response.request_focus();
            }
            self.by_pointer = true;
        } else if !ui.memory(|m| m.has_focus(response.id)) {
            // Window focus alone (switching apps) keeps the view's own focus.
            self.by_pointer = false;
        }
        response.has_focus() && !self.by_pointer
    }
}

/// Draw [`FOCUS_RING`] just inside the part of `rect` the painter shows, so
/// all four edges are seen when the view runs on under a panel.
pub(super) fn focus_ring(painter: &egui::Painter, rect: Rect) {
    let shown = rect.intersect(painter.clip_rect());
    painter.rect_stroke(shown.shrink(2.0), 0, FOCUS_RING, egui::StrokeKind::Inside);
}

pub(super) fn status(ui: &mut egui::Ui, text: &str) {
    let response = ui.label(text);
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_role(egui::accesskit::Role::Status);
        node.set_label(text);
        node.set_live(egui::accesskit::Live::Polite);
    });
}

impl Workspace {
    /// View → Camera and surface: every camera action by name, on the view
    /// shown (the field view on Results, the surface elsewhere). With the
    /// view's own keys these replace the toolbar's old view buttons (#131).
    pub(super) fn camera_controls(&mut self, ui: &mut egui::Ui) {
        ui.checkbox(&mut self.visible, "Show surface");
        if ui.button("Fit view").clicked() {
            self.camera_key(egui::Key::Home, false);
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
                self.look_from(direction);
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

    /// What the 3D view shows, in the words of [`Workspace::view_surface`]:
    /// the sentence it paints when nothing is drawn, else the surface, how
    /// much of it is drawn and its size in the study's length unit.
    fn surface_description(&self) -> String {
        let regions = || {
            self.face_regions()
                .iter()
                .map(|name| {
                    let count = self.face_names.iter().filter(|n| *n == name).count();
                    format!("{name} ({})", face_picking::faces_count(count))
                })
                .collect::<Vec<String>>()
                .join(", ")
        };
        let unit = self.length_unit();
        let size = |mesh: &fluidcraft::geometry::StlMesh| {
            let (lo, hi) = mesh.bounding_box();
            (0..3)
                .map(|i| {
                    format!(
                        "{:.digits$}",
                        unit.from_metres(f64::from(hi[i] - lo[i])),
                        digits = unit.decimals_for(6)
                    )
                })
                .collect::<Vec<_>>()
                .join(" × ")
        };
        let tail = format!(
            "Visibility: {}. Surface preview is not volume-mesh or accuracy qualification.",
            self.visible
        );
        match self.view_surface() {
            home::ViewSurface::Said(text) => text,
            home::ViewSurface::Faces(faces) => {
                let legend = if self.pickable_faces().is_some() {
                    format!(
                        "Faces coloured by boundary region: {}. Click a face to select it, Shift or Ctrl+click adds; right-click, Shift+F10 or the Menu key opens the assignment menu. By keyboard, tick faces in the face list of Name faces… (Shift+F10 on the Geometry row) and assign them there, or with Shift+F10 here. ",
                        regions()
                    )
                } else {
                    format!("Faces coloured by boundary region: {}. ", regions())
                };
                let shown = self.shown_faces();
                let (mut drawn, mut hidden) = (0, 0);
                for (face, shown) in faces
                    .iter()
                    .zip(shown.iter().chain(std::iter::repeat(&true)))
                {
                    if *shown {
                        drawn += face.triangles.len();
                    } else {
                        hidden += face.triangles.len();
                    }
                }
                let hidden = if hidden > 0 {
                    format!(" ({hidden} hidden)")
                } else {
                    String::new()
                };
                let size = self.preview_mesh.as_ref().map(size).unwrap_or_default();
                // Geometry keeps a hidden body's faces for picking: the
                // description starts as the blank view does.
                let legend = if self.body_hidden() {
                    format!("{} {legend}", super::MODEL_HIDDEN)
                } else {
                    legend
                };
                format!(
                    "{legend}Surface faces: {drawn} triangles{hidden}; dimensions in {}: {size}. {tail}",
                    unit.symbol()
                )
            }
            home::ViewSurface::Wireframe { mesh, generated } => format!(
                "{}: {} triangles; dimensions in {}: {}. {tail}",
                if generated {
                    "Generated surface wireframe"
                } else {
                    "Surface wireframe"
                },
                mesh.triangles.len(),
                unit.symbol(),
                size(mesh)
            ),
        }
    }

    /// Look from a world direction, on the view shown.
    pub(super) fn look_from(&mut self, direction: [f64; 3]) {
        if self.stage == RESULTS {
            self.fields.look_from(direction);
            return;
        }
        self.yaw = (-direction[0]).atan2(-direction[1]);
        self.pitch = direction[2].asin();
    }

    /// A camera key (or its View menu item), on the view shown.
    pub(super) fn camera_key(&mut self, key: egui::Key, shift: bool) {
        if self.stage == RESULTS {
            self.fields.camera_key(key, shift);
            return;
        }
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
            node.set_description(format!("{} Focus camera: arrows orbit, Shift+arrows pan, plus/minus zoom, Home fits. Named controls also available in View → Camera and surface.", self.surface_description()));
        });
        let ring = self.view_focus.update(ui, response);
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
            if ring {
                focus_ring(ui.painter(), response.rect);
            }
            let keys = ui.input(|i| {
                if i.modifiers.alt || i.modifiers.ctrl || i.modifiers.command {
                    return Vec::new();
                }
                fields::CAMERA_KEYS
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
    combo_with_id(ui, label, current, items).0
}

/// [`combo`], also returning the combo button's id (for contained traversal).
pub(super) fn combo_with_id(
    ui: &mut egui::Ui,
    label: &str,
    current: &mut String,
    items: &[String],
) -> (bool, egui::Id) {
    combo_box(ui, egui::ComboBox::from_label(label), label, current, items)
}

/// A unit selector beside a value field: a combo showing only the unit's
/// symbol, named "`name`: symbol" for a screen reader ("Inlet speed unit:
/// m/s"), with the same keyboard behaviour as [`combo`].
pub(super) fn unit_combo(
    ui: &mut egui::Ui,
    name: &str,
    current: &mut String,
    items: &[String],
) -> (bool, egui::Id) {
    let combo = egui::ComboBox::from_id_salt(("unit-selector", name)).width(0.0);
    combo_box(ui, combo, name, current, items)
}

/// [`combo`] with its items in groups, each under its group's name (an
/// empty name: no heading). The names are not items: arrow keys and Tab pass
/// over them, so each item has its group's name as its accessible
/// description. The list is taller than a plain combo's, so most groups show
/// without scrolling. Returns whether the choice changed and the combo
/// button's id.
pub(super) fn grouped_combo(
    ui: &mut egui::Ui,
    label: &str,
    current: &mut String,
    groups: &[(&str, Vec<String>)],
) -> (bool, egui::Id) {
    let mut items = Vec::new();
    let mut headings = Vec::new();
    for (group, names) in groups {
        headings.push((items.len(), *group));
        items.extend(names.iter().cloned());
    }
    let combo = egui::ComboBox::from_label(label).height(GROUPED_COMBO_HEIGHT);
    combo_box_with_headings(ui, combo, label, current, &items, &headings)
}

/// The most a [`grouped_combo`]'s open list takes before it scrolls.
const GROUPED_COMBO_HEIGHT: f32 = 480.0;

fn combo_box(
    ui: &mut egui::Ui,
    combo: egui::ComboBox,
    label: &str,
    current: &mut String,
    items: &[String],
) -> (bool, egui::Id) {
    combo_box_with_headings(ui, combo, label, current, items, &[])
}

/// [`combo_box`], with `headings`: (index of the first item under it, text;
/// empty: no heading). Each item under a heading has it as its description.
fn combo_box_with_headings(
    ui: &mut egui::Ui,
    combo: egui::ComboBox,
    label: &str,
    current: &mut String,
    items: &[String],
    headings: &[(usize, &str)],
) -> (bool, egui::Id) {
    let mut changed = false;
    let mut item_focus = None;
    let scrolled = ui.scope_id().with(("fluidcraft-combo-scrolled", label));
    let inner = combo.selected_text(current.as_str()).show_ui(ui, |ui| {
        // A grouped list is long: on opening, scroll the current choice
        // into view once.
        let scroll = !headings.is_empty()
            && ui.ctx().data_mut(|d| {
                let first = d.get_temp::<bool>(scrolled).is_none();
                d.insert_temp(scrolled, true);
                first
            });
        let mut group = None;
        for (index, item) in items.iter().enumerate() {
            for (_, heading) in headings.iter().filter(|(at, _)| *at == index) {
                group = (!heading.is_empty()).then_some(*heading);
                if group.is_none() {
                    continue;
                }
                if index > 0 {
                    ui.separator();
                }
                ui.label(egui::RichText::new(*heading).strong());
            }
            let response = ui.selectable_value(current, item.clone(), item);
            // Arrow keys pass over the headings, so a screen reader hears
            // each item's group in its description.
            if let Some(group) = group {
                ui.ctx()
                    .accesskit_node_builder(response.id, |node| node.set_description(group));
            }
            if scroll && item == current {
                response.scroll_to_me(Some(egui::Align::Center));
            }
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
    if inner.inner.is_none() && !headings.is_empty() {
        // Closed: the next opening scrolls again.
        ui.ctx().data_mut(|d| d.remove::<bool>(scrolled));
    }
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
    (changed, id)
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
        app.navigate(Route::Setup(4));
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
        assert_eq!(label.as_deref(), Some("File"));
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
    fn cancelled_case_picker_returns_focus_to_browse() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        frame(&mut app, &ctx, vec![]);
        app.choose_home(HomeAction::Blank, &ctx);
        frame(&mut app, &ctx, vec![]);
        assert!(tab_to(&mut app, &ctx, "Browse…"));
        // Stand in for the native chooser that Enter starts on this control.
        let (sender, receiver) = std::sync::mpsc::channel();
        app.folder_pick = Some(receiver);
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![]);
        sender.send(Ok(None)).unwrap();
        frame(&mut app, &ctx, vec![]);
        assert!(app.folder_pick.is_none());
        assert!(app.pending_location.is_empty() && app.selection_pending());
        assert_eq!(settled_focus(&mut app, &ctx).as_deref(), Some("Browse…"));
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
        // Reverse Tab from the top reaches the last card: the pinned example.
        let card = if reverse {
            "Pipe flow"
        } else {
            "Box baseline walkthrough"
        };
        assert_eq!(node.1.label(), Some(card));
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
        app.domain.enabled = true;
        for (stage, label) in [
            (MESH, "Background cell size [mm]"),
            (PHYSICS, "Flow type"),
            (PHYSICS, "Edit material…"),
            (PHYSICS, "Edit scenario environment…"),
            (BOUNDARY_CONDITIONS, "Outlet gage pressure [Pa]"),
            (SOLVE, "Ranks"),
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
    /// Orca ignores an announcement less than 0.1 s after the previous one,
    /// so the outcome at the end of a burst of status changes went unspoken
    /// (seen when a STEP import finished). The published status skips what
    /// is replaced within the gap and publishes the newest after it.
    #[test]
    fn a_burst_of_status_changes_publishes_only_its_last_status_after_the_gap() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        // The pacer goes by a fixed time, not the clock: a slow machine
        // must not stretch the burst past the gap.
        let t0 = std::time::Instant::now();
        let mut app = Workspace {
            home_page: false,
            status_clock: Some(t0),
            ..Default::default()
        };
        let published = |app: &mut Workspace| -> Vec<String> {
            let output = frame(app, &ctx, vec![]);
            let tree = output.platform_output.accesskit_update.unwrap();
            tree.nodes
                .iter()
                .filter(|(_, n)| n.role() == egui::accesskit::Role::Status)
                .filter_map(|(_, n)| n.label().map(String::from))
                .collect()
        };
        app.status = "Capturing document…".into();
        assert!(published(&mut app).contains(&app.status));
        let mut seen = Vec::new();
        for status in ["Operation completed", "Geometry imported"] {
            app.status = status.into();
            seen.extend(published(&mut app));
        }
        assert!(!seen.iter().any(|s| s == "Operation completed"), "{seen:?}");
        app.status_clock = Some(t0 + fluidcraft::progress::MIN_STATUS_GAP);
        assert!(published(&mut app).contains(&"Geometry imported".to_string()));
    }
    fn tab_to(app: &mut Workspace, ctx: &egui::Context, target: &str) -> bool {
        for _ in 0..120 {
            frame(app, ctx, vec![key(egui::Key::Tab, egui::Modifiers::NONE)]);
            if focus_label(frame(app, ctx, vec![])).as_deref() == Some(target) {
                return true;
            }
        }
        false
    }
    fn settled_focus(app: &mut Workspace, ctx: &egui::Context) -> Option<String> {
        let mut label = None;
        for _ in 0..4 {
            label = focus_label(frame(app, ctx, vec![]));
        }
        label
    }
    #[test]
    fn keyboard_back_link_returns_home_and_respects_confirmation() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        for route in [Route::New, Route::Templates] {
            let mut app = Workspace::default();
            app.navigate(route);
            frame(&mut app, &ctx, vec![]);
            assert!(tab_to(&mut app, &ctx, "Back to Home"), "{route:?}");
            frame(
                &mut app,
                &ctx,
                vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
            );
            assert_eq!(app.route(), Route::Home);
            // The link vanished with its page; focus lands on Home.
            assert_eq!(settled_focus(&mut app, &ctx).as_deref(), Some("Home"));
        }
        let mut app = Workspace::default();
        app.navigate(Route::New);
        app.pending_box = true;
        frame(&mut app, &ctx, vec![]);
        let tree = frame(&mut app, &ctx, vec![])
            .platform_output
            .accesskit_update
            .unwrap();
        assert!(tree
            .nodes
            .iter()
            .any(|(_, n)| n.label() == Some("Back to Home") && n.is_disabled()));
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
            pending_location: "new-case".into(),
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
        // Reading order: Model, Choose model…, Name, Location, Browse…,
        // Cancel, Start new case.
        let forward = [
            "Start new case",
            super::home::MODEL_FIELD,
            super::home::CHOOSE_MODEL,
            super::home::NAME_FIELD,
            super::home::LOCATION_FIELD,
            "Browse…",
            "Cancel — keep current setup",
        ];
        let backward = [
            "Browse…",
            super::home::LOCATION_FIELD,
            super::home::NAME_FIELD,
            super::home::CHOOSE_MODEL,
            super::home::MODEL_FIELD,
            "Start new case",
            "Cancel — keep current setup",
        ];
        let taps = forward.len();
        for index in 0..2 * taps {
            let modifiers = if index < taps {
                egui::Modifiers::NONE
            } else {
                egui::Modifiers::SHIFT
            };
            let expected = if index < taps {
                forward[index]
            } else {
                backward[index - taps]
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
    fn file_menu_opens_by_tab_and_enter_without_pointer() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        frame(&mut app, &ctx, vec![]);
        // Home is the first stop, then the File menu.
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
        );
        assert_eq!(
            focus_label(frame(&mut app, &ctx, vec![])).as_deref(),
            Some("Home")
        );
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
        );
        assert_eq!(
            focus_label(frame(&mut app, &ctx, vec![])).as_deref(),
            Some("File")
        );
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        let output = frame(&mut app, &ctx, vec![]);
        let tree = output.platform_output.accesskit_update.unwrap();
        let (_, file) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some("File"))
            .unwrap();
        assert_eq!(file.has_popup(), Some(egui::accesskit::HasPopup::Menu));
        assert_eq!(file.is_expanded(), Some(true));
        for item in [
            "New",
            "Open…",
            "Save",
            "Save As…",
            "Recover…",
            "Close",
            "Quit",
        ] {
            assert!(
                tree.nodes.iter().any(|(_, n)| n.label() == Some(item)),
                "{item}"
            );
        }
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
                && n.label() == Some("New case from template")));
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
    fn menu_choice_and_escape_return_focus_to_its_trigger() {
        for menu in ["File", "Edit", "View", "Case", "Help"] {
            for escape in [false, true] {
                if menu == "Edit" && !escape {
                    continue; // Nothing is enabled without a text field.
                }
                let ctx = kit::test_support::context();
                ctx.enable_accesskit();
                let mut app = Workspace::default();
                app.navigate(Route::Setup(1));
                frame(&mut app, &ctx, vec![]);
                assert!(tab_to(&mut app, &ctx, menu), "{menu}");
                frame(
                    &mut app,
                    &ctx,
                    vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
                );
                frame(&mut app, &ctx, vec![]);
                assert!(app.commands_open, "{menu} opened");
                if escape {
                    frame(
                        &mut app,
                        &ctx,
                        vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
                    );
                } else {
                    // A choice that keeps the page: one item per menu.
                    let target = match menu {
                        "File" => "New from template…",
                        "View" => "Reset zoom",
                        "Case" => "Simulation history",
                        _ => "Keyboard shortcuts",
                    };
                    assert!(tab_to(&mut app, &ctx, target), "{menu} → {target}");
                    frame(
                        &mut app,
                        &ctx,
                        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
                    );
                    if menu == "Case" {
                        assert!(app.simulations.show);
                    }
                    if menu == "Help" {
                        // The dialog takes focus; closing it returns to Help.
                        assert_eq!(settled_focus(&mut app, &ctx).as_deref(), Some("Close"));
                        frame(
                            &mut app,
                            &ctx,
                            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
                        );
                        assert!(app.menu_bar.dialog.is_none());
                    }
                    if menu == "File" {
                        assert_eq!(app.route(), Route::Templates);
                    }
                }
                let label = settled_focus(&mut app, &ctx);
                assert!(!app.commands_open, "{menu} escape={escape}");
                assert_eq!(label.as_deref(), Some(menu), "{menu} escape={escape}");
            }
        }
    }
    #[test]
    fn menu_commands_dispatch_to_their_backends() {
        use menu_bar::MenuCommand as M;
        let ctx = kit::test_support::context();
        let mut app = Workspace::default();
        app.run_menu_command(M::Templates, &ctx);
        assert_eq!(app.route(), Route::Templates);
        app.run_menu_command(M::Home, &ctx);
        assert_eq!(app.route(), Route::Home);
        app.run_menu_command(M::TaskPane, &ctx);
        assert!(!app.menu_bar.task_pane);
        for (command, zoomed) in [(M::ZoomIn, true), (M::ZoomReset, false)] {
            app.run_menu_command(command, &ctx);
            let mut output = ctx.run_ui(Default::default(), |_| {});
            output.textures_delta.clear();
            assert_eq!(ctx.zoom_factor() > 1.0, zoomed, "{command:?}");
        }
        let dark = solidcraft_theme::is_dark();
        app.run_menu_command(M::DarkTheme, &ctx);
        assert_ne!(solidcraft_theme::is_dark(), dark);
        app.run_menu_command(M::DarkTheme, &ctx);
        app.run_menu_command(M::OpenFoamSite, &ctx);
        assert_eq!(
            app.menu_bar.opened_url.as_deref(),
            Some(menu_bar::OPENFOAM_URL)
        );
        assert!(app.status.contains("openfoam.org"));
        app.run_menu_command(M::ReportIssue, &ctx);
        assert_eq!(app.menu_bar.dialog, Some(menu_bar::Dialog::ReportIssue));
        assert!(
            app.menu_bar.report.contains("Fluidcraft: "),
            "{}",
            app.menu_bar.report
        );
        app.menu_bar.dialog = None;
        app.run_menu_command(M::About, &ctx);
        assert_eq!(app.menu_bar.dialog, Some(menu_bar::Dialog::About));
        app.menu_bar.dialog = None;
        app.run_menu_command(M::Close, &ctx);
        assert_eq!(app.route(), Route::Home);
        app.run_menu_command(M::New, &ctx);
        assert_eq!(app.route(), Route::New);
        // Quit and Full screen go through the window's own commands, so the
        // unsaved-changes and cleanup checks still run on close.
        let mut output = ctx.run_ui(Default::default(), |ui| {
            app.run_menu_command(M::Quit, ui.ctx());
            app.run_menu_command(M::FullScreen, ui.ctx());
        });
        output.textures_delta.clear();
        let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
        assert!(commands.contains(&egui::ViewportCommand::Close));
        assert!(commands.contains(&egui::ViewportCommand::Fullscreen(true)));
        app.run_menu_command(M::UserGuide, &ctx);
        assert_eq!(app.menu_bar.dialog, Some(menu_bar::Dialog::UserGuide));
        assert_eq!(app.menu_bar.guide_section, 0);
        assert!(
            app.status.starts_with("User guide opened. Section 1 of "),
            "{}",
            app.status
        );
    }
    #[test]
    fn report_an_issue_shows_the_report_with_paths_removed_before_anything_is_sent() {
        use fluidcraft::problem_report::Destination;
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let home = std::env::var("HOME").unwrap_or_default();
        let mut app = Workspace {
            case: format!("{home}/studies/pipe/Design 1/Scenario 1"),
            detail: format!(
                "Host   : \"{host}\"\nPID    : 4242\nFOAM FATAL ERROR: cannot open {home}/studies/pipe/Design 1/Scenario 1/system/x\nread {home}/My Parts/wing 2.stl\n",
                host = menu_bar::host_name().unwrap_or_default()
            ),
            ..Default::default()
        };
        app.navigate(Route::Setup(1));
        frame(&mut app, &ctx, vec![]);
        assert!(tab_to(&mut app, &ctx, "Help"));
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        frame(&mut app, &ctx, vec![]);
        assert!(tab_to(&mut app, &ctx, "Report an issue"));
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        assert_eq!(app.menu_bar.dialog, Some(menu_bar::Dialog::ReportIssue));
        assert!(app.menu_bar.opened_url.is_none(), "nothing opened or sent");
        let report = app.menu_bar.report.clone();
        assert!(
            report.contains("cannot open <case folder>/system/x"),
            "{report}"
        );
        if !home.is_empty() {
            assert!(!report.contains(&home), "{report}");
        }
        // The banner's host and process, and a home path with spaces.
        assert!(
            report.contains("Host   : <removed>\nPID    : <removed>\n"),
            "{report}"
        );
        assert!(report.contains("read <path>\n"), "{report}");
        if let Some(host) = menu_bar::host_name().filter(|h| h.len() >= 2) {
            assert!(!report.contains(&host), "{report}");
        }
        // Private (the default): Copy report and Close; Tab stays inside.
        assert_eq!(
            settled_focus(&mut app, &ctx).as_deref(),
            Some("Copy report")
        );
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
        );
        assert_eq!(settled_focus(&mut app, &ctx).as_deref(), Some("Close"));
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
        );
        assert_eq!(
            settled_focus(&mut app, &ctx).as_deref(),
            Some("Copy report")
        );
        let copied = frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        assert!(
            copied.platform_output.commands.iter().any(|c| matches!(
                c,
                egui::OutputCommand::CopyText(text) if *text == report
            )),
            "Copy report copies exactly what is shown"
        );
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
        );
        assert_eq!(settled_focus(&mut app, &ctx).as_deref(), Some("Help"));
        // A GitHub issue draft: the issue form filled with the same report.
        app.prefs.problem_reports = Destination::GithubDraft;
        app.run_menu_command(menu_bar::MenuCommand::ReportIssue, &ctx);
        frame(&mut app, &ctx, vec![]);
        settled_focus(&mut app, &ctx);
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
        );
        assert_eq!(
            settled_focus(&mut app, &ctx).as_deref(),
            Some("Open GitHub draft")
        );
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        let url = app.menu_bar.opened_url.clone().expect("draft opened");
        assert_eq!(
            url,
            fluidcraft::problem_report::draft_url("Problem report", &app.menu_bar.report)
        );
        assert_eq!(
            app.status,
            "Opening the GitHub draft (check it before sending) in the web browser"
        );
    }
    #[test]
    fn the_user_guide_is_read_section_by_section_from_the_keyboard() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(1));
        frame(&mut app, &ctx, vec![]);
        let enter = || vec![key(egui::Key::Enter, egui::Modifiers::NONE)];
        let tab = || vec![key(egui::Key::Tab, egui::Modifiers::NONE)];
        let back = || vec![key(egui::Key::Tab, egui::Modifiers::SHIFT)];
        assert!(tab_to(&mut app, &ctx, "Help"));
        frame(&mut app, &ctx, enter());
        frame(&mut app, &ctx, vec![]);
        assert!(tab_to(&mut app, &ctx, "User guide"));
        // Accessibility updates carry only the nodes that changed: gather
        // the labels published by the frames that follow an input.
        let published = |app: &mut Workspace, events: Vec<egui::Event>| {
            let mut all = labels(frame(app, &ctx, events));
            for _ in 0..3 {
                all.extend(labels(frame(app, &ctx, vec![])));
            }
            all
        };
        let shown = published(&mut app, enter());
        let sections = user_guide::sections().len();
        // A Dialog named "User guide", its first section, focus on Next.
        assert!(shown.iter().any(|l| l == "User guide"), "{shown:?}");
        assert!(
            shown.contains(&format!("Section 1 of {sections}: Getting started")),
            "{shown:?}"
        );
        assert_eq!(
            settled_focus(&mut app, &ctx).as_deref(),
            Some("Next section")
        );
        // Enter reads on; the dialog's status line announces the new section.
        let shown = published(&mut app, enter());
        assert_eq!(app.menu_bar.guide_section, 1);
        assert!(
            shown.contains(&format!("Section 2 of {sections}: Starting a study")),
            "{shown:?}"
        );
        // Tab cycles Previous section → Next section → Close inside the dialog.
        assert_eq!(
            settled_focus(&mut app, &ctx).as_deref(),
            Some("Next section")
        );
        for expected in ["Close", "Previous section", "Next section", "Close"] {
            frame(&mut app, &ctx, tab());
            assert_eq!(settled_focus(&mut app, &ctx).as_deref(), Some(expected));
        }
        frame(&mut app, &ctx, back());
        assert_eq!(
            settled_focus(&mut app, &ctx).as_deref(),
            Some("Next section")
        );
        frame(&mut app, &ctx, back());
        assert_eq!(
            settled_focus(&mut app, &ctx).as_deref(),
            Some("Previous section")
        );
        frame(&mut app, &ctx, enter());
        assert_eq!(app.menu_bar.guide_section, 0);
        // Previous is now disabled: focus moves to Next, never out of the dialog.
        assert_eq!(
            settled_focus(&mut app, &ctx).as_deref(),
            Some("Next section")
        );
        for section in 1..sections {
            frame(&mut app, &ctx, enter());
            assert_eq!(app.menu_bar.guide_section, section);
            let focus = settled_focus(&mut app, &ctx);
            // At the end Next is disabled: focus moves to Previous section.
            let expected = if section + 1 < sections {
                "Next section"
            } else {
                "Previous section"
            };
            assert_eq!(focus.as_deref(), Some(expected), "section {section}");
        }
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
        );
        assert!(app.menu_bar.dialog.is_none());
        assert_eq!(settled_focus(&mut app, &ctx).as_deref(), Some("Help"));
    }
    #[test]
    fn standard_shortcuts_dispatch_and_yield_to_dialogs() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(2));
        frame(&mut app, &ctx, vec![]);
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::N, egui::Modifiers::COMMAND)],
        );
        assert_eq!(app.route(), Route::New, "Ctrl+N");
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::F1, egui::Modifiers::NONE)],
        );
        assert_eq!(app.menu_bar.dialog, Some(menu_bar::Dialog::Shortcuts));
        // A dialog owns the keyboard: Ctrl+W does nothing behind it.
        app.navigate(Route::Setup(2));
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::W, egui::Modifiers::COMMAND)],
        );
        assert_eq!(app.route(), Route::Setup(2));
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
        );
        assert!(app.menu_bar.dialog.is_none());
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::W, egui::Modifiers::COMMAND)],
        );
        assert_eq!(app.route(), Route::Home, "Ctrl+W closes the document");
        let output = frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Q, egui::Modifiers::COMMAND)],
        );
        assert!(output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&egui::ViewportCommand::Close));
    }
    #[test]
    fn dialog_keeps_tab_inside_and_close_returns_focus_to_help() {
        for route in [Route::Home, Route::Setup(2)] {
            for close in [egui::Key::Enter, egui::Key::Escape] {
                let ctx = kit::test_support::context();
                ctx.enable_accesskit();
                let mut app = Workspace::default();
                app.navigate(route);
                frame(&mut app, &ctx, vec![]);
                frame(
                    &mut app,
                    &ctx,
                    vec![key(egui::Key::F1, egui::Modifiers::NONE)],
                );
                assert_eq!(settled_focus(&mut app, &ctx).as_deref(), Some("Close"));
                for mods in [
                    egui::Modifiers::NONE,
                    egui::Modifiers::SHIFT,
                    egui::Modifiers::NONE,
                ] {
                    frame(&mut app, &ctx, vec![key(egui::Key::Tab, mods)]);
                    assert_eq!(
                        settled_focus(&mut app, &ctx).as_deref(),
                        Some("Close"),
                        "{route:?} Tab stays in the dialog"
                    );
                }
                frame(&mut app, &ctx, vec![key(close, egui::Modifiers::NONE)]);
                assert!(app.menu_bar.dialog.is_none());
                assert_eq!(app.route(), route);
                assert_eq!(
                    settled_focus(&mut app, &ctx).as_deref(),
                    Some("Help"),
                    "{route:?} {close:?}"
                );
            }
        }
    }
    #[test]
    fn quit_with_unsaved_document_cancels_close_and_prompts() -> anyhow::Result<()> {
        let ctx = kit::test_support::context();
        let mut app = Workspace::default();
        app.sync_document(false)?;
        assert!(app.documents.document.as_ref().unwrap().dirty());
        // Quit sends the window close request; the window reports it back as a
        // close event, which the document lifecycle must hold for the prompt.
        frame(&mut app, &ctx, vec![]);
        let quit = frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Q, egui::Modifiers::COMMAND)],
        );
        assert!(quit.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&egui::ViewportCommand::Close));
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1280.0, 800.0))),
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .events
            .push(egui::ViewportEvent::Close);
        let mut output = ctx.run_ui(input, |ui| app.render(ui));
        output.textures_delta.clear();
        let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
        assert!(!commands.contains(&egui::ViewportCommand::Close));
        assert!(commands.contains(&egui::ViewportCommand::CancelClose));
        assert!(app.documents.action_pending(), "unsaved prompt pending");
        Ok(())
    }
    #[test]
    fn refused_file_commands_announce_why() {
        use menu_bar::MenuCommand as M;
        let ctx = kit::test_support::context();
        for (command, name) in [(M::New, "New"), (M::Open, "Open"), (M::Close, "Close")] {
            let mut app = Workspace {
                recovery: Some("preserve lock".into()),
                ..Default::default()
            };
            app.run_menu_command(command, &ctx);
            assert_eq!(
                app.status,
                format!("{name} unavailable while an operation runs"),
                "{command:?}"
            );
        }
    }
    #[test]
    fn workflow_help_is_a_dialog_returning_focus_to_help() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(1));
        frame(&mut app, &ctx, vec![]);
        app.run_menu_command(menu_bar::MenuCommand::WorkflowHelp, &ctx);
        frame(&mut app, &ctx, vec![]);
        let tree = frame(&mut app, &ctx, vec![])
            .platform_output
            .accesskit_update
            .unwrap();
        assert!(tree
            .nodes
            .iter()
            .any(|(_, n)| n.role() == egui::accesskit::Role::Dialog
                && n.label() == Some("Status and workflow help")));
        assert_eq!(settled_focus(&mut app, &ctx).as_deref(), Some("Close"));
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
        );
        assert_eq!(settled_focus(&mut app, &ctx).as_deref(), Some("Help"));
    }
    #[test]
    fn only_one_tab_stop_is_named_home() {
        for route in [Route::Home, Route::New, Route::Setup(0), Route::Setup(5)] {
            let ctx = kit::test_support::context();
            ctx.enable_accesskit();
            let mut app = Workspace::default();
            app.navigate(route);
            frame(&mut app, &ctx, vec![]);
            let mut homes = std::collections::HashSet::new();
            for _ in 0..150 {
                frame(
                    &mut app,
                    &ctx,
                    vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
                );
                if focus_label(frame(&mut app, &ctx, vec![])).as_deref() == Some("Home") {
                    homes.insert(ctx.memory(|m| m.focused()));
                }
            }
            assert_eq!(homes.len(), 1, "{route:?}: {homes:?}");
        }
    }
    #[test]
    fn edit_menu_copy_refocuses_the_last_text_field() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        // The New case dialog's Location is a text field.
        let mut app = Workspace {
            case: "case-fixture".into(),
            pending_blank: true,
            ..Default::default()
        };
        app.navigate(Route::Setup(5));
        frame(&mut app, &ctx, vec![]);
        // Find a text field by Tab.
        let mut field = None;
        for _ in 0..120 {
            frame(
                &mut app,
                &ctx,
                vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
            );
            frame(&mut app, &ctx, vec![]);
            let focused = ctx.memory(|m| m.focused());
            if focused.is_some_and(|id| egui::text_edit::TextEditState::load(&ctx, id).is_some()) {
                field = focused;
                break;
            }
        }
        let field = field.expect("a setup text field");
        app.run_menu_command(menu_bar::MenuCommand::Copy, &ctx);
        ctx.memory_mut(|m| m.surrender_focus(field));
        let output = frame(&mut app, &ctx, vec![]);
        assert!(output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&egui::ViewportCommand::RequestCopy));
        assert_eq!(ctx.memory(|m| m.focused()), Some(field));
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
    fn home_shortcut_lands_on_file_menu() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        for shortcut in [egui::Key::Home] {
            let mut app = Workspace::default();
            app.navigate(Route::Home);
            app.navigate(Route::Setup(5));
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
            assert_eq!(label.as_deref(), Some("File"), "{shortcut:?}");
        }
    }
    fn labels(output: egui::FullOutput) -> Vec<String> {
        let tree = output.platform_output.accesskit_update.unwrap();
        tree.nodes
            .iter()
            .filter_map(|(_, n)| n.label().map(str::to_owned))
            .collect()
    }
    // The old document and history toolbar rows duplicated the menu bar.
    const REMOVED_ROW: [&str; 8] = [
        "New document",
        "Save",
        "Save As…",
        "Recover…",
        "Save setup as template…",
        "Simulation history",
        "Use current case results",
        "Results source: current unsnapshotted case",
    ];
    #[test]
    fn document_and_history_toolbar_rows_are_gone() {
        for route in [Route::Home, Route::Setup(0), Route::Setup(5)] {
            let ctx = kit::test_support::context();
            ctx.enable_accesskit();
            let mut app = Workspace::default();
            app.sync_document(false).unwrap();
            app.navigate(route);
            frame(&mut app, &ctx, vec![]);
            let names = labels(frame(&mut app, &ctx, vec![]));
            for removed in REMOVED_ROW {
                // The Results pane states the source as status text instead.
                if route == Route::Setup(5) && removed.starts_with("Results source") {
                    continue;
                }
                assert!(
                    !names.iter().any(|n| n == removed),
                    "{route:?} still shows {removed}"
                );
            }
            // The start page keeps its own Open document… tile; nothing else does.
            if route != Route::Home {
                assert!(!names.iter().any(|n| n == "Open document…"), "{route:?}");
            }
        }
    }
    #[test]
    fn results_pane_states_the_results_source() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(5));
        frame(&mut app, &ctx, vec![]);
        let names = labels(frame(&mut app, &ctx, vec![]));
        assert!(
            names
                .iter()
                .any(|n| n == "Results source: current unsnapshotted case"),
            "{names:?}"
        );
        app.simulations.source = "Simulation 7".into();
        let tree = frame(&mut app, &ctx, vec![])
            .platform_output
            .accesskit_update
            .unwrap();
        // Polite status, so switching the source is announced.
        assert!(tree
            .nodes
            .iter()
            .any(|(_, n)| n.label() == Some("Results source: Simulation 7")
                && n.role() == egui::accesskit::Role::Status
                && n.live() == Some(egui::accesskit::Live::Polite)));
    }
    fn open_menu(app: &mut Workspace, ctx: &egui::Context, menu: &str) -> Vec<String> {
        assert!(tab_to(app, ctx, menu), "{menu}");
        frame(app, ctx, vec![key(egui::Key::Enter, egui::Modifiers::NONE)]);
        frame(app, ctx, vec![]);
        assert!(app.commands_open, "{menu} opened");
        labels(frame(app, ctx, vec![]))
    }
    #[test]
    fn folded_commands_are_named_menu_items() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(1));
        frame(&mut app, &ctx, vec![]);
        let names = open_menu(&mut app, &ctx, "File");
        assert!(names.iter().any(|n| n == "Save setup as template…"));
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
        );
        let names = open_menu(&mut app, &ctx, "Case");
        for item in ["Simulation history", "Use current case results"] {
            assert!(names.iter().any(|n| n == item), "{item}");
        }
    }
    #[test]
    fn folded_commands_dispatch_and_keep_their_enabled_rules() {
        use menu_bar::MenuCommand as M;
        let ctx = kit::test_support::context();
        let mut app = Workspace::default();
        assert!(!app.simulations.show);
        app.run_menu_command(M::SimulationHistory, &ctx);
        assert!(app.simulations.show);
        app.run_menu_command(M::SimulationHistory, &ctx);
        assert!(!app.simulations.show);
        app.simulations.source = "Simulation 7".into();
        app.run_menu_command(M::CurrentResults, &ctx);
        assert!(app.simulations.source.is_empty());
        assert_eq!(app.status, "Viewing current case results");
        app.run_menu_command(M::SaveTemplate, &ctx);
        assert!(app.simulations.template_picker_open());
        assert!(!app.save_template_enabled(), "one picker at a time");
        // Locked: both case-bound commands refuse and say why.
        let mut app = Workspace {
            recovery: Some("preserve lock".into()),
            ..Default::default()
        };
        assert!(!app.save_template_enabled() && !app.current_results_enabled());
        app.simulations.source = "Simulation 7".into();
        app.run_menu_command(M::CurrentResults, &ctx);
        assert_eq!(app.simulations.source, "Simulation 7");
        assert_eq!(
            app.status,
            "Use current case results unavailable while an operation runs"
        );
        app.run_menu_command(M::SaveTemplate, &ctx);
        assert!(!app.simulations.template_picker_open());
    }
    #[test]
    fn simulation_history_from_case_menu_returns_focus_to_case() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.sync_document(false).unwrap();
        app.navigate(Route::Setup(1));
        frame(&mut app, &ctx, vec![]);
        open_menu(&mut app, &ctx, "Case");
        assert!(tab_to(&mut app, &ctx, "Simulation history"));
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        assert!(app.simulations.show);
        assert_eq!(settled_focus(&mut app, &ctx).as_deref(), Some("Case"));
        let names = labels(frame(&mut app, &ctx, vec![]));
        assert!(names.iter().any(|n| n == "Simulation history"));
    }
    #[test]
    fn current_results_on_results_page_announces_once() {
        use menu_bar::MenuCommand as M;
        let ctx = kit::test_support::context();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(5));
        app.status = "before".into();
        app.simulations.source = "Simulation 7".into();
        app.run_menu_command(M::CurrentResults, &ctx);
        assert!(app.simulations.source.is_empty());
        // The Results pane's source status announces it; status is untouched.
        assert_eq!(app.status, "before");
        assert_eq!(
            app.results_source_label(),
            "Results source: current unsnapshotted case"
        );
    }
    #[test]
    fn locked_case_disables_folded_menu_items() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(1));
        frame(&mut app, &ctx, vec![]);
        app.recovery = Some("preserve lock".into());
        for (menu, item) in [
            ("File", "Save setup as template…"),
            ("Case", "Use current case results"),
        ] {
            assert!(tab_to(&mut app, &ctx, menu), "{menu}");
            frame(
                &mut app,
                &ctx,
                vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
            );
            frame(&mut app, &ctx, vec![]);
            let tree = frame(&mut app, &ctx, vec![])
                .platform_output
                .accesskit_update
                .unwrap();
            let node = tree
                .nodes
                .iter()
                .find(|(_, n)| n.label() == Some(item))
                .unwrap_or_else(|| panic!("{item} listed"));
            assert!(node.1.is_disabled(), "{item} enabled while locked");
            frame(
                &mut app,
                &ctx,
                vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
            );
        }
    }

    #[test]
    fn a_grouped_list_gives_each_item_its_group_as_description() {
        let ctx = kit::test_support::context();
        ctx.enable_accesskit();
        let groups = [
            ("Gas", vec!["Dry air".to_owned(), "Nitrogen".to_owned()]),
            ("", vec!["My fluid".to_owned()]),
            ("Molten salt", vec!["Solar salt".to_owned()]),
        ];
        let mut current = "Nitrogen".to_owned();
        let mut run = |events: Vec<egui::Event>| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(900.0, 600.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    grouped_combo(ui, "Name", &mut current, &groups);
                },
            );
            output.textures_delta.clear();
            output.platform_output.accesskit_update.unwrap()
        };
        let tree = run(vec![]);
        let (_, combo) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some("Name: Nitrogen"))
            .unwrap();
        let bounds = combo.bounds().unwrap();
        let at = egui::pos2(
            ((bounds.x0 + bounds.x1) / 2.0) as f32,
            ((bounds.y0 + bounds.y1) / 2.0) as f32,
        );
        let click = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        run(vec![egui::Event::PointerMoved(at), click(true)]);
        run(vec![click(false)]);
        let tree = run(vec![]);
        let description = |label: &str| {
            tree.nodes
                .iter()
                .find(|(_, n)| n.label() == Some(label) && n.role() != egui::accesskit::Role::Label)
                .unwrap_or_else(|| panic!("{label} listed"))
                .1
                .description()
                .map(str::to_owned)
        };
        assert_eq!(description("Dry air").as_deref(), Some("Gas"));
        assert_eq!(description("Nitrogen").as_deref(), Some("Gas"));
        // An unnamed group has no heading, and does not keep the one above.
        assert_eq!(description("My fluid"), None);
        assert_eq!(description("Solar salt").as_deref(), Some("Molten salt"));
    }
}
