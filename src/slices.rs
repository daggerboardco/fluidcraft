//! The Results stage's slices: any number of named axis-aligned planes, each
//! shown or hidden, saved with the document's view.
//!
//! This is the list itself (names, planes, visibility, selection and the
//! saved form); cutting the mesh is [`crate::section`].
use crate::section::{self, Axis};
use serde_json::{json, Value};

/// The saved form's version.
/// 2: names are "Plane N"; a "Slice N" in a version-2 document was typed.
const VERSION: u64 = 2;
/// Offsets past this magnitude are not plausible coordinates (the field
/// reader's own limit on values).
const MAX_OFFSET: f64 = 1e100;
/// The most slices a list holds, saved or added.
pub const MAX_SLICES: usize = 64;
/// Names are cut to this many characters.
pub const MAX_NAME: usize = 64;
/// The highest number a default name ("Plane N") takes.
pub const MAX_NUMBER: u32 = 1_000_000;

/// One slice: the plane `axis = offset` (metres).
#[derive(Clone, Debug, PartialEq)]
pub struct Slice {
    /// Stable while the document is open; not saved.
    pub id: u32,
    pub name: String,
    pub axis: Axis,
    pub offset: f64,
    pub visible: bool,
}

/// Where the colour scale's range comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Range {
    /// One scale over every visible slice.
    #[default]
    Visible,
    /// The selected slice's own minimum and maximum.
    Selected,
}
impl Range {
    pub const ALL: [Range; 2] = [Range::Visible, Range::Selected];
    pub fn label(self) -> &'static str {
        match self {
            Range::Visible => "All visible planes",
            Range::Selected => "Selected plane",
        }
    }
    fn key(self) -> &'static str {
        match self {
            Range::Visible => "visible",
            Range::Selected => "selected",
        }
    }
}

/// The slice list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Slices {
    items: Vec<Slice>,
    selected: Option<u32>,
    /// The number in the next default name ("Plane N"); names are not reused.
    next_number: u32,
    next_id: u32,
    /// The list was set (by the user or a saved document). A document from
    /// before slices has none and takes the one default slice on load.
    defined: bool,
    pub range: Range,
}

impl Slices {
    pub fn items(&self) -> &[Slice] {
        &self.items
    }
    pub fn visible(&self) -> impl Iterator<Item = &Slice> {
        self.items.iter().filter(|s| s.visible)
    }
    pub fn get(&self, id: u32) -> Option<&Slice> {
        self.items.iter().find(|s| s.id == id)
    }
    pub fn get_mut(&mut self, id: u32) -> Option<&mut Slice> {
        self.items.iter_mut().find(|s| s.id == id)
    }
    pub fn selected(&self) -> Option<u32> {
        self.selected
    }
    pub fn selected_slice(&self) -> Option<&Slice> {
        self.selected.and_then(|id| self.get(id))
    }
    pub fn defined(&self) -> bool {
        self.defined
    }
    /// Selects `id` if it is a slice.
    pub fn select(&mut self, id: u32) -> bool {
        let found = self.get(id).is_some();
        if found {
            self.selected = Some(id);
        }
        found
    }
    fn fresh_name(&mut self) -> String {
        self.next_number = self.next_number.clamp(1, MAX_NUMBER);
        let mut name = format!("Plane {}", self.next_number);
        // Past the cap the counter stays; a taken name gets a suffix.
        self.next_number = (self.next_number + 1).min(MAX_NUMBER);
        while self.items.iter().any(|s| s.name == name) {
            name.push_str(" (2)");
        }
        name
    }
    fn push(&mut self, name: String, axis: Axis, offset: f64, visible: bool) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        self.items.push(Slice {
            id,
            name,
            axis,
            offset,
            visible,
        });
        id
    }
    /// Adds a visible slice through the centre of `bounds` and selects it:
    /// the first one normal to the smallest extent, later ones on the first
    /// axis no slice uses yet (then the default again).
    /// None when the list already holds `MAX_SLICES`.
    pub fn add_default(&mut self, bounds: &[[f64; 3]; 2]) -> Option<u32> {
        if self.items.len() >= MAX_SLICES {
            return None;
        }
        let (default, _) = section::default_plane(bounds);
        let axis = if self.items.is_empty() {
            default
        } else {
            Axis::ALL
                .into_iter()
                .find(|a| self.items.iter().all(|s| s.axis != *a))
                .unwrap_or(default)
        };
        let name = self.fresh_name();
        let id = self.push(name, axis, section::centre(bounds, axis), true);
        self.selected = Some(id);
        self.defined = true;
        Some(id)
    }
    /// The migration of a document from before slices: the one default
    /// slice it showed, added once when nothing was defined.
    pub fn ensure_default(&mut self, bounds: &[[f64; 3]; 2]) -> bool {
        if self.defined {
            return false;
        }
        self.add_default(bounds);
        true
    }
    /// Removes `id`; the selection moves to the next slice, or the previous
    /// one at the end of the list.
    pub fn remove(&mut self, id: u32) -> Option<Slice> {
        let at = self.items.iter().position(|s| s.id == id)?;
        let removed = self.items.remove(at);
        self.defined = true;
        if self.selected == Some(id) {
            self.selected = self
                .items
                .get(at)
                .or_else(|| at.checked_sub(1).and_then(|i| self.items.get(i)))
                .map(|s| s.id);
        }
        Some(removed)
    }
    /// Shows or hides `id`; whether that changed anything.
    pub fn set_visible(&mut self, id: u32, visible: bool) -> bool {
        match self.get_mut(id) {
            Some(s) if s.visible != visible => {
                s.visible = visible;
                true
            }
            _ => false,
        }
    }

    /// The saved form, under the document view's `slices` entry; `null`
    /// while nothing is defined, so a new document still takes the
    /// default slice on its first load.
    pub fn value(&self) -> Value {
        if !self.defined {
            return Value::Null;
        }
        let selected = self
            .selected
            .and_then(|id| self.items.iter().position(|s| s.id == id));
        json!({
            "version": VERSION,
            "items": self.items.iter().map(|s| json!({
                "name": s.name,
                "normal": s.axis.name(),
                "offset": s.offset,
                "visible": s.visible,
            })).collect::<Vec<_>>(),
            "selected": selected,
            "next": self.next_number.max(1),
            "range": self.range.key(),
        })
    }
    /// Reads the saved form. `null` (a document from before slices) is an
    /// undefined list; damaged entries are skipped.
    pub fn from_value(value: &Value) -> Self {
        let mut out = Self::default();
        if value.is_null() {
            return out;
        }
        out.defined = true;
        let saved_version = value["version"].as_u64().unwrap_or(1);
        let saved_next = value["next"].as_u64();
        let mut unnamed = Vec::new();
        for item in value["items"].as_array().into_iter().flatten() {
            if out.items.len() >= MAX_SLICES {
                break;
            }
            let axis = Axis::ALL
                .into_iter()
                .find(|a| item["normal"].as_str() == Some(a.name()));
            let offset = item["offset"]
                .as_f64()
                .filter(|o| o.is_finite() && o.abs() <= MAX_OFFSET);
            let (Some(axis), Some(offset)) = (axis, offset) else {
                continue;
            };
            let visible = item["visible"].as_bool().unwrap_or(true);
            let mut name: String = item["name"]
                .as_str()
                .unwrap_or("")
                .trim()
                .chars()
                .take(MAX_NAME)
                .collect();
            // A default name: "Plane N", or "Slice N" from a document saved
            // before planes were called planes (#156), which reads as
            // "Plane N". "Slice N" is a default name only in such a document
            // and only when its number was already given out (below the
            // saved `next`); any other is a name the user typed, kept.
            let number = |prefix: &str| {
                name.strip_prefix(prefix)
                    .and_then(|n| n.parse::<u32>().ok())
                    .filter(|n| *n < MAX_NUMBER)
            };
            let old_default = number("Slice ").filter(|n| {
                saved_version < 2 && saved_next.is_none_or(|next| u64::from(*n) < next)
            });
            if let Some(n) = number("Plane ").or(old_default) {
                out.next_number = out.next_number.max(n + 1);
                name = format!("Plane {n}");
            }
            // Rows and the chooser tell slices apart by name too.
            while !name.is_empty() && out.items.iter().any(|s| s.name == name) {
                name.push_str(" (2)");
            }
            let id = out.push(name.clone(), axis, offset, visible);
            if name.is_empty() {
                unnamed.push(id);
            }
        }
        if let Some(next) = value["next"].as_u64() {
            out.next_number = out.next_number.max(next.min(MAX_NUMBER as u64) as u32);
        }
        for id in unnamed {
            let name = out.fresh_name();
            out.get_mut(id).unwrap().name = name;
        }
        out.selected = value["selected"]
            .as_u64()
            .and_then(|i| out.items.get(i as usize))
            .or(out.items.first())
            .map(|s| s.id);
        out.range = Range::ALL
            .into_iter()
            .find(|r| value["range"].as_str() == Some(r.key()))
            .unwrap_or_default();
        out
    }
}

#[cfg(test)]
#[path = "slices_tests.rs"]
mod tests;
