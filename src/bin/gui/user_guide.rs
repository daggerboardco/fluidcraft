//! The user guide shown by Help → User guide: docs/user-guide.md, built into
//! the app so it works offline, one section (`## ` heading) at a time.

/// The guide's text as written in the repository.
const TEXT: &str = include_str!("../../../docs/user-guide.md");

/// One section of the guide: its heading and its paragraphs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Section {
    pub(super) title: String,
    pub(super) paragraphs: Vec<String>,
}

/// The sections of the built-in guide, in order.
pub(super) fn sections() -> &'static [Section] {
    static SECTIONS: std::sync::OnceLock<Vec<Section>> = std::sync::OnceLock::new();
    SECTIONS.get_or_init(|| parse(TEXT))
}

/// Splits Markdown into its `## ` sections. Text before the first one (the
/// title and the note for authors) is not shown. Paragraphs are separated by
/// blank lines; lines within one are joined with a space.
pub(super) fn parse(text: &str) -> Vec<Section> {
    let mut sections: Vec<Section> = Vec::new();
    let mut paragraph = String::new();
    let finish = |sections: &mut Vec<Section>, paragraph: &mut String| {
        if let (Some(section), false) = (sections.last_mut(), paragraph.is_empty()) {
            section.paragraphs.push(std::mem::take(paragraph));
        }
        paragraph.clear();
    };
    for line in text.lines() {
        let line = line.trim();
        if let Some(title) = line.strip_prefix("## ") {
            finish(&mut sections, &mut paragraph);
            sections.push(Section {
                title: title.trim().to_owned(),
                paragraphs: Vec::new(),
            });
        } else if line.is_empty() {
            finish(&mut sections, &mut paragraph);
        } else if !sections.is_empty() {
            if !paragraph.is_empty() {
                paragraph.push(' ');
            }
            paragraph.push_str(line);
        }
    }
    finish(&mut sections, &mut paragraph);
    sections
}

/// "Section 2 of 12: Starting a study", the line read out on every change.
pub(super) fn position(index: usize) -> String {
    let all = sections();
    let index = index.min(all.len().saturating_sub(1));
    match all.get(index) {
        Some(section) => format!("Section {} of {}: {}", index + 1, all.len(), section.title),
        None => "The user guide is empty".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_are_split_at_level_two_headings() {
        let parsed = parse(
            "# Title\n\nNote for authors.\n\n## One\n\nFirst line\nsame paragraph.\n\nSecond.\n## Two\nOnly.\n",
        );
        assert_eq!(
            parsed,
            vec![
                Section {
                    title: "One".into(),
                    paragraphs: vec!["First line same paragraph.".into(), "Second.".into()],
                },
                Section {
                    title: "Two".into(),
                    paragraphs: vec!["Only.".into()],
                },
            ]
        );
        assert!(parse("# Only a title\n\ntext\n").is_empty());
    }

    #[test]
    fn the_built_in_guide_has_short_readable_sections() {
        let all = sections();
        assert!(all.len() >= 8, "{}", all.len());
        assert_eq!(all[0].title, "Getting started");
        for section in all {
            assert!(!section.paragraphs.is_empty(), "{}", section.title);
            let words: usize = section
                .paragraphs
                .iter()
                .map(|p| p.split_whitespace().count())
                .sum();
            // Shown without scrolling: keep each section short.
            assert!(words <= 140, "{}: {words} words", section.title);
            let text = section.paragraphs.join(" ");
            // User-visible text: glossary terms only (CODING_STANDARDS.md).
            assert!(!text.to_lowercase().contains("stage"), "{}", section.title);
            assert!(
                !text.contains("**") && !text.contains("]("),
                "{}",
                section.title
            );
        }
        assert_eq!(
            position(1),
            format!("Section 2 of {}: Starting a study", all.len())
        );
        assert!(position(usize::MAX).starts_with(&format!("Section {}", all.len())));
    }
}
