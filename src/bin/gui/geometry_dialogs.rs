//! The Geometry branch's actions and short dialogs (#147, docs/adr/0004),
//! which replace its task pane panel. Right-click Geometry in the Design
//! study tree (or Shift+F10 or the Menu key on its row) offers:
//!
//! - Import geometry… (also on the Ribbon's Setup tab): a STEP
//!   model is previewed at once; an STL asks its unit, starting at the
//!   study's length unit, with the size it gives before it is accepted.
//! - Model unit…: the unit of the model's numbers, with the size it gives,
//!   and whether the setup's lengths are resized with the model (#172).
//! - Preview geometry: read the model again (a STEP model runs the STEP
//!   converter, behind its consent).
//! - External volume… (External flow): the box around the part.
//! - Create independent case, with what it still needs when it cannot.
//! - Review geometry assignments…, while a review is pending.
//!
//! The study's Unit system is changed in Preferences → Units (#172).
//!
//! Each dialog is modal: it opens with focus on its first control, Tab and
//! Shift+Tab stay inside it, Escape or Cancel closes it, and focus returns
//! to where it was opened from.
use super::geometry_import::{dimensions_text, scale_words, snap_scale, units_for, UNITS};
use super::*;

/// The Import geometry dialog's title.
pub(super) const IMPORT_TITLE: &str = "Import geometry";
/// The Model unit dialog's title (and the Geometry menu's item).
pub(super) const MODEL_UNIT_TITLE: &str = "Model unit";
/// The unit selector's accessible name.
pub(super) const MODEL_UNIT_FIELD: &str = "Model unit";
/// Said while the model's size is read.
pub(super) const READING_SIZE: &str = "Reading the model's size…";
/// Largest STL whose size the dialog reads, as the preview reads it.
const STL_LIMIT: u64 = 32 * 1024 * 1024;

/// What the unit dialog does when accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum UnitPurpose {
    /// Import the chosen STL in this unit.
    Import,
    /// Set the current model's unit, which resizes it.
    ModelUnit,
}

/// The unit dialog: Import geometry for an STL, or Model unit.
pub(super) struct UnitDialog {
    pub(super) purpose: UnitPurpose,
    /// The model file.
    pub(super) path: String,
    /// Metres per unit of the model's numbers.
    pub(super) scale: f32,
    /// The length unit a STEP model's file states (#173), with the scale
    /// that reads its model at that size, which the dialog says.
    pub(super) stated: Option<(fluidcraft::units::LengthUnit, f32)>,
    /// Model unit…: resize every length of the setup with the model by the
    /// same factor (the external volume, mesh sizes, refinement regions,
    /// plane offsets).
    pub(super) resize_setup: bool,
    /// The model's extent in its own numbers once read, or why it was not.
    pub(super) extent: Option<Result<[f32; 3], String>>,
    read: Option<std::sync::mpsc::Receiver<Result<[f32; 3], String>>>,
    /// Focus goes into the dialog on its first frame.
    first: bool,
    /// Where focus returns when the dialog closes.
    pub(super) back: Option<egui::Id>,
}

/// The extent of the STL at `path` in its own numbers: read on a worker,
/// bounded as the preview reads it.
fn read_extent(path: String) -> std::sync::mpsc::Receiver<Result<[f32; 3], String>> {
    let (send, receive) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("model-size".into())
        .spawn({
            let send = send.clone();
            move || {
                let result = (|| -> anyhow::Result<[f32; 3]> {
                    use std::io::Read;
                    let file = std::fs::File::open(&path)?;
                    anyhow::ensure!(file.metadata()?.is_file(), "not a regular file");
                    let mut bytes = Vec::new();
                    file.take(STL_LIMIT + 1).read_to_end(&mut bytes)?;
                    anyhow::ensure!(
                        bytes.len() as u64 <= STL_LIMIT,
                        "the file is larger than {} MiB",
                        STL_LIMIT >> 20
                    );
                    let surface = fluidcraft::geometry::parse_surface(&bytes, 1.0)?;
                    anyhow::ensure!(!surface.mesh.triangles.is_empty(), "it has no triangles");
                    let (lo, hi) = surface.mesh.bounding_box();
                    Ok(std::array::from_fn(|i| hi[i] - lo[i]))
                })()
                .map_err(|e| e.to_string());
                let _ = send.send(result);
            }
        });
    if let Err(error) = spawned {
        let _ = send.send(Err(error.to_string()));
    }
    receive
}

impl UnitDialog {
    /// The dialog's title.
    pub(super) fn title(&self) -> &'static str {
        match self.purpose {
            UnitPurpose::Import => IMPORT_TITLE,
            UnitPurpose::ModelUnit => MODEL_UNIT_TITLE,
        }
    }

    /// Take the extent once the worker has read it.
    fn poll(&mut self) {
        if let Some(read) = &self.read {
            match read.try_recv() {
                Ok(result) => {
                    self.extent = Some(result);
                    self.read = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.extent = Some(Err("the reader stopped".into()));
                    self.read = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
    }

    /// Wait for the extent (tests).
    #[cfg(test)]
    pub(super) fn wait(&mut self) {
        if let Some(read) = self.read.take() {
            self.extent = Some(read.recv().unwrap_or_else(|e| Err(e.to_string())));
        }
    }

    /// What the dialog says of the size: the model's dimensions in the
    /// study's length unit at the chosen unit, or why there are none yet.
    pub(super) fn size_text(&self, unit: fluidcraft::units::LengthUnit) -> String {
        match &self.extent {
            None => READING_SIZE.into(),
            Some(Ok(extent)) => dimensions_text(extent.map(|e| e * self.scale), unit),
            Some(Err(error)) => format!("The model's size cannot be read: {error}."),
        }
    }
}

/// The Geometry menu's action ids.
pub(super) mod action {
    pub(in super::super) const IMPORT: &str = "import";
    pub(in super::super) const MODEL_UNIT: &str = "model_unit";
    pub(in super::super) const PREVIEW: &str = "preview";
    pub(in super::super) const EXTERNAL_VOLUME: &str = "external_volume";
    pub(in super::super) const CREATE_CASE: &str = "create_case";
    pub(in super::super) const REVIEW: &str = "review";
}
/// The Geometry menu's labels.
pub(super) const IMPORT_ITEM: &str = "Import geometry…";
pub(super) const MODEL_UNIT_ITEM: &str = "Model unit…";
pub(super) const PREVIEW_ITEM: &str = "Preview geometry";
pub(super) const EXTERNAL_VOLUME_ITEM: &str = "External volume…";
pub(super) const EXTERNAL_VOLUME_TITLE: &str = "External volume";
pub(super) const CREATE_CASE_ITEM: &str = "Create independent case";
pub(super) const REVIEW_ITEM: &str = "Review geometry assignments…";
pub(super) const REVIEW_TITLE: &str = "Review geometry assignments";
/// Model unit…'s choice to resize the setup's lengths with the model.
pub(super) const RESIZE_SETUP: &str =
    "Resize the setup with the model: the external volume, mesh sizes, refinement regions and plane offsets grow or shrink by the same factor";

/// A Geometry dialog other than the unit dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GeometryDialog {
    ExternalVolume,
    Review,
}

impl GeometryDialog {
    pub(super) fn title(self) -> &'static str {
        match self {
            GeometryDialog::ExternalVolume => EXTERNAL_VOLUME_TITLE,
            GeometryDialog::Review => REVIEW_TITLE,
        }
    }
}

/// An open Geometry dialog: which, whether focus has gone into it yet,
/// and where it returns.
#[derive(Clone, Copy, Debug)]
pub(super) struct OpenDialog {
    pub(super) dialog: GeometryDialog,
    first: bool,
    back: Option<egui::Id>,
}

impl Workspace {
    /// The Geometry branch's menu (see the module's documentation): each
    /// action, off with the reason when it cannot run now.
    pub(super) fn geometry_menu_items(&self) -> Vec<kit::menu::Item> {
        use kit::menu::Item;
        let busy =
            (!self.case_editable()).then(|| "Unavailable while an operation runs.".to_owned());
        let model = self
            .geometry
            .trim()
            .is_empty()
            .then(|| "Import geometry first.".to_owned());
        let mut items = vec![
            // The row's own name (#214), as a body's menu leads with it.
            Item::action("rename", "Rename", ""),
            Item::sep(),
            Item::action(action::IMPORT, IMPORT_ITEM, "").off_because(busy.clone()),
            Item::action(action::MODEL_UNIT, MODEL_UNIT_ITEM, "")
                .off_because(model.clone().or(busy.clone())),
            Item::action(action::PREVIEW, PREVIEW_ITEM, "")
                .off_because(model.clone().or(busy.clone())),
        ];
        if !self.domain.internal() {
            items.push(
                Item::action(action::EXTERNAL_VOLUME, EXTERNAL_VOLUME_ITEM, "")
                    .off_because(busy.clone()),
            );
        }
        let create = if self.case_created() {
            Some("The case files exist. Changes anywhere in the Design study tree update them at once.".to_owned())
        } else {
            self.creation_blocker()
        };
        items.push(
            Item::action(action::CREATE_CASE, CREATE_CASE_ITEM, "")
                .off_because(busy.clone().or(create)),
        );
        if self.geometry_review_pending() {
            items.push(Item::action(action::REVIEW, REVIEW_ITEM, ""));
        }
        items
    }

    /// Run a Geometry menu action; `back` is where focus returns when the
    /// dialog it opens closes.
    pub(super) fn geometry_action(
        &mut self,
        ctx: &egui::Context,
        id: &str,
        back: Option<egui::Id>,
    ) {
        match id {
            action::IMPORT => self.import_geometry(ctx),
            action::MODEL_UNIT => self.open_model_unit(back),
            action::PREVIEW => {
                if self.case_editable() {
                    self.preview_geometry();
                } else {
                    self.announce_unavailable(PREVIEW_ITEM);
                }
            }
            action::EXTERNAL_VOLUME => self.open_volume_settings(back),
            action::REVIEW => self.open_geometry_dialog(GeometryDialog::Review, back),
            action::CREATE_CASE => match self.creation_blocker() {
                _ if !self.case_editable() => self.announce_unavailable(CREATE_CASE_ITEM),
                _ if self.case_created() => {
                    self.announce("The case files exist.");
                }
                Some(blocker) => self.announce(&blocker),
                None => self.start(self.create_command()),
            },
            _ => {}
        }
    }

    /// Open a Geometry dialog with focus going into it.
    pub(super) fn open_geometry_dialog(&mut self, dialog: GeometryDialog, back: Option<egui::Id>) {
        if !self.case_editable() {
            return self.announce_unavailable(dialog.title());
        }
        self.commit_drafts();
        self.geometry_dialog = Some(OpenDialog {
            dialog,
            first: true,
            back,
        });
    }

    /// The open Geometry dialog: its controls, then Close. Escape or Close
    /// closes it and focus returns to where it was opened from.
    pub(super) fn geometry_dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(mut open) = self.geometry_dialog else {
            return;
        };
        let title = open.dialog.title();
        let mut close = false;
        let mut first_control = None;
        let modal =
            egui::Modal::new(egui::Id::unique(("geometry-dialog", title))).show(ctx, |ui| {
                ui.set_max_width(560.0);
                ui.heading(title);
                ui.ctx().accesskit_node_builder(ui.scope_id(), |node| {
                    node.set_role(egui::accesskit::Role::Dialog);
                    node.set_label(title);
                });
                let room = (ctx.content_rect().height() * 0.6).max(160.0);
                egui::ScrollArea::vertical()
                    .max_height(room)
                    .animated(false)
                    .show(ui, |ui| {
                        ui.add_enabled_ui(self.case_editable(), |ui| {
                            first_control = match open.dialog {
                                GeometryDialog::ExternalVolume => Some(self.volume_settings(ui)),
                                GeometryDialog::Review => {
                                    self.geometry_review_ui(ui);
                                    None
                                }
                            };
                        });
                        self.task_focus = accessibility::reveal_new_focus(ui, self.task_focus);
                    });
                let button = ui.button("Close");
                close = button.clicked();
                if std::mem::take(&mut open.first) {
                    ui.memory_mut(|m| m.request_focus(first_control.unwrap_or(button.id)));
                }
                button.id
            });
        // egui keeps focus in the modal's layer and the popups over it.
        let _close = modal.inner;
        // The review closes itself once confirmed.
        let reviewed = open.dialog == GeometryDialog::Review && !self.geometry_review_pending();
        if close || modal.should_close() || reviewed {
            self.geometry_dialog = None;
            if open.back.is_some() {
                let inside = ctx.memory(|m| m.focused());
                self.commands_return = Some((3, inside, open.back));
            }
        } else {
            self.geometry_dialog = Some(open);
        }
    }

    /// Import an STL: ask its unit, starting at the study's length unit,
    /// with the size it gives (CONTEXT.md, Import geometry).
    pub(super) fn open_import_unit(&mut self, path: String) {
        // A dialog that just closed (New case, whose model this is) may
        // still be sending focus back to the menu bar: the Import geometry
        // dialog takes it instead, and returns it there when it closes.
        let pending = std::mem::take(&mut self.restore_commands_focus) > 0;
        let back = match self.geometry_menu_return() {
            Some(row) if !pending => Some(row),
            _ => self.commands_focus.or(self.geometry_menu_return()),
        };
        self.commands_return = None;
        self.unit_dialog = Some(UnitDialog {
            purpose: UnitPurpose::Import,
            read: Some(read_extent(path.clone())),
            path,
            scale: snap_scale(self.length_unit().metres()),
            stated: None,
            resize_setup: false,
            extent: None,
            first: true,
            back,
        });
        self.status = format!(
            "{IMPORT_TITLE}: choose the unit of the STL's numbers; its size is shown before it is imported."
        );
    }

    /// Geometry → Model unit…: the unit of the current model's numbers,
    /// with the size it gives.
    pub(super) fn open_model_unit(&mut self, back: Option<egui::Id>) {
        if !self.case_editable() {
            return self.announce_unavailable(MODEL_UNIT_TITLE);
        }
        if self.geometry.trim().is_empty() {
            self.status = super::NO_GEOMETRY_HINT.into();
            return;
        }
        let extent = self
            .preview_mesh
            .as_ref()
            .filter(|_| self.preview_ready())
            .map(|mesh| {
                let (lo, hi) = mesh.bounding_box();
                std::array::from_fn(|i| (hi[i] - lo[i]) / self.scale)
            });
        let kind = fluidcraft::geometry::SourceKind::of(std::path::Path::new(&self.geometry));
        let stl = kind
            .as_ref()
            .is_ok_and(|kind| *kind == fluidcraft::geometry::SourceKind::Stl);
        let stated = kind
            .is_ok_and(|kind| kind == fluidcraft::geometry::SourceKind::Step)
            .then(|| {
                let unit = fluidcraft::step_units::stated_length_unit(std::path::Path::new(
                    &self.geometry,
                ));
                Some((unit.unit()?, snap_scale(unit.converter_scale()?)))
            })
            .flatten();
        let (extent, read) = match extent {
            Some(extent) => (Some(Ok(extent)), None),
            None if stl => (None, Some(read_extent(self.geometry.clone()))),
            None => (Some(Err("preview the geometry first".to_owned())), None),
        };
        self.unit_dialog = Some(UnitDialog {
            purpose: UnitPurpose::ModelUnit,
            path: self.geometry.clone(),
            scale: self.scale,
            stated,
            resize_setup: false,
            extent,
            read,
            first: true,
            back,
        });
    }

    /// Accept the unit dialog: import the model in the chosen unit, or
    /// resize the current model to it.
    pub(super) fn accept_unit_dialog(&mut self) {
        let Some(dialog) = self.unit_dialog.take() else {
            return;
        };
        match dialog.purpose {
            UnitPurpose::Import => self.import_model_command(dialog.path, Some(dialog.scale)),
            UnitPurpose::ModelUnit if dialog.resize_setup => {
                self.resize_model_with_setup(dialog.scale);
            }
            UnitPurpose::ModelUnit => self.set_model_scale(dialog.scale),
        }
    }

    /// Accept the import dialog once the model's size is read (tests).
    #[cfg(test)]
    pub(super) fn accept_import(&mut self) {
        if let Some(dialog) = &mut self.unit_dialog {
            dialog.wait();
        }
        self.accept_unit_dialog();
    }

    /// The current model's numbers are in units of `scale` metres: the
    /// named command Change model unit reads it again at that size. A STEP
    /// model is read again from its kept face-tagged preview, so no tool
    /// runs.
    pub(super) fn set_model_scale(&mut self, scale: f32) {
        if scale.to_bits() == self.scale.to_bits() {
            return;
        }
        self.execute(
            super::commands::CHANGE_MODEL_UNIT,
            super::commands::Change::ModelScale(scale),
        );
        let unit =
            units_for(scale).map_or_else(|| format!("×{scale}"), |(_, symbol, _)| symbol.into());
        self.status = format!("Model unit: {unit}. The model is read again at its new size.");
    }

    /// The unit dialog, while it is open.
    pub(super) fn unit_dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.unit_dialog.take() else {
            return;
        };
        dialog.poll();
        if dialog.read.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        let reverse = ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab));
        let tab =
            reverse || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab));
        if tab {
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        }
        let title = dialog.title();
        let unit = self.length_unit();
        let (mut accept, mut cancel) = (false, false);
        let modal = egui::Modal::new(egui::Id::unique("geometry-unit-dialog")).show(ctx, |ui| {
            ui.set_max_width(480.0);
            ui.heading(title);
            ui.ctx().accesskit_node_builder(ui.scope_id(), |node| {
                node.set_role(egui::accesskit::Role::Dialog);
                node.set_label(title);
            });
            let file = std::path::Path::new(&dialog.path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            ui.label(match dialog.purpose {
                UnitPurpose::Import => format!(
                    "{file} is an STL surface, which does not say its unit. Choose the unit its numbers are in."
                ),
                UnitPurpose::ModelUnit => match dialog.stated {
                    // The model as it is now, not as the combo would make it.
                    Some((stated, scale)) if scale.to_bits() == self.scale.to_bits() => format!(
                        "{file} states its length unit ({}), and its model is read at that size. Another unit resizes the model; the study's length unit stays {}.",
                        stated.symbol(),
                        self.unit_system.label()
                    ),
                    Some((stated, scale)) => format!(
                        "{file} states its length unit ({}), but its model is not read at that size: its numbers are read as {}. Choose {} to read it at that size; the study's length unit stays {}.",
                        stated.symbol(),
                        scale_words(self.scale),
                        units_for(scale).map_or("another unit", |(label, _, _)| label),
                        self.unit_system.label()
                    ),
                    None => format!(
                        "The unit {file}'s numbers are in. Another unit resizes the model; the study's length unit stays {}.",
                        self.unit_system.label()
                    ),
                },
            });
            let labels: Vec<String> = UNITS.iter().map(|(l, _, _)| l.to_string()).collect();
            let mut items = labels.clone();
            let mut chosen = match units_for(dialog.scale) {
                Some((label, _, _)) => label.to_owned(),
                None => {
                    let custom = format!("Custom scale ×{}", dialog.scale);
                    items.push(custom.clone());
                    custom
                }
            };
            let (changed, combo) =
                accessibility::combo_with_id(ui, MODEL_UNIT_FIELD, &mut chosen, &items);
            if changed {
                if let Some((_, _, scale)) = UNITS.iter().find(|(l, _, _)| *l == chosen) {
                    dialog.scale = *scale;
                }
            }
            accessibility::status(ui, &dialog.size_text(unit));
            let resize = (dialog.purpose == UnitPurpose::ModelUnit)
                .then(|| ui.checkbox(&mut dialog.resize_setup, RESIZE_SETUP));
            let ready = matches!(dialog.extent, Some(Ok(_)));
            let (cancel_button, accept_button) = ui
                .horizontal(|ui| {
                    let c = ui.button("Cancel");
                    let label = match dialog.purpose {
                        UnitPurpose::Import => "Import",
                        UnitPurpose::ModelUnit => "Apply",
                    };
                    let a = ui.add_enabled(ready, egui::Button::new(label));
                    (c, a)
                })
                .inner;
            cancel = cancel_button.clicked();
            accept = accept_button.clicked();
            let combo_focused = ui.memory(|m| m.has_focus(combo));
            let order: Vec<(egui::Id, bool)> = [
                (combo, combo_focused, true),
                resize.as_ref().map_or((combo, false, false), |r| {
                    (r.id, r.has_focus(), true)
                }),
                (cancel_button.id, cancel_button.has_focus(), true),
                (accept_button.id, accept_button.has_focus(), ready),
            ]
            .into_iter()
            .filter(|(_, _, enabled)| *enabled)
            .map(|(id, focused, _)| (id, focused))
            .collect();
            if std::mem::take(&mut dialog.first) {
                ui.memory_mut(|m| m.request_focus(combo));
            } else if tab {
                let at = order.iter().position(|(_, focused)| *focused);
                let n = order.len();
                let next = match (at, reverse) {
                    (Some(i), false) => (i + 1) % n,
                    (Some(i), true) => (i + n - 1) % n,
                    (None, _) => 0,
                };
                ui.memory_mut(|m| m.request_focus(order[next].0));
            }
        });
        let back = dialog.back;
        let closing = accept || cancel || modal.should_close();
        self.unit_dialog = Some(dialog);
        if accept {
            self.accept_unit_dialog();
        } else if closing {
            if self
                .unit_dialog
                .as_ref()
                .is_some_and(|d| d.purpose == UnitPurpose::Import)
            {
                self.status = format!("{IMPORT_TITLE} cancelled: the geometry was not changed.");
            }
            self.unit_dialog = None;
        }
        if closing && back.is_some() {
            let inside = ctx.memory(|m| m.focused());
            self.commands_return = Some((3, inside, back));
        }
    }
}

#[cfg(all(test, feature = "gui-tests"))]
mod tests {
    use super::super::home::tests::drain;
    use super::super::stage_layout_tests::{
        click_named, context, focus_label, frame_at, key, labels, press, SIZES,
    };
    use super::*;
    use fluidcraft::units::LengthUnit;

    /// A 10 × 10 × 30 cylinder STL with no unit, and an app on Geometry.
    fn stl() -> (tempfile::TempDir, std::path::PathBuf, Workspace) {
        let dir = crate::test_dirs::tempdir().unwrap();
        let stl = dir.path().join("pipe.stl");
        let surface = fluidcraft::internal_flow::fixtures::cylinder(5., 30., 32);
        std::fs::write(&stl, surface.to_ascii()).unwrap();
        let mut app = Workspace {
            case: dir.path().join("case").to_string_lossy().into_owned(),
            ..Default::default()
        };
        app.navigate(Route::Setup(GEOMETRY));
        (dir, stl, app)
    }

    /// Frames until the dialog has read the model's size.
    fn settle(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2) -> Vec<String> {
        for _ in 0..400 {
            // A dialog is laid out unseen on its first frame.
            let shown = labels(frame_at(app, ctx, size, vec![]));
            if shown.iter().any(|l| l.starts_with(MODEL_UNIT_FIELD))
                && !shown.iter().any(|l| l == READING_SIZE)
            {
                return shown;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the size was never read");
    }

    /// CONTEXT.md, Import geometry: an STL asks its unit, starting at the
    /// study's length unit, and shows the size it gives before it is
    /// accepted; Cancel leaves the study as it was.
    #[test]
    fn an_stl_import_asks_its_unit_and_shows_the_size_before_it_is_accepted() {
        for size in SIZES {
            let ctx = context();
            let (_dir, path, mut app) = stl();
            app.finish_geometry_pick(Ok(Some(path.clone())));
            assert!(app.geometry.is_empty(), "nothing is imported before Import");
            assert_eq!(app.unit_dialog.as_ref().map(|d| d.scale), Some(0.001));
            let shown = settle(&mut app, &ctx, size);
            let mm = dimensions_text([0.01, 0.01, 0.03], LengthUnit::Millimetre);
            assert!(shown.contains(&mm), "{size:?}: {mm} in {shown:?}");
            assert!(shown.iter().any(|l| l == IMPORT_TITLE), "{shown:?}");
            // Another unit: the size the model will have, in the study's
            // length unit (mm), before it is accepted.
            app.unit_dialog.as_mut().unwrap().scale = 0.01;
            let shown = labels(frame_at(&mut app, &ctx, size, vec![]));
            let cm = dimensions_text([0.1, 0.1, 0.3], LengthUnit::Millimetre);
            assert!(shown.contains(&cm), "{size:?}: {cm} in {shown:?}");
            assert!(app.geometry.is_empty());
            assert!(click_named(&mut app, &ctx, size, "Import"), "{size:?}");
            assert!(app.unit_dialog.is_none());
            assert_eq!(app.scale, 0.01);
            drain(&mut app);
            assert!(app.preview_ready(), "{}", app.status);
            let (lo, hi) = app.preview_mesh.as_ref().unwrap().bounding_box();
            assert!((hi[2] - lo[2] - 0.3).abs() < 1e-5);
            // Another import, cancelled: the model stays.
            let geometry = app.geometry.clone();
            app.finish_geometry_pick(Ok(Some(path)));
            settle(&mut app, &ctx, size);
            assert!(click_named(&mut app, &ctx, size, "Cancel"));
            assert!(app.unit_dialog.is_none());
            assert_eq!(app.geometry, geometry);
            assert_eq!(app.scale, 0.01);
            assert!(app.status.contains("cancelled"), "{}", app.status);
        }
    }

    /// #172: Model unit… keeps what Change length units' "Resize the model"
    /// did: with Resize the setup with the model checked, the model and
    /// every length of the setup grow or shrink by the same factor, as one
    /// Change model unit that Undo puts back. Reached by keyboard: Tab
    /// goes from the unit to the choice, Space checks it.
    #[test]
    fn model_unit_can_resize_the_setup_by_keyboard() {
        for size in SIZES {
            let ctx = context();
            let (_dir, path, mut app) = stl();
            app.finish_geometry_pick(Ok(Some(path)));
            settle(&mut app, &ctx, size);
            assert!(click_named(&mut app, &ctx, size, "Import"), "{size:?}");
            drain(&mut app);
            let setup = app.domain.setup.clone();
            app.open_model_unit(None);
            let shown = settle(&mut app, &ctx, size);
            assert!(
                shown.iter().any(|l| l == RESIZE_SETUP),
                "{size:?}: {shown:?}"
            );
            app.unit_dialog.as_mut().unwrap().scale = 0.01;
            let mut stops = Vec::new();
            for _ in 0..4 {
                press(&mut app, &ctx, size, egui::Key::Tab, egui::Modifiers::NONE);
                stops.push(focus_label(frame_at(&mut app, &ctx, size, vec![])).unwrap_or_default());
            }
            assert_eq!(
                stops,
                [
                    RESIZE_SETUP,
                    "Cancel",
                    "Apply",
                    "Model unit: Centimetres (cm)"
                ],
                "{size:?}"
            );
            press(&mut app, &ctx, size, egui::Key::Tab, egui::Modifiers::NONE);
            press(
                &mut app,
                &ctx,
                size,
                egui::Key::Space,
                egui::Modifiers::NONE,
            );
            frame_at(&mut app, &ctx, size, vec![]);
            assert!(app.unit_dialog.as_ref().unwrap().resize_setup, "{size:?}");
            assert!(click_named(&mut app, &ctx, size, "Apply"), "{size:?}");
            drain(&mut app);
            assert_eq!(app.scale, 0.01);
            assert_eq!(app.domain.setup, setup.scaled(10.0), "{size:?}");
            assert_eq!(
                crate::commands::undo_label(&app.history),
                "Undo Change model unit"
            );
            app.undo();
            drain(&mut app);
            assert_eq!((app.scale, &app.domain.setup), (0.001, &setup), "{size:?}");
            // Unchecked (the default), the setup keeps its lengths.
            app.open_model_unit(None);
            settle(&mut app, &ctx, size);
            assert!(!app.unit_dialog.as_ref().unwrap().resize_setup);
            app.unit_dialog.as_mut().unwrap().scale = 0.01;
            assert!(click_named(&mut app, &ctx, size, "Apply"), "{size:?}");
            drain(&mut app);
            assert_eq!((app.scale, &app.domain.setup), (0.01, &setup), "{size:?}");
        }
    }

    /// Found in the native run (#147): a model chosen in the New case
    /// dialog opens the Import geometry dialog as that dialog closes; focus
    /// goes to the unit selector, not back to the menu bar behind it.
    #[test]
    fn the_import_dialog_from_a_new_case_opens_on_its_unit() {
        for size in SIZES {
            let ctx = context();
            // A fresh app, as at start-up: no document to save first.
            let (dir, path, _) = stl();
            let mut app = Workspace::default();
            app.navigate(Route::New);
            frame_at(&mut app, &ctx, size, vec![]);
            app.pending_blank = true;
            app.pending_model = path.to_string_lossy().into_owned();
            app.pending_location = dir.path().to_string_lossy().into_owned();
            for _ in 0..2 {
                frame_at(&mut app, &ctx, size, vec![]);
            }
            assert!(app.selection_ready(), "{size:?}");
            // What Start does in its frame: the study starts (its model
            // opens this dialog), then the closed New case dialog's prompt
            // is finished, which schedules focus back to the menu bar.
            app.request_setup_selection(&ctx);
            app.finish_selection_prompt();
            assert!(app.unit_dialog.is_some(), "{size:?}: {}", app.status);
            let mut focus = None;
            for _ in 0..6 {
                focus = focus_label(frame_at(&mut app, &ctx, size, vec![]));
            }
            assert_eq!(
                focus.as_deref(),
                Some("Model unit: Millimetres (mm)"),
                "{size:?}"
            );
        }
    }

    /// #173: Model unit… for a STEP model whose file states its unit says
    /// so, and whether its model is read at that size (else what to
    /// choose); it opens on its unit, and Escape closes it, at both window
    /// sizes.
    #[test]
    fn model_unit_says_the_unit_a_step_file_states() {
        for size in SIZES {
            let ctx = context();
            let dir = crate::test_dirs::tempdir().unwrap();
            let model = super::super::geometry_import::gui_tests::step_in_unit(
                dir.path(),
                "part.step",
                super::super::geometry_import::gui_tests::INCH,
            );
            let mut app = Workspace {
                case: dir.path().join("case").to_string_lossy().into_owned(),
                geometry: model.to_string_lossy().into_owned(),
                scale: 0.001,
                unit_system: fluidcraft::units::UnitSystem::InchFahrenheit,
                ..Default::default()
            };
            app.navigate(Route::Setup(GEOMETRY));
            frame_at(&mut app, &ctx, size, vec![]);
            app.open_model_unit(None);
            assert_eq!(
                app.unit_dialog.as_ref().and_then(|d| d.stated),
                Some((LengthUnit::Inch, 0.001))
            );
            let mut shown = Vec::new();
            let mut focus = None;
            for _ in 0..3 {
                let output = frame_at(&mut app, &ctx, size, vec![]);
                focus = focus_label(output.clone());
                shown = labels(output);
            }
            let said = "part.step states its length unit (in), and its model is read at that size. Another unit resizes the model; the study's length unit stays inch, °F.";
            assert!(shown.iter().any(|l| l == said), "{size:?}: {shown:?}");
            assert_eq!(
                focus.as_deref(),
                Some("Model unit: Millimetres (mm)"),
                "{size:?}"
            );
            press(
                &mut app,
                &ctx,
                size,
                egui::Key::Escape,
                egui::Modifiers::NONE,
            );
            assert!(app.unit_dialog.is_none(), "{size:?}");
            assert_eq!(app.scale, 0.001);
            // A model read at another size than its file states (a study
            // saved before #173, or a unit chosen since) is told so, and
            // what to choose.
            app.scale = 0.0254;
            app.open_model_unit(None);
            let mut shown = Vec::new();
            for _ in 0..3 {
                shown = labels(frame_at(&mut app, &ctx, size, vec![]));
            }
            let said = "part.step states its length unit (in), but its model is not read at that size: its numbers are read as inches (in). Choose Millimetres (mm) to read it at that size; the study's length unit stays inch, °F.";
            assert!(shown.iter().any(|l| l == said), "{size:?}: {shown:?}");
            press(
                &mut app,
                &ctx,
                size,
                egui::Key::Escape,
                egui::Modifiers::NONE,
            );
            assert!(app.unit_dialog.is_none(), "{size:?}");
            assert_eq!(app.scale, 0.0254, "Escape changes nothing");
            // A file whose inches the converter writes as they are is read
            // at its size in inches.
            let complex = super::super::geometry_import::gui_tests::step_in_unit(
                dir.path(),
                "complex.step",
                "fixture:inch-complex",
            );
            app.geometry = complex.to_string_lossy().into_owned();
            app.open_model_unit(None);
            assert_eq!(
                app.unit_dialog.as_ref().and_then(|d| d.stated),
                Some((LengthUnit::Inch, 0.0254))
            );
            let mut shown = Vec::new();
            for _ in 0..3 {
                shown = labels(frame_at(&mut app, &ctx, size, vec![]));
            }
            let said = "complex.step states its length unit (in), and its model is read at that size. Another unit resizes the model; the study's length unit stays inch, °F.";
            assert!(shown.iter().any(|l| l == said), "{size:?}: {shown:?}");
            app.unit_dialog = None;
            // An STL says the unit of its numbers, as before.
            let (_stl_dir, stl, _) = stl();
            app.geometry = stl.to_string_lossy().into_owned();
            app.open_model_unit(None);
            assert_eq!(app.unit_dialog.as_ref().map(|d| d.stated), Some(None));
        }
    }

    /// The dialog starts at the study's length unit: inch for an inch study.
    #[test]
    fn the_unit_starts_at_the_study_length_unit() {
        let (_dir, path, mut app) = stl();
        app.unit_system = fluidcraft::units::UnitSystem::InchCelsius;
        app.finish_geometry_pick(Ok(Some(path)));
        assert_eq!(app.unit_dialog.as_ref().map(|d| d.scale), Some(0.0254));
        app.unit_dialog.as_mut().unwrap().wait();
        let text = app
            .unit_dialog
            .as_ref()
            .unwrap()
            .size_text(LengthUnit::Inch);
        assert_eq!(
            text,
            dimensions_text([0.254, 0.254, 0.762], LengthUnit::Inch)
        );
    }

    /// #65/#74: the dialog opens on its unit selector; Tab and Shift+Tab
    /// stay inside it; Escape closes it, changes nothing and focus returns
    /// to the Geometry row.
    #[test]
    fn the_import_dialog_is_walked_by_keyboard_and_escape_returns_to_geometry() {
        for size in SIZES {
            let ctx = context();
            let (_dir, path, mut app) = stl();
            frame_at(&mut app, &ctx, size, vec![]);
            app.finish_geometry_pick(Ok(Some(path)));
            settle(&mut app, &ctx, size);
            let focus = |app: &mut Workspace| focus_label(frame_at(app, &ctx, size, vec![]));
            let unit = format!("{MODEL_UNIT_FIELD}: Millimetres (mm)");
            assert_eq!(focus(&mut app).as_deref(), Some(unit.as_str()), "{size:?}");
            let mut forward = Vec::new();
            for _ in 0..3 {
                frame_at(
                    &mut app,
                    &ctx,
                    size,
                    vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
                );
                forward.push(focus(&mut app).unwrap_or_default());
            }
            assert_eq!(forward, ["Cancel", "Import", unit.as_str()], "{size:?}");
            press(&mut app, &ctx, size, egui::Key::Tab, egui::Modifiers::SHIFT);
            assert_eq!(focus(&mut app).as_deref(), Some("Import"), "{size:?}");
            press(
                &mut app,
                &ctx,
                size,
                egui::Key::Escape,
                egui::Modifiers::NONE,
            );
            assert!(app.unit_dialog.is_none(), "{size:?}");
            assert!(app.geometry.is_empty());
            let mut landed = None;
            for _ in 0..5 {
                landed = focus(&mut app);
            }
            assert_eq!(landed.as_deref(), Some("Geometry"), "{size:?}");
        }
    }
    fn menu(app: &Workspace) -> Vec<(String, bool, Option<String>)> {
        app.geometry_menu_items()
            .into_iter()
            .filter(|i| !i.is_sep() && !i.is_heading())
            .map(|i| (i.label, i.enabled, i.tip))
            .collect()
    }

    /// The Geometry menu holds every action the task pane had, each off
    /// with its reason when it cannot run (#147), and leads with Rename
    /// for the row's own name (#214).
    #[test]
    fn the_geometry_menu_offers_the_former_panel_and_says_why_an_action_is_off() {
        let mut app = Workspace {
            case: "case".into(),
            ..Default::default()
        };
        let items = menu(&app);
        let labels: Vec<&str> = items.iter().map(|(l, _, _)| l.as_str()).collect();
        // No Name faces…: faces get their names from Boundary condition…
        // (#150).
        // The study's unit system is in Preferences → Units (#172).
        assert_eq!(
            labels,
            [
                "Rename",
                IMPORT_ITEM,
                MODEL_UNIT_ITEM,
                PREVIEW_ITEM,
                EXTERNAL_VOLUME_ITEM,
                CREATE_CASE_ITEM
            ]
        );
        let item = |label: &str| items.iter().find(|(l, _, _)| l == label).cloned().unwrap();
        assert!(item(IMPORT_ITEM).1);
        // Rename is the row's own name: it is never off (#214).
        assert!(item("Rename").1);
        assert_eq!(
            item(MODEL_UNIT_ITEM).2.as_deref(),
            Some("Import geometry first.")
        );
        assert!(item(EXTERNAL_VOLUME_ITEM).1, "the box around no part");
        // Internal flow has no External volume.
        let (mut step, root) = super::super::geometry_import::gui_tests::step_pipe("menu-items");
        step.domain.enabled = true;
        step.domain.set_internal(true);
        assert!(!menu(&step)
            .iter()
            .any(|(l, _, _)| l == EXTERNAL_VOLUME_ITEM));
        let _ = std::fs::remove_dir_all(root);
        // Busy: every action is off and says so.
        app.job = Some(fluidcraft::workspace::Job::start(Command::Check).unwrap());
        let items = menu(&app);
        for label in [IMPORT_ITEM, EXTERNAL_VOLUME_ITEM, CREATE_CASE_ITEM] {
            let (_, on, why) = items.iter().find(|(l, _, _)| l == label).unwrap();
            assert!(
                !on && why.as_deref() == Some("Unavailable while an operation runs."),
                "{label}"
            );
        }
        if let Some(job) = app.job.take() {
            job.cancel();
        }
        // Review geometry assignments… only while a review is pending.
        assert!(!menu(&app).iter().any(|(l, _, _)| l == REVIEW_ITEM));
    }

    /// #65/#74: External volume… from the Geometry row's keyboard menu
    /// opens on its first control; Tab stays in the dialog; Escape closes
    /// it and focus returns to the Geometry row.
    #[test]
    fn external_volume_is_reached_and_left_by_keyboard() {
        use super::super::stage_layout_tests::tree_row_to;
        for size in SIZES {
            let ctx = context();
            let (mut app, root) = super::super::geometry_import::gui_tests::step_pipe("menu-keys");
            app.navigate(Route::Setup(GEOMETRY));
            frame_at(&mut app, &ctx, size, vec![]);
            let focus = |app: &mut Workspace| {
                let mut label = None;
                for _ in 0..3 {
                    label = focus_label(frame_at(app, &ctx, size, vec![]));
                }
                label
            };
            // The first control: the first face's row, and the flow box's
            // checkbox (its words belong to #159, so only its role is
            // checked here).
            app.domain.enabled = true;
            app.domain.set_internal(false);
            for (item, first) in [(EXTERNAL_VOLUME_ITEM, Some("Upstream (x-min) [mm]"))] {
                assert!(tree_row_to(&mut app, &ctx, size, "Geometry"), "{size:?}");
                press(&mut app, &ctx, size, egui::Key::F10, egui::Modifiers::SHIFT);
                let found = (0..12).any(|_| {
                    focus(&mut app).as_deref() == Some(item) || {
                        press(
                            &mut app,
                            &ctx,
                            size,
                            egui::Key::ArrowDown,
                            egui::Modifiers::NONE,
                        );
                        false
                    }
                });
                assert!(found, "{size:?}: {item}");
                press(
                    &mut app,
                    &ctx,
                    size,
                    egui::Key::Enter,
                    egui::Modifiers::NONE,
                );
                assert!(app.geometry_dialog.is_some(), "{size:?}: {}", app.status);
                let opened = focus(&mut app).unwrap_or_default();
                match first {
                    Some(first) => assert_eq!(opened, first, "{size:?}: {item}"),
                    None => {
                        let tree = frame_at(&mut app, &ctx, size, vec![])
                            .platform_output
                            .accesskit_update
                            .unwrap();
                        let role = (tree.nodes.iter())
                            .find(|(id, _)| *id == tree.focus)
                            .map(|(_, n)| n.role());
                        assert_eq!(
                            role,
                            Some(egui::accesskit::Role::CheckBox),
                            "{size:?}: {item} opens on its first control, not {opened}"
                        );
                    }
                }
                // Every Tab stop of one lap is inside the dialog: none is a
                // tree row, the Ribbon or the menu bar.
                let dialog = app.geometry_dialog.unwrap().dialog;
                let mut stops = Vec::new();
                for _ in 0..40 {
                    press(&mut app, &ctx, size, egui::Key::Tab, egui::Modifiers::NONE);
                    let stop = focus(&mut app).unwrap_or_default();
                    if stops.contains(&stop) {
                        break;
                    }
                    stops.push(stop);
                }
                assert!(stops.iter().any(|s| s == "Close"), "{size:?}: {stops:?}");
                for outside in ["Geometry", "Materials", "File", "Ribbon", "Import geometry"] {
                    assert!(
                        !stops.iter().any(|s| s == outside),
                        "{size:?} {dialog:?}: {stops:?}"
                    );
                }
                press(
                    &mut app,
                    &ctx,
                    size,
                    egui::Key::Escape,
                    egui::Modifiers::NONE,
                );
                assert!(app.geometry_dialog.is_none(), "{size:?}");
                assert_eq!(focus(&mut app).as_deref(), Some("Geometry"), "{size:?}");
            }
            let _ = std::fs::remove_dir_all(root);
        }
    }

    /// The focused node of a frame: label, disabled, description.
    fn focused(output: egui::FullOutput) -> Option<(String, bool, Option<String>)> {
        let tree = output.platform_output.accesskit_update.unwrap();
        tree.nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .map(|(_, node)| {
                (
                    node.label().unwrap_or_default().to_owned(),
                    node.is_disabled(),
                    node.description().map(str::to_owned),
                )
            })
    }

    /// Review of #147, finding 7: a dimmed item of the keyboard menu is
    /// still reached by the arrow keys and says that it is unavailable and
    /// why; Enter on it says the reason and runs nothing.
    #[test]
    fn a_dimmed_menu_item_is_reached_by_keyboard_and_says_why() {
        use super::super::stage_layout_tests::tree_row_to;
        for size in SIZES {
            let ctx = context();
            let mut app = Workspace {
                case: "case".into(),
                ..Default::default()
            };
            app.navigate(Route::Setup(GEOMETRY));
            frame_at(&mut app, &ctx, size, vec![]);
            assert!(tree_row_to(&mut app, &ctx, size, "Geometry"), "{size:?}");
            press(&mut app, &ctx, size, egui::Key::F10, egui::Modifiers::SHIFT);
            let mut now = None;
            for _ in 0..3 {
                now = focused(frame_at(&mut app, &ctx, size, vec![]));
            }
            // The menu leads with Rename (#214), then Import geometry….
            assert_eq!(now.map(|n| n.0).as_deref(), Some("Rename"), "{size:?}");
            press(
                &mut app,
                &ctx,
                size,
                egui::Key::ArrowDown,
                egui::Modifiers::NONE,
            );
            let (label, _, _) = focused(frame_at(&mut app, &ctx, size, vec![])).unwrap();
            assert_eq!(label, IMPORT_ITEM, "{size:?}");
            press(
                &mut app,
                &ctx,
                size,
                egui::Key::ArrowDown,
                egui::Modifiers::NONE,
            );
            let (label, disabled, why) = focused(frame_at(&mut app, &ctx, size, vec![])).unwrap();
            assert_eq!(label, MODEL_UNIT_ITEM, "{size:?}");
            assert!(disabled, "{size:?}: said to be unavailable");
            assert_eq!(why.as_deref(), Some("Import geometry first."), "{size:?}");
            press(
                &mut app,
                &ctx,
                size,
                egui::Key::Enter,
                egui::Modifiers::NONE,
            );
            assert!(app.unit_dialog.is_none(), "{size:?}: nothing runs");
            assert_eq!(
                app.status,
                format!("{MODEL_UNIT_ITEM} is unavailable: Import geometry first."),
                "{size:?}"
            );
            // Up from the top wraps to the last item, dimmed or not: the
            // menu now leads with Rename (#214), so one more step reaches it.
            press(
                &mut app,
                &ctx,
                size,
                egui::Key::ArrowUp,
                egui::Modifiers::NONE,
            );
            press(
                &mut app,
                &ctx,
                size,
                egui::Key::ArrowUp,
                egui::Modifiers::NONE,
            );
            press(
                &mut app,
                &ctx,
                size,
                egui::Key::ArrowUp,
                egui::Modifiers::NONE,
            );
            let last = focused(frame_at(&mut app, &ctx, size, vec![])).unwrap().0;
            assert_eq!(last, CREATE_CASE_ITEM, "{size:?}");
            press(
                &mut app,
                &ctx,
                size,
                egui::Key::Escape,
                egui::Modifiers::NONE,
            );
            let mut back = None;
            for _ in 0..3 {
                back = focus_label(frame_at(&mut app, &ctx, size, vec![]));
            }
            assert_eq!(back.as_deref(), Some("Geometry"), "{size:?}");
        }
    }

    /// #147: Geometry selected shows no task pane at either size: the 3D
    /// view takes its room, wider than on Materials.
    #[test]
    fn geometry_has_no_task_pane_and_the_view_takes_its_room() {
        for size in SIZES {
            let ctx = context();
            let (mut app, root) =
                super::super::geometry_import::gui_tests::step_pipe("no-task-pane");
            let width = |app: &mut Workspace, branch| {
                app.select_branch(branch);
                frame_at(app, &ctx, size, vec![]);
                let shown = labels(frame_at(app, &ctx, size, vec![]));
                (app.face_cache.as_ref().map(|c| c.rect.width()), shown)
            };
            let (geometry, shown) = width(&mut app, super::super::study_tree::Branch::Geometry);
            // None of the former panel's controls.
            assert!(!shown
                .iter()
                .any(|l| l == "Import geometry…" || l == "Change length units…"));
            let (materials, _) = width(&mut app, super::super::study_tree::Branch::Materials);
            let (geometry, materials) = (geometry.unwrap(), materials.unwrap());
            assert!(
                geometry > materials + 100.0,
                "{size:?}: {geometry} vs {materials}"
            );
            let _ = std::fs::remove_dir_all(root);
        }
    }
}
