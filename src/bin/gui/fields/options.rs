//! The legend's Options dialog (#309): a user-specified colour range for
//! the loaded result. Its inputs are typed in the legend's display units;
//! the range is kept in SI values, so changing the legend's unit keeps the
//! same physical range. #328 (levels and colouring) and #329 (label
//! format) extend this dialog.

use super::*;

impl super::View {
    /// The Options dialog window (#309), drawn while it is open, from
    /// wherever it was opened: the legend's right-click menu or the task
    /// pane's keyboard route.
    pub(super) fn options_window(&mut self, field: &Field, ui: &mut egui::Ui) {
        let mut open = self.legend_options.open;
        let mut close_clicked = false;
        egui::Window::new("Legend options")
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .show(ui.ctx(), |ui| {
                ui.set_width(300.0);
                let mut enabled = self.legend_options.enabled;
                if ui.checkbox(&mut enabled, "User specified range").changed() {
                    self.legend_options.enabled = enabled;
                    if enabled {
                        self.enable_user_range(field);
                    } else {
                        self.reset_user_range();
                    }
                }
                let symbol = self.shown_symbol(field);
                ui.add_enabled_ui(self.legend_options.enabled, |ui| {
                    ui.horizontal(|ui| {
                        let min_label = ui.label("Min");
                        let min = ui.add(
                            egui::TextEdit::singleline(&mut self.legend_options.min_text)
                                .desired_width(80.0),
                        );
                        let min = min.labelled_by(min_label.id);
                        ui.ctx().accesskit_node_builder(min.id, |node| {
                            node.set_label(format!("Min ({symbol})"))
                        });
                        ui.label("to");
                        let max_label = ui.label("Max");
                        let max = ui.add(
                            egui::TextEdit::singleline(&mut self.legend_options.max_text)
                                .desired_width(80.0),
                        );
                        let max = max.labelled_by(max_label.id);
                        ui.ctx().accesskit_node_builder(max.id, |node| {
                            node.set_label(format!("Max ({symbol})"))
                        });
                        // What is typed applies with Enter or when it leaves
                        // the inputs, so Tabbing on reaches Reset applied.
                        if (min.lost_focus() || max.lost_focus())
                            || ((min.has_focus() || max.has_focus())
                                && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                        {
                            self.try_apply_user_range(field);
                        }
                    });
                    if ui.button("Reset").clicked() {
                        self.reset_user_range();
                    }
                });
                if let Some(error) = &self.legend_options.error {
                    ui.colored_label(Color32::LIGHT_RED, error);
                }
                ui.separator();
                // The "Levels and coloring" group (#328): Continuous or
                // Levels colouring, Max labels, the colour scheme, the
                // contour lines, and Reset.
                ui.label("Levels and coloring");
                ui.horizontal(|ui| {
                    ui.radio_value(
                        &mut self.legend_options.colouring.levels,
                        false,
                        "Continuous",
                    );
                    ui.radio_value(&mut self.legend_options.colouring.levels, true, "Levels");
                });
                ui.horizontal(|ui| {
                    let max_labels = ui.label("Max labels");
                    let spin = ui.add(
                        egui::DragValue::new(&mut self.legend_options.colouring.max_labels)
                            .range(2..=64)
                            .prefix(" "),
                    );
                    let id = spin.id;
                    spin.labelled_by(max_labels.id);
                    ui.ctx().accesskit_node_builder(id, |node| {
                        node.set_label("Max labels");
                    });
                });
                ui.horizontal(|ui| {
                    // The colour scheme (#328), as the results controls'
                    // combos: an accessible name and the choice.
                    let names: Vec<String> =
                        ColorOption::ENTRIES.iter().map(|n| n.to_string()).collect();
                    let mut current =
                        ColorOption::from_index(self.legend_options.colouring.color as usize)
                            .name()
                            .to_string();
                    if crate::accessibility::combo(ui, "Colour options", &mut current, &names) {
                        self.legend_options.colouring.color = ColorOption::from_index(
                            names.iter().position(|n| n == &current).unwrap_or(0),
                        );
                    }
                });
                ui.checkbox(&mut self.legend_options.colouring.contours, "Contours");
                if ui.button("Reset").clicked() {
                    // Reset restores the default colouring and label
                    // settings (#328).
                    self.legend_options.reset_colours();
                }
                ui.separator();
                // The "Label format" group (#329): the minimum pixels
                // between labels and the number of decimal places, with
                // Reset.
                ui.label("Label format");
                ui.horizontal(|ui| {
                    let min_pixels = ui.label("Min pixels between labels");
                    let spin = ui.add(
                        egui::DragValue::new(&mut self.legend_options.colouring.min_pixels)
                            .range(4..=200)
                            .prefix(" "),
                    );
                    let id = spin.id;
                    spin.labelled_by(min_pixels.id);
                    ui.ctx().accesskit_node_builder(id, |node| {
                        node.set_label("Min pixels between labels");
                    });
                });
                ui.horizontal(|ui| {
                    let decimals = ui.label("Number of decimal places");
                    let spin = ui.add(
                        egui::DragValue::new(&mut self.legend_options.colouring.decimals)
                            .range(0..=9)
                            .prefix(" "),
                    );
                    let id = spin.id;
                    spin.labelled_by(decimals.id);
                    ui.ctx().accesskit_node_builder(id, |node| {
                        node.set_label("Number of decimal places");
                    });
                });
                if ui.button("Reset").clicked() {
                    self.legend_options.reset_labels();
                }
                ui.separator();
                if ui.button("Close").clicked() {
                    close_clicked = true;
                }
            });
        if close_clicked {
            open = false;
        }
        self.legend_options.open = open;
    }
}

/// The dialog's state: whether it is open, the "User specified range"
/// group, and why the last input was rejected.
#[derive(Default)]
pub(super) struct LegendOptions {
    /// The dialog window is open.
    pub(super) open: bool,
    /// The "User specified range" checkbox.
    pub(super) enabled: bool,
    /// The minimum, as typed, in the legend's display units.
    pub(super) min_text: String,
    /// The maximum, as typed, in the legend's display units.
    pub(super) max_text: String,
    /// Why the last input was rejected; None when it was not.
    pub(super) error: Option<String>,
    /// The "Levels and coloring" and "Label format" settings (#328, #329).
    pub(super) colouring: Colouring,
}

impl LegendOptions {
    /// The colouring and label settings, as the scene and the legend take
    /// them (#328, #329).
    pub(super) fn colouring(&self) -> Colouring {
        self.colouring
    }

    /// The "Levels and coloring" group's Reset (#328): the default
    /// colouring — Continuous, the default Max labels and scheme, no
    /// contour lines.
    pub(super) fn reset_colours(&mut self) {
        let d = Colouring::default();
        self.colouring.levels = d.levels;
        self.colouring.max_labels = d.max_labels;
        self.colouring.color = d.color;
        self.colouring.contours = d.contours;
    }

    /// The "Label format" group's Reset (#329): the default pixel spacing
    /// and decimal places.
    pub(super) fn reset_labels(&mut self) {
        let d = Colouring::default();
        self.colouring.min_pixels = d.min_pixels;
        self.colouring.decimals = d.decimals;
    }
}
