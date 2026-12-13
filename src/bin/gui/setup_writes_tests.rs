//! Every setup change is a named, undoable command (ADR 0015): a direct
//! write to a setting outside the command layer bypasses Undo.
//!
//! The settings are not listed by hand. They are every `Workspace` field
//! the study saves as its setup (read from `merged_setup_value` in
//! `documents.rs`), so a setting added there is covered the day it is
//! saved. A write is an assignment (`=`, `+=`, …) to the field or anything
//! inside it (a tuple pattern `(self.a, self.b) = …` too), a `&mut` borrow
//! of it, a struct pattern destructuring the workspace (`let Self { a, .. }
//! = self`), or a method call on it that is not known to take `&self`: the
//! read-only methods are found in the sources (`fn name(&self` and no
//! `fn name(&mut self` anywhere) plus a short list of standard-library
//! readers, less the standard-library `&mut self` methods ([`STD_WRITES`]),
//! which are always writes. The workspace is `self` or any parameter typed
//! `&Workspace`, `&mut Self`, `&mut crate::Workspace`, …. Anything else is a
//! write unless [`ALLOWED`] names the file, the function and the field
//! (and, for a NOT YET A COMMAND entry, the call), with a reason.
//! Re-borrows count as the workspace too (`let w = &mut *self;`), and an
//! index (`counts[self.ranks] = 0`) is a read of the field.
//!
//! Known gaps (it reads text, not types): a `match`/`if let` on a self
//! pattern (`match self { Self { ranks, .. } => … }`), writes a macro
//! expands to (`$w.ranks = 3`), writes through raw pointers, and closures
//! whose parameter type is not written (`|w| w.ranks = 3`) are not seen.

use std::collections::BTreeSet;

/// Fields `merged_setup_value` reads that are not settings.
const NOT_SETTINGS: [(&str, &str); 1] = [(
    "documents",
    "the open document's saved setup and baselines: what was loaded, kept to merge with",
)];

/// Standard-library methods that only read.
const STD_READS: [&str; 41] = [
    "as_deref",
    "as_ref",
    "as_slice",
    "as_str",
    "chars",
    "clone",
    "cloned",
    "contains",
    "contains_key",
    "copied",
    "ends_with",
    "eq",
    "filter",
    "first",
    "get",
    "is_empty",
    "is_finite",
    "is_none",
    "is_none_or",
    "is_ok",
    "is_some",
    "is_some_and",
    "iter",
    "keys",
    "last",
    "len",
    "map",
    "map_or",
    "max",
    "min",
    "ne",
    "starts_with",
    "to_owned",
    "to_bits",
    "to_string",
    "to_vec",
    "trim",
    "unwrap_or",
    "unwrap_or_default",
    "unwrap_or_else",
    "values",
];

/// Standard-library methods that take `&mut self`: always writes, even
/// when the crate declares a same-named `&self` fn (a `fill(&self)` in the
/// library does not make `Vec::fill` a read). Any `sort…` and any `…_mut`
/// name is a write too.
const STD_WRITES: [&str; 31] = [
    "append",
    "as_mut",
    "clear",
    "dedup",
    "drain",
    "entry",
    "extend",
    "extend_from_slice",
    "fill",
    "get_mut",
    "get_or_insert",
    "get_or_insert_with",
    "insert",
    "iter_mut",
    "or_insert",
    "pop",
    "push",
    "push_str",
    "remove",
    "replace",
    "resize",
    "retain",
    "reverse",
    "set",
    "split_off",
    "swap",
    "swap_remove",
    "take",
    "truncate",
    "values_mut",
    "insert_str",
];

/// Whether `name` is a standard-library method that takes `&mut self`.
fn is_std_write(name: &str) -> bool {
    STD_WRITES.contains(&name) || name.starts_with("sort") || name.ends_with("_mut")
}

/// Read-only methods whose name some other type also declares with
/// `&mut self`: (name, reason). Each must still collide.
const COLLIDING_READS: [(&str, &str); 2] = [
    (
        "label",
        "the unit and flow-type labels take self or &self; the &mut one is the case-file parser's",
    ),
    (
        "value",
        "the settings' saved values take &self; the &mut one is the flow editor's private field drawer, never called on a setting",
    ),
];

/// Writes that are not setup changes, or not yet commands: (file,
/// function, field, call, reason). A non-empty call (spaces ignored)
/// limits the entry to writes whose code contains it, so a new write to
/// the same field in the same function is still reported; every NOT YET A
/// COMMAND entry names one. Field `*` is any setting, for the command
/// layer itself and document replacement. Every entry must still match a
/// write (a stale entry fails the test).
pub(super) const ALLOWED: [(&str, &str, &str, &str, &str); 32] = [
    // The command layer: these functions are what a command runs.
    ("commands.rs", "write", "*", "", "the command layer: a command's value written"),
    ("commands.rs", "put_model", "*", "", "the command layer: Undo and Redo of Import geometry"),
    ("commands.rs", "import_model_command", "scale", "", "the command layer: Import geometry in a new unit"),
    ("commands.rs", "resize_lengths", "*", "", "the command layer: Change length units, resized"),
    (
        "commands.rs",
        "settle_import_setup",
        "domain",
        "",
        "the command layer: Import geometry's flow box fit, kept in the import's result so Undo puts it back (docs/adr/0023)",
    ),
    ("boundary_conditions.rs", "put_boundaries", "domain", "", "the command layer: a boundary-conditions command"),
    ("mesh_sizes.rs", "put_mesh", "*", "", "the command layer: a mesh-sizes command, the dialog's Apply (#29)"),
    ("commands.rs", "put_volume", "domain", "", "the command layer: an External volume command's box (#169)"),
    ("commands.rs", "change_flow_type", "domain", "", "the command layer: Change flow type, recorded with what the switch moved (#125)"),
    (
        "volume_panel.rs",
        "volume_settings",
        "domain",
        "self.domain.flow_box(",
        "the command layer: the External volume's settings drawn for editing; track_volume_edit records the change as Edit External volume (#169)",
    ),
    (
        "volume_panel.rs",
        "track_volume_edit",
        "domain",
        "",
        "the command layer: an External volume edit (its settings, the Mesh cell size), changed live and recorded as one Edit External volume when it ends (commit_drafts, #169)",
    ),
    (
        "volume_view.rs",
        "drag_volume_face",
        "domain",
        "",
        "the command layer: a face handle's drag, changed live and recorded as one Move External volume face when it ends (#169)",
    ),
    (
        "volume_panel.rs",
        "keep_fluid_point_with_model",
        "domain",
        "self.domain.keep_fluid_point_valid(",
        "the model's own commands: the External volume's mesher seed point is kept valid when the model is read again (import, Model unit…, back to External flow); it is not a setting the user sees, and the model's command is undone by reading the model again, which checks the point again (#198)",
    ),
    (
        "volume_panel.rs",
        "settle_legacy_box",
        "domain",
        "",
        "document loading: a box saved without its size becomes the one its case was written with (#169)",
    ),
    ("geometry_import.rs", "import_model", "face_names", "", "run by the Import geometry command, which records the names"),
    ("geometry_import.rs", "import_model", "face_fingerprints", "", "run by the Import geometry command, which records them"),
    // Document replacement (Open, New, Close, recovery, a scenario switch).
    ("documents.rs", "apply_setup_value", "*", "", "document replacement: the setup read from the document"),
    // What the case's mesh says of it, not a user's change (#296).
    (
        "stages.rs",
        "refresh_auto_ranks",
        "ranks",
        "",
        "the automatic rank default, re-resolved when the domain size changes: not a user setup change, so not an Undo command (#296)",
    ),
    ("documents.rs", "settle_legacy_units", "unit_system", "", "document loading: a study saved before #148 gets its model's unit"),
    ("documents.rs", "settle_legacy_units", "temperature", "", "document loading: a study saved before #148 gets the Startup temperature for its system (#315)"),
    ("home.rs", "start_new_study", "unit_system", "", "creation: a new study's Unit system from its STEP model (#173)"),
    ("home.rs", "start_new_study", "temperature", "", "creation: a new study's temperature from the system its STEP model states (#315)"),
    ("home.rs", "start_new_study", "domain", "", "creation: the flow type chosen for the new study"),
    // What the model's preview says of it, not a user's change.
    ("home.rs", "poll_preview", "face_names", "", "a new model's first preview gives its faces the guessed names"),
    ("home.rs", "poll_preview", "face_fingerprints", "", "the preview's face fingerprints, matched against saved names"),
    ("home.rs", "poll_preview", "body_fingerprints", "", "the preview's body fingerprints, matched against saved body names (#165)"),
    ("geometry_tree.rs", "migrate_body_keys", "materials", "", "document loading: an older study's whole-model material becomes each body's (#40)"),
    ("geometry_tree.rs", "migrate_body_keys", "initial_conditions", "", "document loading: an older study's whole-model starting values become each body's (#40)"),
    ("home.rs", "poll_preview", "domain", "", "the preview's named regions fill the internal-flow region list"),
    (
        "unit_fields.rs",
        "sync_field_units",
        "domain",
        "",
        "the editor's display units (not saved); a unit chosen there runs as a Change unit command",
    ),
    // A test-only stand-in for a scenario's geometry replacement.
    ("simulations.rs", "edit_geometry", "scale", "", "#[cfg(test)] stand-in for geometry replacement"),
    // Not yet commands: direct, so Undo misses them. Each is replaced by
    // the dialog its issue specifies, which must make them commands.
    ("physics.rs", "physics_stage", "domain", "self.domain.momentum_settings(", "NOT YET A COMMAND: Momentum settings; Solve dialog #30"),
];

/// The production code of a source file: every line except the test
/// modules (`#[cfg(test)]` or `#[cfg(all(test, …))]`, then any further
/// attributes, then `mod name { … }` matched by brace depth or
/// `mod name;`), blanked so line numbers stay. Tests set up their own
/// state directly. Any other item under a test attribute is kept, as is
/// everything after a test module. Comments are removed (outside string
/// and character literals only, so a `//` in a string does not cut the
/// line).
fn production(text: &str) -> Vec<String> {
    let stripped = strip_comments(text);
    let lines: Vec<&str> = stripped.lines().collect();
    let mut kept = Vec::with_capacity(lines.len());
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
                let end = if item.trim_end().ends_with(';') {
                    j
                } else {
                    block_end(&lines, j)
                };
                kept.extend((i..=end.min(lines.len() - 1)).map(|_| String::new()));
                i = end + 1;
                continue;
            }
        }
        kept.push(lines[i].to_owned());
        i += 1;
    }
    kept
}

/// `text` without its comments: a line comment is dropped up to its line
/// break, a block comment (nested too) becomes spaces with its line breaks
/// kept, so line numbers stay. String literals (raw and byte ones too) and
/// character literals are copied as they are.
fn strip_comments(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let at = |k: usize| chars.get(k).copied();
    let mut out = String::with_capacity(text.len());
    let mut k = 0;
    while k < chars.len() {
        let c = chars[k];
        let raw_start = (c == 'r' || (c == 'b' && at(k + 1) == Some('r')))
            && !k.checked_sub(1).is_some_and(|p| is_ident(chars[p]));
        match (c, at(k + 1)) {
            ('/', Some('/')) => {
                while at(k).is_some_and(|c| c != '\n') {
                    k += 1;
                }
                continue;
            }
            ('/', Some('*')) => {
                let mut depth = 0usize;
                while k < chars.len() {
                    if chars[k] == '/' && at(k + 1) == Some('*') {
                        depth += 1;
                        out.push_str("  ");
                        k += 2;
                    } else if chars[k] == '*' && at(k + 1) == Some('/') {
                        depth -= 1;
                        out.push_str("  ");
                        k += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        out.push(if chars[k] == '\n' { '\n' } else { ' ' });
                        k += 1;
                    }
                }
                continue;
            }
            _ if raw_start => {
                // r"…", r#"…"#, br"…": ends at the quote and as many hashes.
                let open = k + usize::from(c == 'b') + 1;
                let mut hashes = 0;
                while at(open + hashes) == Some('#') {
                    hashes += 1;
                }
                if at(open + hashes) != Some('"') {
                    out.push(c);
                    k += 1;
                    continue;
                }
                let mut end = open + hashes + 1;
                while end < chars.len()
                    && !(chars[end] == '"' && (1..=hashes).all(|h| at(end + h) == Some('#')))
                {
                    end += 1;
                }
                let end = (end + hashes + 1).min(chars.len());
                out.extend(&chars[k..end]);
                k = end;
                continue;
            }
            ('"', _) => {
                let mut end = k + 1;
                while end < chars.len() && chars[end] != '"' {
                    end += if chars[end] == '\\' { 2 } else { 1 };
                }
                let end = (end + 1).min(chars.len());
                out.extend(&chars[k..end]);
                k = end;
                continue;
            }
            ('\'', Some('\\')) => {
                let mut end = k + 2;
                while at(end + 1).is_some_and(|c| c != '\'') {
                    end += 1;
                }
                let end = (end + 2).min(chars.len());
                out.extend(&chars[k..end]);
                k = end;
                continue;
            }
            ('\'', Some(_)) if at(k + 2) == Some('\'') => {
                out.extend(&chars[k..k + 3]);
                k += 3;
                continue;
            }
            _ => out.push(c),
        }
        k += 1;
    }
    out
}

/// The line that closes the block opened on line `start`, counting braces
/// outside comments, strings (raw ones too, across lines) and character
/// literals.
fn block_end(lines: &[&str], start: usize) -> usize {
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

/// The identifier starting at `k`, if any.
fn ident_at(chars: &[char], k: usize) -> Option<String> {
    let first = *chars.get(k)?;
    if !is_ident(first) {
        return None;
    }
    Some(chars[k..].iter().take_while(|c| is_ident(**c)).collect())
}

/// The settings: every `self.<field>` that `merged_setup_value` (the
/// setup a study saves) reads, less [`NOT_SETTINGS`].
pub(super) fn setup_fields(documents_rs: &str) -> BTreeSet<String> {
    let lines: Vec<&str> = documents_rs.lines().collect();
    let start = lines
        .iter()
        .position(|l| l.contains("fn merged_setup_value("))
        .expect("documents.rs saves the setup in merged_setup_value");
    let body: Vec<char> = lines[start..=block_end(&lines, start)]
        .join("\n")
        .chars()
        .collect();
    let mut fields = BTreeSet::new();
    for k in 0..body.len() {
        if body[k..].starts_with(&['s', 'e', 'l', 'f', '.'])
            && !k.checked_sub(1).is_some_and(|p| is_ident(body[p]))
        {
            if let Some(field) = ident_at(&body, k + 5) {
                fields.insert(field);
            }
        }
    }
    for (field, _) in NOT_SETTINGS {
        fields.remove(field);
    }
    fields
}

/// Method names that only read: declared somewhere with `&self` (or
/// `self`) and nowhere with `&mut self`, plus [`STD_READS`].
pub(super) fn read_methods(sources: &[String]) -> BTreeSet<String> {
    let (mut reads, mut writes) = (BTreeSet::new(), BTreeSet::new());
    for text in sources {
        for (at, _) in text.match_indices("fn ") {
            let rest = &text[at + 3..];
            let name: String = rest.chars().take_while(|c| is_ident(*c)).collect();
            let Some(open) = rest.find('(') else { continue };
            // Generic parameters may come between the name and the `(`.
            if name.is_empty() || rest[name.len()..open].contains(['{', ';', ')']) {
                continue;
            }
            let receiver = rest[open + 1..].trim_start();
            if receiver.starts_with("&mut self")
                || receiver.starts_with("&'_ mut self")
                || receiver.starts_with("mut self")
            {
                writes.insert(name);
            } else if receiver.starts_with("&self") || receiver.starts_with("self") {
                reads.insert(name);
            }
        }
    }
    reads.retain(|name| !writes.contains(name));
    reads.extend(STD_READS.iter().map(|s| (*s).to_owned()));
    reads.extend(COLLIDING_READS.iter().map(|(name, _)| (*name).to_owned()));
    reads.retain(|name| !is_std_write(name));
    reads
}

/// The [`COLLIDING_READS`] names that no longer collide: declared with
/// `&mut self` nowhere, or not with `&self` anywhere.
fn stale_colliding_reads(sources: &[String]) -> Vec<&'static str> {
    COLLIDING_READS
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| {
            let declared = |receiver: &str| {
                sources
                    .iter()
                    .any(|text| text.contains(&format!("fn {name}({receiver}")))
            };
            !(declared("&mut self") && (declared("&self") || declared("self")))
        })
        .collect()
}

/// The names a `Workspace` goes by: `self`, and every parameter declared
/// `name: &Workspace` or `name: &mut Workspace` in `sources`, the type
/// written with any path (`super::`, `crate::`, …) or as `Self`.
pub(super) fn receivers(sources: &[(String, String)]) -> BTreeSet<String> {
    let mut names = BTreeSet::from(["self".to_owned()]);
    for (_, text) in sources {
        let types = text
            .match_indices("Workspace")
            .chain(text.match_indices("Self"))
            .filter(|(at, word)| !text[at + word.len()..].starts_with(is_ident));
        for (at, _) in types {
            // Drop the type's path: `crate::gui::`, `super::`.
            let mut before = &text[..at];
            while let Some(path) = before.strip_suffix("::") {
                before = path.trim_end_matches(is_ident);
            }
            let Some(before) = before
                .strip_suffix("&mut ")
                .or_else(|| before.strip_suffix('&'))
                .and_then(|b| b.trim_end().strip_suffix(':'))
            else {
                continue;
            };
            let name: String = before
                .chars()
                .rev()
                .take_while(|c| is_ident(*c))
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            if !name.is_empty() && name != "_" {
                names.insert(name);
            }
        }
    }
    // Re-borrows of a receiver: `let w = &mut *self;`, `let w = app;`.
    loop {
        let found: Vec<String> = sources
            .iter()
            .flat_map(|(_, text)| reborrows(text, &names))
            .filter(|name| !names.contains(name))
            .collect();
        if found.is_empty() {
            break names;
        }
        names.extend(found);
    }
}

/// The names `text` binds to a whole receiver in `names`: `let NAME =
/// RECV;`, `let mut NAME = &mut *RECV;` and the like.
fn reborrows(text: &str, names: &BTreeSet<String>) -> Vec<String> {
    /// `rest` after the keyword `word` and the spaces that follow it.
    fn word<'a>(rest: &'a str, word: &str) -> Option<&'a str> {
        rest.strip_prefix(word)
            .filter(|r| !r.starts_with(is_ident))
            .map(str::trim_start)
    }
    let ident = |s: &str| -> String { s.chars().take_while(|c| is_ident(*c)).collect() };
    text.match_indices("let")
        .filter(|(at, _)| !text[..*at].ends_with(is_ident))
        .filter_map(|(at, _)| {
            let rest = word(&text[at..], "let")?;
            let rest = word(rest, "mut").unwrap_or(rest);
            let name = ident(rest);
            let rest = rest[name.len()..].trim_start().strip_prefix('=')?;
            if rest.starts_with(['=', '>']) {
                return None;
            }
            let mut rest = rest.trim_start();
            rest = rest.strip_prefix('&').map_or(rest, str::trim_start);
            rest = word(rest, "mut").unwrap_or(rest);
            rest = rest.strip_prefix('*').map_or(rest, str::trim_start);
            let receiver = ident(rest);
            let whole = rest[receiver.len()..].trim_start().starts_with(';');
            (whole && !name.is_empty() && name != "_" && names.contains(&receiver)).then_some(name)
        })
        .collect()
}

/// Skip spaces and line breaks.
fn skip_space(chars: &[char], mut k: usize) -> usize {
    while chars.get(k).is_some_and(|c| c.is_whitespace()) {
        k += 1;
    }
    k
}

/// Whether `chars[k..]` starts with an assignment operator (`=`, `+=`,
/// …, not `==` or `=>`).
fn assigns(chars: &[char], k: usize) -> bool {
    let rest: String = chars[k.min(chars.len())..].iter().take(3).collect();
    (rest.starts_with('=') && !rest.starts_with("==") && !rest.starts_with("=>"))
        || ["+=", "-=", "*=", "/=", "%=", "^=", "&=", "|=", "<<=", ">>="]
            .iter()
            .any(|op| rest.starts_with(op))
}

/// Whether the place ending at `k` is an element of a tuple or slice
/// pattern that is assigned to: `(self.ranks, self.scale) = (…)`, nested
/// groups too.
fn in_assigned_group(chars: &[char], mut k: usize) -> bool {
    let mut depth = 0usize;
    while let Some(&c) = chars.get(k) {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' if depth > 0 => depth -= 1,
            ']' if indexes(chars, k) => return false,
            ')' | ']' => {
                let next = skip_space(chars, k + 1);
                if assigns(chars, next) {
                    return true;
                }
                if !matches!(chars.get(next), Some(',' | ')' | ']')) {
                    return false;
                }
            }
            '}' | ';' => return false,
            _ => {}
        }
        k += 1;
    }
    false
}

/// Whether the `]` at `close` ends an index (`counts[self.ranks]`): its
/// `[` follows an identifier, a `)` or a `]`, not a slice pattern.
fn indexes(chars: &[char], close: usize) -> bool {
    let mut depth = 0usize;
    for open in (0..close).rev() {
        match chars[open] {
            ']' => depth += 1,
            '[' if depth > 0 => depth -= 1,
            '[' => {
                let before = chars[..open].iter().rev().find(|c| !c.is_whitespace());
                return before.is_some_and(|c| is_ident(*c) || matches!(c, ')' | ']'));
            }
            _ => {}
        }
    }
    false
}

/// Where the write ends if the access path whose root field ends at `k`
/// is written: an assignment to it or to anything inside it (directly or
/// as part of a tuple pattern), or a call of a method not in `reads` on it
/// or on anything inside it (the write then ends after the call's `(`).
fn path_is_written(chars: &[char], mut k: usize, reads: &BTreeSet<String>) -> Option<usize> {
    loop {
        k = skip_space(chars, k);
        match chars.get(k) {
            Some('.') if chars.get(k + 1) != Some(&'.') => {
                let name = ident_at(chars, k + 1)?;
                k = skip_space(chars, k + 1 + name.chars().count());
                if chars.get(k) == Some(&'(') || chars[k..].starts_with(&[':', ':', '<']) {
                    return (!reads.contains(&name)).then_some(k + 1);
                }
            }
            Some('[') => {
                let mut depth = 0;
                while let Some(c) = chars.get(k) {
                    depth += match c {
                        '[' => 1,
                        ']' => -1,
                        _ => 0,
                    };
                    k += 1;
                    if depth == 0 {
                        break;
                    }
                }
            }
            _ => break,
        }
    }
    let grouped = matches!(chars.get(k), Some(',' | ')' | ']')) && in_assigned_group(chars, k);
    (assigns(chars, k) || grouped).then_some(k)
}

/// The fields a struct pattern `Self { … }` or `Workspace { … }` opening
/// at `open` (its `{`) binds, with their positions, when the pattern
/// destructures a receiver (`… } = self`, `= &mut app`): each binding
/// borrows the field, mutably when the receiver is.
fn destructured_fields(
    chars: &[char],
    open: usize,
    receivers: &BTreeSet<String>,
) -> Vec<(usize, String)> {
    let (mut depth, mut k, mut fields) = (0usize, open, Vec::new());
    let mut field_next = false;
    while let Some(&c) = chars.get(k) {
        match c {
            '{' | '(' | '[' => {
                depth += 1;
                field_next = depth == 1;
            }
            '}' | ')' | ']' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            ',' if depth == 1 => field_next = true,
            c if is_ident(c) && depth == 1 && field_next => {
                let word = ident_at(chars, k).unwrap();
                if word != "ref" && word != "mut" {
                    fields.push((k, word.clone()));
                    field_next = false;
                }
                k += word.chars().count();
                continue;
            }
            c if !c.is_whitespace() && depth == 1 => field_next = false,
            _ => {}
        }
        k += 1;
    }
    let mut after = skip_space(chars, k + 1);
    if !assigns(chars, after) || chars.get(after) != Some(&'=') {
        return Vec::new();
    }
    after = skip_space(chars, after + 1);
    if chars.get(after) == Some(&'&') {
        after = skip_space(chars, after + 1);
    }
    if chars[after.min(chars.len())..].starts_with(&['m', 'u', 't'])
        && !chars.get(after + 3).is_some_and(|c| is_ident(*c))
    {
        after = skip_space(chars, after + 3);
    }
    if chars.get(after) == Some(&'*') {
        after = skip_space(chars, after + 1);
    }
    let Some(receiver) = ident_at(chars, after) else {
        return Vec::new();
    };
    let whole = !matches!(
        chars.get(skip_space(chars, after + receiver.chars().count())),
        Some('.')
    );
    if receivers.contains(&receiver) && whole {
        fields
    } else {
        Vec::new()
    }
}

/// `text` without whitespace, to compare code across line breaks.
fn squeezed(text: impl IntoIterator<Item = char>) -> String {
    text.into_iter().filter(|c| !c.is_whitespace()).collect()
}

/// Every production line of `files` (name, text) that writes a setting
/// outside the allowed places: `file:line (function, field): code`. Also
/// returns which [`ALLOWED`] entries were used. An entry naming a call
/// covers only a write whose code (spaces dropped) contains that call.
pub(super) fn scan(
    files: &[(String, String)],
    receivers: &BTreeSet<String>,
    fields: &BTreeSet<String>,
    reads: &BTreeSet<String>,
    allowed: &[(&str, &str, &str, &str, &str)],
) -> (Vec<String>, BTreeSet<usize>) {
    let mut found = Vec::new();
    let mut used = BTreeSet::new();
    for (file, text) in files {
        let lines = production(text);
        let joined = lines.join("\n");
        let chars: Vec<char> = joined.chars().collect();
        let line_of = |k: usize| 1 + chars[..k].iter().filter(|c| **c == '\n').count();
        let mut reported = BTreeSet::new();
        let mut record = |line: usize, function: &str, field: &str, code: &str| {
            let code = squeezed(code.chars());
            match allowed.iter().position(|(f, func, name, call, _)| {
                f == file
                    && *func == function
                    && (*name == field || *name == "*")
                    && code.contains(&squeezed(call.chars()))
            }) {
                Some(entry) => {
                    used.insert(entry);
                }
                None if reported.insert(line) => found.push(format!(
                    "{file}:{line} ({function}, {field}): {}",
                    lines[line - 1].trim()
                )),
                None => {}
            }
        };
        let (mut line, mut function) = (1usize, String::new());
        let mut k = 0;
        while k < chars.len() {
            if chars[k] == '\n' {
                line += 1;
                k += 1;
                continue;
            }
            if !is_ident(chars[k]) || k.checked_sub(1).is_some_and(|p| is_ident(chars[p])) {
                k += 1;
                continue;
            }
            let word = ident_at(&chars, k).unwrap();
            let after = k + word.chars().count();
            if word == "fn" {
                if let Some(name) = ident_at(&chars, skip_space(&chars, after)) {
                    function = name;
                }
            }
            // A struct pattern destructuring a Workspace binds its fields.
            let open = skip_space(&chars, after);
            if (word == "Self" || word == "Workspace") && chars.get(open) == Some(&'{') {
                for (at, field) in destructured_fields(&chars, open, receivers) {
                    if fields.contains(&field) {
                        record(line_of(at), &function, &field, &field);
                    }
                }
            }
            // A root access `receiver.field`: the receiver is a Workspace,
            // not itself a field or a method's result.
            let rooted =
                !k.checked_sub(1).is_some_and(|p| chars[p] == '.') && receivers.contains(&word);
            let field = (chars.get(after) == Some(&'.'))
                .then(|| ident_at(&chars, after + 1))
                .flatten()
                .filter(|field| rooted && fields.contains(field));
            if let Some(field) = field {
                let end = after + 1 + field.chars().count();
                let before: String = chars[k.saturating_sub(16)..k].iter().collect();
                let path: String = chars[k..end].iter().collect();
                if before.trim_end().ends_with("&mut") {
                    record(line, &function, &field, &format!("&mut {path}"));
                } else if let Some(write_end) = path_is_written(&chars, end, reads) {
                    let code: String = chars[k..write_end].iter().collect();
                    record(line, &function, &field, &code);
                }
                k = end;
                continue;
            }
            k = after;
        }
    }
    (found, used)
}

/// The files `gui_rs` includes only in tests (`#[cfg(test)]` or
/// `#[cfg(all(test, …))]` before `#[path = "gui/name.rs"]`).
fn test_only_files(gui_rs: &str) -> BTreeSet<String> {
    let lines: Vec<&str> = gui_rs.lines().map(str::trim).collect();
    lines
        .windows(2)
        .filter(|w| w[0].starts_with("#[cfg(test)]") || w[0].starts_with("#[cfg(all(test"))
        .filter_map(|w| w[1].strip_prefix("#[path = \"gui/"))
        .filter_map(|rest| rest.split('"').next())
        .map(str::to_owned)
        .collect()
}

/// The GUI's production sources (name, text): `gui.rs` and every file
/// under `gui/` except the `_tests.rs` files and those only tests include.
fn gui_sources() -> Vec<(String, String)> {
    fn walk(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if path.is_dir() {
                walk(&path, out);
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
    walk(&bin.join("gui"), &mut files);
    let test_only = test_only_files(&files[0].1);
    assert!(test_only.contains("screenshot_scenes.rs"), "{test_only:?}");
    files.retain(|(name, _)| !test_only.contains(name));
    files
}

/// Every source of the crate, library and binaries, for [`read_methods`].
fn all_sources() -> Vec<String> {
    fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(std::fs::read_to_string(&path).unwrap());
            }
        }
    }
    let mut out = Vec::new();
    walk(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut out,
    );
    out
}

/// The real settings and read-only methods, and `files` scanned against
/// [`ALLOWED`].
pub(super) fn bypasses(files: &[(String, String)]) -> Vec<String> {
    let fields = setup_fields(include_str!("documents.rs"));
    let reads = read_methods(&all_sources());
    let mut sources = gui_sources();
    sources.extend(files.iter().cloned());
    scan(files, &receivers(&sources), &fields, &reads, &ALLOWED).0
}

/// A setting written anywhere but the command layer (or document
/// replacement) bypasses the command layer: Undo would miss it.
#[test]
fn setup_changes_go_through_commands() {
    let files = gui_sources();
    assert!(
        files.iter().any(|(f, _)| f == "physics.rs"),
        "sources found"
    );
    let fields = setup_fields(include_str!("documents.rs"));
    let reads = read_methods(&all_sources());
    let names = receivers(&files);
    assert!(names.contains("app"), "{names:?}");
    let (found, used) = scan(&files, &names, &fields, &reads, &ALLOWED);
    assert!(
        found.is_empty(),
        "setup changes outside commands (make them commands, or add an ALLOWED entry with a reason): {found:#?}"
    );
    let stale: Vec<_> = (0..ALLOWED.len())
        .filter(|i| !used.contains(i))
        .map(|i| ALLOWED[i])
        .collect();
    assert!(
        stale.is_empty(),
        "ALLOWED entries no longer used: {stale:#?}"
    );
    assert_eq!(stale_colliding_reads(&all_sources()), Vec::<&str>::new());
    for (_, _, _, _, reason) in ALLOWED {
        assert!(!reason.trim().is_empty(), "every exception says why");
    }
}

/// The settings are derived, not listed: today's saved setup has each of
/// these, and one added to `merged_setup_value` is a setting at once.
#[test]
fn the_settings_are_the_saved_setup() {
    let fields = setup_fields(include_str!("documents.rs"));
    for field in [
        "unit_system",
        "temperature",
        "field_units",
        "materials",
        "initial_conditions",
        "ranks",
        "scale",
        "layers",
        "domain",
        "face_names",
        "face_name_choices",
        "face_fingerprints",
    ] {
        assert!(fields.contains(field), "{field} in {fields:?}");
    }
    assert!(!fields.contains("documents"));
    let source = "    fn merged_setup_value(&self) -> serde_json::Value {\n        json!({\"new\": self.gravity, \"old\": self.ranks})\n    }\n    fn view_value(&self) { self.yaw }\n";
    assert_eq!(
        setup_fields(source),
        BTreeSet::from(["gravity".to_owned(), "ranks".to_owned()])
    );
}

#[test]
fn a_method_is_a_read_only_when_nothing_declares_it_with_mut_self() {
    let reads = read_methods(&[
        "fn internal(&self) -> bool {}\nfn value<T>(&self) {}\nfn assign(&mut self) {}\nfn both(&self) {}\nfn both(&mut self) {}\nfn text(self) {}".to_owned(),
    ]);
    assert!(reads.contains("internal") && reads.contains("value") && reads.contains("text"));
    assert!(!reads.contains("assign") && !reads.contains("both"));
    assert!(reads.contains("clone") && !reads.contains("insert") && !reads.contains("get_mut"));
    // A standard-library method that takes `&mut self` is a write even
    // when the crate declares a same-named `&self` fn.
    let reads = read_methods(&[
        "fn fill(&self) {}\nfn set(&self) {}\nfn sort_by_name(&self) {}\nfn take(&self) {}"
            .to_owned(),
    ]);
    for name in ["fill", "set", "sort_by_name", "take"] {
        assert!(!reads.contains(name), "{name}");
    }
}

/// A not-yet-a-command exception covers only the call it names: another
/// write to the same field in the same function is reported.
#[test]
fn a_not_yet_a_command_exception_covers_only_its_call() {
    let source = r#"impl Workspace {
    fn physics_stage(&mut self, ui: &mut egui::Ui) {
        self.domain
            .momentum_settings(ui, true);
        self.domain.set_internal(true);
    }
}
"#;
    assert_eq!(
        bypasses(&[("physics.rs".into(), source.into())]),
        ["physics.rs:5 (physics_stage, domain): self.domain.set_internal(true);"]
    );
    for (_, _, _, call, reason) in ALLOWED {
        if reason.starts_with("NOT YET A COMMAND") {
            assert!(!call.is_empty(), "{reason}: names the call it covers");
        }
    }
}

/// Deny by default: a setting the study saves that no hand-written list
/// named (the boundary-layer switch, the face fingerprints, the flow and
/// mesh settings) is still caught when it is written directly, across a
/// line break too; reading it is not a write.
#[test]
fn the_bypass_check_sees_a_write_to_any_saved_setting() {
    let source = r#"impl Workspace {
    fn panel(&mut self, ui: &mut egui::Ui) {
        ui.checkbox(&mut self.layers, "Boundary layers");
        self.face_fingerprints.push([0.0; 4]);
        self.domain.setup.inlet_velocity[0] = 2.0;
        self.domain
            .set_internal(true);
        let n = self.face_fingerprints.len();
        let on = self.layers && self.domain.internal();
        let saved = self.domain.metadata_value();
        let same = self.ranks == 2 && self.scale >= 1.0;
        self.ranks += 1;
        if let Some(m) = self.materials.environment.temperature_k.as_mut() {}
        self.face_names.fill(String::new());
        (self.ranks, self.scale) = (2, 1.0);
        let url = "http://example"; self.layers = true;
        let Self { materials, .. } = self;
        let (a, b) = (self.ranks, self.scale);
        let Self { .. } = self;
    }
    fn by_self(this: &mut Self) {
        this.ranks = 1;
    }
    fn by_path(wk: &mut crate::Workspace) {
        wk.scale = 2.0;
    }
    fn by_pattern(&mut self) {
        let Workspace {
            domain: d, ..
        } = self;
    }
    fn by_reborrow(&mut self, counts: &mut [usize]) {
        let Self { ranks, .. } = &mut *self;
        let w = &mut *self;
        w.ranks = 3;
        let v = self;
        v.scale = 1.0;
        counts[self.ranks] = 0;
        counts[self.ranks] += 1;
        [self.ranks, self.scale] = [1, 2.0];
        (counts[self.ranks], self.scale) = (0, 1.0);
        counts [ self.ranks ] = 0;
    }
}
"#;
    assert_eq!(
        bypasses(&[("physics.rs".into(), source.into())]),
        [
            "physics.rs:3 (panel, layers): ui.checkbox(&mut self.layers, \"Boundary layers\");",
            "physics.rs:4 (panel, face_fingerprints): self.face_fingerprints.push([0.0; 4]);",
            "physics.rs:5 (panel, domain): self.domain.setup.inlet_velocity[0] = 2.0;",
            "physics.rs:6 (panel, domain): self.domain",
            "physics.rs:12 (panel, ranks): self.ranks += 1;",
            "physics.rs:13 (panel, materials): if let Some(m) = self.materials.environment.temperature_k.as_mut() {}",
            "physics.rs:14 (panel, face_names): self.face_names.fill(String::new());",
            "physics.rs:15 (panel, ranks): (self.ranks, self.scale) = (2, 1.0);",
            "physics.rs:16 (panel, layers): let url = \"http://example\"; self.layers = true;",
            "physics.rs:17 (panel, materials): let Self { materials, .. } = self;",
            "physics.rs:22 (by_self, ranks): this.ranks = 1;",
            "physics.rs:25 (by_path, scale): wk.scale = 2.0;",
            "physics.rs:29 (by_pattern, domain): domain: d, ..",
            "physics.rs:33 (by_reborrow, ranks): let Self { ranks, .. } = &mut *self;",
            "physics.rs:35 (by_reborrow, ranks): w.ranks = 3;",
            "physics.rs:37 (by_reborrow, scale): v.scale = 1.0;",
            "physics.rs:40 (by_reborrow, ranks): [self.ranks, self.scale] = [1, 2.0];",
            "physics.rs:41 (by_reborrow, scale): (counts[self.ranks], self.scale) = (0, 1.0);",
        ]
    );
}

/// An exception covers one field in one function of one file, nothing
/// more, and an unused one is reported.
#[test]
fn an_exception_covers_only_its_file_function_and_field() {
    let source = "impl Workspace {\n    fn load(&mut self) {\n        self.ranks = 2;\n        self.scale = 1.0;\n    }\n    fn other(&mut self) {\n        self.ranks = 3;\n    }\n}\n";
    let fields = BTreeSet::from(["ranks".to_owned(), "scale".to_owned()]);
    let allowed = [
        ("documents.rs", "load", "ranks", "", "document replacement"),
        ("documents.rs", "load", "layers", "", "stale"),
    ];
    let (found, used) = scan(
        &[("documents.rs".into(), source.into())],
        &BTreeSet::from(["self".to_owned()]),
        &fields,
        &BTreeSet::new(),
        &allowed,
    );
    assert_eq!(
        found,
        [
            "documents.rs:4 (load, scale): self.scale = 1.0;",
            "documents.rs:7 (other, ranks): self.ranks = 3;"
        ]
    );
    assert_eq!(used, BTreeSet::from([0]));
}

/// The initial conditions' two maps (#151 review): a write to either
/// outside a command is a bypass; reading them is not.
#[test]
fn the_bypass_check_sees_a_write_to_the_initial_conditions_maps() {
    let source = r#"impl Workspace {
    fn set(&mut self, key: String, initial: Initial) {
        self.initial_conditions.set.insert(key.clone(), initial);
        self.initial_conditions.unreadable.remove(&key);
        if let Some(i) = self.initial_conditions.set.get_mut(&key) { *i = initial; }
        self.initial_conditions.unreadable.clear();
        let kept = self.initial_conditions.unreadable.get(&key).is_some();
        let set = self.initial_conditions.set.contains_key(&key);
    }
}
"#;
    assert_eq!(
        bypasses(&[("physics.rs".into(), source.into())]),
        [
            "physics.rs:3 (set, initial_conditions): self.initial_conditions.set.insert(key.clone(), initial);",
            "physics.rs:4 (set, initial_conditions): self.initial_conditions.unreadable.remove(&key);",
            "physics.rs:5 (set, initial_conditions): if let Some(i) = self.initial_conditions.set.get_mut(&key) { *i = initial; }",
            "physics.rs:6 (set, initial_conditions): self.initial_conditions.unreadable.clear();",
        ]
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
        self.materials = id.into();
    }
}
#[cfg(test)]
mod tests {
    fn set(app: &mut super::Workspace) {
        app.materials = Default::default();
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
            "physics.rs:8 (pick, materials): self.materials = id.into();",
            "physics.rs:21 (ranks, ranks): ui.add(egui::DragValue::new(&mut self.ranks));",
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
        ["gui.rs:14 (stage, ranks): ui.add(egui::DragValue::new(&mut self.ranks).prefix(\"Ranks: \"));"]
    );
}
