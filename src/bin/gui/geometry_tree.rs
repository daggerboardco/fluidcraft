//! The geometry pieces under the Geometry branch of the Design study tree (#107):
//! the imported body (the fluid region for internal flow) and its boundary
//! regions, each with a show/hide eye, and a right-click Material menu.
//!
//! The eye is pointer-only in the kit. The keyboard route: Tab to a piece's
//! row, and Shift+F10 or the Menu key on it selects it and opens its
//! right-click menu (Show or Hide, and Edit material…) from the keyboard
//! (#147). The hidden set is saved with the document view.
//!
//! Materials (#133, #149): a piece that takes a material has the menu item
//! Edit material…, which opens the Edit material dialog for it; the menu
//! never lists the materials themselves. It also has Initial condition…
//! (#151), for a fluid body.
//!
//! Renaming (#165): a body's row can be renamed in place (right-click →
//! Rename, F2, or a slower second click on the label). The name replaces
//! "Body N" wherever the body is named, is saved with the document view,
//! and follows the body across a re-import when the bodies still match by
//! their faces' fingerprints. Names are unique and non-empty; renaming is
//! a named, undoable command (ADR 0015).
use super::*;
use fluidcraft::geometry_tree::{self as tree, Key, Piece};
use kit::menu::Item;

/// The Geometry stage's tree state: what is hidden and what bodies are
/// named (saved), which piece is selected, and where keyboard focus goes
/// next.
#[derive(Default)]
pub(super) struct GeometryTree {
    pub(super) hidden: tree::Hidden,
    /// Each renamed body's name, by piece key (#165).
    pub(super) names: tree::Names,
    pub(super) selected: Option<Key>,
    /// The rows drawn last frame: rect, piece index and label.
    pub(super) rows: Vec<(Rect, u32, String)>,
}

/// Whether a piece can be renamed (#165, #214): a body of the imported
/// model — its one body, or one of several — or the External volume.
/// Boundary regions are named by the model.
pub(super) fn renamable(piece: &Piece) -> bool {
    matches!(piece.key, Key::Body | Key::Part(_) | Key::FlowBox)
}

/// A row's context menu: Rename for a body, then Show or Hide, then Edit
/// material… and Initial condition… for a piece that takes a material.
pub(super) fn menu_items(piece: &Piece, visible: bool) -> Vec<Item> {
    let mut items = Vec::new();
    if renamable(piece) {
        items.push(Item::action("rename", "Rename", ""));
        items.push(Item::sep());
    }
    items.push(if visible {
        Item::action("hide", &format!("Hide {}", piece.label), "")
    } else {
        Item::action("show", &format!("Show {}", piece.label), "")
    });
    // External flow's External volume: its settings (#169).
    if piece.key == Key::FlowBox {
        items.push(Item::action(
            geometry_dialogs::action::EXTERNAL_VOLUME,
            geometry_dialogs::EXTERNAL_VOLUME_ITEM,
            "",
        ));
    }
    if piece.kind.material().is_some() {
        items.push(Item::sep());
        items.push(Item::action(
            "edit_material",
            material_dialogs::EDIT_MATERIAL_ITEM,
            "",
        ));
        items.push(Item::action(
            "initial_condition",
            initial_conditions::INITIAL_CONDITION_ITEM,
            "",
        ));
    }
    items
}

impl Workspace {
    /// The geometry pieces in tree order, each with its custom name (#165)
    /// in place of its default label.
    pub(super) fn geometry_pieces(&self) -> Vec<Piece> {
        let regions = self.regions.as_deref().unwrap_or_default();
        let mut pieces = tree::pieces(tree::Source {
            geometry: !self.geometry.trim().is_empty(),
            internal: self.domain.internal(),
            regions,
            bodies: self.body_count(),
            // External flow's External volume, a piece of the Design (#169).
            flow_box: true,
        });
        for piece in &mut pieces {
            if let Some(name) = self.geometry_tree.names.get(&piece.key) {
                piece.label = name.to_owned();
            }
        }
        pieces
    }

    /// How many bodies the model has (#147): a STEP model's, from its
    /// faces; an STL's connected shells (#40); a model not read yet is one.
    pub(super) fn body_count(&self) -> usize {
        match &self.step_faces {
            Some(f) => fluidcraft::step_faces::body_count(&f.bodies).max(1),
            None => fluidcraft::step_faces::body_count(&self.stl_shells).max(1),
        }
    }

    /// A document saved before the model's bodies were pieces (#147; an
    /// STL's shells, #40) kept the whole model's hidden key, material and
    /// starting values under `body`. Once the model reads as several
    /// bodies, each body gets them (document loading, not a setup change).
    pub(super) fn migrate_body_keys(&mut self) {
        let bodies = self.body_count();
        self.geometry_tree.hidden.migrate_model_key(bodies);
        if bodies > 1 {
            let parts: Vec<String> = (1..=bodies as u32).map(|n| Key::Part(n).text()).collect();
            self.materials.migrate_key(&Key::Body.text(), &parts);
            self.initial_conditions
                .migrate_key(&Key::Body.text(), &parts);
        }
    }

    pub(super) fn piece_visible(&self, key: &Key) -> bool {
        !self.geometry_tree.hidden.is_hidden(key)
    }

    /// The name of the material a piece has now, from the study's Local
    /// copy; None while it is Unassigned.
    pub(super) fn piece_material(&self, piece: &Piece) -> Option<String> {
        piece.kind.material()?;
        self.materials
            .material_of(&piece.key.text())
            .map(|m| m.name.clone())
    }

    /// The row's description: shown or hidden, its kind and material.
    pub(super) fn piece_description(&self, piece: &Piece) -> String {
        let state = if self.piece_visible(&piece.key) {
            "Shown"
        } else {
            "Hidden"
        };
        let material = match (piece.kind.material(), self.piece_material(piece)) {
            (Some(_), Some(name)) => format!(". Material: {name}"),
            (Some(_), None) => format!(". Material: {}", material_dialogs::UNASSIGNED),
            (None, _) => String::new(),
        };
        let menu = if piece.key == Key::FlowBox {
            "Enter for its settings; Shift+F10 for Show, External volume, Edit material and Initial condition"
        } else if renamable(piece) && piece.kind.material().is_some() {
            "Shift+F10 for Rename, Show, Edit material and Initial condition"
        } else if renamable(piece) {
            "Shift+F10 for Rename and Show"
        } else if piece.kind.material().is_some() {
            "Shift+F10 for Show, Edit material and Initial condition"
        } else {
            "Shift+F10 for Show"
        };
        format!("{state}. {}{material}. {menu}.", piece.kind.words())
    }

    /// Show or hide a piece and say so.
    pub(super) fn set_piece_visible(&mut self, key: &Key, visible: bool) {
        let Some(piece) = self.geometry_pieces().into_iter().find(|p| &p.key == key) else {
            return;
        };
        // Once the regions are known, keys of pieces no longer there are
        // dropped so only current pieces count toward the cap; before
        // the preview every saved key is kept.
        if self.regions.is_some() {
            let current: Vec<Key> = self.geometry_pieces().into_iter().map(|p| p.key).collect();
            self.geometry_tree.hidden.prune(&current);
        }
        // An older document's whole-model key becomes every body's once
        // there is room (pruning may have just made it).
        let bodies = self.body_count();
        self.geometry_tree.hidden.migrate_model_key(bodies);
        if !self.geometry_tree.hidden.set_visible(key, visible) {
            self.status = if visible {
                format!(
                    "{} cannot be shown on its own: too many pieces are hidden; show one first.",
                    piece.label
                )
            } else {
                format!(
                    "{} cannot be hidden: too many pieces are hidden; show one first.",
                    piece.label
                )
            };
            return;
        }
        // Hidden faces leave the selection and cannot be picked.
        let shown = self.shown_faces();
        let kept: Vec<usize> = self
            .face_selection
            .faces()
            .iter()
            .copied()
            .filter(|f| shown.get(*f).copied().unwrap_or(true))
            .collect();
        if kept.len() != self.face_selection.len() {
            self.face_selection.clear();
            for face in kept {
                self.face_selection.toggle(face);
            }
        }
        if self
            .face_hover
            .is_some_and(|f| !shown.get(f).copied().unwrap_or(true))
        {
            self.face_hover = None;
        }
        self.status = format!(
            "{} {}",
            piece.label,
            if visible { "shown" } else { "hidden" }
        );
    }

    /// Which STEP faces are drawn and picked, one per face of the model:
    /// the one place the hidden set is applied to faces (#132). A face with
    /// no name (names from another model) is shown unless the body is
    /// hidden.
    pub(super) fn shown_faces(&self) -> Vec<bool> {
        let bodies = self
            .step_faces
            .as_ref()
            .map(|f| f.bodies.clone())
            .unwrap_or_default();
        let mut shown = self.geometry_tree.hidden.face_visibility_of_bodies(
            self.domain.internal(),
            &self.face_names,
            &bodies,
        );
        if let Some(faces) = &self.step_faces {
            shown.resize(faces.faces.len(), self.piece_visible(&Key::Body));
        }
        shown
    }

    /// Select a piece (a row click, Enter, or Shift+F10) and say so.
    pub(super) fn select_piece(&mut self, key: &Key) {
        let Some(piece) = self.geometry_pieces().into_iter().find(|p| &p.key == key) else {
            return;
        };
        self.status = format!(
            "{} selected. {}",
            piece.label,
            self.piece_description(&piece)
        );
        self.geometry_tree.selected = Some(piece.key);
    }

    /// Rename a body (#165): the name replaces "Body N" wherever the body
    /// is named. Renaming changes no setting: materials, hidden state and
    /// starting values stay keyed as they are. Blank and duplicate names
    /// are refused, keeping the old name. A named, undoable command
    /// (ADR 0015).
    pub(super) fn rename_piece(&mut self, key: &Key, name: &str) {
        let Some(piece) = self.geometry_pieces().into_iter().find(|p| &p.key == key) else {
            return;
        };
        if !renamable(&piece) {
            return;
        }
        let name = name.trim();
        if name.is_empty() {
            self.status = format!("{} keeps its name: a name cannot be empty.", piece.label);
            return;
        }
        if name.chars().count() > tree::MAX_NAME {
            self.status = format!(
                "{} keeps its name: a name is at most {} characters.",
                piece.label,
                tree::MAX_NAME
            );
            return;
        }
        if name == piece.label {
            return;
        }
        // Names are unique within the design: no other piece may show it.
        if let Some(other) = self
            .geometry_pieces()
            .into_iter()
            .find(|p| p.key != piece.key && p.label == name)
        {
            self.status = format!(
                "{} cannot be named {}: {} already has that name.",
                piece.label, name, other.label
            );
            return;
        }
        let mut names = self.geometry_tree.names.clone();
        if !names.set(key, name) {
            self.status = format!(
                "{} keeps its name: too many pieces are named (at most {}).",
                piece.label,
                tree::MAX_NAMES
            );
            return;
        }
        let command = if piece.key == Key::FlowBox {
            super::commands::RENAME_VOLUME
        } else {
            super::commands::RENAME_BODY
        };
        self.execute(command, super::commands::Change::BodyNames(names));
        self.status = format!("{} renamed to {}.", piece.label, name);
    }

    /// Move each saved body name to the body it still matches (#165): a
    /// name whose body's faces no longer match any body now is dropped,
    /// and its old name is returned (so Messages can say which were
    /// dropped). `now` holds each body's faces' fingerprints, by body.
    pub(super) fn rematch_body_names(
        &mut self,
        now: &[Vec<fluidcraft::step_faces::FaceFingerprint>],
    ) -> Vec<String> {
        let mut dropped = Vec::new();
        if self.geometry_tree.names.is_empty() {
            return dropped;
        }
        let mapping = fluidcraft::step_faces::match_bodies(&self.body_fingerprints, now);
        let mut names = tree::Names::default();
        for (key, name) in self.geometry_tree.names.iter() {
            let Some(key) = Key::parse(key) else { continue };
            // The saved body's fingerprint index: Part(n) is body n-1;
            // the whole model's name is its one body's. The External
            // volume's name (#214) is no body's: it is kept as it is.
            let index = match key {
                Key::Part(n) if n >= 1 => n as usize - 1,
                Key::Body => 0,
                _ => {
                    // Not a body (should not happen): keep it as it is.
                    names.set(&key, name);
                    continue;
                }
            };
            match mapping.get(index).and_then(|hit| hit.as_ref()) {
                Some(&matched) => {
                    let new_key = if matches!(key, Key::Body) {
                        Key::Body
                    } else {
                        Key::Part(matched as u32 + 1)
                    };
                    if names.get(&new_key).is_some() {
                        // Two saved bodies matched one body now: keep the
                        // first, drop the rest.
                        dropped.push(name.clone());
                    } else if !names.set(&new_key, name) {
                        dropped.push(name.clone());
                    }
                }
                None => dropped.push(name.clone()),
            }
        }
        self.geometry_tree.names = names;
        dropped
    }

    /// A Design study tree event on a geometry row (`index` in tree order).
    pub(super) fn geometry_row_event(&mut self, index: u32, event: GeometryEvent) {
        let Some(piece) = self.geometry_pieces().into_iter().nth(index as usize) else {
            return;
        };
        match event {
            GeometryEvent::Select => self.select_piece(&piece.key),
            GeometryEvent::Visible(visible) => self.set_piece_visible(&piece.key, visible),
            GeometryEvent::Rename(text) => self.rename_piece(&piece.key, &text),
            GeometryEvent::Menu { action, .. } => match action.as_str() {
                geometry_dialogs::action::EXTERNAL_VOLUME => {
                    let back = self
                        .study_tree
                        .rows
                        .iter()
                        .find(|r| r.id == study_tree::child_id(GEOMETRY, index))
                        .map(|r| r.widget);
                    self.open_volume_settings(back);
                }
                "rename" => self
                    .browser
                    .request_rename(study_tree::child_id(GEOMETRY, index)),
                "show" => self.set_piece_visible(&piece.key, true),
                "hide" => self.set_piece_visible(&piece.key, false),
                "edit_material" => {
                    let back = self
                        .study_tree
                        .rows
                        .iter()
                        .find(|r| r.id == study_tree::child_id(GEOMETRY, index))
                        .map(|r| r.widget);
                    self.open_material_dialog(vec![piece.key.text()], back);
                }
                "initial_condition" => {
                    let back = self
                        .study_tree
                        .rows
                        .iter()
                        .find(|r| r.id == study_tree::child_id(GEOMETRY, index))
                        .map(|r| r.widget);
                    self.open_initial_dialog(Some(piece.key.text()), back);
                }
                _ => {}
            },
        }
    }
}

/// What a geometry row asked for.
pub(super) enum GeometryEvent {
    Select,
    Visible(bool),
    Menu {
        action: String,
    },
    /// The name editor kept `text` (#165).
    Rename(String),
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "geometry_tree_tests.rs"]
pub(super) mod tests;
