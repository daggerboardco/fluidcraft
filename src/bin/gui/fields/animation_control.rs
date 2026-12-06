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
            },
            camera: (self.yaw, self.pitch, self.zoom, self.pan),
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

    /// Animate at the right end of the View toolbar, and while frames are
    /// read their progress and Cancel to its left. `ui` lays out from the
    /// right.
    pub(crate) fn animate_tool(&mut self, ui: &mut egui::Ui, locked: bool, size: f32) {
        use crate::animation as a;
        // Pressed once OK starts the Animation: while reading and after.
        let pressed = matches!(
            self.animation.state(),
            a::State::Reading | a::State::Ready | a::State::Playing
        );
        let unavailable = self.animate_unavailable(locked);
        if a::animate_button(ui, pressed, unavailable, size).clicked() {
            self.toggle_animation();
            return;
        }
        // Laid out from the right: Step forward, Play or Pause, Step back,
        // then Loop.
        if matches!(self.animation.state(), a::State::Ready | a::State::Playing) {
            if a::step_button(ui, &self.animation, 1, size).clicked() {
                self.step_animation(1);
            }
            if a::play_button(ui, &self.animation, size).clicked() {
                self.play_pause(ui.input(|i| i.time));
            }
            if a::step_button(ui, &self.animation, -1, size).clicked() {
                self.step_animation(-1);
            }
            if a::loop_button(ui, &self.animation, size).clicked() {
                if let Some(text) = self.animation.cycle_repeat() {
                    self.say(text);
                }
            }
            // Export video…, left of Loop (#143).
            if a::export_button(ui, self.export.idle(), size).clicked() {
                self.open_export();
            }
        }
        if let Some((fraction, written, total)) = self.export.progress() {
            let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
            if kit::icon_button_at(ui, rect, "stop", crate::video_export::CANCEL_EXPORT).clicked() {
                if let Some(text) = self.export.cancel() {
                    self.say(text);
                }
            }
            let bar = ui.add(
                egui::ProgressBar::new(fraction)
                    .desired_width(120.0)
                    .show_percentage(),
            );
            ui.ctx().accesskit_node_builder(bar.id, |node| {
                node.set_label(crate::video_export::EXPORT_PROGRESS);
                node.set_numeric_value((fraction * 100.0).round() as f64);
            });
            ui.label(format!("Exporting video… {written} of {total}"));
        }
        if let Some((fraction, read, total)) = self.animation.progress() {
            let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
            if kit::icon_button_at(ui, rect, "stop", a::CANCEL_READING).clicked() {
                self.toggle_animation();
            }
            let bar = ui.add(
                egui::ProgressBar::new(fraction)
                    .desired_width(120.0)
                    .show_percentage(),
            );
            ui.ctx().accesskit_node_builder(bar.id, |node| {
                node.set_label(a::READING_PROGRESS);
                node.set_numeric_value((fraction * 100.0).round() as f64);
            });
            // Not a live region: the Results status says when it starts
            // and ends.
            ui.label(format!("Reading frames… {read} of {total}"));
            ui.add(egui::Spinner::new());
        }
    }
}
