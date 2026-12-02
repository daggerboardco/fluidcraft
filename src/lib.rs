//! Shared Fluidcraft application engine.
pub mod cancellation;
pub mod case_update;
pub mod cli;
pub mod default_fluids;
pub mod document;
pub mod document_case;
pub mod domain;
pub mod error;
pub mod example;
pub mod example_pack;
pub mod face_raster;
pub mod fields;
pub mod flow_metrics;
mod foam;
pub mod geometry;
pub mod geometry_preview;
pub mod geometry_tree;
pub mod hardware;
pub mod history;
pub mod initial;
pub mod internal_flow;
pub mod launch;
pub mod material_library;
pub mod materials;
pub mod meshing;
pub mod of;
pub mod pressure;
pub mod progress;
pub mod reports;
pub mod section;
pub mod slices;
pub mod step_faces;
pub mod study;
#[cfg(any(test, feature = "gui-tests"))]
#[doc(hidden)]
pub mod test_mesh;
pub mod units;
pub mod workspace;
