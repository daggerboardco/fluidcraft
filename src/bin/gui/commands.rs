//! Named, undoable setup commands (docs/adr/0015, #145).
//!
//! Every setup change in a converted area goes through [`Workspace::execute`],
//! which records a named command holding the value before and after. Edit →
//! Undo and Redo (Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z) walk the two stacks and are
//! named after the command ("Undo Edit material"). Converted so far: the
//! material of the fluid region (the Physics fluid, from the tree, the
//! Geometry task pane or the Physics stage) and the Solve stage's settings.
//!
//! Solving, meshing and saving are actions, not commands. The history
//! survives Save; Open, recovery, New, Close and switching scenario from
//! Simulation history replace the setup through `apply_setup_value`, which
//! clears it. Fluidcraft has no delete-results
//! action yet; when it comes it is a named command that asks for
//! confirmation and cannot be undone.
use std::collections::VecDeque;

use super::{physics, Workspace};

/// The name of a material change.
pub(super) const EDIT_MATERIAL: &str = "Edit material";
/// The name of a change to the settings on the Solve stage.
pub(super) const EDIT_SOLVE_SETTINGS: &str = "Edit solve settings";
/// Commands kept for Undo; the oldest is dropped beyond this.
const DEPTH: usize = 100;

/// One setup value a command changes.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Change {
    /// The fluid region's material, which is the Physics fluid.
    Material(String),
    /// Solve stage: the number of parallel ranks.
    Ranks(usize),
}

/// A named change with the value it replaced.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Command {
    pub(super) name: &'static str,
    before: Change,
    after: Change,
}

/// The undo and redo stacks of the open document.
#[derive(Default)]
pub(super) struct History {
    /// Oldest first; capped at [`DEPTH`] by dropping the front.
    undo: VecDeque<Command>,
    redo: Vec<Command>,
    /// The Ranks field while it is being dragged or typed in: one command is
    /// recorded when the edit is committed (focus leaves, the drag ends, or
    /// [`Workspace::commit_drafts`] runs first), not one per frame or
    /// keystroke. Each arrow-key step on the focused field is its own
    /// command, as the field is not being dragged or typed in.
    ranks_draft: Option<usize>,
}

impl History {
    /// The command Undo would revert.
    pub(super) fn undo_name(&self) -> Option<&'static str> {
        self.undo.back().map(|c| c.name)
    }
    /// The command Redo would apply again.
    pub(super) fn redo_name(&self) -> Option<&'static str> {
        self.redo.last().map(|c| c.name)
    }
    /// Forget every command (the setup was replaced).
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }
    #[cfg(test)]
    pub(super) fn undo_names(&self) -> Vec<&'static str> {
        self.undo.iter().map(|c| c.name).collect()
    }
}

/// Undo's menu text: "Undo Edit material", or "Undo" when there is nothing.
pub(super) fn undo_label(history: &History) -> String {
    history
        .undo_name()
        .map_or_else(|| "Undo".into(), |name| format!("Undo {name}"))
}

/// Redo's menu text: "Redo Edit material", or "Redo" when there is nothing.
pub(super) fn redo_label(history: &History) -> String {
    history
        .redo_name()
        .map_or_else(|| "Redo".into(), |name| format!("Redo {name}"))
}

impl Workspace {
    /// The current value of the setting `like` names.
    fn current(&self, like: &Change) -> Change {
        match like {
            Change::Material(_) => Change::Material(self.fluid.clone()),
            Change::Ranks(_) => Change::Ranks(self.ranks),
        }
    }

    /// The one place a converted setup value is written outside document
    /// replacement (`apply_setup_value`).
    fn write(&mut self, change: &Change) {
        match change {
            Change::Material(id) => self.fluid = id.clone(),
            Change::Ranks(ranks) => self.ranks = (*ranks).max(1),
        }
    }

    /// Run a named setup command. Returns false, recording nothing, when the
    /// value is already set.
    pub(super) fn execute(&mut self, name: &'static str, change: Change) -> bool {
        let before = self.current(&change);
        if before == change {
            return false;
        }
        self.write(&change);
        let after = self.current(&change);
        self.history.undo.push_back(Command {
            name,
            before,
            after,
        });
        if self.history.undo.len() > DEPTH {
            self.history.undo.pop_front();
        }
        self.history.redo.clear();
        true
    }

    /// Record a pending edit (the Ranks value being typed or dragged) as its
    /// command now. Called before anything that acts on the setup or leaves
    /// the field: Save, Save As, starting a run, solve or mesh, navigation,
    /// Undo, Redo, and opening, closing or starting a document or scenario.
    pub(super) fn commit_drafts(&mut self) {
        if let Some(ranks) = self.history.ranks_draft.take() {
            self.execute(EDIT_SOLVE_SETTINGS, Change::Ranks(ranks));
        }
    }

    /// Undo is offered when there is a command and the setup can be edited.
    pub(super) fn undo_enabled(&self) -> bool {
        self.history.undo_name().is_some() && self.case_editable()
    }
    pub(super) fn redo_enabled(&self) -> bool {
        self.history.redo_name().is_some() && self.case_editable()
    }

    /// Edit → Undo: put back the value the last command replaced.
    pub(super) fn undo(&mut self) {
        if !self.case_editable() {
            return self.announce_unavailable("Undo");
        }
        // A typed value is committed first, so Undo reverts it.
        self.commit_drafts();
        let Some(command) = self.history.undo.pop_back() else {
            self.status = "Nothing to undo.".into();
            return;
        };
        self.write(&command.before);
        self.status = format!("Undo {}. {}", command.name, self.describe(&command.before));
        self.history.redo.push(command);
    }

    /// Edit → Redo: apply the last undone command again.
    pub(super) fn redo(&mut self) {
        if !self.case_editable() {
            return self.announce_unavailable("Redo");
        }
        // A typed value is a new command: it drops the redo stack.
        self.commit_drafts();
        let Some(command) = self.history.redo.pop() else {
            self.status = "Nothing to redo.".into();
            return;
        };
        self.write(&command.after);
        self.status = format!("Redo {}. {}", command.name, self.describe(&command.after));
        self.history.undo.push_back(command);
    }

    fn describe(&self, change: &Change) -> String {
        match change {
            Change::Material(id) => format!("The Physics fluid is {}.", physics::fluid_name(id)),
            Change::Ranks(ranks) => format!("Ranks: {ranks}."),
        }
    }

    /// The Solve stage's Ranks field. The value is a draft while it is
    /// dragged or typed in; the command is recorded when the edit ends or
    /// [`Self::commit_drafts`] runs. Each arrow-key step is one command.
    pub(super) fn ranks_field(&mut self, ui: &mut super::egui::Ui) {
        let mut shown = self.history.ranks_draft.unwrap_or(self.ranks);
        let response = ui.add(
            super::egui::DragValue::new(&mut shown)
                .range(1..=256)
                .prefix("Ranks: "),
        );
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_label("Ranks"));
        if response.changed() {
            self.history.ranks_draft = Some(shown);
        }
        let editing = response.dragged() || (response.has_focus() && ui.ctx().text_edit_focused());
        if !editing {
            self.commit_drafts();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_is_undone_and_redone_exactly() {
        let mut app = Workspace::default();
        assert_eq!(undo_label(&app.history), "Undo");
        assert!(!app.undo_enabled() && !app.redo_enabled());
        assert!(app.execute(EDIT_MATERIAL, Change::Material("dry_air".into())));
        assert_eq!(app.fluid, "dry_air");
        assert_eq!(undo_label(&app.history), "Undo Edit material");
        assert_eq!(redo_label(&app.history), "Redo");
        app.undo();
        assert_eq!(app.fluid, "water");
        assert_eq!(
            app.status,
            "Undo Edit material. The Physics fluid is Water."
        );
        assert_eq!(undo_label(&app.history), "Undo");
        assert_eq!(redo_label(&app.history), "Redo Edit material");
        app.redo();
        assert_eq!(app.fluid, "dry_air");
        assert_eq!(undo_label(&app.history), "Undo Edit material");
    }

    #[test]
    fn setting_the_same_value_records_nothing() {
        let mut app = Workspace::default();
        assert!(!app.execute(EDIT_MATERIAL, Change::Material("water".into())));
        assert!(app.history.undo_name().is_none());
    }

    #[test]
    fn a_new_command_drops_the_redo_stack() {
        let mut app = Workspace::default();
        app.execute(EDIT_SOLVE_SETTINGS, Change::Ranks(4));
        app.undo();
        assert_eq!(app.ranks, 1);
        app.execute(EDIT_MATERIAL, Change::Material("dry_air".into()));
        assert_eq!(app.history.redo_name(), None);
        assert_eq!(app.history.undo_names(), [EDIT_MATERIAL]);
    }

    #[test]
    fn the_history_is_bounded() {
        let mut app = Workspace::default();
        for ranks in 2..(DEPTH + 10) {
            app.execute(EDIT_SOLVE_SETTINGS, Change::Ranks(ranks));
        }
        assert_eq!(app.history.undo.len(), DEPTH);
    }

    /// Document replacement loads these; it is not a setup change.
    const ALLOWED: [(&str, &str); 4] = [
        ("documents.rs", "self.fluid = setup[\"fluid\"]"),
        ("documents.rs", "self.ranks = setup[\"ranks\"]"),
        (
            "commands.rs",
            "Change::Material(id) => self.fluid = id.clone()",
        ),
        (
            "commands.rs",
            "Change::Ranks(ranks) => self.ranks = (*ranks).max(1)",
        ),
    ];
    /// The spellings of a direct write to a converted setting.
    const WRITES: [&str; 8] = [
        ".fluid =",
        ".fluid=",
        "&mut self.fluid",
        ".ranks =",
        ".ranks=",
        "&mut self.ranks",
        "fluid.push",
        "fluid.clear",
    ];

    /// The production code of a source file: every line except the test
    /// modules (`#[cfg(test)]` or `#[cfg(all(test, …))]`, then any further
    /// attributes, then `mod name { … }` matched by brace depth or
    /// `mod name;`). Tests set up their own state directly. Any other item
    /// under a test attribute is kept, as is everything after a test module.
    fn production(text: &str) -> String {
        let lines: Vec<&str> = text.lines().collect();
        let mut kept = String::new();
        let mut i = 0;
        while i < lines.len() {
            let line = lines[i].trim_start();
            if line.starts_with("#[cfg(test)]") || line.starts_with("#[cfg(all(test") {
                let mut j = i + 1;
                while j < lines.len() && lines[j].trim_start().starts_with("#[") {
                    j += 1;
                }
                let item = lines.get(j).map_or("", |l| l.trim_start());
                let item = item.strip_prefix("pub(super) ").unwrap_or(item);
                let item = item.strip_prefix("pub ").unwrap_or(item);
                if item.starts_with("mod ") {
                    i = if item.trim_end().ends_with(';') {
                        j + 1
                    } else {
                        module_end(&lines, j) + 1
                    };
                    continue;
                }
            }
            kept.push_str(lines[i]);
            kept.push('\n');
            i += 1;
        }
        kept
    }

    /// The line that closes the module opened on line `start`, counting
    /// braces outside comments, strings (raw ones too, across lines) and
    /// character literals.
    fn module_end(lines: &[&str], start: usize) -> usize {
        let text = lines[start..].join("\n");
        let chars: Vec<char> = text.chars().collect();
        let at = |k: usize| chars.get(k).copied();
        let (mut depth, mut line, mut k) = (0usize, start, 0);
        while k < chars.len() {
            match (chars[k], at(k + 1)) {
                ('\n', _) => line += 1,
                ('/', Some('/')) => {
                    while at(k + 1).is_some_and(|c| c != '\n') {
                        k += 1;
                    }
                }
                ('/', Some('*')) => {
                    k += 2;
                    while k < chars.len() && !(chars[k] == '*' && at(k + 1) == Some('/')) {
                        line += usize::from(chars[k] == '\n');
                        k += 1;
                    }
                    k += 1;
                }
                ('r', Some('"' | '#')) if !at(k.wrapping_sub(1)).is_some_and(is_ident) => {
                    // r"…" or r#"…"#: ends at the quote and as many hashes.
                    let mut hashes = 0;
                    while at(k + 1 + hashes) == Some('#') {
                        hashes += 1;
                    }
                    if at(k + 1 + hashes) == Some('"') {
                        k += 2 + hashes;
                        while k < chars.len()
                            && !(chars[k] == '"' && (1..=hashes).all(|h| at(k + h) == Some('#')))
                        {
                            line += usize::from(chars[k] == '\n');
                            k += 1;
                        }
                        k += hashes;
                    }
                }
                ('"', _) => {
                    k += 1;
                    while k < chars.len() && chars[k] != '"' {
                        line += usize::from(chars[k] == '\n');
                        k += if chars[k] == '\\' { 2 } else { 1 };
                    }
                }
                // A character literal ('x' or '\…'); a lifetime ('a) has no
                // closing quote and is passed over as one character.
                ('\'', Some('\\')) => {
                    k += 2;
                    while at(k + 1).is_some_and(|c| c != '\'') {
                        k += 1;
                    }
                    k += 1;
                }
                ('\'', Some(_)) if at(k + 2) == Some('\'') => k += 2,
                ('{', _) => depth += 1,
                ('}', _) => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return line;
                    }
                }
                _ => {}
            }
            k += 1;
        }
        lines.len()
    }

    fn is_ident(c: char) -> bool {
        c.is_alphanumeric() || c == '_'
    }

    /// Every production line of `files` (name, text) that writes a
    /// converted setting outside the command layer.
    fn bypasses(files: &[(String, String)]) -> Vec<String> {
        let mut found = Vec::new();
        for (file, text) in files {
            for line in production(text).lines() {
                let code = line.split("//").next().unwrap();
                if WRITES.iter().any(|w| code.contains(w))
                    && !ALLOWED
                        .iter()
                        .any(|(f, allowed)| *f == file.as_str() && code.contains(allowed))
                {
                    found.push(format!("{file}: {}", line.trim()));
                }
            }
        }
        found
    }

    /// A converted setting written anywhere but here (or in document
    /// replacement) bypasses the command layer: Undo would miss it.
    #[test]
    fn converted_setup_changes_go_through_commands() {
        fn sources(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                if path.is_dir() {
                    sources(&path, out);
                } else if name.ends_with(".rs") && !name.ends_with("_tests.rs") {
                    out.push((name, std::fs::read_to_string(&path).unwrap()));
                }
            }
        }
        let bin = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/bin");
        let mut files = vec![(
            "gui.rs".to_owned(),
            std::fs::read_to_string(bin.join("gui.rs")).unwrap(),
        )];
        sources(&bin.join("gui"), &mut files);
        assert!(
            files.iter().any(|(f, _)| f == "physics.rs"),
            "sources found"
        );
        let found = bypasses(&files);
        assert!(
            found.is_empty(),
            "setup changes outside commands: {found:#?}"
        );
    }

    #[test]
    fn the_bypass_check_sees_a_direct_write_after_a_mid_file_test_item() {
        let source = r#"use super::Workspace;
#[cfg(test)]
fn helper() -> usize {
    1
}
impl Workspace {
    fn pick(&mut self, id: &str) {
        self.fluid = id.into();
    }
}
#[cfg(test)]
mod tests {
    fn set(app: &mut super::Workspace) {
        app.fluid = "water".into();
        let brace = '}';
        let text = "}}";
    }
}
impl Workspace {
    fn ranks(&mut self, ui: &mut egui::Ui) {
        ui.add(egui::DragValue::new(&mut self.ranks));
    }
}
"#;
        assert_eq!(
            bypasses(&[("physics.rs".into(), source.into())]),
            [
                "physics.rs: self.fluid = id.into();",
                "physics.rs: ui.add(egui::DragValue::new(&mut self.ranks));",
            ]
        );
    }

    #[test]
    fn the_bypass_check_sees_a_direct_write_in_the_solve_area_of_gui_rs() {
        let source = r#"#[path = "gui/accessibility.rs"]
mod accessibility;
#[cfg(all(test, feature = "gui-tests"))]
#[path = "gui/stage_layout_tests.rs"]
mod stage_layout_tests;
#[cfg(test)]
thread_local! {
    static CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
impl Workspace {
    fn stage(&mut self, ui: &mut egui::Ui) {
        match self.stage {
            SOLVE => {
                ui.add(egui::DragValue::new(&mut self.ranks).prefix("Ranks: "));
            }
        }
    }
}
#[cfg(all(test, feature = "gui-tests"))]
mod tests {
    #[test]
    fn t() {
        app.ranks = 4;
    }
}
"#;
        assert_eq!(
            bypasses(&[("gui.rs".into(), source.into())]),
            ["gui.rs: ui.add(egui::DragValue::new(&mut self.ranks).prefix(\"Ranks: \"));"]
        );
    }
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "commands_tests.rs"]
mod gui_tests;
