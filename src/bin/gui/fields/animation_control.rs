//! The Results view's Animation and Export video controls: Animate, Play
//! and Pause, the Step and Loop buttons, Export video… and its job, wired
//! to the shown result (#137).

use super::*;

impl View {
    /// Animate pressed: open its dialog, or end the Animation (cancelling a
    /// read, or freeing the frames and showing the result loaded before).
    pub(crate) fn toggle_animation(&mut self) {
        if self.animation.active() {
            if let Some(text) = self.animation.end(&mut self.data) {
                self.shown_changed();
                self.say(text);
            }
            return;
        }
        let (Some(mesh), Some(field)) = (self.mesh.clone(), self.data.clone()) else {
            return;
        };
        self.animation.configure(
            crate::animation::Source {
                case: std::path::PathBuf::from(&self.case),
                mesh,
                name: field.name.clone(),
                label: field.label(),
            },
            self.times.clone(),
        );
    }

    /// Play or Pause the Animation, and say so.
    pub(crate) fn play_pause(&mut self, now: f64) {
        if let Some((text, moved)) = self.animation.play_pause(now, &mut self.data) {
            if moved {
                self.shown_changed();
            }
            self.say(text);
        }
    }

    /// Step back (`by` = -1) or forward (1) one frame while the Animation
    /// is Ready or Playing (it pauses first), and say the frame and its
    /// time.
    pub(crate) fn step_animation(&mut self, by: isize) {
        if let Some((text, moved)) = self.animation.step(by, &mut self.data) {
            if moved {
                self.shown_changed();
            }
            self.say(text);
        }
    }

    /// Results is no longer shown: an Animation ends (its dialog closes, a
    /// read is cancelled, the frames are freed) and the result shown before
    /// it comes back for when Results is shown again.
    pub(crate) fn leave_results(&mut self) {
        if self.animation.active() {
            self.animation.end(&mut self.data);
            self.shown_changed();
            self.say("Animation ended: Results was left.");
        }
    }

    /// Ends an active Animation because the user chose something else,
    /// freeing its frames and showing the result loaded before; the note
    /// to say, if it was active.
    pub(super) fn end_animation_because(&mut self, why: &str) -> Option<String> {
        if !self.animation.active() {
            return None;
        }
        self.animation.end(&mut self.data);
        self.shown_changed();
        Some(format!("Animation ended: {why}."))
    }

    /// The Animate dialog, while it is open, and Export video's.
    pub(crate) fn animation_dialog(&mut self, ctx: &egui::Context) {
        if let Some(text) = self.animation.dialog(ctx) {
            self.say(text);
        }
        let suggested = format!("{} animation", self.field);
        if let Some(text) = self.export.dialog(ctx, &suggested) {
            self.say(text);
        }
    }

    /// An export is being chosen or written.
    #[cfg(test)]
    pub(crate) fn exporting(&self) -> bool {
        !self.export.idle()
    }

    /// Export video… pressed: its dialog, for the view's size and the
    /// frames the Animation gives in the Loop button's order.
    pub(crate) fn open_export(&mut self) {
        let Some((frames, fps, repeat)) = self.animation.export_frames() else {
            return;
        };
        let view = self.view_pixels.unwrap_or([1280, 720]);
        self.export.open(view, (frames.len(), fps, repeat));
    }

    /// What the view draws now, for an export.
    fn snapshot_for_export(&self) -> Option<Still> {
        let (mesh, data, scene) = (
            self.mesh.clone()?,
            self.data.as_ref()?,
            self.scene.as_ref()?,
        );
        Some(Still {
            mesh,
            sections: self.drawn(),
            boundary: match (self.show_boundary, self.boundary_by_field) {
                (false, _) => Boundary::Off,
                (true, false) => Boundary::Kind,
                (true, true) => Boundary::Field,
            },
            range: (scene.range, scene.range_label.clone()),
            legend: Legend {
                title: format!("{} [{}]", data.label(), self.shown_symbol(data)),
                range: scene.range.map(|v| self.shown(data, v)),
                label: scene.range_label.clone(),
                colouring: self.legend_options.colouring(),
            },
            camera: (self.orientation(), self.zoom, self.pan),
            colouring: self.legend_options.colouring(),
        })
    }

    /// Export video's Save chooser answer and its running job.
    pub(super) fn poll_export(&mut self, ctx: &egui::Context) {
        use crate::animation::State;
        // The dialog goes when the Animation ends; a running export has
        // its own frames and carries on.
        if !matches!(self.animation.state(), State::Ready | State::Playing) && self.export.close() {
            self.say("Export video closed: the Animation ended");
        }
        if let Some(picked) = self.export.picked() {
            let started = picked.and_then(|(choices, path)| {
                let (frames, _, _) = self
                    .animation
                    .export_frames()
                    .ok_or_else(|| "Export video stopped: the Animation ended".to_owned())?;
                let still = self
                    .snapshot_for_export()
                    .ok_or_else(|| "Export video stopped: nothing is shown".to_owned())?;
                let paint: crate::video_export::Paint =
                    Box::new(move |painter, rect, field, time| {
                        still.paint(painter, rect, field, time)
                    });
                self.export.start(ctx, &choices, path, frames, paint)
            });
            match started {
                Ok(text) | Err(text) => self.say(text),
            }
        }
        if let Some(text) = self.export.poll(ctx) {
            self.say(text);
        }
    }

    /// The Animation controls at the right end of the View toolbar, led by
    /// Animate (owner's request, #137): Animate, then while it is active
    /// Export video…, Loop, Step back, Play or Pause, Step forward and the
    /// frames-per-second slider (owner's request), and
    /// while frames are read or a video written their progress and Cancel
    /// after them. Each part is as wide as last frame's and at the right
    /// of `ui`; a change of width lays the frame out again. The parts take
    /// rows of their own below Solve and the Slice tool when they do not
    /// fit beside them: the controls and the slider first — the slider
    /// makes the pair too wide for the row at 900 × 600 — then the
    /// progress. Each group is laid out left to right, so Tab follows
    /// what is seen.
    pub(crate) fn animate_tool(&mut self, ui: &mut egui::Ui, locked: bool, size: f32) {
        let id = ui.make_persistent_id("animation-controls");
        let [buttons, slider, progress] =
            ui.data(|d| d.get_temp::<[f32; 3]>(id)).unwrap_or_default();
        let height = size.max(solidcraft_theme::Tokens::get().control_height);
        let busy = self.animation.progress().is_some() || self.export.progress().is_some();
        let gap = ui.spacing().item_spacing.x;
        let mut used = [0.0; 3];
        let available = ui.available_width();
        // The gap belongs between the controls and the slider; with the
        // slider hidden there is nothing to space from.
        let group = buttons + if slider > 0.0 { gap + slider } else { 0.0 };
        if !busy && group <= available {
            // One row at the right end: the controls, then the slider.
            right_aligned(ui, group, height, |ui| {
                used[0] = ui
                    .scope(|ui| self.animation_controls(ui, locked, size))
                    .response
                    .rect
                    .width();
                used[1] = ui.scope(|ui| self.fps_slider(ui)).inner;
            });
        } else if !busy {
            // The slider makes the group too wide for the row beside
            // Solve and the Slice tool: the controls take a row (of their
            // own if need be), the slider the row below, each at the
            // right end.
            if buttons > available {
                ui.end_row();
            }
            right_aligned(ui, buttons, height, |ui| {
                used[0] = ui
                    .scope(|ui| self.animation_controls(ui, locked, size))
                    .response
                    .rect
                    .width();
            });
            ui.end_row();
            right_aligned(ui, slider, height, |ui| {
                used[1] = ui.scope(|ui| self.fps_slider(ui)).inner;
            });
        } else if group + gap + progress <= available {
            right_aligned(ui, group + gap + progress, height, |ui| {
                used[0] = ui
                    .scope(|ui| self.animation_controls(ui, locked, size))
                    .response
                    .rect
                    .width();
                used[1] = ui.scope(|ui| self.fps_slider(ui)).inner;
                used[2] = ui
                    .scope(|ui| self.animation_progress(ui, size))
                    .response
                    .rect
                    .width();
            });
        } else {
            if group > available {
                ui.end_row();
            }
            let full = ui.available_width();
            if group <= full {
                right_aligned(ui, group, height, |ui| {
                    used[0] = ui
                        .scope(|ui| self.animation_controls(ui, locked, size))
                        .response
                        .rect
                        .width();
                    used[1] = ui.scope(|ui| self.fps_slider(ui)).inner;
                });
            } else {
                right_aligned(ui, buttons, height, |ui| {
                    used[0] = ui
                        .scope(|ui| self.animation_controls(ui, locked, size))
                        .response
                        .rect
                        .width();
                });
                ui.end_row();
                right_aligned(ui, slider, height, |ui| {
                    used[1] = ui.scope(|ui| self.fps_slider(ui)).inner;
                });
            }
            ui.end_row();
            right_aligned(ui, progress, height, |ui| {
                used[2] = ui
                    .scope(|ui| self.animation_progress(ui, size))
                    .response
                    .rect
                    .width();
            });
        }
        if used
            .iter()
            .zip([buttons, slider, progress])
            .any(|(a, b)| (a - b).abs() > 0.5)
        {
            ui.data_mut(|d| d.insert_temp(id, used));
            ui.ctx().request_discard("Animation controls changed width");
        }
    }

    /// The Animation controls, left to right; see [`Self::animate_tool`].
    fn animation_controls(&mut self, ui: &mut egui::Ui, locked: bool, size: f32) {
        use crate::animation as a;
        // Pressed once OK starts the Animation: while reading and after.
        let pressed = matches!(
            self.animation.state(),
            a::State::Reading | a::State::Ready | a::State::Playing
        );
        let unavailable = self.animate_unavailable(locked);
        if a::animate_button(ui, pressed, unavailable).clicked() {
            self.toggle_animation();
            return;
        }
        if matches!(self.animation.state(), a::State::Ready | a::State::Playing) {
            // Export video… (#143), Loop (#142), then the transport.
            if a::export_button(ui, self.export.idle(), size).clicked() {
                self.open_export();
            }
            if a::loop_button(ui, &self.animation, size).clicked() {
                if let Some(text) = self.animation.cycle_repeat() {
                    self.say(text);
                }
            }
            if a::step_button(ui, &self.animation, -1, size).clicked() {
                self.step_animation(-1);
            }
            if a::play_button(ui, &self.animation, size).clicked() {
                self.play_pause(ui.input(|i| i.time));
            }
            if a::step_button(ui, &self.animation, 1, size).clicked() {
                self.step_animation(1);
            }
        }
    }

    /// The frames-per-second slider, right of Step forward (owner's
    /// request): it re-times playback and Export video, and stays for the
    /// next Animation of this run. The width it used, or 0 when it is not
    /// shown (the Animation is not Ready or Playing).
    fn fps_slider(&mut self, ui: &mut egui::Ui) -> f32 {
        use crate::animation as a;
        if !matches!(self.animation.state(), a::State::Ready | a::State::Playing) {
            return 0.0;
        }
        let mut fps = self.animation.fps();
        let slider = ui
            .scope(|ui| {
                ui.spacing_mut().slider_width = 120.0;
                ui.add(egui::Slider::new(&mut fps, a::FPS_RANGE).suffix(" FPS"))
            })
            .inner;
        ui.ctx().accesskit_node_builder(slider.id, |node| {
            node.set_label("Frames per second");
            node.set_value(format!("{fps} FPS"));
        });
        if slider.changed() {
            self.animation.set_fps(fps);
        }
        slider.rect.width()
    }

    /// Reading progress or the export's, each with its Cancel.
    fn animation_progress(&mut self, ui: &mut egui::Ui, size: f32) {
        use crate::animation as a;
        if let Some((fraction, read, total)) = self.animation.progress() {
            ui.add(egui::Spinner::new());
            // Not a live region: the Results status says when it starts
            // and ends.
            ui.label(format!("Reading frames… {read} of {total}"));
            progress_bar(ui, fraction, a::READING_PROGRESS);
            let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
            if kit::icon_button_at(ui, rect, "stop", a::CANCEL_READING).clicked() {
                self.toggle_animation();
            }
        }
        if let Some((fraction, handed_over, total)) = self.export.progress() {
            ui.label(if handed_over < total {
                format!("Exporting video… {handed_over} of {total}")
            } else {
                "Finishing the file…".into()
            });
            progress_bar(ui, fraction, crate::video_export::EXPORT_PROGRESS);
            let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
            if kit::icon_button_at(ui, rect, "stop", crate::video_export::CANCEL_EXPORT).clicked() {
                if let Some(text) = self.export.cancel() {
                    self.say(text);
                }
            }
        }
    }
}

/// Lays `add` out left to right in a group `width` wide at the right of
/// `ui`; the width it used.
fn right_aligned(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    add: impl FnOnce(&mut egui::Ui),
) -> f32 {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.allocate_ui_with_layout(
            vec2(width, height),
            egui::Layout::left_to_right(egui::Align::Center),
            add,
        )
        .response
        .rect
        .width()
    })
    .inner
}

/// A progress bar named `name`, its value the percentage done.
fn progress_bar(ui: &mut egui::Ui, fraction: f32, name: &str) {
    let bar = ui.add(
        egui::ProgressBar::new(fraction)
            .desired_width(120.0)
            .show_percentage(),
    );
    ui.ctx().accesskit_node_builder(bar.id, |node| {
        node.set_label(name);
        node.set_numeric_value((fraction * 100.0).round() as f64);
    });
}
