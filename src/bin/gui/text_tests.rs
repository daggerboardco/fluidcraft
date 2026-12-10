//! #177: no kit message id reads as itself in a Fluidcraft window.
//!
//! The text crate installs its catalogs once per process and the first list wins, so the
//! ids used to read as themselves whenever another list got there first: the kit's small
//! test catalog in a test process, and nothing at all before the first frame in the app.
//! [`crate::text`] installs Fluidcraft's catalogs before anything can read a message; these
//! tests keep a missing entry from coming back unnoticed.

use super::*;

/// The kit message ids a Fluidcraft window draws, and where: the three `prefs.*` in the
/// kit's Preferences window (the search field's hint, the empty result, the footer button),
/// the two compass tips in the 3D view's hover text, and the four study-tree hover texts
/// (fold arrows, browser header, visibility arrows). Hover text is no drawn shape, so the
/// scan below cannot see it; this list is what the scan cannot cover.
const KIT_IDS_A_WINDOW_DRAWS: [&str; 9] = [
    "prefs.search",
    "prefs.search_empty",
    "prefs.restore_page_defaults",
    "ui.view_compass_tip",
    "ui.view_compass_tip_snap",
    "ui.expand",
    "ui.collapse",
    "ui.hide",
    "ui.show",
];

/// Every id above has an English entry: `tr` answers with a message, not the id.
#[test]
fn every_kit_message_id_a_fluidcraft_window_draws_reads_as_english() {
    crate::text::install();
    for id in KIT_IDS_A_WINDOW_DRAWS {
        assert_ne!(
            solidcraft_ui_text::tr(id),
            id,
            "{id} reads as itself: no English entry"
        );
    }
}

/// Whether drawn text is a message id reading as itself: ids are lower-case words joined
/// by dots, and no other window text looks like one.
fn is_message_id(text: &str) -> bool {
    (text.starts_with("prefs.") || text.starts_with("ui."))
        && text
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_')
}

/// The text drawn in a frame, read from its shapes: what the window shows, not what it
/// names its controls in the accessibility tree (whose labels are set in English by hand
/// and so would not catch this).
fn drawn_text(output: &egui::FullOutput) -> Vec<String> {
    kit::test_support::text_shapes(output)
        .map(|shape| shape.galley.text().to_owned())
        .collect()
}

fn frame(
    app: &mut Workspace,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    size: egui::Vec2,
) -> egui::FullOutput {
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
            events,
            ..Default::default()
        },
        |ui| app.render(ui),
    );
    // The scan reads galley text, never textures: drop the deltas as the scene harness does,
    // or egui panics on the drop.
    output.textures_delta.clear();
    output
}

/// The Preferences window at both window sizes: the search hint, the footer button and an
/// empty search result read as English, and no drawn text is a message id (#177).
#[test]
fn the_preferences_window_draws_no_message_ids() {
    for size in [vec2(1280.0, 800.0), vec2(900.0, 600.0)] {
        let ctx = crate::text::test_context();
        let mut app = Workspace::default();
        app.open_preferences_at(preferences::PAGE_GENERAL_FOR_TESTS);
        // Settle: the window opens on the search field, empty, with its hint, and the
        // footer holds Restore page defaults on every page.
        let mut output = frame(&mut app, &ctx, vec![], size);
        for _ in 0..5 {
            output = frame(&mut app, &ctx, vec![], size);
        }
        let drawn = drawn_text(&output);
        for text in &drawn {
            assert!(
                !is_message_id(text),
                "{size:?}: {text:?} reads as a message id"
            );
        }
        assert!(
            drawn.iter().any(|t| t == "Search preferences"),
            "{size:?}: the search hint is not drawn: {drawn:?}"
        );
        assert!(
            drawn.iter().any(|t| t == "Restore page defaults"),
            "{size:?}: the footer button is not drawn: {drawn:?}"
        );
        // A word no setting has: the empty result shows, in English.
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::Text("zzqqxx".into())],
            size,
        );
        let output = frame(&mut app, &ctx, vec![], size);
        let drawn = drawn_text(&output);
        for text in &drawn {
            assert!(
                !is_message_id(text),
                "{size:?}: {text:?} reads as a message id"
            );
        }
        assert!(
            drawn.iter().any(|t| t == "No matching settings"),
            "{size:?}: the empty search result is not drawn: {drawn:?}"
        );
    }
}
