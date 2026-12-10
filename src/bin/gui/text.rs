//! Fluidcraft's message catalogs, and the one install the text crate allows.
//!
//! `solidcraft_ui_text::install` takes effect once per process: the first list wins and a
//! later, different list is ignored with a warning. The kit's test support installs its own
//! small catalog when a test asks for a context, so every context a Fluidcraft test makes
//! comes from [`test_context`], which installs Fluidcraft's catalogs first (#177). The app
//! installs them at the top of `main`, before the first frame, as the text crate's docs
//! require — not from inside the Preferences window, which used to be too late: the first
//! frame had already read messages, and in a test process the kit's catalog won outright.

use solidcraft_ui_text::Catalog;

/// English for every kit message id a Fluidcraft window draws, plus the ids of the kit's own
/// test catalog, so that swapping the catalogs in a test process changes nothing a test reads:
///
/// - `prefs.search`, `prefs.search_empty`, `prefs.restore_page_defaults`: the kit's
///   Preferences window — the search field's hint, the empty result, the footer button;
/// - `ui.view_compass_tip`, `ui.view_compass_tip_snap`: the 3D view's compass hover text;
/// - `ui.expand`, `ui.collapse`: the study tree's fold arrows and the browser header's;
/// - `ui.hide`, `ui.show`: the study tree's visibility arrows;
/// - `ui.save`, `ui.cancel`, `ui.don_t_save`, `prefs.sketch.state_icons`,
///   `prefs.sketch_state_icons`: the kit's test catalog's own ids, kept here so a test that
///   reads them gets the same words whichever catalog won the install.
///
/// The words are SolidCraft's own where it has them (its `ui-text` English catalog and the
/// kit's test catalog). Two differ on purpose: `prefs.search_empty` keeps Fluidcraft's
/// "No matching settings" (#177 asks for that wording), and `ui.collapse`, `ui.hide` and
/// `ui.show` have no SolidCraft entry to copy, so they are the obvious English.
static ENGLISH: Catalog = Catalog::new(
    "en",
    "English",
    r#"{
        "prefs.search": "Search preferences",
        "prefs.search_empty": "No matching settings",
        "prefs.restore_page_defaults": "Restore page defaults",
        "prefs.sketch.state_icons": "State icons",
        "prefs.sketch_state_icons": "Sketch icons in the color of their state",
        "ui.cancel": "Cancel",
        "ui.collapse": "Collapse",
        "ui.don_t_save": "Don't Save",
        "ui.expand": "Expand",
        "ui.hide": "Hide",
        "ui.save": "Save",
        "ui.show": "Show",
        "ui.view_compass_tip": "View from {axis}. Click again to reverse. Drag to orbit.",
        "ui.view_compass_tip_snap": "View from {axis}. Click again to reverse. Drag to orbit; hold Shift to snap."
    }"#,
);

/// Fluidcraft's catalogs: English first, the fallback and so far the only language.
pub(crate) static CATALOGS: [&Catalog; 1] = [&ENGLISH];

/// Installs Fluidcraft's catalogs. Once per process: installing the same list again does
/// nothing, and a different list is ignored — the text crate logs a warning then, which is
/// how #177 was traced. Call this before anything reads a message.
pub fn install() {
    solidcraft_ui_text::install(&CATALOGS);
}

/// A context for Fluidcraft's tests: Fluidcraft's catalogs first — the kit's test support
/// installs its own small list, and the first install wins — then the kit's test context.
#[cfg(test)]
pub fn test_context() -> eframe::egui::Context {
    install();
    solidcraft_ui_kit::test_support::context()
}
