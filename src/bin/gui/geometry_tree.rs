//! The geometry pieces under the Geometry branch of the Design study tree (#107):
//! the imported body (the fluid region for internal flow) and its boundary
//! regions, each with a show/hide eye, and a right-click Material menu.
//!
//! The eye is pointer-only in the kit. The keyboard route: Tab to a piece's
//! row and Enter selects it, and the Geometry task pane then offers Show and
//! Material for the selected piece; Shift+F10 or the Menu key on the row
//! selects it and takes focus to its Material control (Show for a boundary
//! region). The hidden set is saved with the document view.
//!
//! Materials: the fluid region takes a fluid from the Physics stage's list
//! and assigning one sets the Physics fluid, the one source of truth. Solid
//! bodies take a solid material from the material library (#114); until it
//! exists [`material_choices`] says so, and #114 fills its `Solid` arm.
use super::*;
use fluidcraft::geometry_tree::{self as tree, Key, MaterialClass, Piece};
use kit::menu::Item;

/// Says a solid body has no materials to choose yet.
pub(super) const SOLID_PENDING: &str = "Solid materials come with the material library (#114).";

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

/// The materials a piece of `class` can take: (id, name) pairs, or why
/// there are none yet.
pub(super) fn material_choices(
    class: MaterialClass,
) -> Result<Vec<(String, String)>, &'static str> {
    match class {
        MaterialClass::Fluid => Ok(physics::FLUIDS
            .iter()
            .map(|(id, name)| (id.to_string(), name.to_string()))
            .collect()),
        MaterialClass::Solid => Err(SOLID_PENDING),
    }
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

/// A row's context menu: Show or Hide, then Material and its choices.
pub(super) fn menu_items(piece: &Piece, visible: bool, current: Option<&str>) -> Vec<Item> {
    let mut items = vec![if visible {
        Item::action("hide", &format!("Hide {}", piece.label), "")
    } else {
        Item::action("show", &format!("Show {}", piece.label), "")
    }];
    if let Some(class) = piece.kind.material() {
        items.push(Item::sep());
        items.push(Item::heading("Material"));
        match material_choices(class) {
            Ok(choices) => {
                for (id, name) in choices {
                    let label = if current == Some(id.as_str()) {
                        format!("{name} (current)")
                    } else {
                        name
                    };
                    items.push(
                        Item::action("material", &label, "")
                            .with(serde_json::json!({ "material": id })),
                    );
                }
            }
            Err(why) => items.push(
                Item::action("material", "No solid materials yet", "")
                    .on(false)
                    .off_because(Some(why.into())),
            ),
        }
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

    /// The material a piece has now: the Physics fluid for a fluid piece.
    pub(super) fn piece_material(&self, piece: &Piece) -> Option<String> {
        match piece.kind.material()? {
            MaterialClass::Fluid => Some(self.fluid.clone()),
            // #114: a solid body's assigned material.
            MaterialClass::Solid => None,
        }
    }

    /// The row's description: shown or hidden, its kind and material.
    pub(super) fn piece_description(&self, piece: &Piece) -> String {
        let state = if self.piece_visible(&piece.key) {
            "Shown"
        } else {
            "Hidden"
        };
        let material = match (piece.kind.material(), self.piece_material(piece)) {
            (Some(_), Some(id)) => format!(". Material: {}", physics::fluid_name(&id)),
            (Some(_), None) => ". Material: none".into(),
            (None, _) => String::new(),
        };
        let menu = if piece.kind.material().is_some() {
            "Shift+F10 for Show and Material"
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

    /// Assign material `id` to a piece; a fluid sets the Physics fluid.
    pub(super) fn assign_material(&mut self, key: &Key, id: &str) -> bool {
        let Some(piece) = self.geometry_pieces().into_iter().find(|p| &p.key == key) else {
            return false;
        };
        let Some(class) = piece.kind.material() else {
            self.status = format!("{} takes no material.", piece.label);
            return false;
        };
        match material_choices(class) {
            Ok(choices) => {
                let Some((id, name)) = choices.into_iter().find(|(c, _)| c == id) else {
                    self.status = format!("Unknown material for {}.", piece.label);
                    return false;
                };
                // The fluid region's fluid is the Physics fluid.
                self.execute(commands::EDIT_MATERIAL, commands::Change::Material(id));
                self.status = format!(
                    "{} material: {name}. The fluid in Materials is {name}.",
                    piece.label
                );
                true
            }
            Err(why) => {
                self.status = why.into();
                false
            }
        }
    }

    /// A Design study tree event on a geometry row (`index` in tree order).
    pub(super) fn geometry_row_event(&mut self, index: u32, event: GeometryEvent) {
        let Some(piece) = self.geometry_pieces().into_iter().nth(index as usize) else {
            return;
        };
        match event {
            GeometryEvent::Select => self.select_piece(&piece.key),
            GeometryEvent::Visible(visible) => self.set_piece_visible(&piece.key, visible),
            GeometryEvent::Menu { action, params } => match action.as_str() {
                "show" => self.set_piece_visible(&piece.key, true),
                "hide" => self.set_piece_visible(&piece.key, false),
                "material" => {
                    if let Some(id) = params
                        .as_ref()
                        .and_then(|p| p["material"].as_str())
                        .map(String::from)
                    {
                        self.assign_material(&piece.key, &id);
                    }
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
    /// keyboard route to Show and Material.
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
        if let Some(class) = piece.kind.material() {
            match material_choices(class) {
                Ok(choices) => {
                    let names: Vec<String> = choices.iter().map(|(_, n)| n.clone()).collect();
                    let current = self.piece_material(&piece).unwrap_or_default();
                    let mut chosen = choices
                        .iter()
                        .find(|(id, _)| *id == current)
                        .map(|(_, n)| n.clone())
                        .unwrap_or(current);
                    let label = format!("Material of {}", piece.label);
                    let (changed, id) =
                        accessibility::combo_with_id(ui, &label, &mut chosen, &names);
                    first = id;
                    if changed {
                        if let Some((id, _)) = choices.iter().find(|(_, n)| *n == chosen) {
                            self.assign_material(&piece.key, &id.clone());
                        }
                    }
                }
                Err(why) => {
                    ui.label(why);
                }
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
    Menu {
        action: String,
        params: Option<serde_json::Value>,
    },
    Keyboard,
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "geometry_tree_tests.rs"]
mod tests;
