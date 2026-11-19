//! Geometry stage: Import geometry… (STEP or STL) into the current case, its
//! model units, its dimensions and its boundary regions (#87).
use super::*;
use fluidcraft::geometry::SourceKind;

/// Model units offered on import, with the scale to metres. Millimetres
/// first: most CAD files are in millimetres.
pub(super) const UNITS: [(&str, &str, f32); 4] = [
    ("Millimetres (mm)", "mm", 0.001),
    ("Centimetres (cm)", "cm", 0.01),
    ("Metres (m)", "m", 1.0),
    ("Inches (in)", "in", 0.0254),
];
pub(super) const DEFAULT_SCALE: f32 = 0.001;

/// The units entry for `scale`, if it is one of [`UNITS`].
pub(super) fn units_for(scale: f32) -> Option<(&'static str, &'static str, f32)> {
    UNITS
        .into_iter()
        .find(|(_, _, s)| s.to_bits() == scale.to_bits())
}

/// Dimensions of a preview in metres, as shown: in the model units, then metres.
pub(super) fn dimensions_text(size_m: [f32; 3], scale: f32) -> String {
    let (unit, factor) = units_for(scale).map_or(("m", 1.0), |(_, unit, s)| (unit, s));
    let model = size_m.map(|v| v / factor);
    let text = |v: [f32; 3], digits: usize| v.map(|x| format!("{x:.digits$}")).join(" × ");
    if unit == "m" {
        format!("Dimensions: {} m", text(model, 4))
    } else {
        format!(
            "Dimensions: {} {unit} ({} m)",
            text(model, 2),
            text(size_m, 4)
        )
    }
}

impl Workspace {
    /// Geometry stage → Import geometry…: choose a STEP or STL file.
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
        match std::thread::Builder::new()
            .name("geometry-picker".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map(|runtime| {
                            runtime
                                .block_on(dialog.pick_file())
                                .map(|file| file.path().to_owned())
                        })
                        .map_err(|error| error.to_string())
                }))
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
        if let Err(error) = SourceKind::of(&path) {
            self.status = format!("Cannot import: {error}");
            return;
        }
        let Ok(path) = path.into_os_string().into_string() else {
            self.status = "This path is not valid UTF-8; the geometry was not changed.".into();
            return;
        };
        if self.geometry.is_empty() {
            // A first import starts in millimetres; a replacement keeps the units.
            self.scale = DEFAULT_SCALE;
        }
        self.geometry = path;
        self.regions = None;
        self.preview_geometry();
    }

    /// Model units: changing them previews the geometry again at the new scale.
    fn units_ui(&mut self, ui: &mut egui::Ui) {
        let mut items: Vec<String> = UNITS.iter().map(|(l, _, _)| l.to_string()).collect();
        let mut current = match units_for(self.scale) {
            Some((label, _, _)) => label.to_string(),
            None => {
                let custom = format!("Custom scale ×{}", self.scale);
                items.push(custom.clone());
                custom
            }
        };
        if accessibility::combo(ui, "Model units", &mut current, &items) {
            if let Some((_, _, scale)) = UNITS.iter().find(|(l, _, _)| *l == current) {
                if scale.to_bits() != self.scale.to_bits() {
                    self.scale = *scale;
                    if !self.geometry.is_empty() {
                        self.preview_geometry();
                    }
                }
            }
        }
    }

    pub(super) fn geometry_stage(&mut self, ui: &mut egui::Ui) {
        ui.label("Import a STEP model or an STL surface into this case. An STL with one named solid per region (for example inlet, outlet, wall) gives internal flow its boundary regions.");
        if ui.button("Import geometry…").clicked() {
            self.import_geometry(ui.ctx());
        }
        if self.geometry.is_empty() {
            ui.label("No geometry: the case is a generated box (External flow).");
            return;
        }
        let name = std::path::Path::new(&self.geometry)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        ui.label(format!("Geometry: {name}"));
        self.units_ui(ui);
        if let (true, Some(mesh)) = (self.preview_ready(), &self.preview_mesh) {
            let (lo, hi) = mesh.bounding_box();
            ui.label(dimensions_text(
                std::array::from_fn(|i| hi[i] - lo[i]),
                self.scale,
            ));
        } else if self.preview_read.is_some() || self.job.is_some() {
            ui.label("Reading the geometry…");
        }
        match &self.regions {
            Some(regions) if !regions.is_empty() => {
                ui.label(format!(
                    "Boundary regions: {}. For internal flow, choose Flow mode → Internal flow on the Domain stage; the regions fill its boundary table.",
                    regions.join(", ")
                ));
            }
            Some(_) => {
                ui.label(self.unnamed_regions_text());
            }
            None => {}
        }
        if ui.button("Preview geometry and dimensions").clicked() {
            self.preview_geometry();
        }
    }

    fn unnamed_regions_text(&self) -> &'static str {
        match SourceKind::of(std::path::Path::new(&self.geometry)) {
            Ok(SourceKind::Step) => "Boundary regions: none. A STEP model is imported as one surface. Internal flow needs named regions (for example inlet, outlet, wall): export the fluid region as an ASCII STL with one solid per region and import that. Naming or splitting faces in Fluidcraft is not available yet. External flow uses the surface as a wall.",
            _ => "Boundary regions: none named. This STL is one surface. Internal flow needs an ASCII STL with one named solid per region (for example inlet, outlet, wall). External flow uses the surface as a wall.",
        }
    }

    /// What blocks creating an internal-flow case from the imported geometry.
    pub(super) fn internal_flow_blocker(&self) -> Option<String> {
        let flow = self.domain.setup.internal.as_ref()?;
        if self.geometry.is_empty() {
            return Some("Internal flow needs a fluid region: Import geometry… a named-region STL on this stage.".into());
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
                    .map(|e| format!("{e} (Boundaries stage)"))
            }
            _ => Some("Internal flow needs named boundary regions, and this geometry has none. Import an ASCII STL with one solid per region.".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_default_to_millimetres_and_show_both_scales() {
        assert_eq!(UNITS[0].1, "mm");
        assert_eq!(units_for(DEFAULT_SCALE).unwrap().1, "mm");
        assert_eq!(units_for(0.0254).unwrap().1, "in");
        assert_eq!(units_for(0.5), None);
        assert_eq!(
            dimensions_text([0.0777, 0.01, 0.2127], 0.001),
            "Dimensions: 77.70 × 10.00 × 212.70 mm (0.0777 × 0.0100 × 0.2127 m)"
        );
        assert_eq!(
            dimensions_text([1.0, 2.0, 0.5], 1.0),
            "Dimensions: 1.0000 × 2.0000 × 0.5000 m"
        );
        // An unlisted scale shows metres only.
        assert_eq!(
            dimensions_text([1.0, 2.0, 0.5], 0.5),
            "Dimensions: 1.0000 × 2.0000 × 0.5000 m"
        );
    }
}

#[cfg(all(test, feature = "gui-tests"))]
mod gui_tests {
    use super::super::home::tests::{drain, fixture};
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
        // A replacement keeps the chosen units.
        app.scale = 0.0254;
        app.finish_geometry_pick(Ok(Some(stl)));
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

    #[test]
    fn regions_fill_the_internal_flow_table_with_guessed_editable_types() {
        let (_dir, stl, mut app) = pipe();
        app.domain.enabled = true;
        app.finish_geometry_pick(Ok(Some(stl)));
        drain(&mut app);
        app.domain.set_internal(true);
        let flow = app.domain.setup.internal.clone().unwrap();
        assert_eq!(
            flow.boundaries.into_iter().collect::<Vec<_>>(),
            [
                ("bore".into(), Boundary::Wall {}),
                ("main_out".into(), Boundary::PressureOutlet { pressure: 0. }),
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
        drain(&mut app);
        assert_eq!(app.creation_blocker(), None);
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

    #[test]
    fn step_geometry_is_one_region_and_internal_flow_says_regions_are_needed() {
        let (mut app, _root) = fixture("step-regions");
        app.case = "case".into();
        app.finish_preview(true);
        drain(&mut app);
        assert!(app.preview_ready(), "{} {}", app.status, app.detail);
        assert_eq!(app.regions.as_deref(), Some(&[][..]));
        assert!(app.status.contains("no named regions"), "{}", app.status);
        assert!(app
            .unnamed_regions_text()
            .contains("STEP model is imported as one surface"));
        app.domain.enabled = true;
        app.domain.set_internal(true);
        let blocker = app.creation_blocker().unwrap();
        assert!(blocker.contains("named boundary regions"), "{blocker}");
        // External flow still uses the STEP surface as a wall.
        app.domain.set_internal(false);
        assert!(app.domain.setup.internal.is_none());
    }

    #[test]
    fn geometry_stage_controls_are_named_and_keyboard_reachable_at_both_sizes() {
        let (_dir, stl, mut app) = pipe();
        app.finish_geometry_pick(Ok(Some(stl)));
        drain(&mut app);
        app.navigate(Route::Setup(0));
        let ctx = context();
        for size in SIZES {
            frame_at(&mut app, &ctx, size, vec![]);
            let names = labels(frame_at(&mut app, &ctx, size, vec![]));
            for expected in [
                "Import geometry…",
                "Geometry: fluid.stl",
                "Model units: Millimetres (mm)",
                "Dimensions: 10.00 × 10.00 × 30.00 mm (0.0100 × 0.0100 × 0.0300 m)",
            ] {
                assert!(
                    names.iter().any(|n| n == expected),
                    "{size:?}: {expected} in {names:?}"
                );
            }
            assert!(
                names
                    .iter()
                    .any(|n| n.starts_with("Boundary regions: pipe_in, main_out, bore.")),
                "{names:?}"
            );
        }
        // Keyboard: Tab reaches Import geometry… and the units combo, and a
        // keyboard choice of units previews the geometry again at that scale.
        assert!(tab_to(&mut app, &ctx, "Import geometry…"));
        assert!(tab_to(&mut app, &ctx, "Model units: Millimetres (mm)"));
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        frame(&mut app, &ctx, vec![]);
        for _ in 0..2 {
            frame(
                &mut app,
                &ctx,
                vec![key(egui::Key::ArrowDown, egui::Modifiers::NONE)],
            );
        }
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        frame(&mut app, &ctx, vec![]);
        assert_ne!(
            app.scale, DEFAULT_SCALE,
            "a keyboard choice changed the units"
        );
        drain(&mut app);
        let label = focus_label(frame(&mut app, &ctx, vec![])).unwrap();
        assert!(label.starts_with("Model units: "), "{label}");
        let (_, unit, scale) = units_for(app.scale).unwrap();
        assert!((size(&app)[2] - 30. * scale).abs() < 1e-5, "{unit}");
        let names = labels(frame(&mut app, &ctx, vec![]));
        assert!(
            names
                .iter()
                .any(|n| n.starts_with("Dimensions: 10.00 × 10.00 × 30.00 ")
                    || n == "Dimensions: 10.0000 × 10.0000 × 30.0000 m"),
            "{names:?}"
        );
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
        assert!(tab_to(&mut app, &ctx, "Import geometry…"));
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
        assert_eq!(label.as_deref(), Some("Import geometry…"));
        assert!(
            app.geometry.is_empty(),
            "a cancelled chooser changes nothing"
        );
    }

    #[test]
    fn internal_flow_boundaries_say_where_the_regions_came_from() {
        let (_dir, stl, mut app) = pipe();
        app.finish_geometry_pick(Ok(Some(stl)));
        drain(&mut app);
        app.domain.enabled = true;
        app.domain.set_internal(true);
        app.navigate(Route::Setup(4));
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let names = labels(frame(&mut app, &ctx, vec![]));
        assert!(
            names
                .iter()
                .any(|n| n
                    .starts_with("Regions from the imported geometry: pipe_in, main_out, bore.")),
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

    #[test]
    fn solve_stage_names_the_openfoam_it_will_use() {
        let mut app = Workspace::default();
        app.prefs.openfoam_bashrc = "/opt/openfoam14/etc/bashrc".into();
        assert_eq!(
            app.openfoam_install(),
            fluidcraft::launch::Install::Preferred("/opt/openfoam14/etc/bashrc".into())
        );
        app.navigate(Route::Setup(5));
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
    /// bash functions and `module` exports are, then takes a moment.
    fn fake_openfoam_with_secret(root: &std::path::Path) -> std::path::PathBuf {
        let bashrc = fake_openfoam(root);
        let mut text = std::fs::read_to_string(&bashrc).unwrap();
        text.push_str(&format!(
            "export FLUIDCRAFT_TEST_TOKEN='line one\n{SECRET}\nline three'\nsleep 0.3\n"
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
        let ctx = context();
        app.start(Command::Check);
        let mut seen = Vec::new();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while app.job.is_some() {
            app.announce_progress();
            seen.push(app.status.clone());
            seen.extend(labels(frame(&mut app, &ctx, vec![])));
            let outcome = app.job.as_mut().and_then(Job::poll);
            app.lifecycle(&ctx, outcome);
            assert!(std::time::Instant::now() < deadline);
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
        app.navigate(Route::Setup(5));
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
        assert!(
            announced.iter().any(|s| s == "Running blockMesh…"),
            "{announced:?}"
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
            app.prefs.default_ranks = ranks;
            app.ranks = ranks;
            app.finish_geometry_pick(Ok(Some(stl)));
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
            app.navigate(Route::Setup(6));
            assert_eq!(app.route(), Route::Setup(6));
            assert_eq!(app.result_case(), app.case);
            drop(dir);
        }
    }
}
