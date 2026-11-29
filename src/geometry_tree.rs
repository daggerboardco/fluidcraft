//! The geometry pieces nested under the Geometry stage (#107): the imported
//! body (the **Fluid region** for internal flow), its **Boundary regions**,
//! and later the flow box (#101). Each piece can be hidden; the hidden set is
//! saved with the document view, and a hidden piece's faces are left out of
//! the 3D view and its picking.
//!
//! A piece also says which kind of material it takes: the fluid region a
//! fluid, a solid body a solid. Boundary regions take none.
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// Saved-form version.
const VERSION: u64 = 1;
/// Most hidden pieces kept; a larger saved list is cut here.
pub const MAX_HIDDEN: usize = 256;
/// Longest piece key kept, in characters; a longer saved key is dropped,
/// never cut (a cut name could hide another region).
pub const MAX_KEY: usize = 256;

/// Which piece: stable across frames and saves.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Key {
    /// The imported model: the fluid region (internal flow) or the solid
    /// body the flow goes around (external flow).
    Body,
    /// The generated box around a body (#101).
    FlowBox,
    /// A boundary region of the fluid region, by name.
    Region(String),
}

impl Key {
    /// The saved text: `body`, `flow_box` or `region:<name>`.
    pub fn text(&self) -> String {
        match self {
            Key::Body => "body".into(),
            Key::FlowBox => "flow_box".into(),
            Key::Region(name) => format!("region:{name}"),
        }
    }
    /// Reads a saved key; unknown kinds and over-long keys are `None`.
    pub fn parse(text: &str) -> Option<Self> {
        if text.chars().count() > MAX_KEY {
            return None;
        }
        match text {
            "body" => Some(Key::Body),
            "flow_box" => Some(Key::FlowBox),
            _ => text
                .strip_prefix("region:")
                .filter(|name| !name.is_empty())
                .map(|name| Key::Region(name.into())),
        }
    }
}

/// What a piece is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    FluidRegion,
    SolidBody,
    BoundaryRegion,
    FlowBox,
}

/// The kind of material a piece takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaterialClass {
    Fluid,
    Solid,
}

impl Kind {
    pub fn material(self) -> Option<MaterialClass> {
        match self {
            Kind::FluidRegion | Kind::FlowBox => Some(MaterialClass::Fluid),
            Kind::SolidBody => Some(MaterialClass::Solid),
            Kind::BoundaryRegion => None,
        }
    }
    /// The piece's kind in words (its row's description).
    pub fn words(self) -> &'static str {
        match self {
            Kind::FluidRegion => "Fluid region",
            Kind::SolidBody => "Solid body",
            Kind::BoundaryRegion => "Boundary region",
            Kind::FlowBox => "Flow box",
        }
    }
}

/// One row of the tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub key: Key,
    pub label: String,
    pub kind: Kind,
    /// 1 under the Geometry stage; boundary regions sit under the fluid
    /// region at 2.
    pub depth: u8,
}

/// What the tree is built from.
#[derive(Clone, Copy, Debug, Default)]
pub struct Source<'a> {
    /// A model is imported.
    pub geometry: bool,
    /// Internal flow: the model is the fluid region.
    pub internal: bool,
    /// The fluid region's boundary regions, in order.
    pub regions: &'a [String],
    /// A flow box surrounds the body (#101; not built yet).
    pub flow_box: bool,
}

/// The pieces, in tree order.
pub fn pieces(source: Source<'_>) -> Vec<Piece> {
    let mut out = Vec::new();
    if source.geometry {
        if source.internal {
            out.push(Piece {
                key: Key::Body,
                label: "Fluid region".into(),
                kind: Kind::FluidRegion,
                depth: 1,
            });
            for name in source.regions {
                out.push(Piece {
                    key: Key::Region(name.clone()),
                    label: name.clone(),
                    kind: Kind::BoundaryRegion,
                    depth: 2,
                });
            }
        } else {
            out.push(Piece {
                key: Key::Body,
                label: "Body".into(),
                kind: Kind::SolidBody,
                depth: 1,
            });
        }
    }
    if source.flow_box && !source.internal {
        out.push(Piece {
            key: Key::FlowBox,
            label: "Flow box".into(),
            kind: Kind::FlowBox,
            depth: 1,
        });
    }
    out
}

/// The hidden pieces.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hidden(BTreeSet<Key>);

impl Hidden {
    pub fn is_hidden(&self, key: &Key) -> bool {
        self.0.contains(key)
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    /// Show or hide `key`. False when the piece cannot be hidden: the list
    /// is full or the key too long to save.
    pub fn set_visible(&mut self, key: &Key, visible: bool) -> bool {
        if visible {
            self.0.remove(key);
            return true;
        }
        if self.0.contains(key) {
            return true;
        }
        if self.0.len() >= MAX_HIDDEN || key.text().chars().count() > MAX_KEY {
            return false;
        }
        self.0.insert(key.clone());
        true
    }
    /// Forget hidden keys that name none of `current` (pieces of an earlier
    /// model or renamed regions), so only current pieces count toward
    /// [`MAX_HIDDEN`]. Call only once the pieces are known (the preview is
    /// ready); before that every saved key is kept.
    pub fn prune(&mut self, current: &[Key]) {
        self.0.retain(|key| current.contains(key));
    }
    /// Which faces are drawn and picked: none while the body is hidden;
    /// with internal flow, none of a hidden boundary region.
    pub fn face_visibility(&self, internal: bool, face_names: &[String]) -> Vec<bool> {
        if self.is_hidden(&Key::Body) {
            return vec![false; face_names.len()];
        }
        face_names
            .iter()
            .map(|name| !(internal && self.0.contains(&Key::Region(name.clone()))))
            .collect()
    }
    /// The saved form, under the document view's `geometry` entry.
    pub fn value(&self) -> Value {
        json!({
            "version": VERSION,
            "hidden": self.0.iter().map(Key::text).collect::<Vec<_>>(),
        })
    }
    /// Reads the saved form. A document from before the tree (no entry)
    /// hides nothing and a newer version is ignored; damaged and unknown
    /// entries are skipped, and at most [`MAX_HIDDEN`] are kept.
    pub fn from_value(value: &Value) -> Self {
        // A newer saved form may mean something else: keep the defaults.
        if value["version"].as_u64().is_some_and(|v| v > VERSION) {
            return Self::default();
        }
        let mut out = BTreeSet::new();
        for key in value["hidden"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter_map(Key::parse)
        {
            if out.len() >= MAX_HIDDEN {
                break;
            }
            out.insert(key);
        }
        Hidden(out)
    }
}

#[cfg(test)]
#[path = "geometry_tree_tests.rs"]
mod tests;
