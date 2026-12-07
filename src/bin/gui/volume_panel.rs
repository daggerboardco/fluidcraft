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
//! dragged), Fit External volume to model and Remove refinement region.
//!
//! Fit adds a refinement region near the model when the cell cap makes the
//! background cells coarser than half the model's smallest extent (#192).
//! It is listed here, with its size, level and cells, and removed here,
//! until the Mesh branch lists refinement regions (#132).
use super::commands::{
    Change, EDIT_EXTERNAL_VOLUME, FIT_EXTERNAL_VOLUME, REMOVE_REFINEMENT_REGION,
};
use super::*;
use fluidcraft::external_volume::FIT_REGION;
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
    pub(super) fn settle_legacy_box(&mut self) {
        if !self.legacy_box_pending {
            return;
        }
        if !self.domain.generated() {
            self.legacy_box_pending = false;
        } else if self.geometry.trim().is_empty() {
            self.domain.keep_baseline_box();
            self.legacy_box_pending = false;
        } else if let Some(model) = self.preview_bounds() {
            self.domain.make_generated_box_explicit(model);
            self.legacy_box_pending = false;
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
        if self.fit_region(ui, fit) {
            self.remove_fit_region();
        }
        first
    }

    /// The refinement region Fit made near the model (#192), listed with
    /// its size, its level and its cells, and its Remove refinement region
    /// button; whether that was clicked. Nothing without one. Right after
    /// Fit (`fitted`), the row is scrolled into view, so the region Fit
    /// added is seen where the settings scroll.
    fn fit_region(&self, ui: &mut egui::Ui, fitted: bool) -> bool {
        let setup = &self.domain.setup;
        let Some(region) = (setup.refinement_regions.iter()).find(|r| r.name() == FIT_REGION)
        else {
            return false;
        };
        let base = setup.cell_size;
        let level = region.level(base);
        let size_unit = self.domain.clearance_unit();
        let cell_unit = self
            .domain
            .units
            .unit("cell_size", fluidcraft::units::Quantity::Length);
        let bounds = region.bounds();
        let size: Vec<String> = (0..3)
            .map(|i| super::domain_editor::length_text(size_unit, bounds.max[i] - bounds.min[i]))
            .collect();
        ui.label(format!(
            "Refinement region near the model: {}, level {level} (cells of {}), about {} cells. Fit to model added it.",
            size.join(" × "),
            super::domain_editor::length_text(cell_unit, base / 2f64.powi(level as i32)),
            about(region.cell_estimate(base))
        ));
        let remove = ui.button(REMOVE_REFINEMENT_REGION);
        if fitted {
            remove.scroll_to_me(None);
        }
        remove.clicked()
    }

    /// Remove refinement region: the region Fit made goes, as one command
    /// (#192); the user's regions stay.
    pub(super) fn remove_fit_region(&mut self) -> bool {
        self.commit_drafts();
        let mut after = self.volume_state();
        (after.size.refinement_regions).retain(|r| r.name() != FIT_REGION);
        let removed = self.execute(REMOVE_REFINEMENT_REGION, Change::Volume(after));
        if removed {
            self.status = "Refinement region near the model removed.".into();
        }
        removed
    }

    /// Fit to model: #17's clearances around the previewed model, as one
    /// command (#169). Says what it did, and when the cell size it chose is
    /// larger than half the model's smallest extent.
    pub(super) fn fit_volume(&mut self) -> bool {
        let Some(model) = self.preview_bounds() else {
            self.status = domain_editor::NEEDS_MODEL_SIZE.into();
            return false;
        };
        self.commit_drafts();
        let mut fitted = self.domain.setup.clone();
        fluidcraft::external_volume::fit(&mut fitted, &model);
        let after = commands::VolumeState {
            fits_model: false,
            enabled: true,
            size: commands::VolumeSize::of(&fitted),
        };
        let changed = self.execute(FIT_EXTERNAL_VOLUME, Change::Volume(after));
        let unit = self
            .domain
            .units
            .unit("cell_size", fluidcraft::units::Quantity::Length);
        self.status = format!(
            "External volume fitted to the model: {} H downstream and {} H on every other side; cells of {}.",
            fluidcraft::external_volume::DOWNSTREAM_H,
            fluidcraft::external_volume::OTHER_H,
            super::domain_editor::length_text(unit, self.domain.setup.cell_size)
        );
        let setup = &self.domain.setup;
        if let Some(region) = (setup.refinement_regions.iter()).find(|r| r.name() == FIT_REGION) {
            let cell = setup.cell_size / 2f64.powi(region.level(setup.cell_size) as i32);
            self.status = format!(
                "{} and a refinement region near the model with cells of {}.",
                self.status.trim_end_matches('.'),
                super::domain_editor::length_text(unit, cell)
            );
        }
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

/// An estimated cell count as said: to the nearest thousand from ten
/// thousand on, with thousands separated by commas ("about 225,000").
fn about(cells: f64) -> String {
    let rounded = if cells >= 10_000. {
        (cells / 1000.).round() * 1000.
    } else {
        cells.round()
    };
    let digits = format!("{rounded:.0}");
    let mut text = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            text.push(',');
        }
        text.push(c);
    }
    text
}

#[cfg(test)]
mod tests {
    #[test]
    fn about_rounds_large_counts_to_thousands_with_commas() {
        for (cells, want) in [
            (225_216., "225,000"),
            (9_876.4, "9,876"),
            (512., "512"),
            (1_234_567., "1,235,000"),
        ] {
            assert_eq!(super::about(cells), want);
        }
    }
}
