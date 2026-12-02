//! Geometry: Import geometry… (STEP or STL) into the current case, the
//! length unit of its file, its dimensions in the study's length unit and
//! its boundary regions (#87, #148). The Geometry branch has no task pane
//! (#147): its actions are in its menu ([`super::geometry_dialogs`]).
use super::*;
use fluidcraft::geometry::SourceKind;
use fluidcraft::step_units::StepUnit;
use fluidcraft::units::LengthUnit;

/// Model units offered on import, with the scale to metres. Millimetres
/// first: most CAD files are in millimetres.
pub(super) const UNITS: [(&str, &str, f32); 5] = [
    ("Millimetres (mm)", "mm", 0.001),
    ("Centimetres (cm)", "cm", 0.01),
    ("Metres (m)", "m", 1.0),
    ("Feet (ft)", "ft", 0.3048),
    ("Inches (in)", "in", 0.0254),
];
#[cfg(test)]
pub(super) const DEFAULT_SCALE: f32 = 0.001;
/// A new study's Unit system for its model `path` (ADR 0007, #173): the
/// one a STEP file's stated length unit names, else the Startup length
/// units `startup`; with the sentence that says which and why, and what
/// the file states. None for a model that is not a STEP file.
pub(super) fn new_study_unit_system(
    path: &std::path::Path,
    startup: fluidcraft::units::UnitSystem,
) -> Option<(fluidcraft::units::UnitSystem, String, StepUnit)> {
    if SourceKind::of(path).ok()? != SourceKind::Step {
        return None;
    }
    let file = file_name(path);
    let unit = fluidcraft::step_units::stated_length_unit(path);
    let (system, text) = match unit.unit() {
        Some(length) => {
            let system = fluidcraft::units::UnitSystem::for_stated_length(length, startup);
            let text = format!(
                "Unit system: {}, from the length unit {file} states ({}).",
                system.label(),
                length.symbol()
            );
            (system, text)
        }
        None => (
            startup,
            format!(
                "Unit system: {}, the Startup length units: {file} {}.",
                startup.label(),
                unit.reason().unwrap_or("states no length unit")
            ),
        ),
    };
    Some((system, text, unit))
}

/// The file name of `path`, as said in sentences.
fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The unit numbers of `scale` metres are in, as said in a sentence:
/// "inches (in)", or the scale itself when it is no listed unit.
pub(super) fn scale_words(scale: f32) -> String {
    match units_for(scale) {
        Some((label, _, _)) => label.to_lowercase(),
        None => format!("numbers of {scale} m"),
    }
}

/// The units entry for `scale`, if it is one of [`UNITS`].
pub(super) fn units_for(scale: f32) -> Option<(&'static str, &'static str, f32)> {
    UNITS
        .into_iter()
        .find(|(_, _, s)| s.to_bits() == scale.to_bits())
}

/// `scale` as the listed scale it is meant to be, if it is within rounding
/// of one (a resize multiplies scales in `f64`), else as it is.
pub(super) fn snap_scale(scale: f64) -> f32 {
    UNITS
        .iter()
        .map(|(_, _, s)| *s)
        .find(|s| (f64::from(*s) - scale).abs() <= 1e-6 * scale.abs())
        .unwrap_or(scale as f32)
}

/// The model's length unit for a study saved before #148, which had no
/// Unit system: the file's unit for a listed scale, millimetres otherwise
/// (no geometry, or a custom scale; ADR 0016).
pub(super) fn length_unit_for(geometry: &str, scale: f32) -> LengthUnit {
    if geometry.is_empty() {
        return LengthUnit::default();
    }
    LengthUnit::from_scale(f64::from(scale)).unwrap_or_default()
}

/// Dimensions of a preview in metres, as shown: in `unit` only.
pub(super) fn dimensions_text(size_m: [f32; 3], unit: LengthUnit) -> String {
    let digits = unit.decimals();
    let text = size_m
        .map(|v| format!("{:.digits$}", unit.from_metres(f64::from(v))))
        .join(" × ");
    format!("Dimensions: {text} {}", unit.symbol())
}

/// The names every face can take, besides those added on the stage.
pub(super) const FACE_NAMES: [&str; 3] = ["inlet", "outlet", "wall"];

/// One face as the Geometry stage lists it: its number, whether it is planar,
/// its area, centre and planar normal, in the study's length unit `unit`.
/// The face's own numbers are in the file's unit, `scale` metres each.
pub(super) fn face_text(
    index: usize,
    face: &fluidcraft::step_faces::FaceSummary,
    scale: f32,
    unit: LengthUnit,
) -> String {
    let symbol = unit.symbol();
    let length = |v: f64| unit.from_metres(v * f64::from(scale));
    // Values that round to zero print as 0.00, never -0.00.
    let v = |v: [f64; 3]| {
        let v = v.map(|c| if c.abs() < 5e-3 { 0. } else { c });
        format!("({:.2}, {:.2}, {:.2})", v[0], v[1], v[2])
    };
    let area = format!("{:.2} {symbol}²", length(1.0).powi(2) * face.area);
    let centre = v(face.centroid.map(length));
    match face.normal {
        Some(normal) => format!(
            "Face {}: planar, area {area}, centre {centre} {symbol}, normal {}",
            index + 1,
            v(normal)
        ),
        None => format!(
            "Face {}: curved, area {area}, centre {centre} {symbol}",
            index + 1,
        ),
    }
}

/// A face's short name in the face list: number, kind and rounded area in
/// the study's length unit ("Face 3, planar, 304 mm²"); [`face_text`] gives
/// the details.
pub(super) fn face_short_text(
    index: usize,
    face: &fluidcraft::step_faces::FaceSummary,
    scale: f32,
    unit: LengthUnit,
) -> String {
    let area = unit.from_metres(f64::from(scale)).powi(2) * face.area;
    let area = match area.abs() {
        a if a >= 100. => format!("{area:.0}"),
        a if a >= 10. => format!("{area:.1}"),
        _ => format!("{area:.2}"),
    };
    let kind = if face.normal.is_some() {
        "planar"
    } else {
        "curved"
    };
    format!("Face {}, {kind}, {area} {}²", index + 1, unit.symbol())
}

/// The chooser Import geometry asks for its file, run on a worker: the
/// native one in the app. Tests put their own in its place, so the real
/// path through [`Workspace::import_geometry`] runs with no native window.
pub(super) type FileChooser = std::sync::Arc<
    dyn Fn(rfd::AsyncFileDialog) -> Result<Option<std::path::PathBuf>, String> + Send + Sync,
>;

/// The native file chooser.
pub(super) fn native_chooser() -> FileChooser {
    std::sync::Arc::new(|dialog: rfd::AsyncFileDialog| {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map(|runtime| {
                runtime
                    .block_on(dialog.pick_file())
                    .map(|file| file.path().to_owned())
            })
            .map_err(|error| error.to_string())
    })
}

impl Workspace {
    /// The boundary regions of a STEP model's named faces: each name once,
    /// in the order of its first face.
    pub(super) fn face_regions(&self) -> Vec<String> {
        fluidcraft::step_faces::region_names(&self.face_names)
    }

    /// Name face `index`; faces with the same name form one region. The
    /// named command Name faces.
    pub(super) fn set_face_name(&mut self, index: usize, name: &str) {
        if self.face_names.get(index).is_none_or(|n| n == name) {
            return;
        }
        let mut names = self.face_names.clone();
        names[index] = name.to_string();
        self.name_faces(names, self.face_name_choices.clone());
        self.status = format!(
            "Face {} is now {name}; boundary regions: {}",
            index + 1,
            self.face_regions().join(", ")
        );
    }

    /// The named command Name faces: `names` for the faces and `choices`
    /// offered for them; the boundary regions follow.
    pub(super) fn name_faces(&mut self, names: Vec<String>, choices: Vec<String>) -> bool {
        self.execute(
            super::commands::NAME_FACES,
            super::commands::Change::FaceNames(super::commands::FaceNaming { names, choices }),
        )
    }

    /// The named command Add region name: offer `name` for every face.
    /// False, with the reason said, when it is not a valid region name or
    /// is offered already.
    pub(super) fn add_region_name(&mut self, name: &str) -> bool {
        let name = name.trim();
        if let Err(error) = fluidcraft::internal_flow::validate_region_name(name) {
            self.status = error.to_string();
            return false;
        }
        if self.face_choices().iter().any(|c| c == name) {
            self.status = format!("Region name {name} is already offered for every face");
            return false;
        }
        let mut choices = self.face_name_choices.clone();
        choices.push(name.to_string());
        self.execute(
            super::commands::ADD_REGION_NAME,
            super::commands::Change::FaceNames(super::commands::FaceNaming {
                names: self.face_names.clone(),
                choices,
            }),
        );
        self.new_face_name.clear();
        self.status = format!("Region name {name} added: choose it for a face above");
        true
    }

    /// Write the named faces, merged by name, as a named-region STL beside
    /// the staged source, for case creation. Returns its path.
    pub(super) fn write_face_regions(
        &self,
        faces: &[fluidcraft::step_faces::FaceGroup],
        staged: &std::path::Path,
    ) -> anyhow::Result<std::path::PathBuf> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let surface = fluidcraft::step_faces::named_region(faces, &self.face_names)?;
        let path = staged
            .parent()
            .unwrap_or(std::path::Path::new("."))
            .join(format!(
                "regions-{}.stl",
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
        std::fs::write(&path, surface.to_ascii())?;
        Ok(path)
    }

    /// The faces of a STEP model, each with its region name (Geometry →
    /// Name faces…): the accessible alternative to picking in the 3D view.
    /// A ticked row is a selected face, so the list and the view show one
    /// selection. Returns the first face's control, where focus goes first.
    pub(super) fn faces_ui(&mut self, ui: &mut egui::Ui) -> Option<egui::Id> {
        let faces = self.step_faces.clone()?;
        let mut first = None;
        ui.label(format!(
            "Faces: {}. Click faces in the 3D view or tick them here, then assign them to a region; faces with the same name form one region. The colours show the guess: open-end flat faces as inlet (the lower one) and outlet, the rest as wall.",
            faces.faces.len()
        ));
        let choices = self.face_choices();
        let order = self.custom_region_order();
        let mut renamed = None;
        let mut toggled = None;
        let mut focused = None;
        for (index, summary) in faces.summaries.iter().enumerate() {
            let details = face_text(index, summary, self.scale, self.length_unit());
            let short = face_short_text(index, summary, self.scale, self.length_unit());
            let mut name = self.face_names.get(index).cloned().unwrap_or_default();
            ui.horizontal_wrapped(|ui| {
                let colour = face_picking::region_colour_in(&name, &order);
                let (swatch, _) = ui.allocate_exact_size(vec2(10., 10.), Sense::hover());
                ui.painter().rect_filled(swatch, 2, colour);
                let mut selected = self.face_selection.contains(index);
                let row = ui.checkbox(&mut selected, &short);
                first.get_or_insert(row.id);
                ui.ctx()
                    .accesskit_node_builder(row.id, |node| node.set_description(details.clone()));
                if row.hovered() || row.has_focus() {
                    focused = Some(index);
                }
                if row.on_hover_text(&details).changed() {
                    toggled = Some(index);
                }
                let (changed, id) = accessibility::combo_with_id(
                    ui,
                    &format!("Region for face {}", index + 1),
                    &mut name,
                    &choices,
                );
                // The combo says which face it names, also when reached by Tab.
                ui.ctx()
                    .accesskit_node_builder(id, |node| node.set_description(details));
                if changed {
                    renamed = Some((index, name));
                }
            });
        }
        self.face_list_focus = focused;
        if let Some(index) = toggled {
            self.face_selection.toggle(index);
            let count = self.face_selection.len();
            self.status = format!(
                "Face {} {}; {} selected",
                index + 1,
                if self.face_selection.contains(index) {
                    "selected"
                } else {
                    "deselected"
                },
                face_picking::faces_count(count)
            );
        }
        if let Some((index, name)) = renamed {
            self.set_face_name(index, &name);
        }
        // Keyboard route to the viewport toolbar's assignment.
        let mut target = String::new();
        let selected = self.face_selection.len();
        ui.add_enabled_ui(selected > 0, |ui| {
            let (changed, _) = accessibility::combo_with_id(
                ui,
                &format!("Assign {} selected to", face_picking::faces_count(selected)),
                &mut target,
                &choices,
            );
            if changed {
                self.assign_selected_faces(&target);
            }
        });
        ui.horizontal_wrapped(|ui| {
            let label = ui.label("New region name");
            let field = ui
                .add(egui::TextEdit::singleline(&mut self.new_face_name).desired_width(120.))
                .labelled_by(label.id);
            ui.ctx()
                .accesskit_node_builder(field.id, |node| node.set_label("New region name"));
            if std::mem::take(&mut self.focus_new_face_name) {
                field.request_focus();
            }
            let name = self.new_face_name.trim().to_string();
            let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let add = ui
                .add_enabled(!name.is_empty(), egui::Button::new("Add region name"))
                .clicked();
            if (add || entered) && !name.is_empty() {
                self.add_region_name(&name);
                self.focus_new_face_name = true;
            }
        });
        first
    }

    /// Import geometry… (the Geometry menu or the Ribbon):
    /// choose a STEP or STL file.
    pub(super) fn import_geometry(&mut self, ctx: &egui::Context) {
        if !self.case_editable() {
            return;
        }
        let mut dialog = self
            .folder_dialog
            .clone()
            .set_title("Import geometry (STEP or STL)")
            .add_filter("STEP or STL", &["step", "stp", "stl", "STEP", "STP", "STL"]);
        if let Some(start) = std::path::Path::new(&self.geometry)
            .parent()
            .and_then(|p| p.to_str())
            .filter(|p| !p.is_empty())
            .or_else(|| self.browse_start())
        {
            dialog = dialog.set_directory(start);
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        let chooser = self.geometry_chooser.clone();
        match std::thread::Builder::new()
            .name("geometry-picker".into())
            .spawn(move || {
                let result =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| chooser(dialog)))
                        .unwrap_or_else(|_| Err("native chooser failed".into()));
                let _ = sender.send(result);
                ctx.request_repaint();
            }) {
            Ok(_) => self.geometry_pick = Some(receiver),
            Err(error) => self.finish_geometry_pick(Err(error.to_string())),
        }
    }

    pub(super) fn poll_geometry_pick(&mut self) {
        let result = self
            .geometry_pick
            .as_ref()
            .map(|receiver| receiver.try_recv());
        match result {
            Some(Ok(result)) => {
                self.geometry_pick = None;
                self.finish_geometry_pick(result);
            }
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.geometry_pick = None;
                self.finish_geometry_pick(Err("worker disconnected".into()));
            }
            _ => {}
        }
    }

    /// A chosen file replaces the case's geometry and is previewed at once.
    pub(super) fn finish_geometry_pick(
        &mut self,
        result: Result<Option<std::path::PathBuf>, String>,
    ) {
        if self.closing || self.recovery.is_some() {
            return;
        }
        let path = match result {
            Ok(Some(path)) => path,
            Ok(None) => return,
            Err(error) => {
                self.status = format!("File chooser unavailable: {error}. Retry Import geometry….");
                return;
            }
        };
        // Chosen from the New case dialog: it only fills the dialog's model,
        // which is imported when the study starts.
        if self.selection_pending() {
            match path.into_os_string().into_string() {
                Ok(path) => self.pending_model = path,
                Err(_) => {
                    self.status = "This path is not valid UTF-8; the model was not changed.".into()
                }
            }
            return;
        }
        if let Err(error) = SourceKind::of(&path) {
            self.status = format!("Cannot import: {error}");
            return;
        }
        let Ok(path) = path.into_os_string().into_string() else {
            self.status = "This path is not valid UTF-8; the geometry was not changed.".into();
            return;
        };
        // An STL has no unit: the Import geometry dialog asks it, with the
        // size it gives, before the model is imported (#147).
        if SourceKind::of(std::path::Path::new(&path)).is_ok_and(|k| k == SourceKind::Stl) {
            self.open_import_unit(path);
            return;
        }
        self.import_step(path, None);
    }

    /// Import the STEP model `path` (the command Import geometry); `unit`
    /// is what its file states, when that is already read.
    ///
    /// A file that states its length unit is imported at the size it
    /// states, whatever the study's Unit system (#173): at the scale of the
    /// numbers the STEP converter writes for it (millimetres when it
    /// converts them, else the file's own unit). A file that states none
    /// starts, on a first import, at the study's length unit (CONTEXT.md,
    /// Import geometry), and a replacement keeps the model's unit. A
    /// replacement whose size this changes says so.
    pub(super) fn import_step(&mut self, path: String, unit: Option<StepUnit>) {
        let unit =
            unit.unwrap_or_else(|| fluidcraft::step_units::stated_length_unit(path.as_ref()));
        let replacing = !self.geometry.is_empty();
        let scale = match unit.converter_scale() {
            Some(scale) => Some(snap_scale(scale)),
            None => (!replacing).then(|| snap_scale(self.length_unit().metres())),
        };
        let said = scale
            .filter(|scale| replacing && scale.to_bits() != self.scale.to_bits())
            .map(|scale| {
                format!(
                    "{} is read at the size it states, in {}; the previous model was read in {}.",
                    file_name(path.as_ref()),
                    scale_words(scale),
                    scale_words(self.scale)
                )
            });
        // The scale rests on what the checked converter writes (#173).
        let caution = unit.converter_scale().and_then(|_| {
            let converter = fluidcraft::geometry::locate_solidcraft(None).ok()?;
            let version = fluidcraft::step_units::converter_version_cached(&converter);
            fluidcraft::step_units::converter_caution(&unit, version.as_deref())
        });
        let said = match (said, caution) {
            (Some(said), Some(caution)) => Some(format!("{said} {caution}")),
            (said, caution) => said.or(caution),
        };
        self.import_model_command(path.clone(), scale);
        if let Some(said) = said {
            self.status = format!("{said} {}", self.status).trim_end().to_owned();
            self.after_preview = Some((path, said));
        }
    }

    /// Make `path` the study's model, in the current scale, and preview it.
    /// Called by the command Import geometry, which records it.
    pub(super) fn import_model(&mut self, path: String) {
        self.geometry = path;
        self.geometry_imports += 1;
        self.regions = None;
        // Another model: every piece shown, none selected.
        self.geometry_tree.hidden = Default::default();
        self.geometry_tree.selected = None;
        // Another model's faces: name them afresh.
        self.face_names.clear();
        self.face_fingerprints.clear();
        self.preview_geometry();
    }

    /// The study's length unit: what lengths start in (#148).
    pub(super) fn length_unit(&self) -> LengthUnit {
        self.unit_system.length()
    }

    /// The previewed model's dimensions in the study's length unit.
    pub(super) fn model_dimensions(&self) -> Option<String> {
        let mesh = self
            .preview_mesh
            .as_ref()
            .filter(|_| self.preview_ready())?;
        let (lo, hi) = mesh.bounding_box();
        Some(dimensions_text(
            std::array::from_fn(|i| hi[i] - lo[i]),
            self.length_unit(),
        ))
    }

    pub(super) fn unnamed_regions_text(&self) -> &'static str {
        match SourceKind::of(std::path::Path::new(&self.geometry)) {
            Ok(SourceKind::Step) => "Boundary regions: none. The faces of this STEP model could not be told apart, so it is one surface. Internal flow needs named regions (for example inlet, outlet, wall). External flow uses the surface as a wall.",
            _ => "Boundary regions: none named. This STL is one surface. Internal flow needs an ASCII STL with one named solid per region (for example inlet, outlet, wall). External flow uses the surface as a wall.",
        }
    }

    /// What blocks creating an internal-flow case from the imported geometry.
    pub(super) fn internal_flow_blocker(&self) -> Option<String> {
        let flow = self.domain.setup.internal.as_ref()?;
        if self.geometry.is_empty() {
            return Some("Internal flow needs a fluid region: Import geometry… a STEP model or a named-region STL in Geometry.".into());
        }
        if !self.preview_ready() {
            return None; // Preview first, said by the caller.
        }
        match &self.regions {
            Some(regions) if !regions.is_empty() => {
                let names: Vec<&str> = regions.iter().map(String::as_str).collect();
                flow.validate()
                    .and_then(|()| flow.validate_region_names(&names))
                    .err()
                    .map(|e| format!("{e} (in Boundary conditions)"))
            }
            _ => Some("Internal flow needs named boundary regions, and this geometry has none. Import a STEP model and name its faces, or an ASCII STL with one solid per region.".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faces_are_listed_in_the_study_length_unit_not_the_file_unit() {
        let face = fluidcraft::step_faces::FaceSummary {
            area: 2.0,
            centroid: [10.0, 0.0, -0.0001],
            normal: Some([0.0, 0.0, 1.0]),
        };
        // A file in centimetres in a study in millimetres.
        assert_eq!(
            face_short_text(0, &face, 0.01, LengthUnit::Millimetre),
            "Face 1, planar, 200 mm²"
        );
        assert_eq!(
            face_text(0, &face, 0.01, LengthUnit::Millimetre),
            "Face 1: planar, area 200.00 mm², centre (100.00, 0.00, 0.00) mm, normal (0.00, 0.00, 1.00)"
        );
        assert!(!face_text(2, &face, 0.3048, LengthUnit::Foot).contains("model units"));
    }

    #[test]
    fn units_default_to_millimetres_and_show_only_the_model_unit() {
        assert_eq!(UNITS[0].1, "mm");
        assert_eq!(units_for(DEFAULT_SCALE).unwrap().1, "mm");
        assert_eq!(units_for(0.0254).unwrap().1, "in");
        assert_eq!(units_for(0.5), None);
        let unit = |scale| length_unit_for("part.stl", scale);
        assert_eq!(
            dimensions_text([0.0777, 0.01, 0.2127], unit(0.001)),
            "Dimensions: 77.70 × 10.00 × 212.70 mm"
        );
        assert_eq!(
            dimensions_text([1.0, 2.0, 0.5], unit(1.0)),
            "Dimensions: 1.0000 × 2.0000 × 0.5000 m"
        );
        assert_eq!(
            dimensions_text([0.0254, 0.0508, 0.01], unit(0.0254)),
            "Dimensions: 1.000 × 2.000 × 0.394 in"
        );
        // Every listed unit maps to its own length unit.
        for (_, symbol, scale) in UNITS {
            assert_eq!(unit(scale).symbol(), symbol);
        }
        // An unlisted scale, or no geometry, shows millimetres (ADR 0016).
        assert_eq!(unit(0.5), LengthUnit::Millimetre);
        assert_eq!(length_unit_for("", 1.0), LengthUnit::Millimetre);
        assert_eq!(
            dimensions_text([1.0, 2.0, 0.5], unit(0.5)),
            "Dimensions: 1000.00 × 2000.00 × 500.00 mm"
        );
    }
}

#[cfg(all(test, feature = "gui-tests"))]
pub(super) mod gui_tests {
    use super::super::home::tests::drain;
    use super::super::stage_layout_tests::{
        context, focus_label, frame, frame_at, key, labels, tab_to, SIZES,
    };
    use super::*;
    use fluidcraft::internal_flow::Boundary;

    /// The fixture's regions in file order: inlet end, outlet end, side wall.
    const REGIONS: [&str; 3] = ["pipe_in", "main_out", "bore"];

    /// A capped 10 mm × 30 mm cylinder in millimetres with regions pipe_in,
    /// main_out and bore, and an app whose case directory is beside it.
    fn pipe() -> (tempfile::TempDir, std::path::PathBuf, Workspace) {
        let dir = tempfile::tempdir().unwrap();
        let stl = dir.path().join("fluid.stl");
        // Names unlike the usual inlet/outlet/wall, so the table must come
        // from the file and the guess from each name.
        let mut surface = fluidcraft::internal_flow::fixtures::cylinder(5., 30., 32);
        for (region, name) in surface.regions.iter_mut().zip(REGIONS) {
            region.name = name.into();
        }
        std::fs::write(&stl, surface.to_ascii()).unwrap();
        let app = Workspace {
            case: dir.path().join("case").to_string_lossy().into_owned(),
            ..Default::default()
        };
        (dir, stl, app)
    }

    fn size(app: &Workspace) -> [f32; 3] {
        let (lo, hi) = app.preview_mesh.as_ref().unwrap().bounding_box();
        std::array::from_fn(|i| hi[i] - lo[i])
    }

    #[test]
    fn named_region_stl_imports_in_millimetres_with_its_regions() {
        let (_dir, stl, mut app) = pipe();
        app.finish_geometry_pick(Ok(Some(stl.clone())));
        app.accept_import();
        assert_eq!(app.scale, DEFAULT_SCALE, "a first import is in millimetres");
        assert!(app.job.is_none(), "an STL needs no converter");
        drain(&mut app);
        assert!(app.preview_ready(), "{} {}", app.status, app.detail);
        assert_eq!(app.regions.as_deref(), Some(&REGIONS.map(String::from)[..]));
        let [x, _, z] = size(&app);
        assert!((x - 0.010).abs() < 1e-6 && (z - 0.030).abs() < 1e-6);
        assert!(
            app.status.contains("pipe_in, main_out, bore"),
            "{}",
            app.status
        );
        // The preview is what the Geometry stage viewport draws.
        assert!(app.display_mesh().is_some());
        // The snapshot keeps the extension that case creation reads.
        let staged = &app.preview_source.as_ref().unwrap().staged;
        assert_eq!(staged.extension().unwrap(), "stl");
        // A replacement asks again, starting at the study's length unit;
        // the unit chosen is the model's.
        app.scale = 0.0254;
        app.finish_geometry_pick(Ok(Some(stl)));
        assert_eq!(
            app.unit_dialog.as_ref().map(|d| d.scale),
            Some(DEFAULT_SCALE)
        );
        app.unit_dialog.as_mut().unwrap().scale = 0.0254;
        app.accept_import();
        drain(&mut app);
        assert_eq!(app.scale, 0.0254);
        assert!((size(&app)[2] - 0.762).abs() < 1e-4);
        // Cancelled and unsupported choices change nothing.
        let geometry = app.geometry.clone();
        app.finish_geometry_pick(Ok(None));
        app.finish_geometry_pick(Ok(Some("part.iges".into())));
        assert_eq!(app.geometry, geometry);
        assert!(app.status.contains("not a STEP"), "{}", app.status);
        app.finish_geometry_pick(Err("portal gone".into()));
        assert!(app.status.contains("portal gone"));
    }

    /// The pipe example's fluid region as a STEP file in `dir`, its length
    /// unit `#5` replaced by `unit`; with `unit` empty, no context assigns
    /// a unit; `fixture:name` copies that committed fixture. The numbers
    /// stay those of the millimetre file.
    pub(in super::super) fn step_in_unit(
        dir: &std::path::Path,
        name: &str,
        unit: &str,
    ) -> std::path::PathBuf {
        let example = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("examples")
            .join("pipe")
            .join("fluid.step");
        let path = dir.join(name);
        // A committed fixture (tests/fixtures/step-units), as it is.
        if let Some(fixture) = unit.strip_prefix("fixture:") {
            let from = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/step-units")
                .join(format!("{fixture}.step"));
            std::fs::copy(from, &path).unwrap();
            return path;
        }
        let text = std::fs::read_to_string(example).unwrap();
        let mm = "#5=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));";
        assert!(text.contains(mm));
        let text = if unit.is_empty() {
            text.replace("GLOBAL_UNIT_ASSIGNED_CONTEXT((#5,#6,#7))", "")
        } else {
            text.replace(mm, unit)
        };
        std::fs::write(&path, text).unwrap();
        path
    }
    pub(in super::super) const INCH: &str =
        "#5=(CONVERSION_BASED_UNIT('INCH',#9001)LENGTH_UNIT()NAMED_UNIT(#9002));
#9001=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#9003);
#9002=DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.);
#9003=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));";
    const METRE: &str = "#5=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT($,.METRE.));";
    const MM: &str = "#5=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));";

    /// ADR 0007 (#173): a STEP file that states its length unit sets the
    /// Unit system of a new study made with it; otherwise it is the
    /// Startup length units. Its model is at its true size, and the status
    /// says where the unit system came from.
    #[test]
    fn a_new_study_takes_the_unit_system_its_step_file_states() {
        use fluidcraft::units::UnitSystem as S;
        for (unit, startup, system, scale, said) in [
            (
                INCH,
                S::Millimetre,
                S::InchFahrenheit,
                0.001,
                "Unit system: inch, °F, from the length unit part.step states (in).",
            ),
            (
                INCH,
                S::InchCelsius,
                S::InchCelsius,
                0.001,
                "Unit system: inch, °C, from the length unit part.step states (in).",
            ),
            // The converter writes these files' numbers as they are, in
            // inches.
            (
                "fixture:inch-complex",
                S::Millimetre,
                S::InchFahrenheit,
                0.0254,
                "Unit system: inch, °F, from the length unit part.step states (in).",
            ),
            (
                "fixture:inch-name-only",
                S::Millimetre,
                S::InchFahrenheit,
                0.0254,
                "Unit system: inch, °F, from the length unit part.step states (in).",
            ),
            (
                METRE,
                S::Foot,
                S::Metre,
                0.001,
                "Unit system: metre, from the length unit part.step states (m).",
            ),
            (
                MM,
                S::InchFahrenheit,
                S::Millimetre,
                0.001,
                "Unit system: mm, from the length unit part.step states (mm).",
            ),
            // A unit stated that is no Unit system: the Startup length
            // units, the model at its true size all the same.
            (
                "fixture:micrometre",
                S::InchFahrenheit,
                S::InchFahrenheit,
                0.001,
                "Unit system: inch, °F, the Startup length units: part.step states its length unit as micrometre, which Fluidcraft does not offer.",
            ),
            (
                "fixture:two-contexts",
                S::Foot,
                S::Foot,
                0.001,
                "Unit system: foot, the Startup length units: part.step states several length units (mm, in).",
            ),
            (
                "",
                S::Foot,
                S::Foot,
                0.3048,
                "Unit system: foot, the Startup length units: part.step states no length unit.",
            ),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let model = step_in_unit(dir.path(), "part.step", unit);
            let mut app = Workspace::default();
            app.prefs.startup_length_units = startup;
            app.start_new_study(super::super::home::NewStudy {
                model: model.to_string_lossy().into_owned(),
                name: "Study 1".into(),
                location: dir.path().to_string_lossy().into_owned(),
            });
            assert_eq!(app.geometry, model.to_string_lossy(), "{said}");
            assert_eq!(app.unit_system, system, "{said}");
            assert_eq!(app.scale, scale, "{said}");
            assert!(app.status.starts_with(said), "{said} in {}", app.status);
            assert_eq!(
                app.setup_value()["unit_system"],
                serde_json::json!(system),
                "saved with the study"
            );
            drain(&mut app);
            assert_eq!(app.unit_system, system, "{said}: the preview keeps it");
            // Said again after what the preview read, whether the converter
            // ran or not, once.
            assert!(
                app.status.ends_with(&format!(". {said}")),
                "{said} in {}",
                app.status
            );
            assert!(app.after_preview.is_none());
        }
    }

    /// ADR 0007 sets the unit system of a new study only: a STEP model
    /// imported into a study keeps the study's Unit system, and a file
    /// that states its unit is at its true size whatever that system is,
    /// also when it is a unit no Unit system has (#173).
    #[test]
    fn a_step_import_keeps_the_study_unit_system_at_the_true_size() {
        use fluidcraft::units::UnitSystem;
        let dir = tempfile::tempdir().unwrap();
        let stated = step_in_unit(dir.path(), "stated.step", MM);
        let unstated = step_in_unit(dir.path(), "unstated.step", "");
        for (unit, scale) in [
            (MM, 0.001),
            ("fixture:micrometre", 0.001),
            ("fixture:two-contexts", 0.001),
            ("fixture:inch-factor", 0.001),
            ("fixture:inch-complex", 0.0254),
            ("fixture:inch-name-only", 0.0254),
            ("fixture:foot-factor", 0.001),
            ("", 0.0254),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let model = step_in_unit(dir.path(), "first.step", unit);
            let mut app = Workspace {
                case: dir.path().join("case").to_string_lossy().into_owned(),
                unit_system: UnitSystem::InchFahrenheit,
                ..Default::default()
            };
            app.finish_geometry_pick(Ok(Some(model.clone())));
            assert_eq!(app.geometry, model.to_string_lossy(), "{unit}");
            assert_eq!(app.unit_system, UnitSystem::InchFahrenheit, "{unit}");
            assert_eq!(app.scale, scale, "{unit}");
            drain(&mut app);
        }
        let mut app = Workspace {
            case: dir.path().join("case").to_string_lossy().into_owned(),
            unit_system: UnitSystem::InchFahrenheit,
            ..Default::default()
        };
        app.finish_geometry_pick(Ok(Some(stated.clone())));
        assert_eq!(app.scale, 0.001, "millimetres, not inches");
        // Imported again after a resize: a file that states its unit is
        // at its true size again.
        app.scale = 0.0254;
        app.finish_geometry_pick(Ok(Some(stated)));
        assert_eq!(app.scale, 0.001);
        // A file that states none keeps the model's unit, as before #173.
        app.scale = 0.0254;
        app.finish_geometry_pick(Ok(Some(unstated)));
        assert_eq!(app.scale, 0.0254);
        drain(&mut app);
    }

    /// A replacement import that changes the model's size says so, before
    /// and after its preview; Undo puts back the model and its scale, Redo
    /// the new ones (#173).
    #[test]
    fn a_replacement_that_changes_the_size_says_so_and_undoes() {
        use fluidcraft::units::UnitSystem;
        let dir = tempfile::tempdir().unwrap();
        let old = step_in_unit(dir.path(), "old.step", "");
        let new = step_in_unit(dir.path(), "part.step", MM);
        let mut app = Workspace {
            case: dir.path().join("case").to_string_lossy().into_owned(),
            unit_system: UnitSystem::InchFahrenheit,
            ..Default::default()
        };
        app.finish_geometry_pick(Ok(Some(old.clone())));
        drain(&mut app);
        assert_eq!(app.scale, 0.0254);
        app.finish_geometry_pick(Ok(Some(new.clone())));
        assert_eq!(app.scale, 0.001);
        let said = "part.step is read at the size it states, in millimetres (mm); the previous model was read in inches (in).";
        assert!(app.status.starts_with(said), "{}", app.status);
        drain(&mut app);
        assert!(app.status.ends_with(said), "{}", app.status);
        assert_eq!(app.unit_system, UnitSystem::InchFahrenheit);
        app.undo();
        drain(&mut app);
        assert_eq!(app.geometry, old.to_string_lossy());
        assert_eq!(app.scale, 0.0254, "Undo puts back the scale");
        app.redo();
        drain(&mut app);
        assert_eq!(app.geometry, new.to_string_lossy());
        assert_eq!(app.scale, 0.001);
        // The same scale: nothing to say.
        app.finish_geometry_pick(Ok(Some(new)));
        assert!(!app.status.contains("the previous model"), "{}", app.status);
        drain(&mut app);
    }

    /// The real STEP converter: an inch file's model is shown at the size
    /// its file states, in the new study's inches, however the file states
    /// its inches (#173).
    #[test]
    #[ignore = "requires the real STEP converter (solidcraft-cli on PATH)"]
    fn real_converter_shows_an_inch_step_file_at_its_stated_size() {
        for unit in [
            INCH,
            "fixture:inch-factor",
            "fixture:inch-complex",
            "fixture:inch-complex-reversed",
            "fixture:inch-name-only",
        ] {
            let dir = tempfile::tempdir().unwrap();
            let model = step_in_unit(dir.path(), "inch.step", unit);
            let mut app = Workspace::default();
            app.start_new_study(super::super::home::NewStudy {
                model: model.to_string_lossy().into_owned(),
                name: "Inch".into(),
                location: dir.path().to_string_lossy().into_owned(),
            });
            drain(&mut app);
            assert!(app.preview_ready(), "{} {}", app.status, app.detail);
            assert_eq!(
                app.unit_system,
                fluidcraft::units::UnitSystem::InchFahrenheit
            );
            assert!(
                app.status.ends_with(
                    "Unit system: inch, °F, from the length unit inch.step states (in)."
                ),
                "{}",
                app.status
            );
            // The file's own numbers, in inches: 77.678 × 10 × 212.678.
            let name = unit.strip_prefix("fixture:").unwrap_or("factor");
            let dimensions = app.model_dimensions().unwrap();
            println!("REAL_INCH {name}: {dimensions}");
            assert_eq!(
                dimensions, "Dimensions: 77.678 × 10.000 × 212.678 in",
                "{name}"
            );
            let faces = app.step_faces.as_ref().unwrap();
            let (index, cap) = faces
                .summaries
                .iter()
                .enumerate()
                .find(|(_, f)| f.normal.is_some())
                .unwrap();
            let text = face_text(index, cap, app.scale, app.length_unit());
            println!("REAL_INCH {name}: {text}");
            // A flat end of the 10 in bore, π × 5² = 78.54 in² less what its
            // triangles cut off, at the end the file states.
            assert!(text.contains("area 78."), "{text}");
            assert!(text.contains("centre (67.68, 0.00, 212.68) in"), "{text}");
        }
    }

    #[test]
    fn undo_puts_back_a_model_imported_after_a_resize_then_undoes_the_resize() {
        use fluidcraft::units::{Resize, UnitSystem};
        let (_dir, stl, mut app) = pipe();
        app.finish_geometry_pick(Ok(Some(stl.clone())));
        app.accept_import();
        drain(&mut app);
        assert_eq!(app.scale, 0.001);
        assert!(app.change_length_units(UnitSystem::InchFahrenheit, Resize::KeepNumbers));
        drain(&mut app);
        assert_eq!(app.scale, 0.0254);
        // The same file imported again keeps the file's unit, inch.
        app.finish_geometry_pick(Ok(Some(stl)));
        app.accept_import();
        drain(&mut app);
        assert_eq!(app.scale, 0.0254);
        let size_now = size(&app);
        // Import geometry is a command (#147): Undo first puts back the
        // model it replaced, at its size, then undoes the resize.
        app.undo();
        drain(&mut app);
        assert_eq!(app.unit_system, UnitSystem::InchFahrenheit);
        assert_eq!((app.scale, size(&app)), (0.0254, size_now));
        app.undo();
        drain(&mut app);
        assert_eq!(app.unit_system, UnitSystem::Millimetre);
        assert_eq!(app.scale, 0.001);
        app.redo();
        drain(&mut app);
        assert_eq!(app.unit_system, UnitSystem::InchFahrenheit);
        assert_eq!(app.scale, 0.0254);
    }

    #[test]
    fn a_resize_is_not_redone_over_a_model_imported_since() {
        use fluidcraft::units::{Resize, UnitSystem};
        let (_dir, stl, mut app) = pipe();
        app.finish_geometry_pick(Ok(Some(stl.clone())));
        app.accept_import();
        drain(&mut app);
        assert!(app.change_length_units(UnitSystem::InchFahrenheit, Resize::KeepNumbers));
        drain(&mut app);
        app.undo();
        drain(&mut app);
        assert_eq!(app.scale, 0.001);
        // Imported again in mm, the scale the undone resize started from:
        // Import geometry is a command (#147), so the resize cannot be
        // redone over it.
        app.finish_geometry_pick(Ok(Some(stl)));
        app.accept_import();
        drain(&mut app);
        assert_eq!(app.scale, 0.001);
        assert_eq!(app.history.redo_name(), None);
        app.redo();
        drain(&mut app);
        assert_eq!(app.unit_system, UnitSystem::Millimetre);
        assert_eq!(app.scale, 0.001, "the model imported since is not resized");
    }

    #[test]
    fn regions_fill_the_internal_flow_table_with_guessed_editable_types() {
        let (_dir, stl, mut app) = pipe();
        app.domain.enabled = true;
        app.finish_geometry_pick(Ok(Some(stl)));
        app.accept_import();
        drain(&mut app);
        app.domain.set_internal(true);
        let flow = app.domain.setup.internal.clone().unwrap();
        assert_eq!(
            flow.boundaries.into_iter().collect::<Vec<_>>(),
            [
                ("bore".into(), Boundary::Wall {}),
                (
                    "main_out".into(),
                    Boundary::PressureOutlet { pressure_pa: 0. }
                ),
                ("pipe_in".into(), Boundary::VelocityInlet { speed: 0.1 }),
            ]
        );
        // Edits survive switching away and back.
        app.domain
            .setup
            .internal
            .as_mut()
            .unwrap()
            .boundaries
            .insert("pipe_in".into(), Boundary::VelocityInlet { speed: 0.3 });
        app.domain.set_internal(false);
        app.domain.set_internal(true);
        assert_eq!(
            app.domain.setup.internal.as_ref().unwrap().boundaries["pipe_in"],
            Boundary::VelocityInlet { speed: 0.3 }
        );
        assert_eq!(app.creation_blocker(), None);
        // A table that no longer matches the regions blocks creation by name.
        app.domain
            .setup
            .internal
            .as_mut()
            .unwrap()
            .boundaries
            .remove("bore");
        let blocker = app.creation_blocker().unwrap();
        assert!(blocker.contains("Region `bore`"), "{blocker}");
    }

    #[test]
    fn internal_case_is_created_from_the_app() {
        let (_dir, stl, mut app) = pipe();
        app.domain.enabled = true;
        app.domain.set_internal(true);
        let blocker = app.creation_blocker().unwrap();
        assert!(blocker.contains("Import geometry…"), "{blocker}");
        app.finish_geometry_pick(Ok(Some(stl)));
        app.accept_import();
        drain(&mut app);
        assert_eq!(app.creation_blocker(), None);
        // The fluid region's fluid, from its Local copy, goes into the case.
        app.give_water();
        app.start(app.create_command());
        assert!(app.job.is_some(), "{}", app.status);
        drain(&mut app);
        assert!(
            app.status.contains("completed"),
            "{} {}",
            app.status,
            app.detail
        );
        let case = std::path::Path::new(&app.case);
        let u = std::fs::read_to_string(case.join("0/U")).unwrap();
        for region in REGIONS {
            assert!(u.contains(region), "{region} in 0/U");
        }
        let domain = std::fs::read_to_string(case.join("fluidcraft-domain.json")).unwrap();
        assert!(domain.contains("\"internal\""), "{domain}");
        // The fluid region is in metres: the 30 mm cylinder ends at z = 0.03.
        let surface = fluidcraft::internal_flow::FluidRegion::read(
            &case.join("constant/geometry/fluidRegion.stl"),
        )
        .unwrap();
        let bounds = surface.bounds();
        assert!(
            (bounds.max[2] - bounds.min[2] - 0.03).abs() < 1e-6,
            "{bounds:?}"
        );
        assert!(case.join("fluidcraft-material.json").is_file());
        assert_eq!(
            app.recent.first().map(String::as_str),
            Some(app.case.as_str())
        );
    }

    /// The converter's face-tagged surface of a capped 10 × 30 mm cylinder in
    /// millimetres, as a B-rep has it: two flat caps and the side in two
    /// halves. The outlet cap (z = 30) comes first, so the guess must come
    /// from the geometry, not the order.
    pub(in super::super) fn step_faces_text() -> String {
        use fluidcraft::step_faces::FaceGroup;
        let surface = fluidcraft::internal_flow::fixtures::cylinder(5., 30., 32);
        let mut faces = vec![
            FaceGroup {
                triangles: Vec::new()
            };
            4
        ];
        for region in &surface.regions {
            for t in &region.triangles {
                let face = match region.name.as_str() {
                    "outlet" => 0,
                    "inlet" => 1,
                    _ if t[0][1] + t[1][1] + t[2][1] >= 0. => 2,
                    _ => 3,
                };
                faces[face].triangles.push(*t);
            }
        }
        fluidcraft::step_faces::tagged_surface(&faces).to_ascii()
    }

    pub(in super::super) fn step_pipe(name: &str) -> (Workspace, std::path::PathBuf) {
        step_pipe_in(&std::env::temp_dir(), name)
    }
    /// As [`step_pipe`], with the fixture's folder made inside `parent`.
    pub(in super::super) fn step_pipe_in(
        parent: &std::path::Path,
        name: &str,
    ) -> (Workspace, std::path::PathBuf) {
        step_pipe_with(parent, name, false)
    }
    /// As [`step_pipe`], with the model file in a folder of its own that
    /// outlives the preview's snapshot (a user's file): for tests that
    /// read the model again. The returned folder holds both.
    pub(in super::super) fn step_model(name: &str) -> (Workspace, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let (app, _) = step_pipe_with(dir.path(), name, true);
        (app, dir)
    }
    fn step_pipe_with(
        parent: &std::path::Path,
        name: &str,
        apart: bool,
    ) -> (Workspace, std::path::PathBuf) {
        let (mut app, root) = super::super::home::tests::fixture_with_model(
            parent,
            name,
            &step_faces_text(),
            DEFAULT_SCALE,
            apart,
        );
        app.case = root.join("case").to_string_lossy().into_owned();
        app.finish_preview(true);
        drain(&mut app);
        assert!(app.preview_ready(), "{} {}", app.status, app.detail);
        (app, root)
    }

    /// One pointer press and release at `at` with `modifiers` held.
    pub(in super::super) fn click_at(
        app: &mut Workspace,
        ctx: &egui::Context,
        size: egui::Vec2,
        at: egui::Pos2,
        button: egui::PointerButton,
        modifiers: egui::Modifiers,
    ) {
        for pressed in [true, false] {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
                    events: vec![
                        egui::Event::ModifiersChanged(modifiers),
                        egui::Event::PointerMoved(at),
                        egui::Event::PointerButton {
                            pos: at,
                            button,
                            pressed,
                            modifiers,
                        },
                    ],
                    ..Default::default()
                },
                |ui| app.render(ui),
            );
            output.textures_delta.clear();
        }
        frame_at(
            app,
            ctx,
            size,
            vec![
                egui::Event::ModifiersChanged(egui::Modifiers::NONE),
                egui::Event::PointerMoved(at),
            ],
        );
    }

    /// A screen point inside face `face` as drawn: a pixel whose
    /// neighbours all show the same face, nearest the middle of those.
    pub(in super::super) fn face_point(app: &Workspace, face: usize) -> egui::Pos2 {
        let cache = app.face_cache.as_ref().expect("faces drawn");
        let r = &cache.raster;
        let inner = cache.rect.shrink(40.);
        let ppp = r.width as f32 / cache.rect.width();
        let at = |x: usize, y: usize| cache.rect.min + vec2(x as f32 + 0.5, y as f32 + 0.5) / ppp;
        let mut points = Vec::new();
        for y in 1..r.height - 1 {
            for x in 1..r.width - 1 {
                let solid = (y - 1..=y + 1)
                    .all(|v| (x - 1..=x + 1).all(|u| r.face[v * r.width + u] == face as u32));
                if solid && inner.contains(at(x, y)) {
                    points.push(at(x, y));
                }
            }
        }
        assert!(!points.is_empty(), "face {} is in view", face + 1);
        let mid =
            points.iter().fold(egui::Vec2::ZERO, |m, p| m + p.to_vec2()) / points.len() as f32;
        let p = *points
            .iter()
            .min_by(|a, b| {
                (a.to_vec2() - mid)
                    .length()
                    .total_cmp(&(b.to_vec2() - mid).length())
            })
            .unwrap();
        assert_eq!(cache.face_at(p), Some(face));
        p
    }

    /// The screen centre of the node named `label`.
    pub(in super::super) fn node_centre(output: egui::FullOutput, label: &str) -> egui::Pos2 {
        let tree = output.platform_output.accesskit_update.unwrap();
        let bounds = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some(label))
            .and_then(|(_, n)| n.bounds())
            .unwrap_or_else(|| panic!("{label} on screen"));
        let p = output.pixels_per_point as f64;
        pos2(
            ((bounds.x0 + bounds.x1) / 2. / p) as f32,
            ((bounds.y0 + bounds.y1) / 2. / p) as f32,
        )
    }

    /// Whether the node named `label` is ticked.
    fn ticked(output: egui::FullOutput, label_start: &str) -> Option<bool> {
        let tree = output.platform_output.accesskit_update.unwrap();
        tree.nodes
            .iter()
            .find(|(_, n)| n.label().is_some_and(|l| l.starts_with(label_start)))
            .and_then(|(_, n)| n.toggled())
            .map(|t| t == egui::accesskit::Toggled::True)
    }

    #[test]
    fn clicking_faces_selects_shift_or_ctrl_adds_and_empty_space_clears() {
        let (mut app, root) = step_pipe("face-click");
        app.navigate(Route::Setup(0));
        let ctx = context();
        let none = egui::Modifiers::NONE;
        let primary = egui::PointerButton::Primary;
        for size in SIZES {
            app.face_selection.clear();
            frame_at(&mut app, &ctx, size, vec![]);
            frame_at(&mut app, &ctx, size, vec![]);
            // The top cap (face 1, outlet) and the near wall half (face 4).
            let (cap, wall) = (face_point(&app, 0), face_point(&app, 3));
            // Hover highlights the face under the pointer.
            frame_at(&mut app, &ctx, size, vec![egui::Event::PointerMoved(cap)]);
            frame_at(&mut app, &ctx, size, vec![egui::Event::PointerMoved(cap)]);
            assert_eq!(app.face_hover, Some(0), "{size:?}");
            click_at(&mut app, &ctx, size, cap, primary, none);
            assert_eq!(app.face_selection.faces(), [0], "{size:?}");
            assert_eq!(app.status, "Face 1 selected (outlet)");
            click_at(&mut app, &ctx, size, wall, primary, egui::Modifiers::SHIFT);
            assert_eq!(app.face_selection.faces(), [0, 3], "{size:?}");
            assert_eq!(app.status, "2 faces selected");
            // Ctrl+click on a selected face removes it.
            click_at(&mut app, &ctx, size, cap, primary, egui::Modifiers::CTRL);
            assert_eq!(app.face_selection.faces(), [3], "{size:?}");
            // A plain click replaces the selection.
            click_at(&mut app, &ctx, size, cap, primary, none);
            assert_eq!(app.face_selection.faces(), [0], "{size:?}");
            // Empty space clears (the left edge, below the toolbar).
            let empty = app.face_cache.as_ref().unwrap().rect.left_center() + vec2(8., 0.);
            click_at(&mut app, &ctx, size, empty, primary, none);
            assert!(app.face_selection.is_empty(), "{size:?}");
            assert_eq!(app.status, "Face selection cleared");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_toolbar_and_the_context_menu_assign_the_selection() {
        let (mut app, root) = step_pipe("face-assign");
        app.navigate(Route::Setup(0));
        let ctx = context();
        let none = egui::Modifiers::NONE;
        for size in SIZES {
            app.face_names = ["outlet", "inlet", "wall", "wall"].map(String::from).into();
            app.face_selection.clear();
            frame_at(&mut app, &ctx, size, vec![]);
            frame_at(&mut app, &ctx, size, vec![]);
            let wall = face_point(&app, 3);
            click_at(
                &mut app,
                &ctx,
                size,
                wall,
                egui::PointerButton::Primary,
                none,
            );
            // Toolbar: a region button.
            let button = node_centre(
                frame_at(&mut app, &ctx, size, vec![]),
                "Assign selection to inlet",
            );
            click_at(
                &mut app,
                &ctx,
                size,
                button,
                egui::PointerButton::Primary,
                none,
            );
            assert_eq!(
                app.face_names,
                ["outlet", "inlet", "wall", "inlet"],
                "{size:?}"
            );
            assert_eq!(
                app.status,
                "1 face assigned to inlet; boundary regions: outlet, inlet, wall"
            );
            assert_eq!(app.regions.as_deref().unwrap(), ["outlet", "inlet", "wall"]);
            // Toolbar: a custom name, typed and entered.
            let field = node_centre(frame_at(&mut app, &ctx, size, vec![]), "Custom region name");
            click_at(
                &mut app,
                &ctx,
                size,
                field,
                egui::PointerButton::Primary,
                none,
            );
            frame_at(&mut app, &ctx, size, vec![egui::Event::Text("bend".into())]);
            frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, none)]);
            frame_at(&mut app, &ctx, size, vec![]);
            assert_eq!(app.face_names[3], "bend", "{size:?}: {}", app.status);
            assert!(app.face_name_choices.contains(&"bend".to_string()));
            // Context menu: right-click an unselected face selects it and
            // offers the region names.
            let cap = face_point(&app, 0);
            click_at(
                &mut app,
                &ctx,
                size,
                cap,
                egui::PointerButton::Secondary,
                none,
            );
            assert_eq!(app.face_selection.faces(), [0], "{size:?}");
            let output = frame_at(&mut app, &ctx, size, vec![]);
            assert!(labels(output).iter().any(|l| l == "Assign 1 face to"));
            let item = node_centre(frame_at(&mut app, &ctx, size, vec![]), "bend");
            click_at(
                &mut app,
                &ctx,
                size,
                item,
                egui::PointerButton::Primary,
                none,
            );
            assert_eq!(
                app.face_names,
                ["bend", "inlet", "wall", "bend"],
                "{size:?}"
            );
            assert_eq!(
                app.status,
                "1 face assigned to bend; boundary regions: bend, inlet, wall"
            );
            // The menu is closed and focus is back on the view.
            let output = frame_at(&mut app, &ctx, size, vec![]);
            assert!(!labels(output).iter().any(|l| l == "Assign 1 face to"));
            assert_eq!(
                focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref(),
                Some("Surface camera")
            );
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_face_list_and_the_view_share_one_selection() {
        let (mut app, root) = step_pipe("face-sync");
        app.navigate(Route::Setup(0));
        let ctx = context();
        let none = egui::Modifiers::NONE;
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![]);
        // The view's description carries the legend for a screen reader.
        let tree = frame(&mut app, &ctx, vec![])
            .platform_output
            .accesskit_update
            .unwrap();
        let description = tree.nodes.iter().find_map(|(_, node)| {
            (node.label() == Some("Surface camera"))
                .then(|| node.description().map(String::from))
                .flatten()
        });
        assert!(
            description.as_deref().is_some_and(|d| d.starts_with(
                "Faces coloured by boundary region: outlet (1 face), inlet (1 face), wall (2 faces)."
            )),
            "{description:?}"
        );
        // View → list: a clicked face is ticked in the list, which is in
        // Geometry → Name faces… (#147).
        let cap = face_point(&app, 0);
        click_at(
            &mut app,
            &ctx,
            SIZES[0],
            cap,
            egui::PointerButton::Primary,
            none,
        );
        app.open_geometry_dialog(super::super::geometry_dialogs::GeometryDialog::Faces, None);
        frame(&mut app, &ctx, vec![]);
        assert_eq!(
            ticked(frame(&mut app, &ctx, vec![]), "Face 1, planar, "),
            Some(true)
        );
        assert_eq!(
            ticked(frame(&mut app, &ctx, vec![]), "Face 2, planar, "),
            Some(false)
        );
        // List → view, by keyboard: Space ticks face 2 and it is selected
        // (and drawn highlighted) in the view.
        let face2 = labels(frame(&mut app, &ctx, vec![]))
            .into_iter()
            .find(|l| l.starts_with("Face 2, planar, "))
            .unwrap();
        assert!(tab_to(&mut app, &ctx, &face2));
        assert_eq!(
            app.face_list_focus,
            Some(1),
            "the focused row is highlighted"
        );
        frame(&mut app, &ctx, vec![key(egui::Key::Space, none)]);
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.face_selection.faces(), [0, 1]);
        assert_eq!(app.status, "Face 2 selected; 2 faces selected");
        // Keyboard assignment of the selection from the list.
        assert!(tab_to(&mut app, &ctx, "Assign 2 faces selected to"));
        frame(&mut app, &ctx, vec![key(egui::Key::Enter, none)]);
        frame(&mut app, &ctx, vec![]);
        // inlet, outlet, wall: the third item.
        for _ in 0..3 {
            frame(&mut app, &ctx, vec![key(egui::Key::ArrowDown, none)]);
        }
        frame(&mut app, &ctx, vec![key(egui::Key::Enter, none)]);
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.face_names, ["wall", "wall", "wall", "wall"]);
        assert_eq!(
            app.status,
            "2 faces assigned to wall; boundary regions: wall"
        );
        assert_eq!(
            focus_label(frame(&mut app, &ctx, vec![])).as_deref(),
            Some("Assign 2 faces selected to"),
            "focus returns to the combo"
        );
        // Unticking in the list deselects in the view.
        assert!(tab_to(&mut app, &ctx, &face2));
        frame(&mut app, &ctx, vec![key(egui::Key::Space, none)]);
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.face_selection.faces(), [0]);
        let _ = std::fs::remove_dir_all(root);
    }

    /// The status, focus and whether the assignment menu is shown.
    fn menu_shown(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2) -> bool {
        labels(frame_at(app, ctx, size, vec![]))
            .iter()
            .any(|l| l.starts_with("Assign ") && l.ends_with(" to") && !l.contains("selected"))
    }

    #[test]
    fn the_menu_clears_the_selection_and_focus_returns_to_the_view() {
        let (mut app, root) = step_pipe("face-menu-clear");
        app.navigate(Route::Setup(0));
        let ctx = context();
        let none = egui::Modifiers::NONE;
        let size = SIZES[1];
        frame_at(&mut app, &ctx, size, vec![]);
        frame_at(&mut app, &ctx, size, vec![]);
        let wall = face_point(&app, 3);
        click_at(
            &mut app,
            &ctx,
            size,
            wall,
            egui::PointerButton::Primary,
            none,
        );
        click_at(
            &mut app,
            &ctx,
            size,
            wall,
            egui::PointerButton::Secondary,
            none,
        );
        assert!(menu_shown(&mut app, &ctx, size));
        let item = node_centre(frame_at(&mut app, &ctx, size, vec![]), "Clear selection");
        click_at(
            &mut app,
            &ctx,
            size,
            item,
            egui::PointerButton::Primary,
            none,
        );
        assert!(app.face_selection.is_empty());
        assert_eq!(app.status, "Face selection cleared");
        assert!(!menu_shown(&mut app, &ctx, size));
        assert_eq!(
            focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref(),
            Some("Surface camera")
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn right_click_on_the_compass_opens_no_menu_and_keeps_the_selection() {
        let (mut app, root) = step_pipe("face-compass");
        app.navigate(Route::Setup(0));
        let ctx = context();
        let none = egui::Modifiers::NONE;
        let size = SIZES[0];
        frame_at(&mut app, &ctx, size, vec![]);
        frame_at(&mut app, &ctx, size, vec![]);
        app.face_selection.click(Some(2), false);
        let rect = app.face_cache.as_ref().unwrap().rect;
        // The compass's centre, top right of the view.
        let compass = pos2(rect.right() - 64.0, rect.top() + 63.0);
        click_at(
            &mut app,
            &ctx,
            size,
            compass,
            egui::PointerButton::Secondary,
            none,
        );
        assert_eq!(app.face_selection.faces(), [2]);
        assert!(!menu_shown(&mut app, &ctx, size));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn shift_f10_or_the_menu_key_opens_the_menu_from_the_focused_view() {
        let (mut app, root) = step_pipe("face-menu-key");
        app.navigate(Route::Setup(0));
        let ctx = context();
        let none = egui::Modifiers::NONE;
        let size = SIZES[0];
        frame_at(&mut app, &ctx, size, vec![]);
        // The description names the keyboard routes.
        let tree = frame_at(&mut app, &ctx, size, vec![])
            .platform_output
            .accesskit_update
            .unwrap();
        let description = tree
            .nodes
            .iter()
            .find_map(|(_, n)| {
                (n.label() == Some("Surface camera"))
                    .then(|| n.description().map(String::from))
                    .flatten()
            })
            .unwrap();
        assert!(
            description.contains("Shift+F10") && description.contains("face list"),
            "{description}"
        );
        app.face_selection.click(Some(2), false);
        assert!(tab_to(&mut app, &ctx, "Surface camera"));
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::F10, egui::Modifiers::SHIFT)],
        );
        assert!(menu_shown(&mut app, &ctx, size));
        // Focus is on the first region; Enter assigns it.
        assert_eq!(
            focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref(),
            Some("inlet")
        );
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, none)]);
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(app.face_names[2], "inlet", "{}", app.status);
        assert!(app.status.starts_with("1 face assigned to inlet"));
        assert!(!menu_shown(&mut app, &ctx, size));
        assert_eq!(
            focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref(),
            Some("Surface camera")
        );
        // The Menu key opens it too; Escape closes it and focus comes back.
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Menu, none)]);
        assert!(menu_shown(&mut app, &ctx, size));
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Escape, none)]);
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(!menu_shown(&mut app, &ctx, size));
        assert_eq!(
            focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref(),
            Some("Surface camera")
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn custom_regions_keep_the_colour_of_the_order_they_were_added() {
        let (mut app, root) = step_pipe("face-colours");
        // "bend" is added but not used; "tee" is used.
        app.face_name_choices.push("bend".into());
        app.face_selection.click(Some(3), false);
        assert!(app.assign_selected_faces("tee"));
        let (bend, tee) = (app.region_colour("bend"), app.region_colour("tee"));
        assert_ne!(bend, tee, "an unused added name has its own colour");
        // Using bend later changes neither colour.
        app.face_selection.click(Some(2), false);
        assert!(app.assign_selected_faces("bend"));
        assert_eq!(
            (app.region_colour("bend"), app.region_colour("tee")),
            (bend, tee)
        );
        // The order is saved with the setup.
        let path = root.join("colours.flc");
        app.save_document(path.clone()).unwrap();
        drain(&mut app);
        let mut reopened = Workspace::default();
        reopened.open_document(path, false).unwrap();
        assert_eq!(reopened.face_name_choices, ["bend", "tee"]);
        let _ = std::fs::remove_dir_all(root);
    }

    /// The face toolbar drawn over the view (#132) is still reached by Tab,
    /// named for screen readers, and works from the keyboard.
    #[test]
    fn the_toolbar_over_the_view_works_by_keyboard_and_is_named() {
        let (mut app, root) = step_pipe("face-toolbar-keys");
        app.navigate(Route::Setup(0));
        let ctx = context();
        let none = egui::Modifiers::NONE;
        app.face_names = ["outlet", "inlet", "wall", "wall"].map(String::from).into();
        frame(&mut app, &ctx, vec![]);
        let output = frame(&mut app, &ctx, vec![]);
        let names = labels(output);
        for name in [
            "Assign selection to outlet",
            "Assign selection to inlet",
            "Assign selection to wall",
            "Custom region name",
            "Assign custom",
        ] {
            assert!(
                names.iter().any(|l| l == name),
                "{name} not named: {names:?}"
            );
        }
        let wall = face_point(&app, 3);
        click_at(
            &mut app,
            &ctx,
            SIZES[0],
            wall,
            egui::PointerButton::Primary,
            none,
        );
        assert_eq!(app.face_selection.faces(), [3]);
        assert!(tab_to(&mut app, &ctx, "Assign selection to inlet"));
        frame(&mut app, &ctx, vec![key(egui::Key::Space, none)]);
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.face_names, ["outlet", "inlet", "wall", "inlet"]);
        assert!(tab_to(&mut app, &ctx, "Custom region name"));
        frame(&mut app, &ctx, vec![egui::Event::Text("bend".into())]);
        frame(&mut app, &ctx, vec![key(egui::Key::Enter, none)]);
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.face_names[3], "bend", "{}", app.status);
        let _ = std::fs::remove_dir_all(root);
    }

    /// Clicks on the face toolbar over the view (#132) do not reach the
    /// view: a disabled button, the "N selected" label or a gap between
    /// buttons leaves the selection as it was.
    #[test]
    fn clicks_on_the_toolbar_do_not_reach_the_view() {
        let (mut app, root) = step_pipe("face-toolbar-clicks");
        app.navigate(Route::Setup(0));
        let ctx = context();
        let none = egui::Modifiers::NONE;
        for size in SIZES {
            frame_at(&mut app, &ctx, size, vec![]);
            frame_at(&mut app, &ctx, size, vec![]);
            let face = face_point(&app, 2);
            click_at(
                &mut app,
                &ctx,
                size,
                face,
                egui::PointerButton::Primary,
                none,
            );
            assert_eq!(app.face_selection.faces(), [2], "{size:?}");
            let output = frame_at(&mut app, &ctx, size, vec![]);
            let ppp = f64::from(output.pixels_per_point);
            let tree = output.platform_output.accesskit_update.as_ref().unwrap();
            let bounds = |pick: &dyn Fn(&str) -> bool| -> Vec<Rect> {
                let mut rects: Vec<Rect> = tree
                    .nodes
                    .iter()
                    .filter(|(_, n)| n.label().is_some_and(pick))
                    .filter_map(|(_, n)| n.bounds())
                    .map(|b| {
                        Rect::from_min_max(
                            egui::pos2((b.x0 / ppp) as f32, (b.y0 / ppp) as f32),
                            egui::pos2((b.x1 / ppp) as f32, (b.y1 / ppp) as f32),
                        )
                    })
                    .collect();
                rects.sort_by(|a, b| a.left().total_cmp(&b.left()));
                rects
            };
            // "Assign" for a custom name is disabled while the name is empty.
            let assign = bounds(&|l| l == "Assign custom")[0];
            let label = output
                .shapes
                .iter()
                .find_map(|c| match &c.shape {
                    egui::Shape::Text(t) if t.galley.text() == "1 selected" => {
                        Some(t.visual_bounding_rect())
                    }
                    _ => None,
                })
                .expect("the selected count");
            let regions = bounds(&|l| l.starts_with("Assign selection to "));
            let (first, second) = (regions[0], regions[1]);
            assert!(second.left() > first.right(), "{size:?}: one row");
            let gap = egui::pos2((first.right() + second.left()) / 2.0, first.center().y);
            for (what, at) in [
                ("the disabled Assign", assign.center()),
                ("the label", label.center()),
                ("the gap", gap),
            ] {
                click_at(&mut app, &ctx, size, at, egui::PointerButton::Primary, none);
                assert_eq!(
                    app.face_selection.faces(),
                    [2],
                    "{size:?}: a click on {what} at {at:?} reached the view"
                );
            }
            // A right-drag from the toolbar still orbits the view.
            let yaw = app.yaw;
            super::super::stage_layout_tests::drag(
                &mut app,
                &ctx,
                size,
                egui::PointerButton::Secondary,
                gap,
                &[gap + vec2(20.0, 0.0), gap + vec2(60.0, 0.0)],
                none,
            );
            assert_ne!(
                app.yaw, yaw,
                "{size:?}: a drag from the toolbar did not orbit"
            );
            assert_eq!(app.face_selection.faces(), [2], "{size:?}");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_hint_fits_the_view_and_the_toolbar_stays_left_of_the_compass() {
        let (mut app, root) = step_pipe("face-hint");
        app.navigate(Route::Setup(0));
        let ctx = context();
        for size in SIZES {
            frame_at(&mut app, &ctx, size, vec![]);
            let output = frame_at(&mut app, &ctx, size, vec![]);
            let rect = app.face_cache.as_ref().unwrap().rect;
            let mut hints = 0;
            for clipped in &output.shapes {
                if let egui::Shape::Text(text) = &clipped.shape {
                    if text.galley.text().starts_with("Click a face to select") {
                        hints += 1;
                        let bounds = text.visual_bounding_rect();
                        assert!(
                            bounds.right() <= rect.right() && bounds.bottom() <= rect.bottom(),
                            "{size:?}: hint {bounds:?} outside the view {rect:?}"
                        );
                    }
                }
            }
            assert_eq!(hints, 1, "{size:?}");
            // The toolbar is drawn over the view (it takes no height from
            // it, #132): every control inside the view's top part, left of
            // the compass.
            let tree = output.platform_output.accesskit_update.unwrap();
            let ppp = f64::from(output.pixels_per_point);
            let compass = super::super::compass_rect(rect);
            let controls: Vec<Rect> = tree
                .nodes
                .iter()
                .filter(|(_, n)| {
                    n.label().is_some_and(|l| {
                        l.starts_with("Assign selection to ")
                            || l == "Custom region name"
                            || l == "Assign custom"
                    })
                })
                .filter_map(|(_, n)| n.bounds())
                .map(|b| {
                    Rect::from_min_max(
                        egui::pos2((b.x0 / ppp) as f32, (b.y0 / ppp) as f32),
                        egui::pos2((b.x1 / ppp) as f32, (b.y1 / ppp) as f32),
                    )
                })
                .collect();
            assert_eq!(controls.len(), 5, "{size:?}");
            for control in controls {
                assert!(
                    rect.contains_rect(control)
                        && control.right() < compass.left()
                        && control.bottom() < rect.center().y,
                    "{size:?}: control {control:?} in view {rect:?}, compass {compass:?}"
                );
            }
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_face_list_highlight_ends_when_the_list_is_not_shown() {
        let (mut app, root) = step_pipe("face-list-focus");
        app.navigate(Route::Setup(0));
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        app.face_list_focus = Some(1);
        app.menu_bar.task_pane = false;
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.face_list_focus, None);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_drawing_is_cached_and_hover_picks_only_when_the_pointer_moves() {
        let (mut app, root) = step_pipe("face-cache");
        app.navigate(Route::Setup(0));
        let ctx = context();
        let size = SIZES[0];
        // Let the layout settle.
        for _ in 0..6 {
            frame_at(&mut app, &ctx, size, vec![]);
        }
        let counts = |app: &Workspace| {
            let c = app.face_cache.as_ref().unwrap();
            (c.rasterized, c.coloured)
        };
        let start = counts(&app);
        for _ in 0..3 {
            frame_at(&mut app, &ctx, size, vec![]);
        }
        assert_eq!(counts(&app), start, "idle frames draw nothing again");
        // Hover recolours; the depth buffer stays.
        let cap = face_point(&app, 0);
        frame_at(&mut app, &ctx, size, vec![egui::Event::PointerMoved(cap)]);
        assert_eq!(app.face_hover, Some(0));
        assert_eq!(counts(&app), (start.0, start.1 + 1));
        // The pointer has not moved: no new pick.
        app.face_hover = None;
        frame_at(&mut app, &ctx, size, vec![egui::Event::PointerMoved(cap)]);
        assert_eq!(app.face_hover, None);
        // Orbiting draws the depth buffer again, and so the image, even
        // with no colour changed (the pointer has left the view).
        frame_at(&mut app, &ctx, size, vec![egui::Event::PointerGone]);
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(app.face_hover, None);
        let before = counts(&app);
        app.yaw += 0.1;
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(counts(&app), (before.0 + 1, before.1 + 1));
        let _ = std::fs::remove_dir_all(root);
    }

    fn settle(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2) {
        for _ in 0..6 {
            frame_at(app, ctx, size, vec![]);
        }
    }

    #[test]
    fn faces_are_picked_at_two_pixels_per_point_and_a_dpi_change_redraws() {
        let (mut app, root) = step_pipe("face-hidpi");
        app.navigate(Route::Setup(0));
        let ctx = context();
        // A view under 1024 points wide, so twice its width is within the
        // test context's largest texture (Geometry's view is wide: #147).
        let size = SIZES[1];
        settle(&mut app, &ctx, size);
        let before = app.face_cache.as_ref().unwrap().rasterized;
        ctx.set_pixels_per_point(2.0);
        settle(&mut app, &ctx, size);
        let cache = app.face_cache.as_ref().unwrap();
        assert!(cache.rasterized > before, "a DPI change draws again");
        assert_eq!(
            cache.raster.width,
            (cache.rect.width() * 2.0).round() as usize,
            "physical pixels"
        );
        let wall = face_point(&app, 3);
        click_at(
            &mut app,
            &ctx,
            size,
            wall,
            egui::PointerButton::Primary,
            egui::Modifiers::NONE,
        );
        assert_eq!(app.face_selection.faces(), [3], "{}", app.status);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_large_viewport_is_drawn_capped_and_still_picks() {
        let (mut app, root) = step_pipe("face-cap");
        app.navigate(Route::Setup(0));
        let ctx = context();
        ctx.set_pixels_per_point(4.0);
        let size = SIZES[0];
        for (side, face) in [(16384, 3), (1024, 2)] {
            // The texture side the platform allows.
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
                    max_texture_side: Some(side),
                    ..Default::default()
                },
                |ui| app.render(ui),
            );
            output.textures_delta.clear();
            settle(&mut app, &ctx, size);
            let cache = app.face_cache.as_ref().unwrap();
            let (w, h) = (cache.raster.width, cache.raster.height);
            let full = (cache.rect.width() * 4.0 * cache.rect.height() * 4.0) as usize;
            assert!(full > face_picking::RASTER_PIXEL_LIMIT, "{full}");
            assert!(w * h <= face_picking::RASTER_PIXEL_LIMIT, "{side}: {w}×{h}");
            assert!(w <= side && h <= side, "{w}×{h} within {side}");
            if side == 16384 {
                // The pixel limit holds it, not much below.
                assert!(w * h > face_picking::RASTER_PIXEL_LIMIT * 9 / 10, "{w}×{h}");
            } else {
                assert!(w == side || h == side, "{w}×{h}");
            }
            // Picking still finds the face drawn.
            let at = face_point(&app, face);
            app.face_selection.clear();
            click_at(
                &mut app,
                &ctx,
                size,
                at,
                egui::PointerButton::Primary,
                egui::Modifiers::NONE,
            );
            assert_eq!(app.face_selection.faces(), [face], "{side}: {}", app.status);
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn hovering_the_compass_highlights_no_face() {
        let (mut app, root) = step_pipe("face-compass-hover");
        app.navigate(Route::Setup(0));
        let ctx = context();
        let size = SIZES[0];
        // Zoomed in, the faces fill the view, under the compass too.
        app.zoom = 8.0;
        settle(&mut app, &ctx, size);
        let cache = app.face_cache.as_ref().unwrap();
        let compass = pos2(cache.rect.right() - 64.0, cache.rect.top() + 63.0);
        assert!(
            cache.face_at(compass).is_some(),
            "a face lies under the compass"
        );
        for _ in 0..2 {
            frame_at(
                &mut app,
                &ctx,
                size,
                vec![egui::Event::PointerMoved(compass)],
            );
        }
        assert_eq!(app.face_hover, None);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn an_older_setup_seeds_the_added_names_so_colours_stay() {
        let (mut app, root) = step_pipe("face-old-setup");
        app.face_names = ["tee", "wall", "bend", "wall"].map(String::from).into();
        app.face_name_choices.clear();
        let mut setup = app.setup_value();
        setup.as_object_mut().unwrap().remove("face_name_choices");
        let mut old = Workspace::default();
        old.apply_setup_value(&setup, false);
        assert_eq!(old.face_name_choices, ["tee", "bend"]);
        let tee = old.region_colour("tee");
        // A name added later takes the next colour; tee keeps its own.
        old.face_name_choices.push("elbow".into());
        assert_eq!(old.region_colour("tee"), tee);
        let _ = std::fs::remove_dir_all(root);
    }

    /// A box of six faces with about 100 000 triangles, in millimetres.
    fn dense_box_text() -> String {
        use fluidcraft::step_faces::FaceGroup;
        let n = 91;
        let mut faces = Vec::new();
        for axis in 0..3 {
            for side in [0., 50.] {
                let mut triangles = Vec::new();
                let p = |u: f64, v: f64| {
                    let mut q = [0.; 3];
                    q[axis] = side;
                    q[(axis + 1) % 3] = u * 50. / n as f64;
                    q[(axis + 2) % 3] = v * 50. / n as f64;
                    q
                };
                for i in 0..n {
                    for j in 0..n {
                        let (u, v) = (i as f64, j as f64);
                        triangles.push([p(u, v), p(u + 1., v), p(u + 1., v + 1.)]);
                        triangles.push([p(u, v), p(u + 1., v + 1.), p(u, v + 1.)]);
                    }
                }
                faces.push(FaceGroup { triangles });
            }
        }
        fluidcraft::step_faces::tagged_surface(&faces).to_ascii()
    }

    /// Frame times with about 100 000 triangles. Run in release:
    /// `cargo test --release --features gui-tests frame_time -- --ignored --nocapture`.
    #[test]
    #[ignore = "timing measurement"]
    fn frame_time_at_100k_triangles() {
        let (mut app, root) =
            super::super::home::tests::fixture_with("face-bench", &dense_box_text(), DEFAULT_SCALE);
        app.finish_preview(true);
        drain(&mut app);
        assert!(app.preview_ready(), "{}", app.status);
        app.navigate(Route::Setup(0));
        let ctx = context();
        let size = SIZES[0];
        frame_at(&mut app, &ctx, size, vec![]);
        let triangles: usize = app
            .pickable_faces()
            .unwrap()
            .iter()
            .map(|f| f.triangles.len())
            .sum();
        let median =
            |app: &mut Workspace, change: &dyn Fn(&mut Workspace, usize) -> Vec<egui::Event>| {
                let mut times: Vec<f64> = (0..15)
                    .map(|k| {
                        let events = change(app, k);
                        let t = std::time::Instant::now();
                        frame_at(app, &ctx, size, events);
                        t.elapsed().as_secs_f64() * 1e3
                    })
                    .collect();
                times.sort_by(f64::total_cmp);
                times[times.len() / 2]
            };
        let idle = median(&mut app, &|_, _| vec![]);
        let hover = median(&mut app, &|_, k| {
            vec![egui::Event::PointerMoved(pos2(500. + 7. * k as f32, 400.))]
        });
        let orbit = median(&mut app, &|app, _| {
            app.yaw += 0.02;
            vec![]
        });
        let c = app.face_cache.as_ref().unwrap();
        println!(
            "{triangles} triangles, {}×{} px: median frame idle {idle:.1} ms, hover {hover:.1} ms, orbit {orbit:.1} ms",
            c.raster.width, c.raster.height
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn step_faces_become_named_regions_that_create_an_internal_case() {
        let (mut app, root) = step_pipe("step-faces");
        // The caps are guessed, the lower one the inlet; the side is wall.
        assert_eq!(
            app.regions.as_deref(),
            Some(&["outlet", "inlet", "wall"].map(String::from)[..]),
            "{}",
            app.status
        );
        assert!(app.status.contains("4 faces"), "{}", app.status);
        // The preview is in millimetres like the model.
        let [x, _, z] = size(&app);
        assert!((x - 0.010).abs() < 1e-6 && (z - 0.030).abs() < 1e-6);
        app.domain.enabled = true;
        app.domain.set_internal(true);
        let flow = app.domain.setup.internal.clone().unwrap();
        assert_eq!(
            flow.boundaries.into_iter().collect::<Vec<_>>(),
            [
                ("inlet".into(), Boundary::VelocityInlet { speed: 0.1 }),
                (
                    "outlet".into(),
                    Boundary::PressureOutlet { pressure_pa: 0. }
                ),
                ("wall".into(), Boundary::Wall {}),
            ]
        );
        assert_eq!(app.creation_blocker(), None);
        // Create: the same internal-flow path as a named-region STL.
        app.start(app.create_command());
        assert!(app.job.is_some(), "{}", app.status);
        drain(&mut app);
        assert!(
            app.status.contains("completed"),
            "{} {}",
            app.status,
            app.detail
        );
        let case = std::path::Path::new(&app.case);
        let u = std::fs::read_to_string(case.join("0/U")).unwrap();
        for region in ["inlet", "outlet", "wall"] {
            assert!(u.contains(region), "{region} in 0/U");
        }
        let surface = fluidcraft::internal_flow::FluidRegion::read(
            &case.join("constant/geometry/fluidRegion.stl"),
        )
        .unwrap();
        assert_eq!(surface.region_names(), ["outlet", "inlet", "wall"]);
        // Both halves of the side merged into one wall: 32 + 32 + 64 facets.
        assert_eq!(surface.regions[2].triangles.len(), 64);
        let bounds = surface.bounds();
        assert!(
            (bounds.max[2] - bounds.min[2] - 0.03).abs() < 1e-6,
            "{bounds:?}"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// Saved face names apply only to the faces they were saved for: each
    /// carries its face's area and centre, and on a mismatch the guess is
    /// used and the status says the saved names were not.
    #[test]
    fn saved_face_names_apply_only_to_faces_that_still_match() {
        let (mut app, root) = step_pipe("step-fingerprint");
        app.face_names[3] = "bend".into();
        let setup = app.setup_value();
        assert_eq!(setup["face_fingerprints"].as_array().unwrap().len(), 4);
        let reopen = |setup: &serde_json::Value, name: &str| {
            let (mut app, root) =
                super::super::home::tests::fixture_with(name, &step_faces_text(), DEFAULT_SCALE);
            app.apply_setup_value(setup, false);
            app.finish_preview(true);
            drain(&mut app);
            let _ = std::fs::remove_dir_all(root);
            app
        };
        let same = reopen(&setup, "step-fingerprint-same");
        assert_eq!(same.face_names, ["outlet", "inlet", "wall", "bend"]);
        assert!(!same.status.contains("do not match"), "{}", same.status);
        // The same number of faces, but face 1 has moved by 1 mm.
        let mut moved = setup.clone();
        let z = moved["face_fingerprints"][0][3].as_f64().unwrap();
        moved["face_fingerprints"][0][3] = serde_json::json!(z + 1.0);
        let changed = reopen(&moved, "step-fingerprint-moved");
        assert_eq!(changed.face_names, ["outlet", "inlet", "wall", "wall"]);
        assert!(
            changed
                .status
                .starts_with("The saved face names do not match this model's faces"),
            "{}",
            changed.status
        );
        // Names saved without fingerprints are not trusted either.
        let mut bare = setup.clone();
        bare.as_object_mut().unwrap().remove("face_fingerprints");
        let bare = reopen(&bare, "step-fingerprint-bare");
        assert_eq!(bare.face_names[3], "wall");
        assert!(bare.status.contains("do not match"), "{}", bare.status);
        let _ = std::fs::remove_dir_all(root);
    }
    /// A STEP model past the 3D preview limit is not drawn, but its faces are
    /// listed and can be named, and the pane says why.
    #[test]
    fn a_model_too_large_to_draw_still_lists_its_faces() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("faces.stl");
        std::fs::write(&path, step_faces_text()).unwrap();
        let read = |drawn| {
            super::super::home::read_display_surface_within(&path, 1.0, true, drawn).unwrap()
        };
        let small = read(10);
        assert!(!small.drawn);
        assert_eq!(small.faces.as_ref().unwrap().summaries.len(), 4);
        assert!(read(100_000).drawn);
        let (mut app, _root) = step_pipe("step-too-large");
        app.preview_drawn = false;
        app.navigate(Route::Setup(0));
        assert!(app.display_mesh().is_none(), "drawn anyway");
        let ctx = context();
        // The 3D view says why; Name faces… still lists the faces (#147).
        app.open_geometry_dialog(super::super::geometry_dialogs::GeometryDialog::Faces, None);
        for size in SIZES {
            frame_at(&mut app, &ctx, size, vec![]);
            let output = frame_at(&mut app, &ctx, size, vec![]);
            let tree = output.platform_output.accesskit_update.clone().unwrap();
            let description = tree.nodes.iter().find_map(|(_, node)| {
                (node.label() == Some("Surface camera"))
                    .then(|| node.description().map(String::from))
                    .flatten()
            });
            assert!(
                description
                    .as_deref()
                    .is_some_and(|d| d.starts_with("3D preview left out: the model has ")),
                "{size:?}: {description:?}"
            );
            let names = labels(output);
            assert!(
                names.iter().any(|n| n == "Region for face 1: outlet"),
                "{size:?}: {names:?}"
            );
        }
    }
    #[test]
    fn faces_are_listed_and_renamed_by_keyboard_and_names_are_saved() {
        let (mut app, root) = step_pipe("step-face-names");
        assert_eq!(app.face_names, ["outlet", "inlet", "wall", "wall"]);
        app.navigate(Route::Setup(0));
        app.open_geometry_dialog(super::super::geometry_dialogs::GeometryDialog::Faces, None);
        let ctx = context();
        for size in SIZES {
            frame_at(&mut app, &ctx, size, vec![]);
            let names = labels(frame_at(&mut app, &ctx, size, vec![]));
            for expected in [
                "Region for face 1: outlet",
                "Region for face 2: inlet",
                "Region for face 3: wall",
                "Region for face 4: wall",
                "New region name",
                "Add region name",
            ] {
                assert!(
                    names.iter().any(|n| n == expected),
                    "{size:?}: {expected} in {names:?}"
                );
            }
            // Each face's combo carries the face's description.
            let tree = frame_at(&mut app, &ctx, size, vec![])
                .platform_output
                .accesskit_update
                .unwrap();
            let description = tree.nodes.iter().find_map(|(_, node)| {
                (node.label() == Some("Region for face 1: outlet"))
                    .then(|| node.description().map(String::from))
                    .flatten()
            });
            assert!(
                description
                    .as_deref()
                    .is_some_and(|d| d.starts_with("Face 1: planar, area ")),
                "{size:?}: {description:?}"
            );
            // Each face has a short name; where it is and which way it faces
            // are in its description and tooltip, not in the list.
            assert!(
                names.iter().any(|n| n == "Face 1, planar, 78.0 mm²"),
                "{names:?}"
            );
            assert!(
                names
                    .iter()
                    .any(|n| n.starts_with("Face 3, curved, ") && n.ends_with(" mm²")),
                "{names:?}"
            );
            assert!(
                !names.iter().any(|n| n.contains("centre (")),
                "no long face prose in the list: {names:?}"
            );
            let description = tree.nodes.iter().find_map(|(_, node)| {
                (node.label() == Some("Face 1, planar, 78.0 mm²"))
                    .then(|| node.description().map(String::from))
                    .flatten()
            });
            assert!(
                description
                    .as_deref()
                    .is_some_and(|d| d
                        .contains("mm², centre (0.00, 0.00, 30.00) mm, normal (0.00, 0.00, 1.00)")),
                "{size:?}: {description:?}"
            );
        }
        // Keyboard: a face's region combo opens with Enter and a choice
        // renames the face; the region list follows.
        assert!(tab_to(&mut app, &ctx, "Region for face 4: wall"));
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        frame(&mut app, &ctx, vec![]);
        // The first arrow press focuses the popup's first item, inlet.
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::ArrowDown, egui::Modifiers::NONE)],
        );
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        frame(&mut app, &ctx, vec![]);
        assert_ne!(
            app.face_names[3], "wall",
            "the keyboard choice renamed face 4"
        );
        let label = focus_label(frame(&mut app, &ctx, vec![])).unwrap();
        assert_eq!(label, format!("Region for face 4: {}", app.face_names[3]));
        // A custom name: typed, added, then offered for every face.
        assert!(tab_to(&mut app, &ctx, "New region name"));
        frame(&mut app, &ctx, vec![egui::Event::Text("bend".into())]);
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.face_name_choices, ["bend"], "{}", app.status);
        assert_eq!(
            focus_label(frame(&mut app, &ctx, vec![])).as_deref(),
            Some("New region name")
        );
        app.set_face_name(3, "bend");
        assert_eq!(
            app.regions.as_deref(),
            Some(&["outlet", "inlet", "wall", "bend"].map(String::from)[..])
        );
        app.domain.enabled = true;
        app.domain.set_internal(true);
        assert_eq!(
            app.domain.setup.internal.as_ref().unwrap().boundaries["bend"],
            Boundary::Wall {}
        );
        // An invalid name is refused with the reason.
        app.new_face_name = "two words".into();
        assert!(tab_to(&mut app, &ctx, "Add region name"));
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        frame(&mut app, &ctx, vec![]);
        assert!(
            app.status.contains("must start with a letter"),
            "{}",
            app.status
        );
        assert_eq!(app.face_name_choices, ["bend"]);
        // The names are saved with the document and come back with it.
        let path = root.join("pipe.flc");
        app.save_document(path.clone()).unwrap();
        drain(&mut app);
        let mut reopened = Workspace::default();
        reopened.open_document(path, false).unwrap();
        assert_eq!(reopened.face_names, ["outlet", "inlet", "wall", "bend"]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_step_preview_without_face_tags_is_one_surface() {
        // An unnamed solid cannot be told apart into faces.
        let (mut app, root) = super::super::home::tests::fixture_with(
            "step-untagged",
            "solid\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 0.04 0 0\nvertex 0 0.003 0\nendloop\nendfacet\nendsolid\n",
            1.0,
        );
        app.case = "case".into();
        app.finish_preview(true);
        drain(&mut app);
        assert!(app.preview_ready(), "{} {}", app.status, app.detail);
        assert_eq!(app.regions.as_deref(), Some(&[][..]));
        assert!(app.step_faces.is_none());
        assert!(app
            .unnamed_regions_text()
            .contains("could not be told apart"));
        app.domain.enabled = true;
        app.domain.set_internal(true);
        let blocker = app.creation_blocker().unwrap();
        assert!(blocker.contains("named boundary regions"), "{blocker}");
        app.domain.set_internal(false);
        assert!(app.domain.setup.internal.is_none());
        let _ = std::fs::remove_dir_all(root);
    }

    /// #147: Geometry has no task pane. Its row says the model's unit
    /// system, file, dimensions and regions; the 3D view describes it in
    /// the study's length unit; and its menu, by keyboard, reaches Model
    /// unit…, whose choice previews the model again at that size.
    #[test]
    fn geometry_is_described_by_its_row_and_view_and_walked_by_its_menu_at_both_sizes() {
        use super::super::geometry_dialogs::{MODEL_UNIT_FIELD, MODEL_UNIT_ITEM};
        use super::super::stage_layout_tests::{press, tree_row_to};
        use super::super::study_tree::Branch;
        let (_dir, stl, mut app) = pipe();
        app.finish_geometry_pick(Ok(Some(stl)));
        app.accept_import();
        drain(&mut app);
        app.navigate(Route::Setup(0));
        let ctx = context();
        for size in SIZES {
            frame_at(&mut app, &ctx, size, vec![]);
            let tree = frame_at(&mut app, &ctx, size, vec![])
                .platform_output
                .accesskit_update
                .unwrap();
            let descriptions: Vec<&str> = tree
                .nodes
                .iter()
                .filter_map(|(_, n)| n.description())
                .collect();
            // The 3D view: dimensions in the study's unit, never metres.
            assert!(
                descriptions
                    .iter()
                    .any(|d| d.contains("dimensions in mm: 10.000 × 10.000 × 30.000.")),
                "{size:?}: {descriptions:?}"
            );
            assert!(
                !descriptions.iter().any(|d| d.contains("metres")),
                "{descriptions:?}"
            );
            let names = labels(frame_at(&mut app, &ctx, size, vec![]));
            assert!(
                !names.iter().any(|n| n.contains("[m]") || n.contains(" m)")),
                "{size:?}: a metre label with a mm model: {names:?}"
            );
            // No task pane: none of its controls is drawn.
            for gone in [
                "Import geometry…",
                "Change length units…",
                "Preview geometry and dimensions",
            ] {
                assert!(
                    !names.iter().any(|n| n == gone),
                    "{size:?}: {gone} in {names:?}"
                );
            }
            assert!(
                !names.iter().any(|n| n.starts_with("Model units")),
                "{names:?}"
            );
        }
        let about = app.branch_description(Branch::Geometry);
        for expected in [
            "mm · fluid.stl",
            "Dimensions: 10.00 × 10.00 × 30.00 mm",
            "Boundary regions: pipe_in, main_out, bore",
        ] {
            assert!(about.contains(expected), "{expected} in {about}");
        }
        // Keyboard: the Geometry row's menu (Shift+F10), Model unit…, cm.
        for size in SIZES {
            assert!(tree_row_to(&mut app, &ctx, size, "Geometry"), "{size:?}");
            press(&mut app, &ctx, size, egui::Key::F10, egui::Modifiers::SHIFT);
            frame_at(&mut app, &ctx, size, vec![]);
            let focus = |app: &mut Workspace| focus_label(frame_at(app, &ctx, size, vec![]));
            assert_eq!(
                focus(&mut app).as_deref(),
                Some("Import geometry…"),
                "{size:?}"
            );
            press(
                &mut app,
                &ctx,
                size,
                egui::Key::ArrowDown,
                egui::Modifiers::NONE,
            );
            assert_eq!(
                focus(&mut app).as_deref(),
                Some(MODEL_UNIT_ITEM),
                "{size:?}"
            );
            press(
                &mut app,
                &ctx,
                size,
                egui::Key::Enter,
                egui::Modifiers::NONE,
            );
            assert!(app.unit_dialog.is_some(), "{size:?}: {}", app.status);
            frame_at(&mut app, &ctx, size, vec![]);
            let unit = focus(&mut app).unwrap_or_default();
            assert!(unit.starts_with(MODEL_UNIT_FIELD), "{size:?}: {unit}");
            // The dialog shows the size the chosen unit gives.
            app.unit_dialog.as_mut().unwrap().scale = 0.01;
            let names = labels(frame_at(&mut app, &ctx, size, vec![]));
            assert!(
                names
                    .iter()
                    .any(|n| n == "Dimensions: 100.00 × 100.00 × 300.00 mm"),
                "{size:?}: {names:?}"
            );
            assert!(super::super::stage_layout_tests::tab_to_at(
                &mut app, &ctx, size, "Apply"
            ));
            press(
                &mut app,
                &ctx,
                size,
                egui::Key::Enter,
                egui::Modifiers::NONE,
            );
            assert!(app.unit_dialog.is_none());
            assert_eq!(app.scale, 0.01);
            drain(&mut app);
            let (lo, hi) = app.preview_mesh.as_ref().unwrap().bounding_box();
            assert!((hi[2] - lo[2] - 0.3).abs() < 1e-5);
            assert!(app
                .branch_description(Branch::Geometry)
                .contains("Dimensions: 100.00 × 100.00 × 300.00 mm"));
            // Focus is back on the Geometry row.
            let mut landed = None;
            for _ in 0..5 {
                landed = focus(&mut app);
            }
            assert_eq!(landed.as_deref(), Some("Geometry"), "{size:?}");
            app.set_model_scale(DEFAULT_SCALE);
            drain(&mut app);
        }
    }

    #[test]
    fn focus_returns_to_import_geometry_after_the_chooser() {
        let ctx = context();
        let mut app = Workspace {
            case: "case".into(),
            ..Default::default()
        };
        app.navigate(Route::Setup(0));
        frame(&mut app, &ctx, vec![]);
        // The Ribbon's Import geometry (the Geometry menu's runs the same).
        assert!(tab_to(&mut app, &ctx, "Import geometry"));
        // Stand in for the native chooser that Enter starts on this control.
        let (sender, receiver) = std::sync::mpsc::channel();
        app.geometry_pick = Some(receiver);
        assert!(!app.case_editable(), "the chooser is a worker lock");
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![]);
        sender.send(Ok(None)).unwrap();
        frame(&mut app, &ctx, vec![]);
        assert!(app.geometry_pick.is_none());
        let mut label = None;
        for _ in 0..4 {
            label = focus_label(frame(&mut app, &ctx, vec![]));
        }
        assert_eq!(label.as_deref(), Some("Import geometry"));
        assert!(
            app.geometry.is_empty(),
            "a cancelled chooser changes nothing"
        );
    }

    #[test]
    fn internal_flow_boundaries_say_where_the_regions_came_from() {
        let (_dir, stl, mut app) = pipe();
        app.finish_geometry_pick(Ok(Some(stl)));
        app.accept_import();
        drain(&mut app);
        app.domain.enabled = true;
        app.domain.set_internal(true);
        app.navigate(Route::Setup(2));
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let names = labels(frame(&mut app, &ctx, vec![]));
        assert!(
            names
                .iter()
                .any(|n| n.starts_with("Regions named in Geometry: pipe_in, main_out, bore.")),
            "{names:?}"
        );
        assert!(tab_to(
            &mut app,
            &ctx,
            "Boundary type for pipe_in: Velocity inlet"
        ));
        assert!(tab_to(
            &mut app,
            &ctx,
            "Boundary type for main_out: Pressure outlet"
        ));
        assert!(tab_to(
            &mut app,
            &ctx,
            "Boundary type for bore: No-slip wall"
        ));
    }

    #[test]
    fn an_imported_stl_survives_save_and_reopen() {
        let (dir, stl, mut app) = pipe();
        app.finish_geometry_pick(Ok(Some(stl)));
        app.accept_import();
        drain(&mut app);
        assert!(app.preview_ready(), "{}", app.status);
        let path = dir.path().join("pipe.flc");
        app.save_document(path.clone()).unwrap();
        drain(&mut app);
        assert!(path.is_file(), "{}", app.status);
        let mut reopened = Workspace::default();
        reopened.open_document(path, false).unwrap();
        assert!(reopened.geometry.ends_with(".stl"), "{}", reopened.geometry);
        reopened.preview_geometry();
        assert!(reopened.job.is_none(), "an STL never reaches the converter");
        drain(&mut reopened);
        assert!(
            reopened.preview_ready(),
            "{} {}",
            reopened.status,
            reopened.detail
        );
        assert_eq!(
            reopened.regions.as_deref(),
            Some(&REGIONS.map(String::from)[..])
        );
    }

    /// Review of #147, finding 10: Import geometry runs its real path: the
    /// chooser on its worker (here a test's in place of the native one),
    /// then the chosen STL's unit dialog; a cancelled choice changes
    /// nothing and a failed one says so.
    #[test]
    fn import_geometry_asks_the_chooser_on_its_worker_and_takes_its_answer() {
        let (_dir, stl, mut app) = pipe();
        let ctx = egui::Context::default();
        let wait = |app: &mut Workspace| {
            for _ in 0..2000 {
                app.poll_geometry_pick();
                if app.geometry_pick.is_none() {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            panic!("the chooser never answered");
        };
        let answer = stl.clone();
        app.geometry_chooser = std::sync::Arc::new(move |_| Ok(Some(answer.clone())));
        app.import_geometry(&ctx);
        assert!(app.geometry_pick.is_some(), "the chooser runs on a worker");
        assert!(!app.case_editable(), "the chooser is a worker lock");
        wait(&mut app);
        let dialog = app.unit_dialog.as_ref().expect("an STL asks its unit");
        assert_eq!(dialog.path, stl.to_string_lossy());
        app.unit_dialog = None;
        app.geometry_chooser = std::sync::Arc::new(|_| Ok(None));
        app.import_geometry(&ctx);
        wait(&mut app);
        assert!(app.unit_dialog.is_none() && app.geometry.is_empty());
        app.geometry_chooser = std::sync::Arc::new(|_| Err("no portal".into()));
        app.import_geometry(&ctx);
        wait(&mut app);
        assert_eq!(
            app.status,
            "File chooser unavailable: no portal. Retry Import geometry…."
        );
        app.geometry_chooser = std::sync::Arc::new(|_| panic!("chooser crashed"));
        app.import_geometry(&ctx);
        wait(&mut app);
        assert!(
            app.status.contains("native chooser failed"),
            "{}",
            app.status
        );
    }

    /// Save `app` to `path` and open it again in a new Workspace, then let
    /// the opened document settle as a frame would: no tool runs.
    fn save_and_reopen(app: &mut Workspace, path: &std::path::Path) -> Workspace {
        app.save_document(path.to_path_buf()).unwrap();
        drain(app);
        assert!(path.is_file(), "{}", app.status);
        let mut reopened = Workspace::default();
        reopened.open_document(path.to_path_buf(), false).unwrap();
        reopened.auto_load_results(&egui::Context::default());
        assert!(
            reopened.job.is_none(),
            "opening runs no tool: {}",
            reopened.status
        );
        drain(&mut reopened);
        reopened
    }

    /// Rewrite the saved document's manifest at `path`.
    fn rewrite_manifest(path: &std::path::Path, change: impl Fn(&mut serde_json::Value)) {
        let db = rusqlite::Connection::open(path).unwrap();
        let bytes: Vec<u8> = db
            .query_row("SELECT data FROM manifest", [], |r| r.get(0))
            .unwrap();
        let mut metadata: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        change(&mut metadata);
        db.execute(
            "UPDATE manifest SET data=?1",
            [serde_json::to_vec(&metadata).unwrap()],
        )
        .unwrap();
    }

    /// #147, #129: a reopened STEP study lists its faces, their regions and
    /// its Geometry pieces from the face-tagged preview kept in the
    /// document, with no tool run; the hidden set comes back too.
    #[test]
    fn a_reopened_step_study_lists_its_faces_and_pieces_with_no_tool_run() {
        use fluidcraft::geometry_tree::Key;
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _root) = step_pipe_in(dir.path(), "reopen-faces");
        app.domain.enabled = true;
        app.domain.set_internal(true);
        app.face_selection.toggle(2);
        assert!(app.assign_selected_faces("bore"));
        app.set_piece_visible(&Key::Region("bore".into()), false);
        let names = app.face_names.clone();
        let path = dir.path().join("faces.flc");
        let reopened = save_and_reopen(&mut app, &path);
        let saved = fluidcraft::document::Document::open(&path, Default::default()).unwrap();
        assert!(saved
            .manifest()
            .assets
            .contains_key(fluidcraft::geometry_preview::ASSET));
        assert!(fluidcraft::geometry_preview::Record::from_value(
            &saved.manifest().view[fluidcraft::geometry_preview::VIEW_KEY]
        )
        .is_some());
        assert!(
            reopened.preview_ready(),
            "{} {}",
            reopened.status,
            reopened.detail
        );
        assert_eq!(reopened.step_faces.as_ref().map(|f| f.faces.len()), Some(4));
        assert_eq!(reopened.face_names, names);
        assert!(reopened
            .geometry_pieces()
            .iter()
            .any(|p| p.key == Key::Region("bore".into())));
        assert!(!reopened.piece_visible(&Key::Region("bore".into())));
        assert_eq!(
            reopened.shown_faces().iter().filter(|s| !**s).count(),
            1,
            "the hidden region's face stays out of the view and picking"
        );
        // Saved again and reopened, it is still there (the preview is kept).
        let mut reopened = reopened;
        let again = save_and_reopen(&mut reopened, &path);
        assert_eq!(again.step_faces.as_ref().map(|f| f.faces.len()), Some(4));
    }

    /// A document saved before #147 has no preview: it opens as it did,
    /// runs nothing and asks for a preview; a preview whose source or bytes
    /// no longer match the record is not used.
    #[test]
    fn an_older_or_mismatched_step_document_opens_and_runs_no_tool() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _root) = step_pipe_in(dir.path(), "older-faces");
        let path = dir.path().join("older.flc");
        app.save_document(path.clone()).unwrap();
        drain(&mut app);
        let pristine = std::fs::read(&path).unwrap();
        let older = |m: &mut serde_json::Value| {
            m["assets"]
                .as_object_mut()
                .unwrap()
                .remove(fluidcraft::geometry_preview::ASSET);
            m["view"]
                .as_object_mut()
                .unwrap()
                .remove(fluidcraft::geometry_preview::VIEW_KEY);
        };
        let mismatched = |m: &mut serde_json::Value| {
            m["view"][fluidcraft::geometry_preview::VIEW_KEY]["source"] =
                serde_json::json!("0".repeat(64));
        };
        let variants: [&dyn Fn(&mut serde_json::Value); 2] = [&older, &mismatched];
        for change in variants {
            std::fs::write(&path, &pristine).unwrap();
            rewrite_manifest(&path, change);
            let mut reopened = Workspace::default();
            reopened.open_document(path.clone(), false).unwrap();
            reopened.auto_load_results(&egui::Context::default());
            assert!(reopened.job.is_none(), "{}", reopened.status);
            drain(&mut reopened);
            assert!(!reopened.preview_ready(), "{path:?}");
            assert!(reopened.step_faces.is_none());
            assert!(reopened.geometry.ends_with(".step"));
            assert!(
                matches!(
                    reopened.view_surface(),
                    super::super::home::ViewSurface::Said(text) if text == crate::MODEL_NOT_PREVIEWED
                ),
                "{path:?}"
            );
            // Saved again, it keeps no preview that does not match.
            reopened.save_document(path.clone()).unwrap();
            drain(&mut reopened);
            let saved = fluidcraft::document::Document::open(&path, Default::default()).unwrap();
            assert!(!saved
                .manifest()
                .assets
                .contains_key(fluidcraft::geometry_preview::ASSET));
        }
    }

    /// The saved document at `path`: whether it keeps a face-tagged preview
    /// asset, and whether its view has a preview record.
    fn saved_preview(path: &std::path::Path) -> (bool, bool) {
        use fluidcraft::geometry_preview::{ASSET, VIEW_KEY};
        let saved = fluidcraft::document::Document::open(path, Default::default()).unwrap();
        (
            saved.manifest().assets.contains_key(ASSET),
            !saved.manifest().view[VIEW_KEY].is_null(),
        )
    }

    /// Review of #147, finding 1: a STEP study's face-tagged preview never
    /// reaches another document. Close, New, a new study without a model
    /// and a study opened without a saved document each leave it behind,
    /// so the next Save keeps no `preview/faces.stl` and no record.
    #[test]
    fn a_closed_or_replaced_step_study_leaves_no_preview_in_the_next_document() {
        use super::super::documents::Action;
        let ctx = egui::Context::default();
        for how in ["Close", "New", "New case", "Open study"] {
            let dir = tempfile::tempdir().unwrap();
            let (mut app, _root) = step_pipe_in(dir.path(), "leak");
            // The STEP study itself keeps its preview.
            let own = dir.path().join("own.flc");
            app.save_document(own.clone()).unwrap();
            drain(&mut app);
            assert_eq!(saved_preview(&own), (true, true), "{how}");
            let path = match how {
                "Close" | "New" => {
                    let action = if how == "Close" {
                        Action::CloseDocument
                    } else {
                        Action::New
                    };
                    app.perform_document_action(action, &ctx);
                    dir.path().join("unrelated.flc")
                }
                "New case" => {
                    app.start_new_study(super::super::home::NewStudy {
                        model: String::new(),
                        name: "Other".into(),
                        location: dir.path().to_string_lossy().into_owned(),
                    });
                    dir.path().join("Other/Other.flc")
                }
                _ => {
                    let (study, root) =
                        fluidcraft::study::Study::create(dir.path(), "Bare").unwrap();
                    let case = study.case_folder(&root);
                    std::fs::create_dir_all(&case).unwrap();
                    app.open_recent_study(case.to_string_lossy().into_owned());
                    assert!(app.documents.error.is_empty(), "{}", app.documents.error);
                    root.join("Bare.flc")
                }
            };
            assert!(app.geometry.is_empty(), "{how}: {}", app.geometry);
            app.save_document(path.clone()).unwrap();
            drain(&mut app);
            assert!(
                app.documents.error.is_empty(),
                "{how}: {}",
                app.documents.error
            );
            assert_eq!(saved_preview(&path), (false, false), "{how}");
        }
    }

    /// The preview is kept only for the model it was made from: with the
    /// model replaced behind it (no preview run since), Save keeps none.
    #[test]
    fn a_preview_is_kept_only_for_the_source_it_was_made_from() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, root) = step_pipe_in(dir.path(), "other-source");
        let other = root.join("other.step");
        std::fs::write(&other, b"another model").unwrap();
        app.geometry = other.to_string_lossy().into_owned();
        let path = dir.path().join("other.flc");
        app.save_document(path.clone()).unwrap();
        drain(&mut app);
        assert_eq!(saved_preview(&path), (false, false));
    }

    /// #185: putting back a kept preview whose read fails (the model file
    /// changed again during it) keeps neither the stored preview nor the
    /// opened one nor the source digest; a failed read of a new preview
    /// leaves them as they are.
    #[test]
    fn a_failed_restore_keeps_no_preview() {
        for restoring in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let (mut app, _root) = step_pipe_in(dir.path(), "restore-fails");
            assert!(app.preview_store.is_some());
            let digest = app.source_digest.clone();
            let (send, receive) = std::sync::mpsc::channel();
            app.reading_preview = true;
            app.restoring_preview = restoring;
            app.preview_read = Some(receive);
            send.send(Err("the model file changed".into())).unwrap();
            app.poll_preview();
            assert_eq!(app.preview_store.is_none(), restoring, "{restoring}");
            assert!(app.opened_preview.is_none(), "{restoring}");
            if restoring {
                assert_eq!(app.source_digest, None);
            } else {
                assert_eq!(app.source_digest, digest);
            }
            assert!(!app.restoring_preview);
            assert!(
                app.status.starts_with("Preview unavailable"),
                "{}",
                app.status
            );
        }
    }

    /// Review of #209: the read that puts back a kept preview is marked as
    /// a restore by the code that starts it (a preview read with a kept
    /// digest), and no other read is: each case starts from the opposite
    /// mark, so a read that left it alone fails here.
    #[test]
    fn a_read_is_a_restore_only_when_it_puts_back_a_kept_preview() {
        for (preview, kept, restoring) in [
            (true, true, true),
            (true, false, false),
            (false, true, false),
            (false, false, false),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let (mut app, root) = step_pipe_in(dir.path(), "restore-mark");
            let digest = kept.then(|| "a kept preview's digest".to_string());
            app.restoring_preview = !restoring;
            app.reading_preview = preview;
            let path = if preview {
                root.join("pipe.step")
            } else {
                root.clone()
            };
            app.read_surface_background(path, preview, app.scale, digest);
            assert_eq!(
                app.restoring_preview, restoring,
                "preview {preview}, kept {kept}"
            );
            drain(&mut app);
            assert!(!app.restoring_preview, "taken when the read ends");
        }
    }

    /// Review of #147 (round 2), finding 4: the model file is overwritten
    /// in place (same path) after its preview, and nothing is previewed
    /// since. Save keeps the new bytes as the source and neither the old
    /// face-tagged preview nor its record; so does a capture.
    #[test]
    fn a_model_file_changed_in_place_saves_no_preview() {
        use fluidcraft::document::Document;
        for how in ["Save", "Capture", "Checked"] {
            let dir = tempfile::tempdir().unwrap();
            let (mut app, _root) = step_pipe_in(dir.path(), "in-place");
            assert!(app.kept_store().is_some(), "{how}");
            std::fs::write(&app.geometry, b"another model, same path").unwrap();
            // Once the file's check finds the change, nothing keeps the
            // preview; before it, the save checks the source it writes.
            if how == "Checked" {
                super::super::home::tests::wait_for_source_check(&mut app);
                assert!(app.kept_store().is_none());
            }
            let path = dir.path().join("in-place.flc");
            if how != "Capture" {
                app.save_document(path.clone()).unwrap();
                drain(&mut app);
            } else {
                app.sync_document(true).unwrap();
                let doc = app.documents.document.as_mut().unwrap();
                doc.save(&path).unwrap();
            }
            assert_eq!(saved_preview(&path), (false, false), "{how}");
            let saved = Document::open(&path, Default::default()).unwrap();
            let name = super::super::documents::stored_source(&saved.manifest().assets, "source/")
                .unwrap()
                .0;
            let mut bytes = Vec::new();
            saved.read_asset(&name, &mut bytes).unwrap();
            assert_eq!(bytes, b"another model, same path", "{how}");
        }
    }

    /// Review of #147, finding 6: a stored preview that is damaged, missing
    /// or too large is not used. Opening runs no tool and shows the model
    /// as not previewed; the next Save drops the asset and leaves the
    /// source byte-identical.
    #[test]
    fn a_damaged_missing_or_oversized_stored_preview_is_not_used() {
        use fluidcraft::document::{AssetKind, Document};
        use fluidcraft::geometry_preview::{Record, ASSET, VIEW_KEY};
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _root) = step_pipe_in(dir.path(), "damaged");
        let path = dir.path().join("damaged.flc");
        app.save_document(path.clone()).unwrap();
        drain(&mut app);
        let pristine = std::fs::read(&path).unwrap();
        let read = |name: &str| {
            let doc = Document::open(&path, Default::default()).unwrap();
            let mut bytes = Vec::new();
            doc.read_asset(name, &mut bytes).unwrap();
            bytes
        };
        let source_name = super::super::documents::stored_source(
            &Document::open(&path, Default::default())
                .unwrap()
                .manifest()
                .assets,
            "source/",
        )
        .unwrap()
        .0;
        let source = read(&source_name);
        let preview = read(ASSET);
        // Replace the preview asset with `bytes`; `rehash` writes a record
        // that matches them (self-consistent damage), else the record stays.
        let damage = |bytes: Option<&[u8]>, rehash: bool| {
            std::fs::write(&path, &pristine).unwrap();
            let mut doc = Document::open(&path, Default::default()).unwrap();
            match bytes {
                Some(bytes) => doc.add_reader(ASSET, AssetKind::View, bytes).unwrap(),
                None => assert!(doc.delete_asset(ASSET)),
            }
            if let (Some(bytes), true) = (bytes, rehash) {
                let mut view = doc.manifest().view.clone();
                view[VIEW_KEY] = Record::of(&source, bytes).value();
                doc.set_view(view);
            }
            doc.save(&path).unwrap();
        };
        let truncated = &preview[..preview.len() / 2];
        let changed = preview
            .iter()
            .map(|b| b.to_ascii_uppercase())
            .collect::<Vec<_>>();
        let cases: [(&str, Option<&[u8]>, bool); 6] = [
            ("changed bytes, record unchanged", Some(&changed), false),
            ("empty, record matching", Some(b""), true),
            ("truncated, record matching", Some(truncated), true),
            (
                "garbage, record matching",
                Some(b"\x00\xffnot an stl\x01"),
                true,
            ),
            ("84 zero bytes, record matching", Some(&[0; 84]), true),
            ("record with no asset", None, false),
        ];
        for (case, bytes, rehash) in cases {
            damage(bytes, rehash);
            let mut reopened = Workspace::default();
            reopened.open_document(path.clone(), false).unwrap();
            reopened.auto_load_results(&egui::Context::default());
            assert!(reopened.job.is_none(), "{case}: {}", reopened.status);
            drain(&mut reopened);
            assert!(reopened.step_faces.is_none(), "{case}");
            assert!(!reopened.preview_ready(), "{case}");
            reopened.save_document(path.clone()).unwrap();
            drain(&mut reopened);
            assert_eq!(saved_preview(&path), (false, false), "{case}");
            assert_eq!(
                read(&source_name),
                source,
                "{case}: the source is untouched"
            );
        }
        // An asset over the face file limit is not read at all.
        std::fs::write(&path, &pristine).unwrap();
        let doc = Document::open(&path, Default::default()).unwrap();
        let geometry = dir.path().join("source.step");
        std::fs::write(&geometry, &source).unwrap();
        assert!(super::super::documents::stored_preview_within(
            &doc,
            &geometry,
            preview.len() as u64
        )
        .is_some());
        assert!(super::super::documents::stored_preview_within(
            &doc,
            &geometry,
            preview.len() as u64 - 1
        )
        .is_none());
    }

    /// A reopened STL study is read again at once: reading a file runs no
    /// tool.
    #[test]
    fn a_reopened_stl_study_shows_its_model_and_regions_at_once() {
        let (dir, stl, mut app) = pipe();
        app.finish_geometry_pick(Ok(Some(stl)));
        app.accept_import();
        drain(&mut app);
        let reopened = save_and_reopen(&mut app, &dir.path().join("stl.flc"));
        assert!(reopened.preview_ready(), "{}", reopened.status);
        assert_eq!(
            reopened.regions.as_deref(),
            Some(&REGIONS.map(String::from)[..])
        );
    }

    #[test]
    fn solve_stage_names_the_openfoam_it_will_use() {
        let mut app = Workspace::default();
        app.prefs.openfoam_bashrc = "/opt/openfoam14/etc/bashrc".into();
        assert_eq!(
            app.openfoam_install(),
            fluidcraft::launch::Install::Preferred("/opt/openfoam14/etc/bashrc".into())
        );
        app.navigate(Route::Setup(4));
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let names = labels(frame(&mut app, &ctx, vec![]));
        assert!(
            names
                .iter()
                .any(|n| n == "OpenFOAM: Using /opt/openfoam14/etc/bashrc (from Preferences)"),
            "{names:?}"
        );
    }

    fn fake_openfoam(root: &std::path::Path) -> std::path::PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let home = root.join("OpenFOAM-14");
        let bin = home.join("platforms/bin");
        std::fs::create_dir_all(&bin).unwrap();
        let tool = bin.join("blockMesh");
        std::fs::write(&tool, "#!/bin/sh\nsleep 0.3\necho 'foamVersion : 14'\n").unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::create_dir_all(home.join("etc")).unwrap();
        let bashrc = home.join("etc/bashrc");
        std::fs::write(
            &bashrc,
            format!(
                "export WM_PROJECT_DIR={}\nexport PATH={}:$PATH\n",
                home.display(),
                bin.display()
            ),
        )
        .unwrap();
        bashrc
    }

    /// A bashrc that exports a multi-line variable holding a fake secret, as
    /// bash functions and `module` exports are, then waits until the file
    /// `go` in `root` exists, so loading lasts until the test has seen it.
    /// The wait gives up after 600 s, so a test that never writes `go` ends.
    fn fake_openfoam_with_secret(root: &std::path::Path) -> std::path::PathBuf {
        let bashrc = fake_openfoam(root);
        let mut text = std::fs::read_to_string(&bashrc).unwrap();
        text.push_str(&format!(
            "export FLUIDCRAFT_TEST_TOKEN='line one\n{SECRET}\nline three'\n\
             n=0; while [ ! -e '{}' ] && [ $n -lt 60000 ]; do sleep 0.01; n=$((n+1)); done\n",
            root.join("go").display()
        ));
        std::fs::write(&bashrc, text).unwrap();
        bashrc
    }
    const SECRET: &str = "fake-secret-0d1e";

    #[test]
    fn the_loaded_environment_never_reaches_the_status_or_the_tree() {
        let root = tempfile::tempdir().unwrap();
        let mut app = Workspace::default();
        app.prefs.openfoam_bashrc = fake_openfoam_with_secret(root.path())
            .to_string_lossy()
            .into_owned();
        app.allow_openfoam_environment();
        let ctx = context();
        app.start(Command::Check);
        let mut seen = Vec::new();
        // Waits for the job, however long a busy machine takes to run it, but
        // fails rather than hangs if it never ends.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(600);
        let go = root.path().join("go");
        while app.job.is_some() {
            assert!(
                std::time::Instant::now() < deadline,
                "the check job was still running after 600 s; last status: {:?}",
                app.status
            );
            app.announce_progress();
            seen.push(app.status.clone());
            seen.extend(labels(frame(&mut app, &ctx, vec![])));
            // Loading goes on until its status has been seen.
            if !go.exists()
                && seen
                    .iter()
                    .any(|s| s == "Loading the OpenFOAM environment…")
            {
                std::fs::write(&go, "").unwrap();
            }
            let outcome = app.job.as_mut().and_then(Job::poll);
            app.lifecycle(&ctx, outcome);
        }
        seen.push(app.status.clone());
        seen.push(app.detail.clone());
        seen.extend(labels(frame(&mut app, &ctx, vec![])));
        assert!(app.status.contains("completed"), "{}", app.status);
        assert!(
            seen.iter()
                .any(|s| s == "Loading the OpenFOAM environment…"),
            "{seen:?}"
        );
        let leaked: Vec<_> = seen
            .iter()
            .filter(|s| s.contains(SECRET) || s.contains("WM_PROJECT_DIR="))
            .collect();
        assert!(leaked.is_empty(), "{leaked:?}");
        assert!(!seen.iter().any(|s| s.contains("see terminal")), "{seen:?}");
    }

    /// Loading the OpenFOAM environment takes a moment; the next step must not
    /// replace its announcement before a screen reader speaks it, and the
    /// operation itself must not wait for the announcement.
    #[test]
    fn a_short_step_stays_announced_and_the_operation_is_not_slowed() {
        use std::time::{Duration, Instant};
        let root = tempfile::tempdir().unwrap();
        let bashrc = fake_openfoam(root.path());
        let tool = root.path().join("OpenFOAM-14/platforms/bin/blockMesh");
        std::fs::write(&tool, "#!/bin/sh\nsleep 2.5\necho 'foamVersion : 14'\n").unwrap();
        let mut app = Workspace::default();
        app.prefs.openfoam_bashrc = bashrc.to_string_lossy().into_owned();
        app.allow_openfoam_environment();
        let started = Instant::now();
        app.start(Command::Check);
        let mut shown: Vec<(String, Instant)> = Vec::new();
        let mut tool_started = None;
        let deadline = started + Duration::from_secs(20);
        while app.job.is_some() {
            app.announce_progress();
            if shown.last().map(|(s, _)| s) != Some(&app.status) {
                shown.push((app.status.clone(), Instant::now()));
            }
            if tool_started.is_none()
                && app
                    .job
                    .as_ref()
                    .map(Job::progress)
                    .and_then(|p| p.step)
                    .as_deref()
                    == Some("blockMesh")
            {
                tool_started = Some(started.elapsed());
            }
            let outcome = app.job.as_mut().and_then(Job::poll);
            app.lifecycle(&egui::Context::default(), outcome);
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        let texts: Vec<&str> = shown.iter().map(|(s, _)| s.as_str()).collect();
        let loading = texts
            .iter()
            .position(|s| *s == "Loading the OpenFOAM environment…")
            .unwrap_or_else(|| panic!("{texts:?}"));
        let (next, at) = &shown[loading + 1];
        assert!(next.contains("Running blockMesh…"), "{texts:?}");
        let held = at.duration_since(shown[loading].1);
        assert!(
            held >= Duration::from_millis(1400),
            "held {held:?}: {texts:?}"
        );
        // The tool started straight after the environment loaded.
        let tool_started = tool_started.expect("blockMesh ran");
        assert!(
            tool_started < Duration::from_millis(1000),
            "{tool_started:?}"
        );
        assert!(app.status.contains("completed"), "{}", app.status);
    }

    #[test]
    fn about_reports_the_selected_openfoam() {
        use super::super::menu_bar::{MenuCommand, Probe};
        let root = tempfile::tempdir().unwrap();
        let bashrc = fake_openfoam(root.path());
        // This install's blockMesh reports release 77.
        let tool = root.path().join("OpenFOAM-14/platforms/bin/blockMesh");
        std::fs::write(&tool, "#!/bin/sh\necho 'foamVersion : 77'\n").unwrap();
        let mut app = Workspace::default();
        app.prefs.openfoam_bashrc = bashrc.to_string_lossy().into_owned();
        app.allow_openfoam_environment();
        let ctx = context();
        app.run_menu_command(MenuCommand::About, &ctx);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !matches!(app.menu_bar.openfoam, Probe::Done(_)) {
            frame(&mut app, &ctx, vec![]);
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let names = labels(frame(&mut app, &ctx, vec![]));
        assert!(
            names.iter().any(|n| n.starts_with("OpenFOAM: 77 (")),
            "{names:?}"
        );
    }

    #[test]
    fn the_openfoam_lookup_runs_once_per_preferences_value() {
        let mut app = Workspace::default();
        app.prefs.openfoam_bashrc = "/opt/openfoam14/etc/bashrc".into();
        app.navigate(Route::Setup(4));
        let ctx = context();
        for _ in 0..5 {
            frame(&mut app, &ctx, vec![]);
        }
        assert_eq!(app.openfoam.lookups(), 1);
        app.prefs.openfoam_bashrc = "/opt/openfoam13/etc/bashrc".into();
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.openfoam.lookups(), 2);
        assert_eq!(
            app.openfoam_install(),
            fluidcraft::launch::Install::Preferred("/opt/openfoam13/etc/bashrc".into())
        );
    }

    #[test]
    fn operations_use_the_preferred_openfoam_and_announce_each_step() {
        let root = tempfile::tempdir().unwrap();
        let mut app = Workspace::default();
        app.prefs.openfoam_bashrc = fake_openfoam(root.path()).to_string_lossy().into_owned();
        app.allow_openfoam_environment();
        app.start(Command::Check);
        assert!(app.job.is_some(), "{}", app.status);
        let mut announced = Vec::new();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while app.job.is_some() {
            app.announce_progress();
            if announced.last() != Some(&app.status) {
                announced.push(app.status.clone());
            }
            let outcome = app.job.as_mut().and_then(Job::poll);
            app.lifecycle(&egui::Context::default(), outcome);
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        // blockMesh (0.3 s) ends before the environment's announcement has
        // had its minimum time, so the outcome names it.
        assert!(
            announced.iter().any(|s| s == "Running blockMesh…")
                || app.status.ends_with("(last step: blockMesh)"),
            "{announced:?} {}",
            app.status
        );
        assert!(app.status.contains("completed"), "{}", app.status);
        // A missing preferred file fails the operation and says where to fix it.
        app.prefs.openfoam_bashrc = root
            .path()
            .join("none/etc/bashrc")
            .to_string_lossy()
            .into_owned();
        app.start(Command::Check);
        drain(&mut app);
        assert!(
            app.status.contains("Preferences → OpenFOAM"),
            "{}",
            app.status
        );
    }

    /// Mesh and a short solve of an imported fluid region, serial then
    /// parallel, through the app's own job path and its Preferences →
    /// OpenFOAM setting:
    ///
    /// FLUIDCRAFT_OPENFOAM_BASHRC=<OpenFOAM-14>/etc/bashrc cargo test --release \
    ///   --features gui-tests --bin fluidcraft-gui openfoam_ -- --ignored --nocapture
    ///
    /// FLUIDCRAFT_PIPE_STL (default: a generated 10 × 30 mm cylinder) is a
    /// named-region STL in millimetres; FLUIDCRAFT_PIPE_CELL (m, default
    /// 0.001), FLUIDCRAFT_PIPE_END_TIME (s, default 0.02) and
    /// FLUIDCRAFT_PIPE_RANKS (default 2) set the run.
    #[test]
    #[ignore = "requires OpenFOAM 14 via FLUIDCRAFT_OPENFOAM_BASHRC"]
    fn openfoam_imported_fluid_region_meshes_and_solves_through_the_app() {
        let env = |name: &str| std::env::var(name).ok();
        let bashrc = env("FLUIDCRAFT_OPENFOAM_BASHRC").expect("FLUIDCRAFT_OPENFOAM_BASHRC");
        let cell: f64 = env("FLUIDCRAFT_PIPE_CELL").map_or(0.001, |v| v.parse().unwrap());
        let end: f64 = env("FLUIDCRAFT_PIPE_END_TIME").map_or(0.02, |v| v.parse().unwrap());
        let ranks: usize = env("FLUIDCRAFT_PIPE_RANKS").map_or(2, |v| v.parse().unwrap());
        for ranks in [1, ranks] {
            let (dir, generated, mut app) = pipe();
            let stl = env("FLUIDCRAFT_PIPE_STL").map_or(generated, Into::into);
            app.prefs.openfoam_bashrc = bashrc.clone();
            app.allow_openfoam_environment();
            app.prefs.default_ranks = ranks;
            app.ranks = ranks;
            app.finish_geometry_pick(Ok(Some(stl)));
            app.accept_import();
            drain(&mut app);
            assert_eq!(
                app.regions.as_ref().map(Vec::len),
                Some(3),
                "{}",
                app.status
            );
            app.domain.enabled = true;
            app.domain.set_internal(true);
            app.domain.setup.internal.as_mut().unwrap().cell_size = cell;
            assert_eq!(app.creation_blocker(), None);
            app.start(app.create_command());
            drain(&mut app);
            assert!(
                app.status.contains("completed"),
                "{} {}",
                app.status,
                app.detail
            );
            let case = std::path::PathBuf::from(&app.case);
            // Short run for the test only: the generated endTime is three flow-throughs.
            let control = std::fs::read_to_string(case.join("system/controlDict")).unwrap();
            let control: String = control
                .lines()
                .map(|l| {
                    if l.trim_start().starts_with("endTime ") {
                        format!("endTime {end};")
                    } else {
                        l.into()
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
            std::fs::write(case.join("system/controlDict"), control).unwrap();
            let started = std::time::Instant::now();
            app.start(Command::Mesh { path: case.clone() });
            drain(&mut app);
            assert!(
                app.status.contains("completed"),
                "{} {}",
                app.status,
                app.detail
            );
            let boundary =
                std::fs::read_to_string(case.join("constant/polyMesh/boundary")).unwrap();
            for region in app.regions.clone().unwrap() {
                assert!(boundary.contains(&region), "{region} patch");
            }
            println!("ranks={ranks} mesh {:.1}s", started.elapsed().as_secs_f64());
            let started = std::time::Instant::now();
            app.start(app.solve_command());
            drain(&mut app);
            assert!(
                app.status.starts_with("Solve completed"),
                "{} {}",
                app.status,
                app.detail
            );
            println!(
                "ranks={ranks} solve {:.1}s: {}",
                started.elapsed().as_secs_f64(),
                app.status
            );
            let report = std::fs::read_to_string(case.join("fluidcraft-run.json")).unwrap();
            assert!(report.contains("\"completed\""), "{report}");
            assert!(report.contains(&format!("\"ranks\": {ranks}")), "{report}");
            // Results opens the solved case.
            app.navigate(Route::Setup(5));
            assert_eq!(app.route(), Route::Setup(5));
            assert_eq!(app.result_case(), app.case);
            drop(dir);
        }
    }
}
