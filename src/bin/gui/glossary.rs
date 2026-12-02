//! The user glossary (Help → Glossary) and the Info button (#160).
//!
//! The glossary is docs/glossary.md, built into the app. An Info button is
//! a small circled "i" beside a field: pointing at it shows the entry's
//! first sentence, clicking it opens the glossary at the entry. It is not a
//! Tab stop: the same sentence is the field's accessible description, so a
//! screen reader reads it with the field.

use super::*;

/// The glossary as written in the repository.
const TEXT: &str = include_str!("../../../docs/glossary.md");

/// A glossary term an Info button or description can name. Only the
/// constants in [`terms`] exist, and a test checks each has an entry, so a
/// missing entry fails the tests rather than showing an empty Info button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Term(&'static str);

impl Term {
    pub(super) fn name(self) -> &'static str {
        self.0
    }
}

macro_rules! terms {
    ($($name:ident = $text:literal),* $(,)?) => {
        /// Every term the app names.
        pub(super) mod terms {
            use super::Term;
            $(pub(in crate) const $name: Term = Term($text);)*
            /// All of them, for the test that each has an entry.
            #[cfg(test)]
            pub(in crate) const ALL: &[Term] = &[$($name),*];
        }
    };
}

terms! {
    MATERIAL = "Material",
    MATERIAL_DB_NAME = "Material DB Name",
    MATERIAL_TYPE = "Material type",
    ENVIRONMENT_PRESSURE = "Environment pressure",
    ENVIRONMENT_TEMPERATURE = "Environment temperature",
    INITIAL_VELOCITY = "Initial velocity",
    INITIAL_PRESSURE = "Initial pressure",
}

/// One entry: the term, its one-sentence explanation and what follows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Entry {
    pub(super) term: String,
    pub(super) short: String,
    pub(super) more: Vec<String>,
}

/// Every entry, in the file's (alphabetical) order.
pub(super) fn entries() -> &'static [Entry] {
    static ENTRIES: std::sync::OnceLock<Vec<Entry>> = std::sync::OnceLock::new();
    ENTRIES.get_or_init(|| parse(TEXT))
}

/// `## ` headings start entries; the first paragraph is the short text.
pub(super) fn parse(text: &str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut paragraph = String::new();
    let finish = |entries: &mut Vec<Entry>, paragraph: &mut String| {
        let text = std::mem::take(paragraph);
        if let (Some(entry), false) = (entries.last_mut(), text.is_empty()) {
            if entry.short.is_empty() {
                entry.short = text;
            } else {
                entry.more.push(text);
            }
        }
    };
    for line in text.lines() {
        let line = line.trim();
        if let Some(term) = line.strip_prefix("## ") {
            finish(&mut entries, &mut paragraph);
            entries.push(Entry {
                term: term.trim().to_owned(),
                short: String::new(),
                more: Vec::new(),
            });
        } else if line.is_empty() {
            finish(&mut entries, &mut paragraph);
        } else if !entries.is_empty() {
            if !paragraph.is_empty() {
                paragraph.push(' ');
            }
            paragraph.push_str(line);
        }
    }
    finish(&mut entries, &mut paragraph);
    entries
}

/// The entry for `term` (case does not matter).
pub(super) fn entry(term: &str) -> Option<&'static Entry> {
    entries().iter().find(|e| e.term.eq_ignore_ascii_case(term))
}

/// The entries whose term or text has every word of `query` (case does not
/// matter); all of them for an empty query. Matches in the term come first.
pub(super) fn search(query: &str) -> Vec<&'static Entry> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut found: Vec<(bool, &'static Entry)> = entries()
        .iter()
        .filter_map(|e| {
            let term = e.term.to_lowercase();
            let all = format!("{term} {} {}", e.short, e.more.join(" ")).to_lowercase();
            words
                .iter()
                .all(|w| all.contains(w.as_str()))
                .then(|| (!words.iter().all(|w| term.contains(w.as_str())), e))
        })
        .collect();
    found.sort_by_key(|(in_text_only, _)| *in_text_only);
    found.into_iter().map(|(_, e)| e).collect()
}

/// The id under which a click on an Info button asks for the glossary.
pub(super) fn request_id() -> egui::Id {
    egui::Id::unique("fluidcraft-open-glossary")
}

/// The entry's sentence as `field`'s accessible description.
pub(super) fn describe(ui: &egui::Ui, field: egui::Id, term: Term) {
    if let Some(entry) = entry(term.name()) {
        ui.ctx()
            .accesskit_node_builder(field, |node| node.set_description(entry.short.clone()));
    }
}

/// An Info button for `term` beside the control `field`: the entry's
/// sentence becomes `field`'s accessible description, pointing shows it,
/// and a click asks for the glossary at the entry. Not a Tab stop.
pub(super) fn info(ui: &mut egui::Ui, field: egui::Id, term: Term) -> egui::Response {
    let term = term.name();
    let short = entry(term).map_or("", |e| e.short.as_str());
    ui.ctx()
        .accesskit_node_builder(field, |node| node.set_description(short));
    let size = egui::vec2(16.0, 16.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::CLICK);
    let visuals = ui.style().interact(&response);
    let stroke = egui::Stroke::new(1.2, visuals.fg_stroke.color);
    let painter = ui.painter();
    painter.circle_stroke(rect.center(), 6.5, stroke);
    painter.text(
        rect.center() + egui::vec2(0.0, 0.5),
        egui::Align2::CENTER_CENTER,
        "i",
        egui::FontId::proportional(10.0),
        visuals.fg_stroke.color,
    );
    let response = response.on_hover_text(format!("{short}\nClick for the glossary."));
    if response.clicked() {
        ui.ctx()
            .data_mut(|d| d.insert_temp(request_id(), term.to_owned()));
    }
    // Pointer only: a screen reader already has the sentence on the field.
    // egui gives bounds only to focusable widgets: set them, so a screen
    // reader's pointer and review can find the button.
    let scale = f64::from(ui.ctx().pixels_per_point());
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_role(egui::accesskit::Role::Button);
        node.set_label(format!("{term}: more in the glossary"));
        node.set_bounds(egui::accesskit::Rect {
            x0: f64::from(rect.min.x) * scale,
            y0: f64::from(rect.min.y) * scale,
            x1: f64::from(rect.max.x) * scale,
            y1: f64::from(rect.max.y) * scale,
        });
    });
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The terms of `terms` with no glossary entry, or an empty one.
    fn missing(terms: &[Term]) -> Vec<&'static str> {
        terms
            .iter()
            .filter(|t| entry(t.name()).is_none_or(|e| e.short.is_empty()))
            .map(|t| t.name())
            .collect()
    }

    #[test]
    fn every_term_the_app_names_has_an_entry() {
        assert_eq!(missing(terms::ALL), Vec::<&str>::new());
        // A term without an entry is found, in any build (not only debug).
        assert_eq!(missing(&[Term("No such term")]), ["No such term"]);
    }

    #[test]
    fn every_entry_has_one_short_sentence() {
        let all = entries();
        assert!(all.len() >= 60, "{}", all.len());
        for e in all {
            assert!(!e.short.is_empty(), "{}", e.term);
            assert!(e.short.ends_with('.'), "{}: {}", e.term, e.short);
            assert!(e.short.len() <= 170, "{}: too long for a tooltip", e.term);
            let text = format!("{} {}", e.short, e.more.join(" "));
            assert!(!text.to_lowercase().contains(" stage"), "{}", e.term);
            assert!(!text.contains("**") && !text.contains("]("), "{}", e.term);
        }
        // Alphabetical, so the list reads as a glossary.
        let terms: Vec<String> = all.iter().map(|e| e.term.to_lowercase()).collect();
        let mut sorted = terms.clone();
        sorted.sort();
        assert_eq!(terms, sorted);
    }

    #[test]
    fn every_glossary_term_of_the_project_has_an_entry() {
        // CONTEXT.md's bold terms (its Language section) are what users meet.
        let context = include_str!("../../../CONTEXT.md");
        let language = context.split("## Later features").next().unwrap();
        let mut missing = Vec::new();
        for line in language.lines() {
            let Some(term) = line.strip_prefix("**").and_then(|l| l.strip_suffix("**:")) else {
                continue;
            };
            for term in term.split("** / **") {
                if entry(term).is_none() {
                    missing.push(term.to_owned());
                }
            }
        }
        assert!(missing.is_empty(), "no glossary entry for {missing:?}");
    }

    #[test]
    fn search_finds_words_anywhere_and_terms_first() {
        let terms = |q: &str| search(q).iter().map(|e| e.term.clone()).collect::<Vec<_>>();
        assert_eq!(search("").len(), entries().len());
        let wall = terms("wall");
        assert_eq!(
            wall[0], "Wall layers",
            "the term match comes first: {wall:?}"
        );
        assert!(
            wall.contains(&"Boundary condition".to_owned()),
            "and text matches: {wall:?}"
        );
        assert_eq!(terms("REYNOLDS"), ["Reynolds number", "Laminar"]);
        assert!(terms("pressure environment").contains(&"Environment pressure".to_owned()));
        assert!(search("no such word anywhere").is_empty());
        assert_eq!(entry("wall LAYERS").unwrap().term, "Wall layers");
    }
}
