//! The geometry pieces nested under the Geometry stage (#107): the imported
//! body (the **Fluid region** for internal flow), its **Boundary regions**,
//! and later the flow box (#101). Each piece can be hidden; the hidden set is
//! saved with the document view, and a hidden piece's faces are left out of
//! the 3D view and its picking.
//!
//! A piece also says which kind of material it takes: the fluid region a
//! fluid, a solid body a solid. Boundary regions take none.
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// Saved-form version.
const VERSION: u64 = 1;
/// Most hidden pieces kept; a larger saved list is cut here.
pub const MAX_HIDDEN: usize = 256;
/// Longest piece key kept, in characters; a longer saved key is dropped,
/// never cut (a cut name could hide another region).
pub const MAX_KEY: usize = 256;
/// Most body names kept; a larger saved list is cut here.
pub const MAX_NAMES: usize = 256;
/// Longest body name kept, in characters; a longer name is refused.
pub const MAX_NAME: usize = 64;

/// Which piece: stable across frames and saves.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Key {
    /// The imported model: the fluid region (internal flow) or the solid
    /// body the flow goes around (external flow).
    Body,
    /// One body of a model of several bodies (#147), numbered from 1 in
    /// face order.
    Part(u32),
    /// The generated box around a body (#101).
    FlowBox,
    /// A boundary region of the fluid region, by name.
    Region(String),
}

impl Key {
    /// The saved text: `body`, `body:<n>`, `flow_box` or `region:<name>`.
    pub fn text(&self) -> String {
        match self {
            Key::Body => "body".into(),
            Key::Part(n) => format!("body:{n}"),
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
            _ if text.starts_with("body:") => text["body:".len()..]
                .parse::<u32>()
                .ok()
                .filter(|n| *n >= 1 && text["body:".len()..].bytes().all(|b| b.is_ascii_digit()))
                .map(Key::Part),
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
            Kind::FlowBox => "External volume",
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
    /// How many bodies the model has; 0 or 1 lists the one model piece
    /// (an STL, or a model not read yet), more lists one piece per body.
    pub bodies: usize,
    /// A flow box surrounds the body (#101; not built yet).
    pub flow_box: bool,
}

/// The pieces, in tree order.
pub fn pieces(source: Source<'_>) -> Vec<Piece> {
    let mut out = Vec::new();
    if source.geometry && source.bodies > 1 {
        let kind = if source.internal {
            Kind::FluidRegion
        } else {
            Kind::SolidBody
        };
        for n in 1..=source.bodies {
            out.push(Piece {
                key: Key::Part(n as u32),
                label: format!("Body {n}"),
                kind,
                depth: 1,
            });
        }
        // A boundary region may span bodies: it sits beside them.
        if source.internal {
            for name in source.regions {
                out.push(Piece {
                    key: Key::Region(name.clone()),
                    label: name.clone(),
                    kind: Kind::BoundaryRegion,
                    depth: 1,
                });
            }
        }
    } else if source.geometry {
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
            label: "External volume".into(),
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
    /// Whether `key` is hidden. A body of a model of several bodies is
    /// also hidden while the whole model's key is held (see
    /// [`Self::migrate_model_key`]).
    pub fn is_hidden(&self, key: &Key) -> bool {
        self.0.contains(key) || matches!(key, Key::Part(_)) && self.0.contains(&Key::Body)
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    /// Show or hide `key`. False when the piece cannot be hidden: the list
    /// is full or the key too long to save; or when a body cannot be shown
    /// on its own because the whole model's key still hides it (the list
    /// had no room for every body's key, see [`Self::migrate_model_key`]).
    pub fn set_visible(&mut self, key: &Key, visible: bool) -> bool {
        if visible {
            self.0.remove(key);
            return !self.is_hidden(key);
        }
        if self.is_hidden(key) {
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
    /// ready); before that every saved key is kept. The whole model's key
    /// is kept while it still hides the bodies of a model of several.
    pub fn prune(&mut self, current: &[Key]) {
        let bodies = current.iter().any(|k| matches!(k, Key::Part(_)));
        self.0
            .retain(|key| current.contains(key) || bodies && *key == Key::Body);
    }
    /// A document saved before bodies were pieces (#147) hid the whole
    /// model with [`Key::Body`]. Once the model reads as `bodies` bodies
    /// and that is more than one, the key has no row: it becomes every
    /// body's key, so the model stays hidden and each body can be shown
    /// from its own row. With one body the model's key is kept. All or
    /// nothing: when the list has no room for every body's key, the
    /// model's key stays and hides every body until there is room.
    pub fn migrate_model_key(&mut self, bodies: usize) {
        if bodies < 2 || !self.0.contains(&Key::Body) {
            return;
        }
        let parts: Vec<Key> = (1..=bodies as u32).map(Key::Part).collect();
        let added = parts.iter().filter(|k| !self.0.contains(k)).count();
        if self.0.len() - 1 + added > MAX_HIDDEN {
            return;
        }
        self.0.remove(&Key::Body);
        self.0.extend(parts);
    }
    /// Which faces are drawn and picked: none while the body is hidden;
    /// with internal flow, none of a hidden boundary region.
    pub fn face_visibility(&self, internal: bool, face_names: &[String]) -> Vec<bool> {
        self.face_visibility_of_bodies(internal, face_names, &vec![0; face_names.len()])
    }
    /// [`Self::face_visibility`] for a model whose face `i` belongs to body
    /// `bodies[i]` (see [`crate::step_faces::bodies_of`]): a hidden body
    /// hides its faces. With one body, the model's own key hides it all;
    /// with several, each body has its own key, and the model's key (held
    /// only while the list has no room for every body's) hides them all.
    pub fn face_visibility_of_bodies(
        &self,
        internal: bool,
        face_names: &[String],
        bodies: &[usize],
    ) -> Vec<bool> {
        let several = bodies.iter().any(|b| *b > 0);
        face_names
            .iter()
            .enumerate()
            .map(|(face, name)| {
                let body = bodies.get(face).copied().unwrap_or(0);
                let body_hidden = if several {
                    self.is_hidden(&Key::Part(body as u32 + 1))
                } else {
                    self.0.contains(&Key::Body)
                };
                !(body_hidden || internal && self.0.contains(&Key::Region(name.clone())))
            })
            .collect()
    }
    /// The saved form, under the document view's `geometry` entry.
    pub fn value(&self) -> Value {
        json!({
            "version": VERSION,
            "hidden": self.0.iter().map(Key::text).collect::<Vec<_>>(),
        })
    }
    /// Show every body of a model of several again (#39: their numbering
    /// changed, so a saved `body:N` may name another body now). Returns
    /// whether any was hidden.
    pub fn show_all_parts(&mut self) -> bool {
        let before = self.0.len();
        self.0.retain(|key| !matches!(key, Key::Part(_)));
        self.0.len() != before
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

/// The custom names of bodies (#165), by piece key: a body the user
/// renamed shows its name instead of "Body N". Names are saved with the
/// document view and follow their bodies across a re-import when the
/// bodies still match by their faces' fingerprints.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Names(BTreeMap<String, String>);

impl Names {
    /// The name of `key`, if it has one.
    pub fn get(&self, key: &Key) -> Option<&str> {
        self.0.get(&key.text()).map(String::as_str)
    }
    /// Every saved (key text, name) pair, in key order.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &String)> {
        self.0.iter()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    /// Name `key`. False when the name is empty, too long, the key too
    /// long to save, or the list is full.
    pub fn set(&mut self, key: &Key, name: &str) -> bool {
        if name.is_empty()
            || name.chars().count() > MAX_NAME
            || key.text().chars().count() > MAX_KEY
        {
            return false;
        }
        if !self.0.contains_key(&key.text()) && self.0.len() >= MAX_NAMES {
            return false;
        }
        self.0.insert(key.text(), name.to_owned());
        true
    }
    /// Forget the name of `key`.
    pub fn remove(&mut self, key: &Key) {
        self.0.remove(&key.text());
    }
    /// Forget names of pieces no longer in `current`, so only current
    /// pieces count toward [`MAX_NAMES`].
    pub fn prune(&mut self, current: &[Key]) {
        self.0
            .retain(|key, _| current.iter().any(|k| k.text() == *key));
    }
    /// The saved form: an object of piece key to name, under the
    /// document view's `geometry` entry.
    pub fn value(&self) -> Value {
        Value::Object(
            self.0
                .iter()
                .map(|(key, name)| (key.clone(), Value::String(name.clone())))
                .collect(),
        )
    }
    /// Reads the saved form from the document view's `geometry` entry.
    /// A newer saved version is ignored; damaged and unknown entries are
    /// skipped, and at most [`MAX_NAMES`] are kept.
    pub fn from_value(value: &Value) -> Self {
        if value["version"].as_u64().is_some_and(|v| v > VERSION) {
            return Self::default();
        }
        let mut out = BTreeMap::new();
        for (key, name) in value["names"].as_object().into_iter().flatten() {
            if out.len() >= MAX_NAMES {
                break;
            }
            let Some(parsed) = Key::parse(key) else {
                continue;
            };
            let Some(name) = name.as_str() else {
                continue;
            };
            if name.is_empty() || name.chars().count() > MAX_NAME {
                continue;
            }
            out.insert(parsed.text(), name.to_owned());
        }
        Self(out)
    }
}

#[cfg(test)]
#[path = "geometry_tree_tests.rs"]
mod tests;
