//! External flow's External volume as a piece of the Design (#169): its row
//! under Geometry in the Design study tree, its settings, Fit to model, and
//! what Solve and the mesh setup warn about.
//!
//! The box is always there: a document saved without its size opens with
//! the box its case used ([`super::domain_editor::Editor::settle_legacy_box`]).
//! Selecting the box (its row, or a click on it in the 3D view away from
//! Boundary conditions) shows its settings beside the 3D view on Geometry, and
//! its face handles in the view ([`super::volume_view`]). The Ribbon's
//! External volume… button, Enter or a double-click on the row, and the
//! Geometry row's right-click menu open the same settings as a dialog.
//! Every change is a named command (docs/adr/0015): Edit External volume
//! (a value typed or stepped), Move External volume face (a handle
//! dragged), Fit External volume to model, and Refine near the model and
//! Don't refine near the model (its check box).
//!
//! Fit adds a refinement region near the model when the cell cap makes the
//! External volume's cells coarser than half the model's smallest extent
//! (#192). Refine near the model, checked by default, decides whether it
//! does and whether the case uses the region; the region is listed under it,
//! with its size, level and cells, until the Mesh branch lists refinement
//! regions (#132).
use super::commands::{
    Change, DONT_REFINE_NEAR_MODEL, EDIT_EXTERNAL_VOLUME, FIT_EXTERNAL_VOLUME, REFINE_NEAR_MODEL,
};
use super::*;
use fluidcraft::geometry_tree::Key;

impl Workspace {
    /// The External volume is selected: its row under Geometry, or the box
    /// clicked in the view (External flow only).
    pub(super) fn volume_selected(&self) -> bool {
        !self.domain.internal() && self.geometry_tree.selected == Some(Key::FlowBox)
    }

    /// Select the External volume, as its row under Geometry does: the
    /// Geometry branch opens with its settings beside the view.
    pub(super) fn select_volume(&mut self) {
        if self.domain.internal() {
            return;
        }
        if self.stage != GEOMETRY {
            self.navigate(Route::Setup(GEOMETRY));
        }
        if self.stage != GEOMETRY {
            return;
        }
        self.select_piece(&Key::FlowBox);
        let index = self
            .geometry_pieces()
            .iter()
            .position(|p| p.key == Key::FlowBox);
        if let Some(index) = index {
            self.browser
                .reveal(study_tree::child_id(GEOMETRY, index as u32));
        }
    }

    /// While a document is loading: a box saved without its size becomes
    /// the box its case used once the model's size is known, or keeps the
    /// generated one-metre cube's values with no model (#169). Not a command: the box
    /// is the one the case was already written with, and Open clears the
    /// history. It runs only while [`Workspace::legacy_box_pending`] holds,
    /// which document replacement sets and which the first command, or the
    /// settling itself, clears; a box still generated later (Undo back to
    /// one) is settled only by a command (Import geometry, or an edit).
    ///
    /// A box saved with its size keeps its mesher seed point when the point
    /// is inside the box and clear of the model, so its case files stay as
    /// they were; a point that is not (an older or edited document) is
    /// placed again, once the model's size is known (#198,
    /// [`fluidcraft::external_volume::keep_fluid_point_valid`]).
    pub(super) fn settle_legacy_box(&mut self) {
        if !self.legacy_box_pending {
            return;
        }
        if self.domain.setup.internal.is_some() {
            self.legacy_box_pending = false;
        } else if self.geometry.trim().is_empty() {
            if self.domain.generated() {
                self.domain.keep_baseline_box();
            } else {
                self.domain.keep_fluid_point_valid(None);
            }
            self.legacy_box_pending = false;
        } else if let Some(model) = self.preview_bounds() {
            if !self.domain.make_generated_box_explicit(model) {
                self.domain.keep_fluid_point_valid(Some(model));
            }
            self.legacy_box_pending = false;
        }
    }

    /// A model read again (Model unit… at another size, or put back by
    /// Undo or Redo): the External volume's mesher seed point is kept if
    /// it is still clear of the model, else placed again (#198). Not a
    /// command of its own: the point is no setting the user sees, and the
    /// model's own command is undone by reading the model again, which
    /// checks the point again. Left to [`Workspace::settle_legacy_box`]
    /// while a document is loading.
    pub(super) fn keep_fluid_point_with_model(&mut self) {
        if self.legacy_box_pending || !self.domain.enabled || self.domain.internal() {
            return;
        }
        if let Some(model) = self.preview_bounds() {
            self.domain.keep_fluid_point_valid(Some(model));
        }
    }

    /// After the External volume's values were drawn for editing: a change
    /// since `before` makes the box explicit and is (or continues) one
    /// Edit External volume command, recorded once the value is no longer
    /// being typed or dragged (docs/adr/0015, #169).
    pub(super) fn track_volume_edit(&mut self, ui: &egui::Ui, before: commands::VolumeState) {
        if self.volume_state() != before {
            self.domain.enabled = true;
            self.begin_volume_edit(EDIT_EXTERNAL_VOLUME, before);
        }
        let ctx = ui.ctx();
        let editing = ctx.dragged_id().is_some() || ctx.text_edit_focused();
        if !editing {
            self.commit_drafts();
        }
    }

    /// The External volume's settings, beside the 3D view or in its dialog; the
    /// id of their first control. Each change is a named command: a typed
    /// or dragged value is one Edit External volume once the edit ends (or
    /// [`Workspace::commit_drafts`] runs first), and Fit to model is Fit
    /// External volume to model.
    pub(super) fn volume_settings(&mut self, ui: &mut egui::Ui) -> egui::Id {
        let before = self.volume_state();
        let model = self.preview_bounds();
        let (first, fit) = self.domain.flow_box(ui, model);
        self.track_volume_edit(ui, before);
        if fit {
            self.fit_volume();
        }
        if let Some(on) = self.refine_near_model_box(ui, model, fit) {
            self.set_refine_near_model(on);
        }
        first
    }

    /// Refine near the model (#192): its check box, the region Fit made
    /// near the model listed under it (size, level, cells and estimate;
    /// dimmed as not used while unchecked), and the cell size warning when
    /// the cells near the model are too coarse. Returns the state chosen
    /// when it was toggled. Right after Fit (`fitted`) and after a toggle,
    /// they are scrolled into view, so the region and the warning are seen
    /// where the settings scroll. Nothing before the model's size is known.
    fn refine_near_model_box(
        &self,
        ui: &mut egui::Ui,
        model: Option<fluidcraft::meshing::BoundingBox>,
        fitted: bool,
    ) -> Option<bool> {
        model?;
        let setup = &self.domain.setup;
        let mut on = setup.refine_near_model;
        // Shown whole right after Fit and after a toggle, for a few frames:
        // the region's line and the warning change on the frame after it,
        // and the settings' scroll range a frame after that.
        const REVEAL_FRAMES: u8 = 4;
        let reveal = ui.make_persistent_id("refine near the model shown");
        let left = ui.data(|d| d.get_temp::<u8>(reveal).unwrap_or(0));
        let show = fitted || left > 0;
        let group = ui.scope(|ui| {
            let check = ui.checkbox(&mut on, REFINE_NEAR_MODEL);
            if let Some((region, cell)) = fluidcraft::external_volume::kept_fit_region(setup) {
                let base = setup.cell_size;
                let size_unit = self.domain.clearance_unit();
                let cell_unit = self
                    .domain
                    .units
                    .unit("cell_size", fluidcraft::units::Quantity::Length);
                let bounds = region.bounds();
                let size: Vec<String> = (0..3)
                    .map(|i| {
                        super::domain_editor::length_text(size_unit, bounds.max[i] - bounds.min[i])
                    })
                    .collect();
                let details = format!(
                    "{}, level {} (cells of {}), about {} cells.",
                    size.join(" × "),
                    region.level(base),
                    super::domain_editor::length_text(cell_unit, cell),
                    super::domain_editor::count_text(region.cell_estimate(base))
                );
                if setup.refine_near_model {
                    ui.label(format!(
                        "Refinement region near the model: {details} Fit to model added it."
                    ));
                } else {
                    ui.weak(format!(
                        "Refinement region near the model, not used: {details}"
                    ));
                }
            }
            if let Some(warning) = self.domain.cell_warning(model) {
                ui.colored_label(domain_editor::WARNING_COLOUR, warning);
            }
            check.changed()
        });
        if show {
            group.response.scroll_to_me(None);
        }
        let left = if group.inner || fitted {
            REVEAL_FRAMES
        } else {
            left.saturating_sub(1)
        };
        ui.data_mut(|d| d.insert_temp(reveal, left));
        (on != setup.refine_near_model).then_some(on)
    }

    /// Refine near the model (`on`) or Don't refine near the model: one
    /// command each (#192, [`fluidcraft::external_volume::set_refine_near_model`]).
    /// Off keeps Fit's region, unused; on again puts it back, or makes the
    /// one Fit gives the current box once Fit has run since. Returns false,
    /// recording nothing, when it is already so.
    pub(super) fn set_refine_near_model(&mut self, on: bool) -> bool {
        self.commit_drafts();
        let mut setup = self.domain.setup.clone();
        match self.preview_bounds() {
            Some(model) => {
                fluidcraft::external_volume::set_refine_near_model(&mut setup, &model, on)
            }
            None => setup.refine_near_model = on,
        }
        let mut after = self.volume_state();
        after.size = commands::VolumeSize::of(&setup);
        let name = if on {
            REFINE_NEAR_MODEL
        } else {
            DONT_REFINE_NEAR_MODEL
        };
        let changed = self.execute(name, Change::Volume(after));
        if changed {
            self.status = if on {
                "Refine near the model: Fit's refinement region near the model is used.".into()
            } else {
                "Don't refine near the model: Fit's refinement region near the model is kept but not used.".into()
            };
        }
        changed
    }

    /// Fit to model: #17's clearances around the previewed model, as one
    /// command (#169). Says what it did, and when the cell size it chose is
    /// larger than half the model's smallest extent.
    pub(super) fn fit_volume(&mut self) -> bool {
        self.size_volume_from_model(
            FIT_EXTERNAL_VOLUME,
            domain_editor::NEEDS_MODEL_SIZE,
            fluidcraft::external_volume::fit,
            fluidcraft::external_volume::fitted_text,
        )
    }

    /// The named command `name` that sizes the External volume from the
    /// previewed model with `size` (Fit to model, #169; Autosize in
    /// External flow, #220): it makes the box explicit, and Undo puts back
    /// the box, the cell size and the regions. Says what it did with
    /// `said` in the cell size's unit, and when the cells near the model
    /// are too coarse; without a model, says `needs_model`. False when it
    /// can't run or changes nothing.
    pub(super) fn size_volume_from_model(
        &mut self,
        name: &'static str,
        needs_model: &str,
        size: fn(&mut fluidcraft::domain::Setup, &fluidcraft::meshing::BoundingBox),
        said: fn(&fluidcraft::domain::Setup, fluidcraft::units::Unit) -> String,
    ) -> bool {
        let Some(model) = self.preview_bounds() else {
            self.status = needs_model.into();
            return false;
        };
        self.commit_drafts();
        let mut sized = self.domain.setup.clone();
        size(&mut sized, &model);
        let after = commands::VolumeState {
            fits_model: false,
            enabled: true,
            size: commands::VolumeSize::of(&sized),
        };
        let changed = self.execute(name, Change::Volume(after));
        let unit = self
            .domain
            .units
            .unit("cell_size", fluidcraft::units::Quantity::Length);
        self.status = said(&self.domain.setup, unit);
        if let Some(warning) = self.domain.cell_warning(Some(model)) {
            self.status = format!("{} {warning}", self.status);
        }
        changed
    }

    /// What Solve warns about the External volume without blocking (#169):
    /// each side closer to the model than #17 asks (linked to Geometry), and
    /// a background cell larger than half the model's smallest extent
    /// (linked to Mesh).
    pub(super) fn volume_warnings(&self) -> Vec<(String, usize)> {
        if self.domain.internal() || self.geometry.trim().is_empty() {
            return Vec::new();
        }
        let Some(model) = self.preview_bounds() else {
            return Vec::new();
        };
        let short = if self.domain.enabled {
            fluidcraft::external_volume::short_clearances(&self.domain.setup, &model)
        } else {
            Vec::new()
        };
        let mut warnings: Vec<(String, usize)> = (short.iter())
            .map(|short| (self.domain.clearance_warning(short), GEOMETRY))
            .collect();
        if let Some(warning) = self.domain.cell_warning(Some(model)) {
            warnings.push((warning, MESH));
        }
        warnings
    }

    /// The Ribbon's, the row's and the Geometry menu's External volume…:
    /// select the box and open its settings with focus in them.
    pub(super) fn open_volume_settings(&mut self, back: Option<egui::Id>) {
        if self.domain.internal() {
            return;
        }
        self.select_volume();
        self.open_geometry_dialog(geometry_dialogs::GeometryDialog::ExternalVolume, back);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn counts_round_large_numbers_to_thousands_with_commas() {
        for (cells, want) in [
            (225_216., "225,000"),
            (9_876.4, "9,876"),
            (512., "512"),
            (1_234_567., "1,235,000"),
        ] {
            assert_eq!(super::super::domain_editor::count_text(cells), want);
        }
    }
}
