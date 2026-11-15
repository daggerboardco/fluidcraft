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
    yaw: f64,
    pitch: f64,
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
        }
    }
    pub fn controls(&mut self, ui: &mut egui::Ui, case: &str, busy: bool) {
        self.synchronize(case, busy);
        ui.label("Read-only saved fields; no solver is launched.");
        ui.label("Static ASCII mesh only. Exterior edges show adjacent internal-cell values, NOT boundary values. Vectors show magnitude.");
        ui.add_enabled_ui(!busy, |ui| {
            if ui.button("Discover saved times").clicked() {
                self.data = None;
                self.times.clear();
                self.time.clear();
                match fields::times(std::path::Path::new(case)) {
                    Ok(v) => {
                        self.times = v;
                        self.time = self.times.last().cloned().unwrap_or_default();
                        self.error.clear();
                    }
                    Err(e) => self.error = e.to_string(),
                }
            }
            egui::ComboBox::from_label("Saved time")
                .selected_text(&self.time)
                .show_ui(ui, |ui| {
                    for t in &self.times {
                        if ui.selectable_value(&mut self.time, t.clone(), t).changed() {
                            self.data = None;
                        }
                    }
                });
            ui.horizontal(|ui| {
                let label = ui.label("Field name");
                if ui
                    .text_edit_singleline(&mut self.field)
                    .labelled_by(label.id)
                    .changed()
                {
                    self.data = None;
                }
            });
            if ui.button("Load saved field").clicked() {
                self.data = None;
                match fields::load(std::path::Path::new(case), &self.time, &self.field) {
                    Ok(v) => {
                        self.data = Some(v);
                        self.error.clear();
                    }
                    Err(e) => self.error = e.to_string(),
                }
            }
        });
        if busy {
            self.data = None;
            ui.label("Inspection unavailable during case operations.");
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
        ui.label(format!(
            "Source simulation: saved case {} | time {} | {}{}",
            d.source.display(),
            d.time,
            d.name,
            if d.vector { " magnitude" } else { "" }
        ));
        ui.label(format!("Dimensions (kg m s K mol A cd): {}", d.dimensions));
        ui.horizontal(|ui| {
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
        ui.horizontal(|ui| {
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
            ui.allocate_exact_size(ui.available_size().max(vec2(100.0, 100.0)), Sense::drag());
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
                    view.controls(ui, "saved-case", false);
                    view.show(ui, "saved-case");
                },
            );
            output.textures_delta.clear();
            let tree = output.platform_output.accesskit_update.unwrap();
            let named = |node: &egui::accesskit::Node, name: &str| {
                node.label() == Some(name)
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
}
