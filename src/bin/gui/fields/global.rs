//! The Global tool (#326, #327): the whole-model result quantity and the
//! saved time, in a strip docked under the Ribbon from the Results tab's
//! Global tool. While it is open the saved results cannot be modified
//! (#326) and the mode is announced; choosing a quantity or a saved time
//! reloads the results for it, ending any running Animation. The task
//! pane holds the same two controls on the same state: a choice made in
//! either place is the other's next frame. #345 adds the vector arrows'
//! grid spacing to the strip, and #347 the arrows' size scalers: the
//! uniform scale factor, the arrowhead toggle and the arrowhead size.

use super::*;

/// The saved-time entry that selects the latest saved time (#327).
const LAST_TIME: &str = "Last";

/// #347: the scale factor slider's range, as a multiplier on the drawn
/// lengths: 0.1× to 4×.
const SCALE_RANGE: std::ops::RangeInclusive<f32> = 0.1..=4.0;
/// #347: the arrowhead size slider's range, as a multiplier on the
/// proportional head: 0.1× to 4×.
const HEAD_RANGE: std::ops::RangeInclusive<f32> = 0.1..=4.0;

/// The Global tool's state: whether its strip under the Ribbon is open.
#[derive(Default)]
pub struct Global {
    /// The strip is open.
    pub open: bool,
}

impl View {
    /// Open the Global tool (#326): close the other open results dialogs,
    /// open its strip under the Ribbon, and announce that the saved results
    /// cannot be modified while it is open.
    pub fn open_global(&mut self) {
        // Opening Global closes the other open results dialogs (#326).
        self.legend_options.open = false;
        // #336: the custom quantity dialog closes with them.
        self.custom.open = false;
        self.animation.cancel_configuring();
        self.export.close();
        self.global.open = true;
        self.say(GLOBAL_MODE_ON);
    }

    /// Close the Global tool (#326), announcing that the saved results can
    /// be modified again.
    pub fn close_global(&mut self) {
        if self.global.open {
            self.global.open = false;
            self.say(GLOBAL_MODE_OFF);
        }
    }

    /// While the Global tool is open, the saved results cannot be modified
    /// (#326): the Plane tool and the planes' controls are read-only.
    pub fn global_active(&self) -> bool {
        self.global.open
    }

    /// The saved-time choices (#327): a "Last" entry that selects the
    /// latest saved time, then the saved times.
    pub(super) fn time_choices(&self) -> Vec<String> {
        let mut times = vec![LAST_TIME.to_owned()];
        times.extend(self.times.iter().cloned());
        times
    }

    /// The entry of the saved-time combo (#327) that shows the current
    /// time: "Last" when the current time is the latest saved time, else
    /// the time itself.
    pub(super) fn current_time_entry(&self) -> String {
        if !self.times.is_empty() && self.time == *self.times.last().unwrap() {
            LAST_TIME.to_owned()
        } else {
            self.time.clone()
        }
    }

    /// The result quantity chosen (#326): ending any Animation, dropping a
    /// user-specified range (#309), and reloading the results for the new
    /// quantity. Returns what the Animation says it was ended by, if it was
    /// running.
    pub(super) fn choose_global_field(
        &mut self,
        ctx: &egui::Context,
        case: &str,
    ) -> Option<String> {
        let note = self.end_animation_because("another result was chosen");
        // A new result invalidates a user-specified range (#309).
        self.clear_user_range();
        self.data = None;
        self.status.clear();
        if !self.time.is_empty() && !self.field.is_empty() {
            self.load(ctx, case);
        }
        note
    }

    /// The saved time chosen in the Global panel (#327): `entry` is the
    /// combo's current entry, "Last" selecting the latest saved time. It
    /// ends any Animation, drops a user-specified range (#309), rediscovers
    /// the quantities of the new time, and reloads the results. Returns
    /// what the Animation says it was ended by, if it was running.
    pub(super) fn choose_global_time(
        &mut self,
        ctx: &egui::Context,
        case: &str,
        entry: &str,
    ) -> Option<String> {
        let note = self.end_animation_because("another saved time was chosen");
        if entry == LAST_TIME {
            if let Some(last) = self.times.last() {
                self.time = last.clone();
            }
        } else {
            self.time = entry.to_owned();
        }
        // A new time invalidates a user-specified range (#309).
        self.clear_user_range();
        self.data = None;
        self.status.clear();
        self.discover_fields(case);
        if !self.time.is_empty() && self.has_quantity(&self.field) {
            self.load(ctx, case);
        }
        // #334: the vector quantity's arrows are redrawn at the new time.
        if !self.vector_field.is_empty() && self.vector_field != NO_VECTOR {
            self.load_vectors(ctx, case);
        }
        note
    }

    /// #334: the Vector quantity choice: `NO_VECTOR` clears the arrows;
    /// any vector quantity loads its components off-thread and draws the
    /// arrows over the whole model at the current saved time.
    pub(super) fn choose_global_vector(&mut self, ctx: &egui::Context, case: &str) {
        if self.vector_field == NO_VECTOR {
            self.vectors = None;
            self.arrows = Vec::new();
            self.say("Vector arrows cleared");
        } else {
            self.load_vectors(ctx, case);
        }
    }

    /// #345: the grid spacing in metres the arrows are sampled at: the
    /// chosen spacing, or the readable default for the loaded model's
    /// bounding box.
    pub(super) fn spacing_m(&self) -> f64 {
        self.vector_spacing.unwrap_or_else(|| match &self.mesh {
            Some(mesh) => fields::default_spacing(mesh.bounds),
            None => 0.0,
        })
    }

    /// #345: the grid spacing bounds in metres for the loaded model, or
    /// `None` before a model is loaded. #346: on a model so flat that the
    /// coarse bound is past the density cap, the coarse end is the clamp's
    /// spacing, so a clamped spacing stays in range across reloads.
    pub(crate) fn spacing_bounds_m(&self) -> Option<[f64; 2]> {
        self.mesh
            .as_ref()
            .map(|mesh| fields::guarded_spacing_bounds(mesh.bounds))
    }

    /// #345: keeps a chosen grid spacing inside the loaded model's bounds
    /// when the model changes; an unset spacing stays unset, so the
    /// readable default applies.
    pub(super) fn clamp_spacing(&mut self) {
        if let (Some(s), Some(bounds)) = (self.vector_spacing, self.spacing_bounds_m()) {
            self.vector_spacing = Some(s.clamp(bounds[0], bounds[1]));
        }
    }

    /// #346: the density clamp: a current spacing whose lattice would exceed
    /// the point cap is raised ([`fields::guard_spacing`]) and the raised
    /// value stored as the current spacing, so later frames use it and do
    /// not clamp again. Returns the warning naming both spacings, which
    /// stays on screen until the next spacing that needs no clamp; the
    /// caller says it. No model: nothing to guard.
    pub(super) fn guard_current_spacing(&mut self) -> Option<String> {
        let mesh = self.mesh.as_deref()?;
        let Some(clamp) = fields::guard_spacing(mesh.bounds, self.spacing_m()) else {
            self.vector_spacing_warning = None;
            return None;
        };
        self.vector_spacing = Some(clamp.adjusted);
        self.vector_spacing_error = None;
        let length = self.length;
        let shown = |m: f64| format!("{} {}", number(length.from_metres(m)), length.symbol());
        // The cap in the text is fields::LATTICE_POINT_CAP.
        const _: () = assert!(fields::LATTICE_POINT_CAP == 1_000_000.0);
        let warning = format!(
            "Grid spacing {} would sample more than 1,000,000 lattice points; adjusted to {}.",
            shown(clamp.requested),
            shown(clamp.adjusted),
        );
        self.vector_spacing_warning = Some(warning.clone());
        Some(warning)
    }

    /// #345, #346: applies a changed spacing: guards it against the density
    /// cap, resamples the arrows and announces the spacing — or, when the
    /// clamp fired, its warning.
    fn respace(&mut self) {
        let warning = self.guard_current_spacing();
        self.resample_arrows();
        match warning {
            Some(warning) => self.say(warning),
            None => self.announce_spacing(),
        }
    }

    /// #345: redraws the arrows at the current grid spacing from the
    /// loaded components. No components loaded: nothing to redraw.
    pub(super) fn resample_arrows(&mut self) {
        let (Some(mesh), Some(vectors)) = (self.mesh.as_deref(), self.vectors.as_deref()) else {
            return;
        };
        let display = fields::VectorDisplay {
            lattice_spacing: self.spacing_m(),
            scale_factor: self.scale_factor(),
            // #348: the magnitude filter hides the strokes outside the
            // applied range; None filters nothing.
            filter: self.vector_filter,
        };
        self.arrows = fields::vector_arrows(mesh, vectors, &display);
    }

    /// #345: applies the typed grid spacing entry: the text is a number
    /// in the model's length unit within the spacing bounds. Anything
    /// else is rejected with a visible message naming the bounds, and the
    /// last valid spacing stays applied. Returns whether a spacing was
    /// applied.
    pub(super) fn try_apply_spacing_entry(&mut self) -> bool {
        let Some(bounds) = self.spacing_bounds_m() else {
            return false;
        };
        let length = self.length;
        // The bounds as shown (four significant figures), in the message
        // and as what the entry accepts: a bound shown rounded, typed back
        // or left in the entry, is accepted and snapped onto the bound
        // (#346: the clamp's coarse end is rarely a round number).
        let shown = bounds.map(|b| number(length.from_metres(b)));
        let bounds_text = format!("between {} and {} {}", shown[0], shown[1], length.symbol(),);
        let shown_m = shown.map(|t| t.parse::<f64>().map_or(f64::NAN, |v| length.to_metres(v)));
        let accept = [bounds[0].min(shown_m[0]), bounds[1].max(shown_m[1])];
        let Ok(value) = self.vector_spacing_text.trim().parse::<f64>() else {
            self.vector_spacing_error =
                Some(format!("Grid spacing must be a number {bounds_text}."));
            return false;
        };
        if !value.is_finite() || value <= 0.0 {
            self.vector_spacing_error = Some(format!(
                "Grid spacing must be a positive number {bounds_text}."
            ));
            return false;
        }
        let metres = length.to_metres(value);
        if !(accept[0]..=accept[1]).contains(&metres) {
            self.vector_spacing_error = Some(format!("Grid spacing must be {bounds_text}."));
            return false;
        }
        self.vector_spacing = Some(metres.clamp(bounds[0], bounds[1]));
        self.vector_spacing_error = None;
        true
    }

    /// #345: applies the typed entry through the UI: a valid spacing
    /// resamples the arrows and is announced; a rejected one shows its
    /// message and says it in the live region. Returns whether a spacing
    /// was applied.
    pub(crate) fn apply_spacing_entry(&mut self) -> bool {
        if self.try_apply_spacing_entry() {
            self.respace();
            true
        } else {
            if let Some(error) = self.vector_spacing_error.clone() {
                self.say(error);
            }
            false
        }
    }

    /// #345: Reset: restores the readable default spacing for the model,
    /// resamples the arrows and announces.
    pub(super) fn reset_spacing(&mut self) {
        self.vector_spacing = None;
        self.vector_spacing_error = None;
        self.respace();
    }

    /// #345: announces the current grid spacing in the live region.
    fn announce_spacing(&mut self) {
        let length = self.length;
        self.say(format!(
            "Grid spacing set to {}",
            length.format(self.spacing_m(), length.decimals())
        ));
    }

    /// #347: the uniform scale factor on the arrows' drawn lengths: the
    /// chosen factor, or 1 when unset.
    pub(crate) fn scale_factor(&self) -> f64 {
        self.vector_scale.unwrap_or(1.0)
    }

    /// #347: whether the arrowheads show: shown unless turned off.
    pub(super) fn arrowheads_visible(&self) -> bool {
        self.arrowheads_visible.unwrap_or(true)
    }

    /// #347: the arrowhead size: the chosen multiplier on the head, or 1
    /// — the proportional VTK-proportion head — when unset.
    pub(super) fn arrowhead_size(&self) -> f64 {
        self.arrowhead_size.unwrap_or(1.0)
    }

    /// #347: Reset for the scale factor: restores the default 1,
    /// resamples the arrows at it and announces the restored factor.
    pub(super) fn reset_scale(&mut self) {
        self.vector_scale = None;
        self.resample_arrows();
        self.announce_scale();
    }

    /// #347: Reset for the arrowheads: shows them at the default size 1
    /// and announces. The heads are built by the painter at draw time,
    /// so there is nothing to resample.
    pub(super) fn reset_arrowheads(&mut self) {
        self.arrowheads_visible = None;
        self.arrowhead_size = None;
        self.say("Arrowheads reset");
    }

    /// #347: announces the current scale factor in the live region.
    fn announce_scale(&mut self) {
        self.say(format!(
            "Arrow scale factor set to {}",
            number(self.scale_factor())
        ));
    }

    /// #347: announces the current arrowhead size in the live region.
    fn announce_head_size(&mut self) {
        self.say(format!(
            "Arrowhead size set to {}",
            number(self.arrowhead_size())
        ));
    }

    /// #348: the unit the filter's Min and Max entries show and take: the
    /// study's velocity result unit. Every vector field a study can load
    /// today is a velocity field, so this is the filtered quantity's
    /// display unit; a non-velocity vector quantity would need its own
    /// unit here. The legend's per-quantity unit choice is deliberately not used:
    /// the filter is not the colour range and must not be conflated with
    /// it (#348).
    pub(super) fn filter_unit(&self) -> fluidcraft::units::Unit {
        self.units.result(fluidcraft::units::Quantity::Velocity)
    }

    /// #348: whether the magnitude filter is on: a range is applied.
    pub(crate) fn filtering(&self) -> bool {
        self.vector_filter.is_some()
    }

    /// #348: applies the typed Min and Max entries, in the display unit:
    /// both parse as finite numbers and Min does not exceed Max. An
    /// invalid entry is rejected with a visible message and the last valid
    /// range stays applied. Returns whether a range was applied.
    pub(super) fn try_apply_filter_entries(&mut self) -> bool {
        let parsed = |text: &str| text.trim().parse::<f64>().ok().filter(|v| v.is_finite());
        let (Some(lo), Some(hi)) = (
            parsed(&self.vector_filter_min_text),
            parsed(&self.vector_filter_max_text),
        ) else {
            self.vector_filter_error = Some("Filter Min and Max must be numbers.".into());
            return false;
        };
        if lo > hi {
            self.vector_filter_error = Some("Filter Min must not be greater than Max.".into());
            return false;
        }
        let unit = self.filter_unit();
        // The range is kept in SI, so a change of the unit keeps the same
        // physical range.
        self.vector_filter = Some([unit.to_si(lo), unit.to_si(hi)]);
        self.vector_filter_error = None;
        true
    }

    /// #348: applies the typed entries through the UI: a valid range
    /// resamples the arrows and is announced; a rejected one shows its
    /// message and says it, and the last valid range stays applied.
    /// Returns whether a range was applied.
    pub(crate) fn apply_filter_entries(&mut self) -> bool {
        if self.try_apply_filter_entries() {
            self.resample_arrows();
            self.announce_filter();
            true
        } else {
            if let Some(error) = self.vector_filter_error.clone() {
                self.say(error);
            }
            false
        }
    }

    /// #348: the filter toggle: on applies the entries' range — a
    /// rejection leaves filtering off and says why; off shows the entire
    /// model, as Reset does.
    pub(crate) fn set_filtering(&mut self, on: bool) {
        if on {
            self.apply_filter_entries();
        } else {
            self.clear_filter("Filtering off: the whole model is shown");
        }
    }

    /// #348: Reset: clears the filter — the entire model shows again —
    /// resamples the arrows and announces.
    pub(crate) fn reset_filter(&mut self) {
        self.clear_filter("Filter reset: the whole model is shown");
    }

    /// #348: clears the applied filter, resamples the arrows and says
    /// `announcement` in the polite status.
    fn clear_filter(&mut self, announcement: &str) {
        self.vector_filter = None;
        self.vector_filter_error = None;
        self.resample_arrows();
        self.say(announcement);
    }

    /// #348: announces the applied filter range in the live region, in
    /// the display unit.
    fn announce_filter(&mut self) {
        let unit = self.filter_unit();
        if let Some([lo, hi]) = self.vector_filter {
            self.say(format!(
                "Filtering on: arrows shown for magnitudes between {} and {}",
                unit.format(lo, 4),
                unit.format(hi, 4),
            ));
        } else {
            self.say("Filtering off: the whole model is shown");
        }
    }

    /// #349: the view's `vector_display` entry to save: the applied vector
    /// display settings, each off its default only, over the entries this
    /// build could not read (kept as saved so a save gives them back).
    /// A clamp-adjusted spacing (#346) saves as the value it was adjusted
    /// to, so it round-trips as the spacing the arrows draw at.
    pub(crate) fn vector_settings_value(&self) -> serde_json::Value {
        let settings = crate::vector_settings::VectorDisplaySettings {
            spacing: self.vector_spacing,
            scale_factor: self.vector_scale,
            arrowheads_visible: self.arrowheads_visible,
            arrowhead_size: self.arrowhead_size,
            filter: self.vector_filter,
        };
        crate::vector_settings::SavedVectorDisplay::new(
            settings,
            self.vector_display_unread.clone(),
        )
        .value()
    }

    /// #349: restores the vector display settings from the document's
    /// `vector_display` entry: every setting the Global strip's vector
    /// controls change comes back as the document saved it, and a
    /// document from before the settings takes every default. The entries'
    /// texts and the status follow in the next frames, and the arrows are
    /// redrawn when the results load.
    pub(crate) fn restore_vector_settings(&mut self, value: &serde_json::Value) {
        let saved = crate::vector_settings::SavedVectorDisplay::load(value);
        self.vector_spacing = saved.settings.spacing;
        self.vector_scale = saved.settings.scale_factor;
        self.arrowheads_visible = saved.settings.arrowheads_visible;
        self.arrowhead_size = saved.settings.arrowhead_size;
        self.vector_filter = saved.settings.filter;
        self.vector_spacing_error = None;
        self.vector_filter_error = None;
        self.vector_display_unread = saved.unread().clone();
    }

    /// #348: the vector arrows' magnitude filter: a toggle with Min and
    /// Max entries in the active quantity's display unit, and Reset.
    /// Only arrows whose magnitude falls inside the inclusive range draw;
    /// unchecking or Reset shows the entire model. Filtering hides
    /// geometry only: the arrows' lengths keep the whole field's
    /// normalisation, and the colour range and the legend are untouched.
    /// What is typed applies with Enter or when it leaves the entries
    /// while filtering is on; an invalid entry is refused with a message
    /// and the last valid range stays applied. Without a loaded model
    /// there are no arrows to filter, and the control is not shown.
    pub(super) fn filter_controls(&mut self, ui: &mut egui::Ui, readonly: bool) {
        if self.mesh.is_none() {
            return;
        }
        ui.add_enabled_ui(!readonly, |ui| {
            ui.horizontal_wrapped(|ui| {
                // The toggle: on applies the entries' range, off shows the
                // entire model.
                let mut on = self.filtering();
                if ui.checkbox(&mut on, "Filter by magnitude").changed() {
                    self.set_filtering(on);
                }
                // The Min and Max entries, typed in the display unit.
                let unit = self.filter_unit();
                let min_label = ui.label("Min");
                let min_entry = ui.add(
                    egui::TextEdit::singleline(&mut self.vector_filter_min_text)
                        .desired_width(60.0),
                );
                let min_entry = min_entry.labelled_by(min_label.id);
                ui.ctx().accesskit_node_builder(min_entry.id, |node| {
                    node.set_label(format!("Filter min ({})", unit.symbol()))
                });
                ui.label("to");
                let max_label = ui.label("Max");
                let max_entry = ui.add(
                    egui::TextEdit::singleline(&mut self.vector_filter_max_text)
                        .desired_width(60.0),
                );
                let max_entry = max_entry.labelled_by(max_label.id);
                ui.ctx().accesskit_node_builder(max_entry.id, |node| {
                    node.set_label(format!("Filter max ({})", unit.symbol()))
                });
                // What is typed applies with Enter or when it leaves the
                // entries, while filtering is on; the toggle validates the
                // entries when it turns on.
                let enter = (min_entry.has_focus() || max_entry.has_focus())
                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (min_entry.lost_focus() || max_entry.lost_focus() || enter) && self.filtering() {
                    self.apply_filter_entries();
                }
                // While the entries are idle and a range is applied, they
                // show it; a rejected entry keeps its text until the next
                // apply or Reset.
                if self.filtering()
                    && self.vector_filter_error.is_none()
                    && !min_entry.has_focus()
                    && !max_entry.has_focus()
                    && !min_entry.lost_focus()
                    && !max_entry.lost_focus()
                {
                    if let Some([lo, hi]) = self.vector_filter {
                        let want_min = number(unit.from_si(lo));
                        let want_max = number(unit.from_si(hi));
                        if self.vector_filter_min_text != want_min {
                            self.vector_filter_min_text = want_min;
                        }
                        if self.vector_filter_max_text != want_max {
                            self.vector_filter_max_text = want_max;
                        }
                    }
                }
                if ui.button("Reset filter").clicked() {
                    self.reset_filter();
                }
            });
        });
        if let Some(error) = &self.vector_filter_error {
            ui.colored_label(Color32::LIGHT_RED, error);
        }
    }

    /// #345: the grid spacing control: the lattice the vector arrows are
    /// sampled on — a Fine↔Coarse slider and a numeric entry in the
    /// model's length unit, with Reset. The spacing is kept in metres;
    /// the controls show and take it in the selected length unit. What is
    /// typed applies with Enter or when it leaves the entry; an
    /// out-of-range or unparseable entry is rejected with a message
    /// naming the bounds. Without a loaded model there is no geometry to
    /// bound the spacing, and the control is not shown.
    pub(super) fn spacing_control(&mut self, ui: &mut egui::Ui, readonly: bool) {
        let Some(bounds) = self.spacing_bounds_m() else {
            return;
        };
        let length = self.length;
        let (lo, hi) = (length.from_metres(bounds[0]), length.from_metres(bounds[1]));
        if hi <= lo || lo.is_nan() || hi.is_nan() {
            // A degenerate model (any zero extent) has no spacing range;
            // the arrows draw nothing and the control has nothing to say.
            return;
        }
        ui.add_enabled_ui(!readonly, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Vector arrow grid spacing.");
                // The slider: fine at the left, coarse at the right, its
                // box showing four significant figures.
                let mut shown = length.from_metres(self.spacing_m());
                let label = ui.label(length.label("Grid spacing"));
                let slider = ui
                    .add(
                        egui::Slider::new(&mut shown, lo..=hi)
                            .custom_formatter(|v, _| number(v))
                            .clamping(egui::SliderClamping::Always),
                    )
                    .labelled_by(label.id);
                if slider.dragged() {
                    // A drag tracks live; the arrows resample on release,
                    // so a fine lattice (the bounds allow some millions of
                    // points) cannot freeze the GUI mid-drag.
                    self.vector_spacing = Some(length.to_metres(shown));
                    self.vector_spacing_error = None;
                } else if slider.changed() {
                    // A keyboard or box edit applies at once.
                    self.vector_spacing = Some(length.to_metres(shown));
                    self.vector_spacing_error = None;
                    self.respace();
                }
                if slider.drag_stopped() {
                    self.vector_spacing = Some(length.to_metres(shown));
                    self.respace();
                }
                // The numeric entry: typed in the length unit, applied
                // with Enter or when it leaves the entry.
                let entry = ui.add(
                    egui::TextEdit::singleline(&mut self.vector_spacing_text).desired_width(80.0),
                );
                ui.ctx().accesskit_node_builder(entry.id, |node| {
                    node.set_label(format!("Grid spacing entry ({})", length.symbol()))
                });
                let enter = entry.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if entry.lost_focus() || enter {
                    self.apply_spacing_entry();
                }
                // While the entry is idle it shows the current spacing;
                // a rejected entry keeps its text until the next apply or
                // Reset.
                if !entry.has_focus() && !entry.lost_focus() && self.vector_spacing_error.is_none()
                {
                    let want = number(length.from_metres(self.spacing_m()));
                    if self.vector_spacing_text != want {
                        self.vector_spacing_text = want;
                    }
                }
                if ui.button("Reset grid spacing").clicked() {
                    self.reset_spacing();
                }
            });
        });
        if let Some(error) = &self.vector_spacing_error {
            ui.colored_label(Color32::LIGHT_RED, error);
        }
        // #346: the density clamp's warning, while the raised spacing
        // stands; it was said in the live region when the clamp fired.
        if let Some(warning) = &self.vector_spacing_warning {
            let colour = ui.visuals().warn_fg_color;
            ui.colored_label(colour, warning);
        }
    }

    /// #347: the vector arrows' size scalers: the uniform **Scale
    /// factor** on their drawn lengths, the **Show arrowheads** toggle
    /// and the **Arrowhead size** multiplier, each with its Reset. The
    /// scale factor is carried by the drawn arrows, so a change resamples
    /// them (a drag resamples on release, as the grid spacing does);
    /// the heads are built by the painter at draw time, so their controls
    /// need no resample. Without a loaded model there are no arrows to
    /// size, and the controls are not shown.
    pub(super) fn size_controls(&mut self, ui: &mut egui::Ui, readonly: bool) {
        if self.mesh.is_none() {
            return;
        }
        ui.add_enabled_ui(!readonly, |ui| {
            ui.horizontal_wrapped(|ui| {
                // The scale factor: a uniform multiplier on every arrow's
                // drawn length; directions, ordering and magnitude
                // fractions are untouched.
                let mut shown = self.scale_factor() as f32;
                let label = ui.label("Scale factor");
                let slider = ui
                    .add(
                        egui::Slider::new(&mut shown, SCALE_RANGE)
                            .custom_formatter(|v, _| number(v))
                            .clamping(egui::SliderClamping::Always),
                    )
                    .labelled_by(label.id);
                if slider.dragged() {
                    // A drag tracks live; the arrows resample on release,
                    // as with the grid spacing.
                    self.vector_scale = Some(shown as f64);
                } else if slider.changed() {
                    self.vector_scale = Some(shown as f64);
                    self.resample_arrows();
                    self.announce_scale();
                }
                if slider.drag_stopped() {
                    self.vector_scale = Some(shown as f64);
                    self.resample_arrows();
                    self.announce_scale();
                }
                if ui.button("Reset scale factor").clicked() {
                    self.reset_scale();
                }
                // The arrowhead toggle: hidden heads draw nothing.
                let mut heads = self.arrowheads_visible();
                if ui.checkbox(&mut heads, "Show arrowheads").changed() {
                    self.arrowheads_visible = Some(heads);
                    if heads {
                        self.say("Arrowheads shown");
                    } else {
                        self.say("Arrowheads hidden");
                    }
                }
                // The arrowhead size: 1 keeps the merged VTK-proportion
                // head; other values are a fixed multiplier on it.
                let mut head = self.arrowhead_size() as f32;
                let label = ui.label("Arrowhead size");
                let slider = ui
                    .add(
                        egui::Slider::new(&mut head, HEAD_RANGE)
                            .custom_formatter(|v, _| number(v))
                            .clamping(egui::SliderClamping::Always),
                    )
                    .labelled_by(label.id);
                if slider.dragged() {
                    self.arrowhead_size = Some(head as f64);
                } else if slider.changed() {
                    self.arrowhead_size = Some(head as f64);
                    self.announce_head_size();
                }
                if slider.drag_stopped() {
                    self.arrowhead_size = Some(head as f64);
                    self.announce_head_size();
                }
                if ui.button("Reset arrowheads").clicked() {
                    self.reset_arrowheads();
                }
            });
        });
    }

    /// The Global tool's strip under the Ribbon (#326, #327): the
    /// whole-model result quantity and the saved time, each reloading the
    /// results when chosen. The Ribbon's Global tool closes the strip again;
    /// the task pane holds the same two controls on the same state.
    pub(super) fn global_strip(&mut self, ui: &mut egui::Ui, case: &str, locked: bool) {
        let mut field_note = None;
        let mut time_note = None;
        // While a read is in flight, or the case is held, the choice is
        // read-only too.
        let readonly = locked || self.loading.is_some() || self.vector_loading.is_some();
        ui.horizontal_wrapped(|ui| {
            ui.label("Whole-model result selection.");
            ui.add_enabled_ui(!readonly, |ui| {
                // The scalar result quantity shown on the whole model
                // (#326), with the custom quantities defined for the
                // study (#336): choosing one loads and recolours it.
                let items = self.scalar_choices();
                if items.is_empty() {
                    ui.label("No result quantities found; discover saved times first.");
                } else if crate::accessibility::combo(
                    ui,
                    "Result quantity",
                    &mut self.field,
                    &items,
                ) {
                    field_note = self.choose_global_field(ui.ctx(), case);
                }
                // The vector result quantity drawn as arrows over the
                // whole model (#334): choosing one loads its components
                // and draws the arrows; "None" clears them. It is added
                // alongside the scalar quantity (#326), not instead of it.
                let mut vitems = vec![NO_VECTOR.to_owned()];
                vitems.extend(self.vector_fields.clone());
                let mut current_vector = self.vector_field.clone();
                if current_vector.is_empty() {
                    current_vector = NO_VECTOR.to_owned();
                }
                if crate::accessibility::combo(ui, "Vector quantity", &mut current_vector, &vitems)
                {
                    self.vector_field = current_vector;
                    self.choose_global_vector(ui.ctx(), case);
                }
                // The saved time shown (#327), with a "Last" entry that
                // selects the latest saved time.
                let mut current = self.current_time_entry();
                if crate::accessibility::combo(ui, "Saved time", &mut current, &self.time_choices())
                {
                    time_note = self.choose_global_time(ui.ctx(), case, &current);
                }
                // #336: the route to define a custom result quantity from
                // the loaded results: the dialog's definition joins the
                // quantity choices above.
                if ui.button("Custom quantity…").clicked() {
                    self.open_custom_dialog();
                }
            });
        });
        // #345: the grid spacing: the lattice the vector arrows are
        // sampled on, in the model's length unit.
        self.spacing_control(ui, readonly);
        // #347: the arrows' size scalers: the uniform scale factor, the
        // arrowhead toggle and the arrowhead size, each with its Reset.
        self.size_controls(ui, readonly);
        // #348: the magnitude filter: a toggle with Min and Max entries in
        // the active quantity's display unit, and Reset.
        self.filter_controls(ui, readonly);
        self.say_after(field_note);
        self.say_after(time_note);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "gui-tests")]
    use fluidcraft::test_mesh;

    /// A test Animation source: the 4×1×2 grid with the result "p".
    #[cfg(feature = "gui-tests")]
    fn source(case: &str) -> crate::animation::Source {
        crate::animation::Source {
            case: std::path::PathBuf::from(case),
            mesh: Arc::new(test_mesh::grid([4, 1, 2], [0.0; 3], [2.0, 0.5, 1.0])),
            name: "p".into(),
            label: "p".into(),
        }
    }

    /// #326: opening the Global tool closes the other open results dialogs
    /// and announces the mode; closing it announces the end of the mode.
    #[test]
    fn opening_global_closes_the_other_results_dialogs_and_announces() {
        let mut view = View::default();
        view.legend_options.open = true;
        view.open_global();
        assert!(view.global.open, "the Global tool is open");
        assert!(!view.legend_options.open, "Legend Options was closed");
        assert!(
            view.status.contains("cannot be modified"),
            "the mode is announced: {}",
            view.status
        );
        view.close_global();
        assert!(!view.global.open);
        assert!(
            view.status.contains("can be modified"),
            "the end of the mode is announced: {}",
            view.status
        );
    }

    /// #326: opening the Global tool closes an open Animation dialog.
    #[cfg(feature = "gui-tests")]
    #[test]
    fn opening_global_closes_an_open_animation_dialog() {
        let mut view = View::default();
        view.animation
            .configure(source("case"), vec!["0".to_owned(), "1".to_owned()]);
        assert_eq!(view.animation.state(), crate::animation::State::Configuring);
        view.open_global();
        assert_eq!(view.animation.state(), crate::animation::State::Inactive);
    }

    /// #327: the saved-time combo offers "Last" first and shows "Last" when
    /// the current time is the latest saved time.
    #[test]
    #[allow(clippy::field_reassign_with_default)]
    fn the_saved_time_combo_offers_last_and_shows_it_for_the_latest() {
        let mut view = View::default();
        view.times = vec!["0".to_owned(), "0.5".to_owned(), "1".to_owned()];
        assert_eq!(
            view.time_choices(),
            ["Last", "0", "0.5", "1"],
            "Last comes first, then the saved times"
        );
        view.time = "0.5".to_owned();
        assert_eq!(view.current_time_entry(), "0.5");
        view.time = "1".to_owned();
        assert_eq!(view.current_time_entry(), "Last");
        view.time = String::new();
        assert_eq!(view.current_time_entry(), "", "no time chosen yet");
    }

    /// #326, #327: choosing a quantity or a saved time in the Global panel
    /// ends a running Animation and drops a user-specified range (#309).
    #[cfg(feature = "gui-tests")]
    #[test]
    #[allow(clippy::field_reassign_with_default)]
    fn choosing_in_global_ends_animation_and_drops_the_user_range() {
        let root = crate::test_dirs::tempdir().unwrap();
        let case = root.path().to_string_lossy().into_owned();
        let ctx = egui::Context::default();
        let mut view = View::default();
        view.times = vec!["0".to_owned(), "1".to_owned()];
        view.fields = vec!["p".to_owned()];
        view.time = "0".to_owned();
        view.field = "p".to_owned();
        // A configured Animation and a user-specified range (#309).
        view.animation
            .configure(source(&case), vec!["0".to_owned(), "1".to_owned()]);
        assert!(view.animation.active(), "the Animation is active");
        view.user_range = Some([0.0, 1.0]);
        let note = view.choose_global_field(&ctx, &case);
        assert!(note.is_some(), "the Animation was ended");
        assert!(!view.animation.active(), "the Animation is not active");
        assert_eq!(view.user_range, None, "the user range was dropped");
        view.animation
            .configure(source(&case), vec!["0".to_owned(), "1".to_owned()]);
        let note = view.choose_global_time(&ctx, &case, "Last");
        assert!(note.is_some(), "the Animation was ended");
        assert!(!view.animation.active());
        assert_eq!(view.time, "1", "Last selects the latest saved time");
        assert_eq!(view.user_range, None, "the user range was dropped");
    }
}
