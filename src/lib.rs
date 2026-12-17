//! Shared Fluidcraft application engine.
pub mod animation;
pub mod cancellation;
pub mod case_scan;
pub mod case_update;
pub mod cli;
pub mod convergence;
pub mod custom;
pub mod default_fluids;
pub mod document;
pub mod document_case;
pub mod domain;
pub mod error;
pub mod example;
pub mod example_pack;
pub mod external_volume;
pub mod face_raster;
pub mod fields;
pub mod flow_metrics;
mod foam;
pub mod geometry;
pub mod geometry_preview;
pub mod geometry_tree;
pub mod grid_convergence;
pub mod hardware;
pub mod history;
pub mod initial;
pub mod internal_flow;
pub mod launch;
pub mod material_library;
pub mod materials;
pub mod mesh_sizing;
pub mod meshing;
pub mod my_materials;
pub mod of;
pub mod plausibility;
pub mod pressure;
pub mod progress;
pub mod recovery;
pub mod reports;
pub mod run_control;
pub mod run_log;
pub mod section;
pub mod signing;
pub mod slices;
pub mod solve_settings;
pub mod solver_setup;
pub mod step_faces;
pub mod step_units;
pub mod study;
pub mod template;
#[cfg(test)]
mod test_dirs;
#[cfg(test)]
#[path = "test_dirs_tests.rs"]
mod test_dirs_tests;
#[cfg(any(test, feature = "gui-tests"))]
#[doc(hidden)]
pub mod test_mesh;
#[cfg(test)]
mod test_scripts;
pub mod units;
pub mod update;
pub mod video;
pub mod wall_forces;
pub mod wall_layers;
pub mod workspace;
