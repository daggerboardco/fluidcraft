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

    /// What a master may use: what the kit's SVG reader draws (docs/gui.md,
    /// "Third-party provenance"). The reader refuses other elements and path
    /// commands, and silently drops attributes it does not read, such as
    /// `transform` and `style`, so an icon drawn with them looks wrong.
    const ELEMENTS: &[&str] = &[
        "svg", "title", "defs", "g", "mask", "clipPath", "path", "circle",
    ];
    const PATH_COMMANDS: &str = "MLCQAZ";
    const DROPPED_ATTRIBUTES: &[&str] = &["transform", "style", "class"];

    /// Each feature of `svg` the kit's reader drops or refuses, in words.
    fn unsupported(svg: &str) -> Vec<String> {
        let mut found = Vec::new();
        for tag in svg.split('<').skip(1) {
            let tag = tag.split('>').next().unwrap_or_default();
            if tag.starts_with(['/', '?', '!']) {
                continue;
            }
            let name: String = tag
                .chars()
                .take_while(|c| !c.is_whitespace() && *c != '/')
                .collect();
            if !ELEMENTS.contains(&name.as_str()) {
                found.push(format!("element <{name}>"));
            }
            for attribute in DROPPED_ATTRIBUTES {
                let at = |i: usize| tag[..i].ends_with(char::is_whitespace);
                if tag
                    .match_indices(&format!("{attribute}="))
                    .any(|(i, _)| at(i))
                {
                    found.push(format!("attribute {attribute}= on <{name}>"));
                }
            }
            if name == "path" {
                let d = tag
                    .split_once(" d=\"")
                    .and_then(|(_, rest)| rest.split_once('"'))
                    .map_or("", |(d, _)| d);
                let mut previous = ' ';
                for c in d.chars() {
                    // An exponent (`1e-3`) is part of a number, not a command.
                    let exponent = matches!(c, 'e' | 'E') && previous.is_ascii_digit();
                    if c.is_ascii_alphabetic() && !exponent && !PATH_COMMANDS.contains(c) {
                        found.push(format!("path command {c}"));
                    }
                    previous = c;
                }
            }
        }
        found
    }

    #[test]
    fn every_fluidcraft_master_uses_only_what_the_kits_reader_draws() {
        for (id, _, src) in MASTERS {
            let found = unsupported(src);
            assert!(
                found.is_empty(),
                "icon {id}: the UI kit's SVG reader drops or refuses {}; draw it with \
                 <path> (absolute M, L, C, Q, A, Z), <circle>, <g>, <mask> and <clipPath> \
                 instead (docs/gui.md)",
                found.join(", ")
            );
        }
    }

    #[test]
    fn the_icon_check_names_each_feature_the_reader_drops_or_refuses() {
        let icon = |body: &str| format!("<svg viewBox=\"0 0 64 64\"><title>T</title>{body}</svg>");
        for (body, feature) in [
            (
                r#"<rect x="1" y="1" width="4" height="4"/>"#,
                "element <rect>",
            ),
            (
                r#"<ellipse cx="1" cy="1" rx="2" ry="3"/>"#,
                "element <ellipse>",
            ),
            (r#"<line x1="1" y1="1" x2="2" y2="2"/>"#, "element <line>"),
            (r#"<polygon points="1,1 2,2 3,1"/>"#, "element <polygon>"),
            (r##"<use href="#a"/>"##, "element <use>"),
            (
                r#"<g transform="rotate(45)"></g>"#,
                "attribute transform= on <g>",
            ),
            (
                r#"<path style="fill:red" d="M1 1L2 2Z"/>"#,
                "attribute style= on <path>",
            ),
            (r#"<path d="M1 1H5Z"/>"#, "path command H"),
            (r#"<path d="M1 1h5Z"/>"#, "path command h"),
            (r#"<path d="M1 1V5Z"/>"#, "path command V"),
            (r#"<path d="M1 1v5Z"/>"#, "path command v"),
            (r#"<path d="m1 1l2 2z"/>"#, "path command m"),
            (r#"<path d="M1 1S2 2 3 3"/>"#, "path command S"),
            (r#"<path d="M1 1T2 2"/>"#, "path command T"),
        ] {
            let found = unsupported(&icon(body));
            assert!(found.contains(&feature.to_owned()), "{body}: {found:?}");
        }
        let fine = icon(
            r##"<defs><mask id="m"><path d="M1 1L2e1 2E-1Z" fill="white"/></mask></defs><g opacity="0.5"><circle cx="1" cy="1" r="1" mask="url(#m)"/><path d="M1 1C1 2 3 4 5 6Q1 1 2 2A3 3 0 0 1 4 4Z"/></g>"##,
        );
        assert_eq!(unsupported(&fine), Vec::<String>::new());
    }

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
