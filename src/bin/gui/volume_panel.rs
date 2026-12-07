//! External flow's External volume as a piece of the Design (#169): its row
//! under Geometry in the Design study tree, its settings, Fit to model, and
//! what Solve and the mesh setup warn about.
//!
//! The box is always there: a document saved without its size opens with
//! the box its case used ([`super::domain_editor::Editor::settle_legacy_box`]).
//! Selecting the box (its row, or a click on it in the 3D view away from
//! Boundary conditions) shows its settings in the task pane on Geometry, and
//! its face handles in the view ([`super::volume_view`]). The Ribbon's
//! External volume… button, Enter or a double-click on the row, and the
//! Geometry row's right-click menu open the same settings as a dialog.
//! Every change is a named command (docs/adr/0015): Edit External volume
//! (a value typed or stepped), Move External volume face (a handle
//! dragged) and Fit External volume to model.
use super::commands::{Change, EDIT_EXTERNAL_VOLUME, FIT_EXTERNAL_VOLUME};
use super::*;
use fluidcraft::geometry_tree::Key;

impl Workspace {
    /// The External volume is selected: its row under Geometry, or the box
    /// clicked in the view (External flow only).
    pub(super) fn volume_selected(&self) -> bool {
        !self.domain.internal() && self.geometry_tree.selected == Some(Key::FlowBox)
    }

    /// Select the External volume, as its row under Geometry does: the
    /// Geometry branch opens with its settings in the task pane.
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

    /// A box saved without its size becomes the box its case used, once
    /// the model's size is known (#169). Not a command: the box is the
    /// one the case was already written with.
    pub(super) fn settle_legacy_box(&mut self) {
        let geometry = !self.geometry.trim().is_empty();
        let model = self.preview_bounds();
        self.domain.settle_legacy_box(geometry, model);
    }

    /// The External volume's settings, in the task pane or its dialog; the
    /// id of their first control. Each change is a named command: a typed
    /// or dragged value is one Edit External volume once the edit ends (or
    /// [`Workspace::commit_drafts`] runs first), and Fit to model is Fit
    /// External volume to model.
    pub(super) fn volume_settings(&mut self, ui: &mut egui::Ui) -> egui::Id {
        let before = self.flow_box_fit();
        let model = self.preview_bounds();
        let (first, fit) = self.domain.flow_box(ui, model);
        if self.flow_box_fit() != before {
            // An edit makes the box explicit.
            self.domain.enabled = true;
            self.begin_volume_edit(EDIT_EXTERNAL_VOLUME, before);
        }
        let ctx = ui.ctx();
        let editing = ctx.dragged_id().is_some() || ctx.text_edit_focused();
        if !editing {
            self.commit_drafts();
        }
        if fit {
            self.fit_volume();
        }
        first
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
        let after = commands::FlowBoxFit {
            fits_model: false,
            enabled: true,
            envelope_min: fitted.envelope_min,
            envelope_max: fitted.envelope_max,
            fluid_point: fitted.fluid_point,
            cell_size: fitted.cell_size,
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
