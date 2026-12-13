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

impl Workspace {
    /// The boundary regions of a STEP model's named faces: each name once,
    /// in the order of its first face.
    pub(super) fn face_regions(&self) -> Vec<String> {
        fluidcraft::step_faces::region_names(&self.face_names)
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

    /// Import geometry… (the Geometry menu or the Ribbon):
    /// choose a STEP or STL file.
    pub(super) fn import_geometry(&mut self, ctx: &egui::Context) {
        if !self.case_editable() {
            return;
        }
        let start = std::path::Path::new(&self.geometry)
            .parent()
            .and_then(|p| p.to_str())
            .filter(|p| !p.is_empty())
            .or_else(|| self.browse_start());
        let ask = crate::file_chooser::Ask::new(crate::file_chooser::Kind::Open)
            .title("Import geometry (STEP or STL)")
            .filter("STEP or STL", &["step", "stp", "stl", "STEP", "STP", "STL"])
            .directory(start);
        let pick = self.files.ask(ask, "geometry-picker", ctx, |answer| answer);
        self.geometry_pick = Some(pick);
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
            let converter =
                fluidcraft::geometry::locate_solidcraft(self.converter.as_deref()).ok()?;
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

    /// Internal flow meshes one fluid body: a model of several (#39) is
    /// refused, naming them, until the fluid body can be chosen. None for
    /// one body, or for External flow, which meshes around the model.
    pub(super) fn bodies_blocker(&self) -> Option<String> {
        let bodies = self.body_count();
        if !self.domain.internal() || bodies < 2 {
            return None;
        }
        let names: Vec<String> = (self.geometry_pieces().into_iter())
            .filter(|p| matches!(p.key, fluidcraft::geometry_tree::Key::Part(_)))
            .map(|p| p.label)
            .collect();
        Some(format!(
            "The model has {bodies} bodies ({}): Internal flow meshes one fluid body, and choosing it comes in a later version. Import the fluid region on its own to generate the mesh and solve.",
            names.join(", ")
        ))
    }

    /// What keeps Internal flow from creating its case. `conditions`: also
    /// the boundary conditions' own rules (case creation); Geometry's
    /// completion leaves those to the Boundary conditions branch, so Solve's
    /// list says them once.
    pub(super) fn internal_flow_blocker(&self, conditions: bool) -> Option<String> {
        let flow = self.domain.setup.internal.as_ref()?;
        if self.geometry.is_empty() {
            return Some("Internal flow needs a fluid region: Import geometry… a STEP model or a named-region STL in Geometry.".into());
        }
        if !self.preview_ready() {
            return None; // Preview first, said by the caller.
        }
        if let Some(why) = self.bodies_blocker() {
            return Some(why);
        }
        match &self.regions {
            Some(regions) if !regions.is_empty() => {
                let names: Vec<&str> = regions.iter().map(String::as_str).collect();
                if !conditions && flow.validate().is_err() {
                    return None;
                }
                flow.validate()
                    .and_then(|()| flow.validate_region_names(&names))
                    .err()
                    .map(|e| format!("{e} (in Boundary conditions)"))
            }
            _ => Some("Internal flow needs named boundary regions, and this geometry has none. Import a STEP model and name its faces, or an ASCII STL with one solid per region.".into()),
        }
    }

    /// A hint that the Internal flow fluid region looks like a solid part
    /// rather than a fluid volume (#297). Its closed preview surface has a
    /// through-hole or a handle — Euler characteristic χ < 2, genus ≥ 1 —
    /// while one fluid body is a sphere (χ = 2). Internal flow meshes the
    /// body's interior as fluid, so importing a solid part would fill its
    /// walls. A heuristic, not a verdict: a toroidal fluid domain is
    /// legitimate, and a wall solid without a through-hole (χ = 2) is not
    /// caught. None unless Internal flow has a previewed surface with χ < 2.
    pub(super) fn solid_part_warning(&self) -> Option<String> {
        if !self.domain.internal() {
            return None;
        }
        let mesh = self.preview_mesh.as_ref()?;
        let chi = fluidcraft::geometry::euler_characteristic(mesh)?;
        if chi >= 2 {
            return None;
        }
        let genus = (2 - chi) / 2;
        Some(format!(
            "The fluid region's surface has a through-hole (genus {genus}), so it looks like a solid part rather than a fluid volume. Internal flow meshes its interior as fluid — if this is a part, import the fluid volume instead."
        ))
    }

    /// Hints that the previewed Internal flow fluid region looks like a
    /// solid part (#297): a warning in the Messages bar, not a block.
    pub(super) fn hint_solid_part(&mut self) {
        if let Some(warning) = self.solid_part_warning() {
            self.output
                .push(crate::output_bar::Kind::Warning, warning, Some(GEOMETRY));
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
        let dir = crate::test_dirs::tempdir().unwrap();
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

    /// A closed genus-1 surface (a square torus), triangulated: χ = 0. It
    /// stands in for a solid part with a through-hole, which Internal flow
    /// would otherwise mesh as a fluid volume (#297).
    pub(in super::super) fn torus_mesh() -> fluidcraft::geometry::StlMesh {
        use fluidcraft::geometry::{StlMesh, StlTriangle};
        let n = 8usize;
        let r = 2.0_f32;
        let at = |i: usize, j: usize| -> [f32; 3] {
            let a = std::f32::consts::TAU * (i % n) as f32 / n as f32;
            let b = std::f32::consts::TAU * (j % n) as f32 / n as f32;
            [
                (r + 0.5 * b.cos()) * a.cos(),
                (r + 0.5 * b.cos()) * a.sin(),
                0.5 * b.sin(),
            ]
        };
        let mut triangles = Vec::new();
        for i in 0..n {
            for j in 0..n {
                let (v00, v10, v11, v01) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
                for [v0, v1, v2] in [[v00, v10, v11], [v00, v11, v01]] {
                    triangles.push(StlTriangle {
                        normal: [0.0, 0.0, 1.0],
                        v0,
                        v1,
                        v2,
                    });
                }
            }
        }
        StlMesh { triangles }
    }

    /// A tetrahedron: the simplest closed surface, χ = 2 (a sphere), as a
    /// fluid volume is.
    fn tetra_mesh() -> fluidcraft::geometry::StlMesh {
        use fluidcraft::geometry::{StlMesh, StlTriangle};
        let v = [
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [-1.0, -1.0, -1.0],
        ];
        let triangles = [[0, 1, 2], [0, 3, 1], [0, 2, 3], [1, 3, 2]]
            .into_iter()
            .map(|[a, b, c]| StlTriangle {
                normal: [0.0, 0.0, 1.0],
                v0: v[a],
                v1: v[b],
                v2: v[c],
            })
            .collect();
        StlMesh { triangles }
    }

    #[test]
    fn solid_part_warning_flags_a_region_with_a_through_hole() {
        let mut app = Workspace::default();
        app.domain.enabled = true;
        app.domain.set_internal(true);
        app.preview_mesh = Some(torus_mesh());
        let warning = app.solid_part_warning().expect("warned");
        assert!(warning.contains("through-hole"), "{warning}");
        assert!(warning.contains("genus 1"), "{warning}");
        assert!(warning.contains("solid part"), "{warning}");
    }

    #[test]
    fn solid_part_warning_is_silent_for_a_fluid_volume() {
        let mut app = Workspace::default();
        app.domain.enabled = true;
        app.domain.set_internal(true);
        // A capped cylinder / tetrahedron is a sphere topologically: χ = 2.
        app.preview_mesh = Some(tetra_mesh());
        assert!(app.solid_part_warning().is_none());
    }

    #[test]
    fn solid_part_warning_is_silent_for_external_flow() {
        // External flow meshes around the model, so a through-hole is fine.
        let app = Workspace {
            preview_mesh: Some(torus_mesh()),
            ..Workspace::default()
        };
        assert!(app.solid_part_warning().is_none());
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
        use fluidcraft::units::{TemperatureUnit as T, UnitSystem as S};
        // (#315) The length system is length only; the temperature is the
        // Startup temperature when chosen, else the length's companion:
        // foot and inch °F, the metric systems °C.
        for (unit, startup, startup_temp, system, temperature, scale, said) in [
            (
                INCH,
                S::Millimetre,
                None,
                S::Inch,
                T::Fahrenheit,
                0.001,
                "Unit system: inch, from the length unit part.step states (in).",
            ),
            (
                INCH,
                S::Inch,
                Some(T::Celsius),
                S::Inch,
                T::Celsius,
                0.001,
                "Unit system: inch, from the length unit part.step states (in).",
            ),
            // The converter writes these files' numbers as they are, in
            // inches.
            (
                "fixture:inch-complex",
                S::Millimetre,
                None,
                S::Inch,
                T::Fahrenheit,
                0.0254,
                "Unit system: inch, from the length unit part.step states (in).",
            ),
            (
                "fixture:inch-name-only",
                S::Millimetre,
                None,
                S::Inch,
                T::Fahrenheit,
                0.0254,
                "Unit system: inch, from the length unit part.step states (in).",
            ),
            (
                METRE,
                S::Foot,
                None,
                S::Metre,
                T::Celsius,
                0.001,
                "Unit system: metre, from the length unit part.step states (m).",
            ),
            (
                MM,
                S::Inch,
                None,
                S::Millimetre,
                T::Celsius,
                0.001,
                "Unit system: mm, from the length unit part.step states (mm).",
            ),
            // A unit stated that is no Unit system: the Startup length
            // units, the model at its true size all the same.
            (
                "fixture:micrometre",
                S::Inch,
                None,
                S::Inch,
                T::Fahrenheit,
                0.001,
                "Unit system: inch, the Startup length units: part.step states its length unit as micrometre, which Fluidcraft does not offer.",
            ),
            (
                "fixture:two-contexts",
                S::Foot,
                None,
                S::Foot,
                T::Fahrenheit,
                0.001,
                "Unit system: foot, the Startup length units: part.step states several length units (mm, in).",
            ),
            (
                "",
                S::Foot,
                None,
                S::Foot,
                T::Fahrenheit,
                0.3048,
                "Unit system: foot, the Startup length units: part.step states no length unit.",
            ),
        ] {
            let dir = crate::test_dirs::tempdir().unwrap();
            let model = step_in_unit(dir.path(), "part.step", unit);
            let mut app = Workspace {
                converter: Some(fake_converter(dir.path())),
                ..Default::default()
            };
            app.prefs.startup_length_units = startup;
            app.prefs.startup_temperature_units = startup_temp;
            app.start_new_study(super::super::home::NewStudy {
                model: model.to_string_lossy().into_owned(),
                name: "Study 1".into(),
                location: dir.path().to_string_lossy().into_owned(),
                template: None,
            });
            assert_eq!(app.geometry, model.to_string_lossy(), "{said}");
            assert_eq!(app.unit_system, system, "{said}");
            assert_eq!(app.temperature, temperature, "{said}");
            assert_eq!(app.scale, scale, "{said}");
            assert!(app.status.starts_with(said), "{said} in {}", app.status);
            assert_eq!(
                app.setup_value()["unit_system"],
                serde_json::json!(system),
                "saved with the study"
            );
            assert_eq!(
                app.setup_value()["temperature_unit"],
                serde_json::json!(temperature),
                "saved with the study"
            );
            drain(&mut app);
            assert!(app.preview_ready(), "{said}: {} {}", app.status, app.detail);
            assert_eq!(app.unit_system, system, "{said}: the preview keeps it");
            assert_eq!(app.temperature, temperature, "{said}: the preview keeps it");
            // Said again after what the preview read, once.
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
        let dir = crate::test_dirs::tempdir().unwrap();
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
            let dir = crate::test_dirs::tempdir().unwrap();
            let model = step_in_unit(dir.path(), "first.step", unit);
            let mut app = Workspace {
                case: dir.path().join("case").to_string_lossy().into_owned(),
                unit_system: UnitSystem::Inch,
                converter: Some(fake_converter(dir.path())),
                ..Default::default()
            };
            app.finish_geometry_pick(Ok(Some(model.clone())));
            assert_eq!(app.geometry, model.to_string_lossy(), "{unit}");
            assert_eq!(app.unit_system, UnitSystem::Inch, "{unit}");
            assert_eq!(app.scale, scale, "{unit}");
            drain(&mut app);
        }
        let mut app = Workspace {
            case: dir.path().join("case").to_string_lossy().into_owned(),
            unit_system: UnitSystem::Inch,
            converter: Some(fake_converter(dir.path())),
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

    /// A STEP file that states its unit, imported with a converter other
    /// than the checked one, asks to check the model's dimensions, before
    /// and after its preview; with the checked one it does not (#173).
    #[test]
    fn another_converter_version_asks_to_check_the_dimensions() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let model = step_in_unit(dir.path(), "part.step", MM);
        let caution = format!(
            "Check the model's dimensions: the STEP converter is version 9.8.7, and the size of a model whose file states its unit was checked with version {}.",
            fluidcraft::step_units::CHECKED_CONVERTER
        );
        for (converter, cautioned) in [
            (fake_converter_version(dir.path(), "9.8.7"), true),
            (fake_converter(dir.path()), false),
        ] {
            let mut app = Workspace {
                case: dir.path().join("case").to_string_lossy().into_owned(),
                converter: Some(converter),
                ..Default::default()
            };
            app.finish_geometry_pick(Ok(Some(model.clone())));
            assert_eq!(
                app.status.starts_with(&caution),
                cautioned,
                "{}",
                app.status
            );
            drain(&mut app);
            assert!(app.preview_ready(), "{} {}", app.status, app.detail);
            assert_eq!(app.status.ends_with(&caution), cautioned, "{}", app.status);
            assert!(
                cautioned || !app.status.contains("Check the model's dimensions"),
                "{}",
                app.status
            );
        }
    }

    /// A replacement import that changes the model's size says so, before
    /// and after its preview; Undo puts back the model and its scale, Redo
    /// the new ones (#173).
    #[test]
    fn a_replacement_that_changes_the_size_says_so_and_undoes() {
        use fluidcraft::units::UnitSystem;
        let dir = crate::test_dirs::tempdir().unwrap();
        let old = step_in_unit(dir.path(), "old.step", "");
        let new = step_in_unit(dir.path(), "part.step", MM);
        let mut app = Workspace {
            case: dir.path().join("case").to_string_lossy().into_owned(),
            unit_system: UnitSystem::Inch,
            // The checked converter, whatever is installed: no caution.
            converter: Some(fake_converter(dir.path())),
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
        assert_eq!(app.unit_system, UnitSystem::Inch);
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
            let dir = crate::test_dirs::tempdir().unwrap();
            let model = step_in_unit(dir.path(), "inch.step", unit);
            // The real converter, found as the app finds it.
            let mut app = Workspace {
                converter: None,
                ..Default::default()
            };
            app.start_new_study(super::super::home::NewStudy {
                model: model.to_string_lossy().into_owned(),
                name: "Inch".into(),
                location: dir.path().to_string_lossy().into_owned(),
                template: None,
            });
            drain(&mut app);
            assert!(app.preview_ready(), "{} {}", app.status, app.detail);
            assert_eq!(app.unit_system, fluidcraft::units::UnitSystem::Inch);
            assert!(
                app.status
                    .ends_with("Unit system: inch, from the length unit inch.step states (in)."),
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
        use fluidcraft::units::UnitSystem;
        let (_dir, stl, mut app) = pipe();
        app.finish_geometry_pick(Ok(Some(stl.clone())));
        app.accept_import();
        drain(&mut app);
        assert_eq!(app.scale, 0.001);
        assert!(app.resize_model_with_setup(0.0254));
        drain(&mut app);
        assert_eq!(app.scale, 0.0254);
        // The same file imported again, in inches: the import dialog
        // starts at the study's length unit, still mm (#172), so inches
        // are chosen.
        app.finish_geometry_pick(Ok(Some(stl)));
        assert_eq!(app.unit_dialog.as_ref().unwrap().scale, 0.001);
        app.unit_dialog.as_mut().unwrap().scale = 0.0254;
        app.accept_import();
        drain(&mut app);
        assert_eq!(app.scale, 0.0254);
        let size_now = size(&app);
        // Import geometry is a command (#147): Undo first puts back the
        // model it replaced, at its size, then undoes the resize.
        app.undo();
        drain(&mut app);
        assert_eq!((app.scale, size(&app)), (0.0254, size_now));
        app.undo();
        drain(&mut app);
        assert_eq!(app.scale, 0.001);
        app.redo();
        drain(&mut app);
        assert_eq!(app.scale, 0.0254);
        // A resize with the model leaves the study's unit system.
        assert_eq!(app.unit_system, UnitSystem::Millimetre);
    }

    #[test]
    fn a_resize_is_not_redone_over_a_model_imported_since() {
        use fluidcraft::units::UnitSystem;
        let (_dir, stl, mut app) = pipe();
        app.finish_geometry_pick(Ok(Some(stl.clone())));
        app.accept_import();
        drain(&mut app);
        assert!(app.resize_model_with_setup(0.0254));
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
                ("main_out".into(), Boundary::pressure(0.)),
                ("pipe_in".into(), Boundary::velocity(0.1)),
            ]
        );
        // Edits survive switching away and back.
        app.domain
            .setup
            .internal
            .as_mut()
            .unwrap()
            .boundaries
            .insert("pipe_in".into(), Boundary::velocity(0.3));
        app.domain.set_internal(false);
        app.domain.set_internal(true);
        assert_eq!(
            app.domain.setup.internal.as_ref().unwrap().boundaries["pipe_in"],
            Boundary::velocity(0.3)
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
        fluidcraft::step_faces::tagged_surface(&step_faces()).to_ascii()
    }
    fn step_faces() -> Vec<fluidcraft::step_faces::FaceGroup> {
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
        faces
    }

    /// A stand-in STEP converter in a folder of its own in `dir`, for the
    /// tests that import a STEP model: they must not depend on the
    /// converter installed, if any (CI has none). It answers `--version` as
    /// the checked version ([`fluidcraft::step_units::CHECKED_CONVERTER`]),
    /// refuses a file that is not STEP, and exports the faces of
    /// [`step_faces_text`]'s cylinder for any STEP file, as the converter's
    /// face-tagged 3MF.
    pub(in super::super) fn fake_converter(dir: &std::path::Path) -> std::path::PathBuf {
        fake_converter_version(dir, fluidcraft::step_units::CHECKED_CONVERTER)
    }
    /// As [`fake_converter`], answering `--version` with `version`.
    fn fake_converter_version(dir: &std::path::Path, version: &str) -> std::path::PathBuf {
        use std::io::Write;
        let folder = dir.join(format!("stand-in converter {version}"));
        std::fs::create_dir(&folder).unwrap();
        // The model, its vertices shared between the faces that meet.
        let mut vertices: Vec<[f64; 3]> = Vec::new();
        let mut triangles = String::new();
        for (face, group) in step_faces().iter().enumerate() {
            for t in &group.triangles {
                let [a, b, c] = t.map(|v| match vertices.iter().position(|w| *w == v) {
                    Some(i) => i,
                    None => {
                        vertices.push(v);
                        vertices.len() - 1
                    }
                });
                triangles +=
                    &format!("<triangle v1=\"{a}\" v2=\"{b}\" v3=\"{c}\" ft:face=\"{face}\"/>\n");
            }
        }
        let vertices: String = vertices
            .iter()
            .map(|[x, y, z]| format!("<vertex x=\"{x}\" y=\"{y}\" z=\"{z}\"/>\n"))
            .collect();
        let model = format!(
            "<?xml version=\"1.0\"?>\n<model unit=\"millimeter\" xmlns:ft=\"x\"><resources>\n<object id=\"2\" type=\"model\" ft:faces=\"4\"><mesh>\n<vertices>\n{vertices}</vertices>\n<triangles>\n{triangles}</triangles>\n</mesh></object></resources></model>\n"
        );
        let mut zip = zip::ZipWriter::new(std::fs::File::create(folder.join("faces.3mf")).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("[Content_Types].xml", options).unwrap();
        zip.write_all(b"<Types/>").unwrap();
        zip.start_file("3D/3dmodel.model", options).unwrap();
        zip.write_all(model.as_bytes()).unwrap();
        zip.finish().unwrap();
        // `run <script> --in <step> --quiet`: the export's path is the one
        // the script names.
        let script = format!(
            r#"#!/bin/sh
case "$1" in
--version) echo "solidcraft-cli {version}"; exit 0 ;;
run) [ "$3" = --in ] || exit 9 ;;
*) exit 9 ;;
esac
head -n 1 "$4" | grep -q '^ISO-10303-21;' || {{ echo "$4 is not a STEP file" >&2; exit 1; }}
grep -q 3mf-tagged "$2" || exit 8
out=$(sed 's/.*"path":"\([^"]*\)".*/\1/' "$2")
cp "$(dirname "$0")/faces.3mf" "$out"
"#
        );
        let converter = folder.join("solidcraft-cli");
        crate::test_scripts::write(&converter, script);
        converter
    }

    pub(in super::super) fn step_pipe(name: &str) -> (Workspace, std::path::PathBuf) {
        step_pipe_in(&super::super::home::tests::kept_parent(), name)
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
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, _) = step_pipe_with(dir.path(), name, true);
        app.converter = Some(fake_converter(dir.path()));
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

    #[test]
    fn clicking_faces_selects_shift_or_ctrl_adds_and_empty_space_clears() {
        let (mut app, root) = step_pipe("face-click");
        app.domain.set_internal(true);
        app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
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

    /// Whether the view's menu is shown (its Clear selection item).
    fn menu_shown(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2) -> bool {
        labels(frame_at(app, ctx, size, vec![]))
            .iter()
            .any(|l| l == "Clear selection")
    }

    #[test]
    fn the_menu_clears_the_selection_and_focus_returns_to_the_view() {
        let (mut app, root) = step_pipe("face-menu-clear");
        app.domain.set_internal(true);
        app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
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
        app.domain.set_internal(true);
        app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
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
        app.domain.set_internal(true);
        app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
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
        // Focus is on Boundary condition…; Enter opens the dialog for the
        // selected face (#150), and Close brings focus back to the view.
        assert_eq!(
            focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref(),
            Some(super::super::boundary_conditions::BOUNDARY_CONDITION_ITEM)
        );
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, none)]);
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(
            app.boundary_dialog.as_ref().map(|d| d.faces.clone()),
            Some(vec![2]),
            "{}",
            app.status
        );
        assert!(!menu_shown(&mut app, &ctx, size));
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Escape, none)]);
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(app.boundary_dialog.is_none());
        let mut focus = None;
        for _ in 0..4 {
            focus = focus_label(frame_at(&mut app, &ctx, size, vec![]));
        }
        assert_eq!(focus.as_deref(), Some("Surface camera"));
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
        app.domain.set_internal(true);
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

    #[test]
    fn the_hint_fits_the_view() {
        let (mut app, root) = step_pipe("face-hint");
        app.domain.set_internal(true);
        app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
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
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_drawing_is_cached_and_hover_picks_only_when_the_pointer_moves() {
        let (mut app, root) = step_pipe("face-cache");
        app.domain.set_internal(true);
        app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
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
        app.domain.set_internal(true);
        app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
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
        app.domain.set_internal(true);
        app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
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
        app.domain.set_internal(true);
        app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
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
        app.domain.set_internal(true);
        app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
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
                ("inlet".into(), Boundary::velocity(0.1)),
                ("outlet".into(), Boundary::pressure(0.)),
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
        let root = crate::test_dirs::tempdir().unwrap();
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
        // The 3D view says why; Boundary condition… still lists the faces
        // (#150).
        app.domain.set_internal(true);
        app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
        app.open_boundary_dialog(None, None);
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
                names
                    .iter()
                    .any(|n| n.starts_with("Face 1, planar, ") && n.ends_with("(outlet)")),
                "{size:?}: {names:?}"
            );
        }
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
            // The menu leads with Rename (#214), then Import geometry….
            assert_eq!(focus(&mut app).as_deref(), Some("Rename"), "{size:?}");
            press(
                &mut app,
                &ctx,
                size,
                egui::Key::ArrowDown,
                egui::Modifiers::NONE,
            );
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
        // An STL's regions are named in its file: each is listed under
        // Boundary conditions with its guessed type (#150).
        let names = labels(frame(&mut app, &ctx, vec![]));
        for row in [
            "pipe_in · Velocity",
            "main_out · Pressure",
            "bore · No-slip wall",
        ] {
            assert!(names.iter().any(|n| n == row), "{row}: {names:?}");
        }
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
        app.files = crate::file_chooser::Chooser::choosing(answer);
        app.import_geometry(&ctx);
        assert!(app.geometry_pick.is_some(), "the chooser runs on a worker");
        assert!(!app.case_editable(), "the chooser is a worker lock");
        wait(&mut app);
        let dialog = app.unit_dialog.as_ref().expect("an STL asks its unit");
        assert_eq!(dialog.path, stl.to_string_lossy());
        app.unit_dialog = None;
        app.files = crate::file_chooser::Chooser::default();
        app.import_geometry(&ctx);
        wait(&mut app);
        assert!(app.unit_dialog.is_none() && app.geometry.is_empty());
        app.files = crate::file_chooser::Chooser::answering(|_| Err("no portal".into()));
        app.import_geometry(&ctx);
        wait(&mut app);
        assert_eq!(
            app.status,
            "File chooser unavailable: no portal. Retry Import geometry…."
        );
        app.files = crate::file_chooser::Chooser::answering(|_| panic!("chooser crashed"));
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
        let dir = crate::test_dirs::tempdir().unwrap();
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

    /// #258: a reopened study keeps the view it was saved with, its roll
    /// included, once its model has been read again; a model imported after
    /// that is fitted.
    #[test]
    fn a_reopened_study_keeps_its_view_once_its_model_is_read() {
        let view = |app: &Workspace| (app.yaw, app.pitch, app.roll, app.zoom, app.pan);
        let saved = (1.3, 0.2, 0.7, 2.0, egui::vec2(12.0, -8.0));
        let fitted = (0.65, 0.45, 0.0, 1.0, egui::Vec2::ZERO);
        let check = |app: &mut Workspace, path: &std::path::Path, other: &std::path::Path| {
            assert_eq!(view(app), fitted, "an imported model is fitted");
            (app.yaw, app.pitch, app.roll, app.zoom, app.pan) = saved;
            let mut reopened = save_and_reopen(app, path);
            assert!(reopened.preview_ready(), "{}", reopened.status);
            assert_eq!(view(&reopened), saved, "{}", path.display());
            // Only the first read after opening keeps the view (an STL is
            // previewed again without a tool).
            if reopened.geometry.ends_with(".stl") {
                reopened.preview_geometry();
                drain(&mut reopened);
                assert!(reopened.preview_ready(), "{}", reopened.status);
                assert_eq!(view(&reopened), fitted, "previewed again, it is fitted");
                let app = &mut reopened;
                (app.yaw, app.pitch, app.roll, app.zoom, app.pan) = saved;
            }
            reopened.finish_geometry_pick(Ok(Some(other.to_path_buf())));
            reopened.accept_import();
            drain(&mut reopened);
            assert_eq!(view(&reopened), fitted, "another model is fitted");
        };
        let (dir, stl, mut app) = pipe();
        app.finish_geometry_pick(Ok(Some(stl.clone())));
        app.accept_import();
        drain(&mut app);
        let other = dir.path().join("other.stl");
        std::fs::copy(&stl, &other).unwrap();
        check(&mut app, &dir.path().join("stl.flc"), &other);
        let (mut app, _root) = step_pipe_in(dir.path(), "reopen-view");
        check(&mut app, &dir.path().join("step.flc"), &other);
    }

    /// A document saved before #147 has no preview: it opens as it did,
    /// runs nothing and asks for a preview; a preview whose source or bytes
    /// no longer match the record is not used.
    #[test]
    fn an_older_or_mismatched_step_document_opens_and_runs_no_tool() {
        let dir = crate::test_dirs::tempdir().unwrap();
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
            let dir = crate::test_dirs::tempdir().unwrap();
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
                        template: None,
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
        let dir = crate::test_dirs::tempdir().unwrap();
        let (mut app, root) = step_pipe_in(dir.path(), "other-source");
        let other = root.join("other.step");
        std::fs::write(&other, b"another model").unwrap();
        app.geometry = other.to_string_lossy().into_owned();
        let path = dir.path().join("other.flc");
        app.save_document(path.clone()).unwrap();
        drain(&mut app);
        assert_eq!(saved_preview(&path), (false, false));
    }

    /// #41: putting back a kept preview whose read fails (the model file
    /// changed again during it) keeps neither the stored preview nor the
    /// opened one nor the source digest; a failed read of a new preview
    /// leaves them as they are.
    #[test]
    fn a_failed_restore_keeps_no_preview() {
        for restoring in [true, false] {
            let dir = crate::test_dirs::tempdir().unwrap();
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
            let dir = crate::test_dirs::tempdir().unwrap();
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
            let dir = crate::test_dirs::tempdir().unwrap();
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
        let dir = crate::test_dirs::tempdir().unwrap();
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
        let home = root.join("OpenFOAM-14");
        let bin = home.join("platforms/bin");
        std::fs::create_dir_all(&bin).unwrap();
        let tool = bin.join("blockMesh");
        crate::test_scripts::write(&tool, "#!/bin/sh\nsleep 0.3\necho 'foamVersion : 14'\n");
        std::fs::create_dir_all(home.join("etc")).unwrap();
        let bashrc = home.join("etc/bashrc");
        std::fs::write(
            &bashrc,
            format!(
                "export WM_PROJECT_DIR=\"{}\"\nexport PATH=\"{}:$PATH\"\n",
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
             n=0; while [ ! -e \"{}\" ] && [ $n -lt 60000 ]; do sleep 0.01; n=$((n+1)); done\n",
            root.join("go").display()
        ));
        std::fs::write(&bashrc, text).unwrap();
        bashrc
    }
    const SECRET: &str = "fake-secret-0d1e";

    #[test]
    fn the_loaded_environment_never_reaches_the_status_or_the_tree() {
        let root = crate::test_dirs::tempdir().unwrap();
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
        let root = crate::test_dirs::tempdir().unwrap();
        let bashrc = fake_openfoam(root.path());
        let tool = root.path().join("OpenFOAM-14/platforms/bin/blockMesh");
        crate::test_scripts::write(&tool, "#!/bin/sh\nsleep 2.5\necho 'foamVersion : 14'\n");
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
        let root = crate::test_dirs::tempdir().unwrap();
        let bashrc = fake_openfoam(root.path());
        // This install's blockMesh reports release 77.
        let tool = root.path().join("OpenFOAM-14/platforms/bin/blockMesh");
        crate::test_scripts::write(&tool, "#!/bin/sh\necho 'foamVersion : 77'\n");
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
        // Its bashrc names no website: the distribution isn't guessed from 77.
        assert!(
            names.iter().any(|n| n
                == "OpenFOAM: 77 (distribution not detected: the installation's etc/bashrc names no OpenFOAM website)"),
            "{names:?}"
        );
    }

    #[test]
    fn about_names_the_distribution_the_installation_names() {
        use super::super::menu_bar::{MenuCommand, Probe};
        for (website, label) in [
            ("Website:  https://openfoam.org", "openfoam.org"),
            ("www.openfoam.com", "openfoam.com"),
        ] {
            let root = crate::test_dirs::tempdir().unwrap();
            let bashrc = fake_openfoam(root.path());
            let text = std::fs::read_to_string(&bashrc).unwrap();
            std::fs::write(
                &bashrc,
                format!("#  \\\\    /   O peration     | {website}\n{text}"),
            )
            .unwrap();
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
            let expected = format!(
                "OpenFOAM: 14 ({label} distribution, detected from the website named in its etc/bashrc)"
            );
            assert!(names.contains(&expected), "{names:?}");
        }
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
        let root = crate::test_dirs::tempdir().unwrap();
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
        let _lock = crate::openfoam_lock::openfoam_lock();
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
