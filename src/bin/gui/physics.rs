//! The Materials panel (the former Physics stage, #100, #103, #149): the
//! flow type, a read-only summary of the materials in use, the Environment
//! and the fluid's properties, and buttons for Edit material… and Edit
//! scenario environment… (see `material_dialogs`).
use super::{accessibility, Workspace, BOUNDARY_CONDITIONS, GEOMETRY};
use eframe::egui;

pub(super) const INTERNAL_FLOW: &str = "Internal flow — through a part (pipe, duct, manifold)";
pub(super) const EXTERNAL_FLOW: &str = "External flow — around a part (car, wing, building)";

impl Workspace {
    /// Internal or External flow. A change updates the Geometry and Boundary
    /// conditions stages, which the Design study tree then marks for review.
    pub(super) fn set_flow_type(&mut self, internal: bool) {
        let before = self.domain.internal();
        if before == internal {
            return;
        }
        self.domain.set_internal(internal);
        if !internal {
            // A model imported while Internal flow was selected may cover
            // the External volume's mesher seed point (#198).
            self.keep_fluid_point_with_model();
        }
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

    pub(super) fn physics_stage(&mut self, ui: &mut egui::Ui) {
        // Short names in the combo, so it fits beside its label in the setup
        // panel; the example is the line below.
        let (flow, example) = if self.domain.internal() {
            ("Internal flow", "Through a part (pipe, duct, manifold)")
        } else {
            ("External flow", "Around a part (car, wing, building)")
        };
        let mut chosen = flow.to_string();
        let flows = ["Internal flow", "External flow"].map(String::from);
        if accessibility::combo(ui, "Flow type", &mut chosen, &flows) {
            self.set_flow_type(chosen == "Internal flow");
        }
        ui.label(example);
        ui.separator();
        self.materials_summary(ui);
        ui.separator();
        if self.domain.internal() {
            self.domain.momentum_settings(ui);
        } else {
            ui.label(
                "Momentum: laminar. Turbulence models for external flow are not available yet.",
            );
        }
    }
}

#[cfg(all(test, feature = "gui-tests"))]
mod gui_tests {
    use super::super::stage_layout_tests::{context, frame, labels};
    use super::super::{Route, PHYSICS};
    use super::*;

    #[test]
    fn the_flow_type_combo_is_short_and_its_example_is_a_line_below() {
        // A long combo value squeezed the "Flow type" label into one letter
        // per line in the 1280 px setup panel.
        let ctx = context();
        let mut app = Workspace::default();
        app.navigate(Route::Setup(PHYSICS));
        frame(&mut app, &ctx, vec![]);
        let names = labels(frame(&mut app, &ctx, vec![]));
        for expected in [
            "Flow type: External flow",
            "Around a part (car, wing, building)",
        ] {
            assert!(
                names.iter().any(|n| n == expected),
                "{expected} in {names:?}"
            );
        }
        app.set_flow_type(true);
        let names = labels(frame(&mut app, &ctx, vec![]));
        for expected in [
            "Flow type: Internal flow",
            "Through a part (pipe, duct, manifold)",
        ] {
            assert!(
                names.iter().any(|n| n == expected),
                "{expected} in {names:?}"
            );
        }
    }
}
