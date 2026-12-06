//! Fluidcraft's icons: the pinned UI kit's look (`solidcraft_look`) with a few
//! masters of Fluidcraft's own, drawn in the kit's model style and colour
//! roles. The masters in `icons/` are Fluidcraft's work under Apache-2.0
//! (licensing.md, "Fluidcraft icons"); the look's own stay under its terms.
use eframe::egui;
use solidcraft_ui_kit::icons::{self, IconExtension, IconSet};

/// Fluidcraft's masters: (id, family, SVG source), as the kit's `IconData`.
const MASTERS: &[(&str, &str, &str)] = &[
    // Solve: a lightning bolt in Play's round button (#138).
    (
        super::toolbar::SOLVE_ICON,
        "model",
        include_str!("icons/solve.svg"),
    ),
    // Animate: a film strip, leading the Animation controls on the View toolbar (#139).
    (
        super::animation::ICON,
        "model",
        include_str!("icons/animate.svg"),
    ),
    // The same film strip as one silhouette with its holes cut out, for
    // the labelled Animate button, which paints its icon in one ink (#137).
    (
        super::animation::INK_ICON,
        "model",
        include_str!("icons/animate_ink.svg"),
    ),
    // Step back and Step forward: bar and triangle in Play's round button,
    // in the Animation controls (#140).
    (
        super::animation::STEP_BACK_ICON,
        "model",
        include_str!("icons/step_back.svg"),
    ),
    (
        super::animation::STEP_FORWARD_ICON,
        "model",
        include_str!("icons/step_forward.svg"),
    ),
    // Pause: two bars in Play's round button, between the Step buttons
    // while playing (#141). Play is the kit's own `play`.
    (
        super::animation::PAUSE_ICON,
        "model",
        include_str!("icons/pause.svg"),
    ),
    // Loop: a rounded loop with one arrow (Loop, and unpressed when
    // looping is off); Bounce: two opposed arrows (#142).
    (
        super::animation::LOOP_ICON,
        "model",
        include_str!("icons/loop.svg"),
    ),
    (
        super::animation::BOUNCE_ICON,
        "model",
        include_str!("icons/bounce.svg"),
    ),
];

/// The look's icons with Fluidcraft's masters over them.
static SET: IconSet = IconSet::extended(
    solidcraft_look::icons::DATA,
    IconExtension {
        masters: MASTERS,
        aliases: &[],
        icon_accents: &[],
    },
);

/// Install the look (fonts, glyphs, themes) with [`SET`] as its icons, in
/// place of `solidcraft_look::install`: before the first frame and in every
/// test context. The kit keeps the first set installed in a process, so
/// nothing may install the look's own set first.
pub(super) fn install(ctx: &egui::Context) {
    icons::install(&SET);
    solidcraft_look::glyphs::install();
    solidcraft_look::themes::install();
    solidcraft_look::fonts::install(ctx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_fluidcraft_master_parses_in_the_looks_colour_roles() {
        for (id, _, src) in MASTERS {
            assert!(SET.parse(src).is_ok(), "{id}: {:?}", SET.parse(src).err());
            assert!(SET.has_master(id), "{id}");
            assert!(
                !solidcraft_look::icons::SET.has_master(id),
                "{id} must not replace one of the look's masters"
            );
        }
    }
}
