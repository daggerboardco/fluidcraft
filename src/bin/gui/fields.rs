use eframe::egui::{self, pos2, vec2, Color32, Sense};
use fluidcraft::fields::{self, SavedField};
#[derive(Default)]
pub struct View {
    case: String,
    time: String,
    field: String,
    times: Vec<String>,
    data: Option<SavedField>,
    error: String,
    // Polite live-region announcement of the last discover/load outcome.
    status: String,
    yaw: f64,
    pitch: f64,
    #[cfg(test)]
    layout: Option<(egui::Rect, egui::Rect)>,
}
impl View {
    pub fn synchronize(&mut self, case: &str, busy: bool) {
        if self.case != case {
            *self = Self {
                case: case.into(),
                field: "p".into(),
                yaw: 0.6,
                pitch: 0.4,
                ..Default::default()
            };
        }
        if busy {
            self.data = None;
            // A loaded-field announcement must not outlive the field it names.
            if self.status.starts_with("Loaded") {
                self.status.clear();
            }
        }
    }
    fn discover(&mut self, case: &str) {
        self.data = None;
        self.times.clear();
        self.time.clear();
        match fields::times(std::path::Path::new(case)) {
            Ok(v) => {
                self.times = v;
                self.time = self.times.last().cloned().unwrap_or_default();
                self.error.clear();
                self.status = match self.times.len() {
                    0 => "No saved times found".into(),
                    n => format!(
                        "Found {n} saved time{}; selected {}",
                        if n == 1 { "" } else { "s" },
                        self.time
                    ),
                };
            }
            Err(e) => {
                self.error = e.to_string();
                self.status = "Saved times unavailable — see error".into();
            }
        }
    }
    fn load(&mut self, case: &str) {
        self.data = None;
        match fields::load(std::path::Path::new(case), &self.time, &self.field) {
            Ok(v) => {
                self.status = format!(
                    "Loaded {}{} at time {}",
                    v.name,
                    if v.vector { " magnitude" } else { "" },
                    v.time
                );
                self.data = Some(v);
                self.error.clear();
            }
            Err(e) => {
                self.error = e.to_string();
                self.status = "Saved field unavailable — see error".into();
            }
        }
    }
    /// `locked` disables the controls; `discard` also drops the loaded field
    /// (an operation that may change the saved case is running).
    pub fn controls(&mut self, ui: &mut egui::Ui, case: &str, locked: bool, discard: bool) {
        self.synchronize(case, discard);
        ui.label("Read-only saved fields; no solver is launched.");
        ui.label("Static ASCII mesh only. Exterior edges show adjacent internal-cell values, NOT boundary values. Vectors show magnitude.");
        ui.add_enabled_ui(!locked, |ui| {
            if ui.button("Discover saved times").clicked() {
                self.discover(case);
            }
            if super::accessibility::combo(ui, "Saved time", &mut self.time, &self.times) {
                self.data = None;
                self.status.clear();
            }
            ui.horizontal(|ui| {
                let label = ui.label("Field name");
                if ui
                    .text_edit_singleline(&mut self.field)
                    .labelled_by(label.id)
                    .changed()
                {
                    self.data = None;
                    self.status.clear();
                }
            });
            if ui.button("Load saved field").clicked() {
                self.load(case);
            }
        });
        if discard {
            self.data = None;
        }
        if locked {
            ui.label("Inspection unavailable during case operations.");
        }
        if !self.status.is_empty() {
            super::accessibility::status(ui, &self.status);
        }
        ui.colored_label(Color32::LIGHT_RED, &self.error);
    }
    pub fn show(&mut self, ui: &mut egui::Ui, case: &str) {
        if self.case != case {
            self.data = None;
        }
        let Some(d) = &self.data else {
            ui.label("Choose a saved time and field, then Load saved field.");
            return;
        };
        // Metadata must not consume the canvas at narrow sizes or with long paths.
        // Keep rotation outside the scroll area so keyboard focus stays visible.
        let metadata_height = (ui.available_height() - 200.0).clamp(0.0, 120.0);
        egui::ScrollArea::vertical()
            .id_salt("saved-field-metadata")
            .max_height(metadata_height)
            .show(ui, |ui| {
                ui.label(format!(
                    "Source simulation: saved case {} | time {} | {}{}",
                    d.source.display(),
                    d.time,
                    d.name,
                    if d.vector { " magnitude" } else { "" }
                ));
                ui.label(format!("Dimensions (kg m s K mol A cd): {}", d.dimensions));
                ui.horizontal_wrapped(|ui| {
                    if d.range[0] == d.range[1] {
                        ui.colored_label(
                            color(0.5),
                            format!("{:.5e} (constant internal field)", d.range[0]),
                        );
                    } else {
                        ui.colored_label(color(0.0), format!("{:.5e}", d.range[0]));
                        ui.label("— internal-cell range —");
                        ui.colored_label(color(1.0), format!("{:.5e}", d.range[1]));
                    }
                });
            });
        ui.horizontal_wrapped(|ui| {
            for (name, dy, dp) in [
                ("Rotate field left", -0.1, 0.0),
                ("Rotate field right", 0.1, 0.0),
                ("Rotate field up", 0.0, 0.1),
                ("Rotate field down", 0.0, -0.1),
            ] {
                if ui.button(name).clicked() {
                    self.yaw += dy;
                    self.pitch += dp;
                }
            }
        });
        ui.label("Drag or use rotation buttons. Orthographic exterior wireframe; no interpolation or slicing.");
        let (rect, response) =
            ui.allocate_exact_size(ui.available_size().max(vec2(0.0, 0.0)), Sense::drag());
        #[cfg(test)]
        {
            self.layout = Some((rect, ui.clip_rect()));
        }
        if response.dragged() {
            let delta = ui.input(|i| i.pointer.delta());
            self.yaw += delta.x as f64 * 0.01;
            self.pitch += delta.y as f64 * 0.01;
        }
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for p in &d.points {
            for i in 0..3 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        let center = std::array::from_fn::<_, 3, _>(|i| lo[i] + (hi[i] - lo[i]) * 0.5);
        let extent = (0..3)
            .map(|i| hi[i] - lo[i])
            .fold(0.0, f64::max)
            .max(1e-100);
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let projected: Vec<_> = d
            .points
            .iter()
            .map(|p| {
                let x = (p[0] - center[0]) / extent;
                let y = (p[1] - center[1]) / extent;
                let z = (p[2] - center[2]) / extent;
                let a = cy * x - sy * y;
                let b = sy * x + cy * y;
                (
                    pos2(
                        rect.center().x + (a as f32) * rect.width().min(rect.height()) * 0.65,
                        rect.center().y
                            - ((cp * z - sp * b) as f32) * rect.width().min(rect.height()) * 0.65,
                    ),
                    sp * z + cp * b,
                )
            })
            .collect();
        let mut faces: Vec<_> = d.faces.iter().collect();
        faces.sort_by(|a, b| {
            let depth = |f: &&(Vec<usize>, f64)| {
                f.0.iter().map(|i| projected[*i].1).sum::<f64>() / f.0.len() as f64
            };
            depth(a).total_cmp(&depth(b))
        });
        for (face, value) in faces {
            let t = if d.range[1] > d.range[0] {
                (value - d.range[0]) / (d.range[1] - d.range[0])
            } else {
                0.5
            };
            let stroke = egui::Stroke::new(2.0, color(t));
            for i in 0..face.len() {
                ui.painter().line_segment(
                    [
                        projected[face[i]].0,
                        projected[face[(i + 1) % face.len()]].0,
                    ],
                    stroke,
                );
            }
        }
    }
}
fn color(t: f64) -> Color32 {
    Color32::from_rgb((255.0 * t) as u8, 100, (255.0 * (1.0 - t)) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "gui-tests")]
    #[test]
    fn results_controls_bind_retained_case_not_active_setup() {
        let ctx = solidcraft_ui_kit::test_support::context();
        let retained = tempfile::tempdir().unwrap();
        let mut app = super::super::Workspace {
            stage: 6,
            case: "mutable-case".into(),
            ..Default::default()
        };
        app.simulations.results = Some(retained);
        app.simulations.source = "Simulation 7".into();
        let expected = app.result_case().to_owned();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.editor(ui));
        output.textures_delta.clear();
        assert_eq!(app.fields.case, expected);
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn saved_field_controls_expose_accessible_names() {
        use egui::accesskit::{Action, Role};
        let ctx = solidcraft_ui_kit::test_support::context();
        ctx.enable_accesskit();
        let mut view = View {
            case: "saved-case".into(),
            field: "p".into(),
            time: "1".into(),
            times: vec!["0".into(), "1".into()],
            data: Some(SavedField {
                source: "saved-case".into(),
                time: "1".into(),
                name: "p".into(),
                dimensions: "[0 2 -2 0 0 0 0]".into(),
                vector: false,
                points: vec![[0.0; 3], [1.0; 3]],
                faces: vec![],
                range: [5.0, 5.0],
            }),
            ..Default::default()
        };
        for _ in 0..2 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(1280.0, 800.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    view.controls(ui, "saved-case", false, false);
                    view.show(ui, "saved-case");
                },
            );
            output.textures_delta.clear();
            let tree = output.platform_output.accesskit_update.unwrap();
            let named = |node: &egui::accesskit::Node, name: &str| {
                node.label()
                    .is_some_and(|l| l == name || l.starts_with(&format!("{name}: ")))
                    || node.labelled_by().iter().any(|id| {
                        tree.nodes.iter().any(|(other, label)| {
                            other == id
                                && (label.value() == Some(name)
                                    || label.children().iter().any(|child| {
                                        tree.nodes.iter().any(|(other, text)| {
                                            other == child && text.value() == Some(name)
                                        })
                                    }))
                        })
                    })
            };
            for name in [
                "Field name",
                "Saved time",
                "Load saved field",
                "Rotate field left",
                "Rotate field right",
                "Rotate field up",
                "Rotate field down",
            ] {
                assert!(
                    tree.nodes
                        .iter()
                        .any(|(_, node)| named(node, name) && node.supports_action(Action::Focus)),
                    "missing focusable {name}: {:?}",
                    tree.nodes
                );
            }
            assert!(tree.nodes.iter().any(|(_, node)| named(node, "Field name")
                && node.role() == Role::TextInput
                && node.value() == Some("p")));
            for name in [
                "Load saved field",
                "Rotate field left",
                "Rotate field right",
                "Rotate field up",
                "Rotate field down",
            ] {
                assert!(tree.nodes.iter().any(|(_, node)| named(node, name)
                    && node.role() == Role::Button
                    && node.supports_action(Action::Click)));
            }
        }
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn full_workspace_results_rotation_and_canvas_remain_visible() {
        for size in [vec2(900.0, 600.0), vec2(1280.0, 800.0)] {
            for reverse in [false, true] {
                let ctx = solidcraft_ui_kit::test_support::context();
                ctx.enable_accesskit();
                let mut app = crate::Workspace {
                    stage: 6,
                    home_page: false,
                    case: "saved-case".into(),
                    ..Default::default()
                };
                let draw = |app: &mut crate::Workspace, events| {
                    let mut output = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                            events,
                            ..Default::default()
                        },
                        |ui| app.render(ui),
                    );
                    output.textures_delta.clear();
                    output
                };
                let key = |key, pressed| egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: if reverse {
                        egui::Modifiers::SHIFT
                    } else {
                        egui::Modifiers::NONE
                    },
                };
                draw(&mut app, vec![]);
                draw(&mut app, vec![]);
                app.fields.synchronize("saved-case", false);
                app.fields.data = Some(SavedField {
                    source: format!("saved-case/{}", "long-source-label/".repeat(60)).into(),
                    time: "1".into(),
                    name: "p".into(),
                    dimensions: "[0 2 -2 0 0 0 0]".into(),
                    vector: false,
                    points: vec![[0.0; 3], [1.0; 3]],
                    faces: vec![(vec![0, 1], 5.0)],
                    range: [5.0, 5.0],
                });
                draw(&mut app, vec![]);
                assert!(
                    app.fields.data.is_some(),
                    "fixture invalidated: case={} stage={} editable={}",
                    app.result_case(),
                    app.stage,
                    app.case_editable()
                );
                let mut seen = std::collections::BTreeSet::new();
                for _ in 0..100 {
                    draw(&mut app, vec![key(egui::Key::Tab, true)]);
                    let output = draw(&mut app, vec![key(egui::Key::Tab, false)]);
                    let tree = output.platform_output.accesskit_update.unwrap();
                    let name = tree
                        .nodes
                        .iter()
                        .find(|(id, _)| *id == tree.focus)
                        .and_then(|(_, node)| node.label())
                        .unwrap_or_default();
                    if !name.starts_with("Rotate field ") {
                        continue;
                    }
                    for _ in 0..30 {
                        draw(&mut app, vec![]);
                    }
                    let response = ctx
                        .read_response(ctx.memory(|m| m.focused()).unwrap())
                        .unwrap();
                    let (canvas, clip) = app.fields.layout.unwrap();
                    assert!(
                        clip.contains_rect(response.rect),
                        "{size:?}, reverse={reverse}: {name} clipped: {:?} vs {clip:?}",
                        response.rect
                    );
                    assert!(
                        clip.contains_rect(canvas) && canvas.height() >= 100.0,
                        "{size:?}: canvas clipped or collapsed: {canvas:?} vs {clip:?}"
                    );
                    let before = (app.fields.yaw, app.fields.pitch);
                    draw(&mut app, vec![key(egui::Key::Enter, true)]);
                    draw(&mut app, vec![key(egui::Key::Enter, false)]);
                    let delta = match name {
                        "Rotate field left" => (-0.1, 0.0),
                        "Rotate field right" => (0.1, 0.0),
                        "Rotate field up" => (0.0, 0.1),
                        "Rotate field down" => (0.0, -0.1),
                        _ => unreachable!(),
                    };
                    assert!((app.fields.yaw - before.0 - delta.0).abs() < 1e-10);
                    assert!((app.fields.pitch - before.1 - delta.1).abs() < 1e-10);
                    // Activation keeps keyboard focus on the same rotation button.
                    let tree = draw(&mut app, vec![])
                        .platform_output
                        .accesskit_update
                        .unwrap();
                    let after = tree
                        .nodes
                        .iter()
                        .find(|(id, _)| *id == tree.focus)
                        .and_then(|(_, node)| node.label());
                    assert_eq!(after, Some(name), "{size:?}, reverse={reverse}");
                    seen.insert(name.to_owned());
                    if seen.len() == 4 {
                        break;
                    }
                }
                assert_eq!(
                    seen.len(),
                    4,
                    "all rotation buttons reachable at {size:?}, reverse={reverse}"
                );
            }
        }
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn document_write_keeps_loaded_field_and_its_rotation_focus() -> anyhow::Result<()> {
        let ctx = solidcraft_ui_kit::test_support::context();
        ctx.enable_accesskit();
        let root = tempfile::tempdir()?;
        let mut app = crate::Workspace {
            stage: 6,
            home_page: false,
            case: "saved-case".into(),
            ..Default::default()
        };
        app.sync_document(false)?;
        let draw = |app: &mut crate::Workspace, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(1280.0, 800.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| app.render(ui),
            );
            output.textures_delta.clear();
            output.platform_output.accesskit_update.unwrap()
        };
        draw(&mut app, vec![]);
        app.fields.synchronize("saved-case", false);
        app.fields.data = Some(SavedField {
            source: "saved-case".into(),
            time: "1".into(),
            name: "p".into(),
            dimensions: "[0 2 -2 0 0 0 0]".into(),
            vector: false,
            points: vec![[0.0; 3], [1.0; 3]],
            faces: vec![(vec![0, 1], 5.0)],
            range: [5.0, 5.0],
        });
        draw(&mut app, vec![]);
        let tab = |pressed| egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let focus = |tree: &egui::accesskit::TreeUpdate| {
            tree.nodes
                .iter()
                .find(|(id, _)| *id == tree.focus)
                .and_then(|(_, n)| n.label().map(str::to_owned))
        };
        let mut found = false;
        for _ in 0..100 {
            draw(&mut app, vec![tab(true)]);
            if focus(&draw(&mut app, vec![tab(false)])).as_deref() == Some("Rotate field up") {
                found = true;
                break;
            }
        }
        assert!(found);
        // An automatic recovery-style write reads the document; the field stays.
        app.save_document(root.path().join("snapshot.flc"))?;
        assert!(app.documents.persisting());
        let tree = draw(&mut app, vec![]);
        assert!(
            app.fields.data.is_some(),
            "document write keeps the loaded field"
        );
        assert_eq!(focus(&tree).as_deref(), Some("Rotate field up"));
        while app.documents.persisting() {
            std::thread::sleep(std::time::Duration::from_millis(1));
            draw(&mut app, vec![]);
        }
        let tree = draw(&mut app, vec![]);
        assert!(app.fields.data.is_some());
        assert_eq!(focus(&tree).as_deref(), Some("Rotate field up"));
        // Opening a document replaces the case, so the loaded field goes.
        app.start_open(root.path().join("missing.flc"), false)?;
        assert!(app.documents.persisting() && !app.documents.writing());
        assert!(
            app.discard_saved_field("saved-case"),
            "opening drops the loaded field"
        );
        Ok(())
    }
    #[test]
    fn operation_outside_results_discards_cached_field() {
        let mut app = crate::Workspace {
            stage: 2,
            ..Default::default()
        };
        app.fields.data = Some(SavedField {
            source: "saved-case".into(),
            time: "1".into(),
            name: "p".into(),
            dimensions: "[0 2 -2 0 0 0 0]".into(),
            vector: false,
            points: vec![],
            faces: vec![],
            range: [5.0, 5.0],
        });
        app.start(fluidcraft::cli::Command::Check);
        assert!(app.fields.data.is_none());
    }
    #[test]
    fn discover_and_load_announce_outcome_in_status() {
        let root = tempfile::tempdir().unwrap();
        let case = root.path().to_string_lossy().into_owned();
        let mut view = View::default();
        view.synchronize(&case, false);
        view.discover(&case);
        assert_eq!(view.status, "No saved times found");
        std::fs::create_dir(root.path().join("0")).unwrap();
        std::fs::create_dir(root.path().join("0.5")).unwrap();
        view.discover(&case);
        assert_eq!(view.status, "Found 2 saved times; selected 0.5");
        view.load(&case);
        assert!(view.data.is_none());
        assert_eq!(view.status, "Saved field unavailable — see error");
        assert!(!view.error.is_empty());
        view.discover(&root.path().join("missing").to_string_lossy());
        assert_eq!(view.status, "Saved times unavailable — see error");
        view.status = "Loaded p at time 0.5".into();
        view.synchronize(&case, true);
        assert!(
            view.status.is_empty(),
            "busy clears stale load announcement"
        );
    }
    #[cfg(feature = "gui-tests")]
    #[test]
    fn field_status_is_a_polite_live_region() {
        use egui::accesskit::{Live, Role};
        let ctx = solidcraft_ui_kit::test_support::context();
        ctx.enable_accesskit();
        let mut view = View {
            case: "saved-case".into(),
            status: "Found 2 saved times; selected 1".into(),
            ..Default::default()
        };
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            view.controls(ui, "saved-case", false, false)
        });
        output.textures_delta.clear();
        let tree = output.platform_output.accesskit_update.unwrap();
        assert!(tree.nodes.iter().any(|(_, n)| n.role() == Role::Status
            && n.live() == Some(Live::Polite)
            && n.label() == Some("Found 2 saved times; selected 1")));
    }
}
