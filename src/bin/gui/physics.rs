//! The flow type (the former Physics stage, #100, #103). Its control is in
//! the Solve dialog's Physics tab (#153); materials are set with Edit
//! material… and Edit scenario environment… (`material_dialogs`).
use super::{Workspace, BOUNDARY_CONDITIONS, GEOMETRY};

pub(super) const INTERNAL_FLOW: &str = "Internal flow — through a part (pipe, duct, manifold)";
pub(super) const EXTERNAL_FLOW: &str = "External flow — around a part (car, wing, building)";

impl Workspace {
    /// The named command Flow type: Internal or External flow. False when
    /// it is set already.
    pub(super) fn set_flow_type(&mut self, internal: bool) -> bool {
        self.commit_drafts();
        self.execute(
            super::commands::FLOW_TYPE,
            super::commands::Change::FlowType(internal),
        )
    }

    /// Put the flow type `internal` in place (the Flow type command, its
    /// Undo and Redo). A change updates the Geometry and Boundary conditions
    /// stages, which the Design study tree then marks for review.
    pub(super) fn put_flow_type(&mut self, internal: bool) {
        let before = self.domain.internal();
        if before == internal {
            return;
        }
        self.domain.set_internal(internal);
        if self.marks.flow_before_review.get_or_insert(before) == &internal {
            // Back to what the stages were set up for: nothing to review.
            self.marks.review.remove(&GEOMETRY);
            self.marks.review.remove(&BOUNDARY_CONDITIONS);
            self.marks.flow_before_review = None;
        } else {
            self.marks.review.insert(GEOMETRY);
            self.marks.review.insert(BOUNDARY_CONDITIONS);
        }
    }
}
