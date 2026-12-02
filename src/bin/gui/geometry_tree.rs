//! The geometry pieces under the Geometry branch of the Design study tree (#107):
//! the imported body (the fluid region for internal flow) and its boundary
//! regions, each with a show/hide eye, and a right-click Material menu.
//!
//! The eye is pointer-only in the kit. The keyboard route: Tab to a piece's
//! row and Enter selects it, and the Geometry task pane then offers Show and
//! Edit material… for the selected piece; Shift+F10 or the Menu key on the
//! row selects it and takes focus to its Edit material… button (Show for a
//! boundary region). The hidden set is saved with the document view.
//!
//! Materials (#133, #149): a piece that takes a material has one menu item,
//! Edit material…, which opens the Edit material dialog for it; the menu
//! never lists the materials themselves.
use super::*;
use fluidcraft::geometry_tree::{self as tree, Key, Piece};
use kit::menu::Item;

/// The Geometry stage's tree state: what is hidden (saved), which piece is
/// selected, and where keyboard focus goes next.
#[derive(Default)]
pub(super) struct GeometryTree {
    pub(super) hidden: tree::Hidden,
    pub(super) selected: Option<Key>,
    /// Shift+F10 on a row: focus the selected piece's first control.
    pub(super) focus_controls: bool,
    /// The rows drawn last frame: rect, piece index and label.
    pub(super) rows: Vec<(Rect, u32, String)>,
}

/// The task pane's line for the selected piece: its label, and its kind
/// unless the label already says it ("Fluid region", not "Fluid region
/// (Fluid region)").
pub(super) fn selected_text(piece: &Piece) -> String {
    if piece.label == piece.kind.words() {
        format!("Selected piece: {}", piece.label)
    } else {
        format!("Selected piece: {} ({})", piece.label, piece.kind.words())
    }
}

/// A row's context menu: Show or Hide, then Edit material… for a piece
/// that takes a material.
pub(super) fn menu_items(piece: &Piece, visible: bool) -> Vec<Item> {
    let mut items = vec![if visible {
        Item::action("hide", &format!("Hide {}", piece.label), "")
    } else {
        Item::action("show", &format!("Show {}", piece.label), "")
    }];
    if piece.kind.material().is_some() {
        items.push(Item::sep());
        items.push(Item::action(
            "edit_material",
            material_dialogs::EDIT_MATERIAL_ITEM,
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
            // The flow box (#101) is not built yet.
            flow_box: false,
        })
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
        let menu = if piece.kind.material().is_some() {
            "Shift+F10 for Show and Edit material"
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
        if !self.geometry_tree.hidden.set_visible(key, visible) {
            self.status = format!(
                "{} cannot be hidden: too many pieces are hidden; show one first.",
                piece.label
            );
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
        let mut shown = self
            .geometry_tree
            .hidden
            .face_visibility(self.domain.internal(), &self.face_names);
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
                _ => {}
            },
            GeometryEvent::Keyboard => {
                self.select_piece(&piece.key);
                self.geometry_tree.focus_controls = true;
            }
        }
    }

    /// The selected piece's controls on the Geometry task pane: the
    /// keyboard route to Show and Edit material….
    pub(super) fn geometry_piece_controls(&mut self, ui: &mut egui::Ui) {
        let pieces = self.geometry_pieces();
        let Some(piece) = self
            .geometry_tree
            .selected
            .as_ref()
            .and_then(|key| pieces.iter().find(|p| &p.key == key))
            .cloned()
        else {
            return;
        };
        let focus = std::mem::take(&mut self.geometry_tree.focus_controls);
        ui.separator();
        ui.label(selected_text(&piece));
        let mut visible = self.piece_visible(&piece.key);
        let show = ui.checkbox(&mut visible, format!("Show {}", piece.label));
        if show.changed() {
            self.set_piece_visible(&piece.key, visible);
        }
        let mut first = show.id;
        if piece.kind.material().is_some() {
            let material = self
                .piece_material(&piece)
                .unwrap_or_else(|| material_dialogs::UNASSIGNED.into());
            ui.label(format!("Material of {}: {material}", piece.label));
            let button = ui.button(material_dialogs::EDIT_MATERIAL_ITEM);
            first = button.id;
            if button.clicked() {
                self.open_material_dialog(vec![piece.key.text()], Some(button.id));
            }
        }
        if focus {
            ui.memory_mut(|m| m.request_focus(first));
        }
    }
}

/// What a geometry row asked for.
pub(super) enum GeometryEvent {
    Select,
    Visible(bool),
    Menu { action: String },
    Keyboard,
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "geometry_tree_tests.rs"]
mod tests;
