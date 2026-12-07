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
use super::*;
use fluidcraft::geometry_tree::{self as tree, Key, Piece};
use kit::menu::Item;

/// The Geometry stage's tree state: what is hidden (saved), which piece is
/// selected, and where keyboard focus goes next.
#[derive(Default)]
pub(super) struct GeometryTree {
    pub(super) hidden: tree::Hidden,
    pub(super) selected: Option<Key>,
    /// The rows drawn last frame: rect, piece index and label.
    pub(super) rows: Vec<(Rect, u32, String)>,
}

/// A row's context menu: Show or Hide, then Edit material… and Initial
/// condition… for a piece that takes a material.
pub(super) fn menu_items(piece: &Piece, visible: bool) -> Vec<Item> {
    let mut items = vec![if visible {
        Item::action("hide", &format!("Hide {}", piece.label), "")
    } else {
        Item::action("show", &format!("Show {}", piece.label), "")
    }];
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
    /// The geometry pieces in tree order.
    pub(super) fn geometry_pieces(&self) -> Vec<Piece> {
        let regions = self.regions.as_deref().unwrap_or_default();
        tree::pieces(tree::Source {
            geometry: !self.geometry.trim().is_empty(),
            internal: self.domain.internal(),
            regions,
            bodies: self.body_count(),
            // External flow's External volume, a piece of the Design (#169).
            flow_box: true,
        })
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

    /// A Design study tree event on a geometry row (`index` in tree order).
    pub(super) fn geometry_row_event(&mut self, index: u32, event: GeometryEvent) {
        let Some(piece) = self.geometry_pieces().into_iter().nth(index as usize) else {
            return;
        };
        match event {
            GeometryEvent::Select => self.select_piece(&piece.key),
            GeometryEvent::Visible(visible) => self.set_piece_visible(&piece.key, visible),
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
    Menu { action: String },
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "geometry_tree_tests.rs"]
pub(super) mod tests;
