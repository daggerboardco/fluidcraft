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
                if ui
                    .checkbox(&mut enabled, "User specified range")
                    .changed()
                {
                    self.legend_options.enabled = enabled;
                    if enabled {
                        self.try_apply_user_range(field);
                    } else {
                        self.reset_user_range();
                    }
                }
                let symbol = match self.legend_unit() {
                    Some((_, unit)) => unit.symbol().to_owned(),
                    None => field.units(),
                };
                ui.add_enabled_ui(self.legend_options.enabled, |ui| {
                    ui.horizontal(|ui| {
                        let min_label = ui.label("Min");
                        let min = ui.add(
                            egui::TextEdit::singleline(&mut self.legend_options.min_text)
                                .desired_width(80.0),
                        );
                        let min = min.labelled_by(min_label.id);
                        ui.ctx()
                            .accesskit_node_builder(min.id, |node| {
                                node.set_label(format!("Min ({symbol})"))
                            });
                        ui.label("to");
                        let max_label = ui.label("Max");
                        let max = ui.add(
                            egui::TextEdit::singleline(&mut self.legend_options.max_text)
                                .desired_width(80.0),
                        );
                        let max = max.labelled_by(max_label.id);
                        ui.ctx()
                            .accesskit_node_builder(max.id, |node| {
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
pub(super) struct Options {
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
}
