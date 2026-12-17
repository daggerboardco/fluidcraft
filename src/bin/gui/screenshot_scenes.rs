//! Screenshot scenes for reviews of GUI changes: each named scene is drawn
//! at 1280×800 (a few also at 900×600) from a fresh Workspace and context and written as a PNG into
//! the folder named by `FLUIDCRAFT_SHOTS_DIR`. Ignored by default; run with
//! `--ignored` and that variable set (see docs/gui.md).
use super::*;
use crate::geometry_import::gui_tests::step_pipe_in;
use fluidcraft::{fields::Field, internal_flow::Boundary, test_mesh, units::UnitSystem};
use std::collections::HashMap;
use std::sync::Arc;

const SIZE: egui::Vec2 = vec2(1280.0, 800.0);
/// The smallest window size the layout supports, for scenes that check it.
const SMALL: egui::Vec2 = vec2(900.0, 600.0);
/// Frames per scene: enough for every font and icon texture to be
/// uploaded and every deferred layout to settle.
const FRAMES: usize = 30;

/// One scene's context and the textures it has uploaded so far. Every
/// frame goes through [`Shot::frame`], so texture patches always have the
/// base texture they apply to.
struct Shot {
    ctx: egui::Context,
    textures: HashMap<egui::TextureId, egui::ColorImage>,
    /// The window size the scene is drawn at.
    size: egui::Vec2,
    /// The clock (egui's input time) frames are drawn at, when set: an
    /// Animation then plays only as the scene moves it on (#141).
    clock: Option<f64>,
}

impl Shot {
    fn new() -> Self {
        Self::at(SIZE)
    }

    /// A scene drawn at `size` instead of [`SIZE`].
    fn at(size: egui::Vec2) -> Self {
        Self {
            ctx: crate::stage_layout_tests::context(),
            textures: HashMap::new(),
            size,
            clock: None,
        }
    }

    fn frame(&mut self, app: &mut Workspace, events: Vec<egui::Event>) -> egui::FullOutput {
        let mut output = self.ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, self.size)),
                events,
                time: self.clock,
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        kit::test_support::textures_update(&mut self.textures, &output.textures_delta);
        output.textures_delta.clear();
        output
    }

    /// Clicks the right-most node named `name`, as the pointer would.
    fn click(&mut self, app: &mut Workspace, name: &str) {
        self.click_with(app, name, egui::PointerButton::Primary);
    }

    /// Clicks the right-most node named `name` with `button`.
    fn click_with(&mut self, app: &mut Workspace, name: &str, button: egui::PointerButton) {
        let output = self.frame(app, vec![]);
        let ppp = f64::from(output.pixels_per_point);
        let tree = output.platform_output.accesskit_update.expect("accesskit");
        let at = tree
            .nodes
            .iter()
            .filter(|(_, n)| n.label() == Some(name))
            .filter_map(|(_, n)| n.bounds())
            .max_by(|a, b| a.x0.total_cmp(&b.x0))
            .map(|b| {
                pos2(
                    ((b.x0 + b.x1) / 2. / ppp) as f32,
                    ((b.y0 + b.y1) / 2. / ppp) as f32,
                )
            })
            .unwrap_or_else(|| panic!("no node named {name}"));
        self.click_at(app, at, button);
    }

    /// Clicks at `at` with `button`, as the pointer would.
    fn click_at(&mut self, app: &mut Workspace, at: egui::Pos2, button: egui::PointerButton) {
        self.frame(app, vec![egui::Event::PointerMoved(at)]);
        for pressed in [true, false] {
            self.frame(
                app,
                vec![egui::Event::PointerButton {
                    pos: at,
                    button,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
        }
    }

    /// Sets the value of the node named `name`, as a screen reader would
    /// (a typed value, committed).
    fn set_value(&mut self, app: &mut Workspace, name: &str, value: f64) {
        let output = self.frame(app, vec![]);
        let tree = output.platform_output.accesskit_update.expect("accesskit");
        let target = (tree.nodes.iter())
            .find(|(_, n)| n.label() == Some(name) && n.role() != egui::accesskit::Role::Label)
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("no node named {name}"));
        self.frame(
            app,
            vec![egui::Event::AccessKitActionRequest(
                egui::accesskit::ActionRequest {
                    action: egui::accesskit::Action::SetValue,
                    target_tree: egui::accesskit::TreeId::ROOT,
                    target_node: target,
                    data: Some(egui::accesskit::ActionData::NumericValue(value)),
                },
            )],
        );
        self.frame(app, vec![]);
    }

    /// The bounds of the node named `name`, in points.
    fn bounds(&mut self, app: &mut Workspace, name: &str) -> Rect {
        let output = self.frame(app, vec![]);
        let ppp = f64::from(output.pixels_per_point);
        let tree = output.platform_output.accesskit_update.expect("accesskit");
        tree.nodes
            .iter()
            .find(|(_, n)| n.label() == Some(name))
            .and_then(|(_, n)| n.bounds())
            .map(|b| {
                Rect::from_min_max(
                    pos2((b.x0 / ppp) as f32, (b.y0 / ppp) as f32),
                    pos2((b.x1 / ppp) as f32, (b.y1 / ppp) as f32),
                )
            })
            .unwrap_or_else(|| panic!("no node named {name}"))
    }

    /// A primary click at `at`, then the pointer leaves the window.
    fn click_and_leave(&mut self, app: &mut Workspace, at: egui::Pos2) {
        self.frame(app, vec![egui::Event::PointerMoved(at)]);
        for pressed in [true, false] {
            self.frame(
                app,
                vec![egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
        }
        self.frame(app, vec![egui::Event::PointerGone]);
    }

    /// Presses Tab until the node named `name` has keyboard focus.
    fn tab_to(&mut self, app: &mut Workspace, name: &str) {
        let tab = crate::stage_layout_tests::key(egui::Key::Tab, egui::Modifiers::NONE);
        for _ in 0..150 {
            self.frame(app, vec![tab.clone()]);
            let output = self.frame(app, vec![]);
            if crate::stage_layout_tests::focus_label(output).as_deref() == Some(name) {
                return;
            }
        }
        panic!("Tab never reached {name}");
    }

    /// Draws `FRAMES` frames and writes the last one as
    /// `<dir>/<NN>-<name>.png` (see [`file_name`]).
    fn save(mut self, app: &mut Workspace, dir: &std::path::Path, name: &str) {
        self.snap(app, dir, name);
    }

    /// As [`Shot::save`], keeping the context for the next scene of the
    /// same app: the textures the app made in it (the 3D view's) stay its
    /// own.
    fn snap(&mut self, app: &mut Workspace, dir: &std::path::Path, name: &str) {
        let mut last = None;
        for _ in 0..FRAMES {
            last = Some(self.frame(app, vec![]));
        }
        let output = last.unwrap();
        assert!(!output.shapes.is_empty(), "{name} drew nothing");
        kit::test_support::raster(
            &self.ctx,
            output.shapes,
            output.pixels_per_point,
            Rect::from_min_size(egui::Pos2::ZERO, self.size),
            &self.textures,
        )
        .save(dir.join(file_name(name)))
        .unwrap_or_else(|e| panic!("writing {name}: {e}"));
    }
}

/// A Workspace that uses the STEP converter installed, if any, as the
/// scenes always have (a test's Workspace names none by default).
fn workspace() -> Workspace {
    Workspace {
        converter: None,
        ..Default::default()
    }
}

/// Where scenes make their studies and cases: a fixed folder outside the
/// user's home, whatever `TMPDIR` says, because the views show these paths
/// (the Study folder, the Results source line) and a screenshot must not
/// show the user's name. Screenshots are made on Linux; elsewhere the
/// system's temporary folder is used.
#[cfg(unix)]
fn shots_root() -> std::path::PathBuf {
    std::path::PathBuf::from("/tmp/fluidcraft-shots")
}
#[cfg(not(unix))]
#[allow(clippy::disallowed_methods)] // a neutral folder, not a test folder
fn shots_root() -> std::path::PathBuf {
    std::env::temp_dir().join("fluidcraft-shots")
}

/// A scene's own folder, `<shots root>/<name>`, empty when made and removed
/// when dropped (whether the scene passed or panicked). One left by a run
/// that was killed is replaced. Two runs of the same scenes at once share
/// it: run them one at a time.
struct SceneFolder(std::path::PathBuf);

impl SceneFolder {
    fn new(name: &str) -> Self {
        let root = shots_root();
        std::fs::create_dir_all(&root).unwrap_or_else(|e| panic!("{}: {e}", root.display()));
        let path = root.join(name);
        for folder in [&root, &path] {
            if let Ok(meta) = std::fs::symlink_metadata(folder) {
                assert!(
                    !meta.file_type().is_symlink(),
                    "{} is a link: remove it and run the scenes again",
                    folder.display()
                );
            }
        }
        if path.exists() {
            std::fs::remove_dir_all(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        }
        std::fs::create_dir(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        Self(path)
    }

    fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for SceneFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A saved case in `folder` with a 24 × 12 × 16 box of cells and U at
/// each of `times`: a wave moving along x.
fn saved_case(folder: &std::path::Path, times: &[&str]) -> String {
    use fluidcraft::test_mesh::Style;
    let case = folder.join("saved-case");
    std::fs::create_dir_all(&case).unwrap();
    let (n, hi) = ([24, 12, 16], [3.0, 1.5, 2.0]);
    let mesh = test_mesh::grid(n, [0.0; 3], hi);
    test_mesh::write_mesh(&case, &mesh, Style::Binary { label64: false }, false);
    for time in times {
        let t: f64 = time.parse().unwrap();
        let u: Vec<[f64; 3]> = (0..mesh.cells)
            .map(|c| {
                let (i, k) = (c % n[0], c / (n[0] * n[1]));
                let x = i as f64 / n[0] as f64;
                let z = k as f64 / n[2] as f64;
                let wave = (std::f64::consts::TAU * (x - 0.5 * t)).sin();
                [1.0 + 0.5 * wave * (1.0 - (2.0 * z - 1.0).powi(2)), 0.0, 0.0]
            })
            .collect();
        test_mesh::write_field(
            &case,
            time,
            "U",
            Style::Binary { label64: false },
            false,
            &[],
            &u,
        );
    }
    case.to_string_lossy().into_owned()
}

/// The Results view of `case`, read from disk as a user's case is, its
/// first slice cut.
fn results_read(shot: &mut Shot, case: &str) -> Workspace {
    let mut app = Workspace {
        converter: None,
        stage: SOLVE,
        home_page: false,
        case: case.to_owned(),
        ..Default::default()
    };
    shot.frame(&mut app, vec![]);
    app.select_branch(crate::study_tree::Branch::Results);
    let ctx = shot.ctx.clone();
    app.fields.auto_load(&ctx, case);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while app.fields.reading() || app.fields.section().is_none() {
        assert!(
            std::time::Instant::now() < deadline,
            "{}",
            app.fields.status
        );
        shot.frame(&mut app, vec![]);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app
}

/// The scenes' paths are neutral: the Results source line names the case
/// under the shots root, never a folder in the user's home, even when
/// `TMPDIR` is one.
#[test]
fn the_results_source_line_shows_a_neutral_folder() {
    let folder = SceneFolder::new(&format!("source-line-{}", std::process::id()));
    let case = saved_case(folder.path(), &["1"]);
    let mut shot = Shot::new();
    let mut app = results_read(&mut shot, &case);
    let shown = crate::stage_layout_tests::labels(shot.frame(&mut app, vec![]));
    let source = shown
        .iter()
        .find(|l| l.starts_with("Source simulation:"))
        .unwrap_or_else(|| panic!("no source line: {shown:?}"));
    let expected = format!(
        "Source simulation: saved case {}{}",
        shots_root().display(),
        std::path::MAIN_SEPARATOR
    );
    assert!(source.starts_with(&expected), "{source}");
    for home in ["HOME", "USERPROFILE"]
        .into_iter()
        .filter_map(std::env::var_os)
    {
        let home = home.to_string_lossy();
        assert!(
            home.len() < 2 || !source.contains(&*home),
            "{source} is in {home}"
        );
    }
    assert!(
        !source.contains(crate::test_dirs::PREFIX.trim()),
        "{source}"
    );
}

thread_local! {
    /// The scene slugs written so far this run, in order.
    static WRITTEN: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The file a scene is written to: its slug, numbered in the order the
/// scenes are written (`07-results-slice.png`), so the folder reads as a
/// walk through the app. Scenes are named by slug only: a new scene never
/// renumbers or collides with another's name in the source. A slug is
/// lower-case words joined by `-` and is used once.
fn file_name(slug: &str) -> String {
    assert!(
        !slug.is_empty()
            && slug.split('-').all(|word| {
                !word.is_empty()
                    && word
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            })
            && !slug.starts_with(|c: char| c.is_ascii_digit()),
        "a scene's slug is lower-case words joined by '-', not starting with a number: {slug:?}"
    );
    WRITTEN.with(|written| {
        let mut written = written.borrow_mut();
        assert!(
            !written.iter().any(|w| w == slug),
            "two scenes are named {slug:?}"
        );
        written.push(slug.to_owned());
        format!("{:02}-{slug}.png", written.len())
    })
}

/// A study with an imported STEP pipe as the Fluid region (internal flow),
/// on `stage`, its fixture's files inside `fixtures`.
fn pipe_on(fixtures: &std::path::Path, stage: usize, name: &str) -> Workspace {
    let (mut app, _) = step_pipe_in(fixtures, &format!("shots-{name}"));
    app.converter = None;
    app.domain.enabled = true;
    app.domain.set_internal(true);
    app.navigate(Route::Setup(stage));
    app
}

/// The STEP pipe in External flow on `stage`: a solid Body and the flow box
/// around it, both Unassigned.
fn external_on(fixtures: &std::path::Path, stage: usize, name: &str) -> Workspace {
    let (mut app, _) = step_pipe_in(fixtures, &format!("shots-{name}"));
    app.converter = None;
    app.domain.enabled = true;
    app.domain.set_internal(false);
    app.navigate(Route::Setup(stage));
    app
}

/// Results of a saved case in `fixtures`: a 3 × 1.5 × 2 m box of cells with
/// |U| rising along it, and its default slice cut. The case has a solved
/// time folder, and the user opens Results from the Design study tree, so
/// the Ribbon has switched to its Results tab as it does for any solved case.
fn results(shot: &mut Shot, fixtures: &std::path::Path) -> Workspace {
    results_of(shot, fixtures, None)
}

/// [`results`], showing `pressure`, the solver's pressure p as static gage
/// pressure (#171), instead of |U| when given: kinematic values times the
/// case's water density.
fn results_of(shot: &mut Shot, fixtures: &std::path::Path, pressure: Option<f64>) -> Workspace {
    let case = fixtures.join("saved-case");
    std::fs::create_dir_all(case.join("1")).unwrap();
    let case = case.to_string_lossy().into_owned();
    let mut app = Workspace {
        converter: None,
        stage: SOLVE,
        home_page: false,
        case: case.clone(),
        ..Default::default()
    };
    shot.frame(&mut app, vec![]);
    app.select_branch(crate::study_tree::Branch::Results);
    assert_eq!(app.route(), Route::Setup(RESULTS), "{}", app.status);
    shot.frame(&mut app, vec![]);
    assert_eq!(app.ribbon.tab, ribbon::Tab::Results);
    let mesh = Arc::new(test_mesh::grid([24, 12, 16], [0.0; 3], [3.0, 1.5, 2.0]));
    let cells = mesh.cells;
    let values: Vec<f64> = (0..cells).map(|c| (c % 24) as f64 * 0.05).collect();
    let top = values.iter().copied().fold(0.0, f64::max);
    let field = match pressure {
        None => Field {
            source: "saved-case".into(),
            time: "1".into(),
            name: "U".into(),
            vector: true,
            dimensions: [0.0, 1.0, -1.0, 0.0, 0.0, 0.0, 0.0],
            values,
            range: [0.0, top],
            density_kg_m3: None,
            density_error: None,
        },
        // Kinematic p falling along the box, from 1.15 m²/s² to 0.
        Some(density) => Field {
            source: "saved-case".into(),
            time: "1".into(),
            name: "p".into(),
            vector: false,
            dimensions: [0.0, 2.0, -2.0, 0.0, 0.0, 0.0, 0.0],
            values: values.iter().map(|v| top - v).collect(),
            range: [0.0, top],
            density_kg_m3: None,
            density_error: None,
        }
        .as_static_pressure(density),
    };
    let sender = app.fields.start_test_reading();
    sender.send(Ok((mesh, Arc::new(field)))).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while app.fields.section().is_none() {
        assert!(
            std::time::Instant::now() < deadline,
            "the slice was not cut"
        );
        shot.frame(&mut app, vec![]);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app
}

/// Writes every scene. Run with
/// `FLUIDCRAFT_SHOTS_DIR=<folder> cargo test --features gui-tests screenshot_scenes -- --ignored`.
#[test]
#[ignore = "writes screenshots; needs FLUIDCRAFT_SHOTS_DIR"]
fn screenshot_scenes() {
    let dir = std::env::var_os("FLUIDCRAFT_SHOTS_DIR").expect(
        "set FLUIDCRAFT_SHOTS_DIR to the folder for the screenshots, e.g. \
         FLUIDCRAFT_SHOTS_DIR=shots cargo test --features gui-tests screenshot_scenes -- --ignored",
    );
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    WRITTEN.with(|written| written.borrow_mut().clear());
    // Every fixture is made in here; it is removed when this test ends,
    // whether a scene passed or panicked.
    let tmp = SceneFolder::new("screenshot-scenes");
    let fixtures = tmp.path();

    let mut app = workspace();
    app.navigate(Route::Home);
    Shot::new().save(&mut app, &dir, "start-page");

    let shot = Shot::new();
    let mut app = workspace();
    app.run_menu_command(menu_bar::MenuCommand::New, &shot.ctx);
    app.choose_home(HomeAction::Blank, &shot.ctx);
    shot.save(&mut app, &dir, "new-case-dialog");

    // The built-in templates (#121): the Templates page, the New case
    // dialog for each, and a case started from each with a model.
    let shot = Shot::new();
    let mut app = workspace();
    app.run_menu_command(menu_bar::MenuCommand::Templates, &shot.ctx);
    shot.save(&mut app, &dir, "templates-page");
    for (template, name) in [
        (
            fluidcraft::template::INTERNAL_FLOW,
            "new-from-internal-flow-template",
        ),
        (
            fluidcraft::template::EXTERNAL_FLOW,
            "new-from-external-flow-template",
        ),
    ] {
        let shot = Shot::new();
        let mut app = workspace();
        app.run_menu_command(menu_bar::MenuCommand::Templates, &shot.ctx);
        app.choose_home(HomeAction::Template(template), &shot.ctx);
        shot.save(&mut app, &dir, name);
    }
    let from_template = |template: usize, model: String, study: &str| {
        let mut app = workspace();
        app.start_new_study(crate::home::NewStudy {
            model,
            name: study.into(),
            location: fixtures.to_string_lossy().into_owned(),
            template: Some(template),
        });
        if app.unit_dialog.is_some() {
            app.accept_import();
        }
        crate::home::tests::drain(&mut app);
        app
    };
    let pipe = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/pipe/fluid.step").to_string();
    let mut app = from_template(fluidcraft::template::INTERNAL_FLOW, pipe, "Internal");
    app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
    Shot::new().save(&mut app, &dir, "internal-flow-case-pipe");
    // A model none of whose faces is guessed as an inlet or an outlet (a
    // capsule, every face a wall): the template's conditions wait.
    let mut app = from_template(
        fluidcraft::template::INTERNAL_FLOW,
        crate::template_tests::capsule(),
        "Waiting",
    );
    app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
    Shot::new().save(&mut app, &dir, "internal-flow-conditions-waiting");
    let cube = crate::template_tests::cube_stl(fixtures);
    let mut app = from_template(fluidcraft::template::EXTERNAL_FLOW, cube, "External");
    app.navigate(Route::Setup(GEOMETRY));
    Shot::new().save(&mut app, &dir, "external-flow-case-cube");
    app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
    Shot::new().save(&mut app, &dir, "external-flow-case-conditions");

    for (stage, name) in [
        (GEOMETRY, "geometry"),
        (PHYSICS, "materials"),
        (BOUNDARY_CONDITIONS, "boundary-conditions"),
        (MESH, "mesh"),
        (SOLVE, "solve"),
    ] {
        let mut app = pipe_on(fixtures, stage, name);
        Shot::new().save(&mut app, &dir, name);
    }

    // Geometry (#147): its right-click menu, which holds what its task pane
    // had; the STL import's unit with the size it gives; and its pieces,
    // one hidden.
    let mut shot = Shot::new();
    let mut app = pipe_on(fixtures, GEOMETRY, "geometry-menu");
    shot.frame(&mut app, vec![]);
    shot.frame(&mut app, vec![]);
    let row = app
        .branch_rect(crate::study_tree::Branch::Geometry)
        .left_center()
        + vec2(40.0, 0.0);
    shot.click_at(&mut app, row, egui::PointerButton::Secondary);
    shot.save(&mut app, &dir, "geometry-menu");

    // #214: the Design row's inline name editor, opened with F2 on the
    // focused row: the row's name is selected, ready to be replaced.
    let shot = Shot::new();
    let mut app = pipe_on(fixtures, GEOMETRY, "rename-editor");
    app.browser
        .request_rename(crate::study_tree::Branch::Design.id());
    shot.save(&mut app, &dir, "rename-editor");

    let shot = Shot::new();
    let stl = fixtures.join("pipe.stl");
    std::fs::write(
        &stl,
        fluidcraft::internal_flow::fixtures::cylinder(5., 30., 32).to_ascii(),
    )
    .unwrap();
    let mut app = Workspace {
        case: fixtures.join("stl-case").to_string_lossy().into_owned(),
        ..Default::default()
    };
    app.navigate(Route::Setup(GEOMETRY));
    app.finish_geometry_pick(Ok(Some(stl)));
    app.unit_dialog.as_mut().expect("the unit dialog").wait();
    shot.save(&mut app, &dir, "stl-import-unit");

    // A new study from a STEP file that states inches (#173): the study
    // starts in inch (#315: length only) and the status says why once
    // the model is read
    // (with the STEP converter, if it is installed); then Model unit… for
    // that model, drawn in the same context so the 3D view keeps its
    // texture.
    let mut shot = Shot::new();
    let model = crate::geometry_import::gui_tests::step_in_unit(
        fixtures,
        "inch-part.step",
        crate::geometry_import::gui_tests::INCH,
    );
    let mut app = workspace();
    app.start_new_study(crate::home::NewStudy {
        model: model.to_string_lossy().into_owned(),
        name: "Inch study".into(),
        location: fixtures.to_string_lossy().into_owned(),
        template: None,
    });
    crate::home::tests::drain(&mut app);
    shot.snap(&mut app, &dir, "new-study-from-inch-step");
    app.navigate(Route::Setup(GEOMETRY));
    app.open_model_unit(None);
    shot.save(&mut app, &dir, "model-unit-inch-step");

    // An inch file whose factor is the complex instance the converter
    // does not follow: the same size, read in inches (#173).
    let mut shot = Shot::new();
    let model = crate::geometry_import::gui_tests::step_in_unit(
        fixtures,
        "inch-complex.step",
        "fixture:inch-complex",
    );
    let mut app = workspace();
    app.start_new_study(crate::home::NewStudy {
        model: model.to_string_lossy().into_owned(),
        name: "Complex inch study".into(),
        location: fixtures.to_string_lossy().into_owned(),
        template: None,
    });
    crate::home::tests::drain(&mut app);
    app.navigate(Route::Setup(GEOMETRY));
    app.open_model_unit(None);
    shot.snap(&mut app, &dir, "model-unit-inch-complex-step");
    app.unit_dialog = None;

    // A replacement import that changes the model's size says so.
    let mm = crate::geometry_import::gui_tests::step_in_unit(
        fixtures,
        "mm-part.step",
        "#5=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));",
    );
    app.finish_geometry_pick(Ok(Some(mm)));
    crate::home::tests::drain(&mut app);
    shot.save(&mut app, &dir, "replacement-changes-size");

    let mut app = pipe_on(fixtures, GEOMETRY, "geometry-pieces");
    app.set_piece_visible(
        &fluidcraft::geometry_tree::Key::Region("wall".into()),
        false,
    );
    Shot::new().save(&mut app, &dir, "geometry-pieces-one-hidden");

    // Two STEP bodies that touch (#39): two pieces, read from the file.
    let (mut touching, _) = crate::home::tests::fixture_with_model(
        fixtures,
        "step-touching-bodies",
        &crate::geometry_tree::tests::two_touching_cubes(true),
        0.001,
        false,
    );
    touching.finish_preview(true);
    crate::home::tests::drain(&mut touching);
    touching.home_page = false;
    touching.domain.enabled = true;
    touching.navigate(Route::Setup(GEOMETRY));
    Shot::new().save(&mut touching, &dir, "step-touching-bodies");

    // An STL of two separate shells (#40): two pieces, the second hidden.
    let stl = fixtures.join("two-shells.stl");
    let mut surface = fluidcraft::internal_flow::fixtures::cylinder(5., 30., 32);
    let mut second = fluidcraft::internal_flow::fixtures::cylinder(5., 30., 32);
    for region in &mut second.regions {
        region.name = format!("{}_2", region.name);
        for t in &mut region.triangles {
            for v in t.iter_mut() {
                v[0] += 20.;
            }
        }
    }
    surface.regions.extend(second.regions);
    std::fs::write(&stl, surface.to_ascii()).unwrap();
    let mut app = Workspace {
        home_page: false,
        case: fixtures
            .join("two-shells-case")
            .to_string_lossy()
            .into_owned(),
        ..Default::default()
    };
    app.finish_geometry_pick(Ok(Some(stl)));
    app.accept_import();
    crate::home::tests::drain(&mut app);
    app.domain.enabled = true;
    // Framed with the External volume when it is drawn (#184): fit the
    // volume around the model so the wireframe is at its size.
    if let Some(model) = app.preview_bounds() {
        app.domain.fit_around(model);
    }
    app.navigate(Route::Setup(GEOMETRY));
    app.set_piece_visible(&fluidcraft::geometry_tree::Key::Part(2), false);
    Shot::new().save(&mut app, &dir, "stl-two-shells-one-hidden");

    let mut shot = Shot::new();
    let mut app = results(&mut shot, fixtures);
    shot.save(&mut app, &dir, "results-slice");

    // #309: the legend's Options dialog with a user-specified range
    // applied: the dialog holds the range in the legend's units, and the
    // legend's label says it is user-specified.
    let mut shot = Shot::new();
    let mut app = results(&mut shot, fixtures);
    shot.click(&mut app, "Legend options…");
    for _ in 0..3 {
        shot.frame(&mut app, vec![]);
    }
    shot.click(&mut app, "User specified range");
    shot.tab_to(&mut app, "Min (m/s)");
    shot.frame(
        &mut app,
        vec![crate::stage_layout_tests::key(
            egui::Key::A,
            egui::Modifiers::COMMAND,
        )],
    );
    shot.frame(&mut app, vec![egui::Event::Text("0.2".into())]);
    shot.tab_to(&mut app, "Max (m/s)");
    shot.frame(
        &mut app,
        vec![crate::stage_layout_tests::key(
            egui::Key::A,
            egui::Modifiers::COMMAND,
        )],
    );
    shot.frame(&mut app, vec![egui::Event::Text("0.9".into())]);
    shot.frame(
        &mut app,
        vec![crate::stage_layout_tests::key(
            egui::Key::Enter,
            egui::Modifiers::NONE,
        )],
    );
    // The status line says the range was applied; let it stand a moment.
    std::thread::sleep(std::time::Duration::from_millis(350));
    shot.save(&mut app, &dir, "results-legend-options");

    // #326, #327, #334: the Global tool's strip under the Ribbon, opened
    // from the Results tab's Global tool: the whole-model result quantity,
    // the vector quantity whose arrows are drawn over the model, and the
    // saved time, its "Last" entry selecting the latest saved time.
    let case = saved_case(fixtures, &["0", "0.5", "1"]);
    let mut shot = Shot::new();
    let mut app = results_read(&mut shot, &case);
    shot.click(&mut app, "Global");
    for _ in 0..3 {
        shot.frame(&mut app, vec![]);
    }
    // #334: the vector quantity U, chosen in the strip's Vector quantity
    // combo: its components load and the arrows are drawn over the model.
    // #345: a coarse grid spacing so the screenshot shows a readable
    // lattice of arrows instead of the dense default sampling.
    app.fields.vector_field = "U".into();
    app.fields.vector_spacing = Some(0.25);
    app.fields.load_vectors(&shot.ctx, &case);
    for _ in 0..2000 {
        shot.frame(&mut app, vec![]);
        if !app.fields.reading() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    // The base panel scene, snapped rather than saved: the next scene
    // draws the same app in the same context, and the 3D view's textures
    // stay its own.
    shot.snap(&mut app, &dir, "results-global-panel");

    // #347: the size scalers at work: the same arrows reloaded at a scale
    // factor of 2 — every drawn length doubled, the strip's Scale factor
    // slider showing it — with the arrowheads at their default size.
    app.fields.vector_scale = Some(2.0);
    app.fields.load_vectors(&shot.ctx, &case);
    for _ in 0..2000 {
        shot.frame(&mut app, vec![]);
        if !app.fields.reading() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    shot.snap(&mut app, &dir, "results-global-vector-size");

    // #348: the magnitude filter at work: the same arrows filtered to
    // 1.0 to 1.2 m/s — the wave's crest band — so only the arrows whose
    // magnitude falls inside the inclusive range draw, and the strip's
    // toggle and Min/Max entries show the applied range.
    app.fields.vector_scale = None;
    app.fields.vector_filter_min_text = "1".into();
    app.fields.vector_filter_max_text = "1.2".into();
    app.fields.set_filtering(true);
    for _ in 0..3 {
        shot.frame(&mut app, vec![]);
    }
    // The status line says the filter was applied; let it stand a moment.
    std::thread::sleep(std::time::Duration::from_millis(350));
    shot.snap(&mut app, &dir, "results-global-vector-filter");

    // #349: the settings survive the document. The scene takes the
    // settings as the document would save them, then reopens the view as
    // a document from before the settings (every setting unset, arrows at
    // the readable defaults), and restores the saved settings: the arrows
    // and the strip come back exactly as they were left.
    let saved = app.fields.vector_settings_value();
    app.fields.restore_vector_settings(&serde_json::Value::Null);
    app.fields.load_vectors(&shot.ctx, &case);
    for _ in 0..2000 {
        shot.frame(&mut app, vec![]);
        if !app.fields.reading() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(app.fields.vector_spacing, None, "the defaults apply");
    assert!(!app.fields.filtering(), "the range is cleared");
    app.fields.restore_vector_settings(&saved);
    app.fields.load_vectors(&shot.ctx, &case);
    for _ in 0..2000 {
        shot.frame(&mut app, vec![]);
        if !app.fields.reading() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(app.fields.vector_spacing, Some(0.25), "the spacing returns");
    assert!(app.fields.filtering(), "the range returns");
    assert_eq!(app.fields.scale_factor(), 1.0, "the scale was left off");
    // The status line says the settings were restored; let it stand a moment.
    std::thread::sleep(std::time::Duration::from_millis(350));
    shot.snap(&mut app, &dir, "results-global-vector-restored");

    // #336: a custom result quantity, defined from the Global tool's
    // strip: the dialog with its name and expression over the saved
    // quantities, then the defined quantity displayed like a built-in
    // one — the model coloured by twice |U| — with it in the quantity
    // choices.
    let mut shot = Shot::new();
    let mut app = results_read(&mut shot, &case);
    shot.click(&mut app, "Global");
    shot.click(&mut app, "Custom quantity…");
    app.fields.custom.name = "2U".into();
    app.fields.custom.expression = "2*U".into();
    for _ in 0..3 {
        shot.frame(&mut app, vec![]);
    }
    shot.snap(&mut app, &dir, "results-custom-quantity-dialog");
    shot.click(&mut app, "Add");
    for _ in 0..2000 {
        shot.frame(&mut app, vec![]);
        if !app.fields.reading() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(
        app.fields.data.as_ref().is_some_and(|d| d.name == "2U"),
        "{}",
        app.fields.status
    );
    // The status line says what loaded; let it stand a moment.
    std::thread::sleep(std::time::Duration::from_millis(350));
    shot.snap(&mut app, &dir, "results-custom-quantity");

    // #346: the density clamp: the finest grid spacing typed in the
    // entry asks for millions of lattice points; the spacing is raised
    // and the warning under the control names both spacings.
    for (size, words) in [(SIZE, "1280x800"), (SMALL, "900x600")] {
        let mut shot = Shot::at(size);
        let mut app = results_read(&mut shot, &case);
        shot.click(&mut app, "Global");
        app.fields.vector_field = "U".into();
        app.fields.vector_spacing = Some(0.25);
        app.fields.load_vectors(&shot.ctx, &case);
        for _ in 0..2000 {
            shot.frame(&mut app, vec![]);
            if !app.fields.reading() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        // The idle entry shows the spacing in the study's unit; a hair
        // above the fine bound so its rounding stays inside the bounds.
        let finest = app.fields.spacing_bounds_m().expect("a model")[0];
        app.fields.vector_spacing = Some(finest * 1.001);
        shot.frame(&mut app, vec![]);
        assert!(app.fields.apply_spacing_entry(), "{}", app.fields.status);
        assert!(
            app.fields.vector_spacing_warning.is_some(),
            "the clamp fires"
        );
        for _ in 0..3 {
            shot.frame(&mut app, vec![]);
        }
        // The status line changes at most every 0.3 s.
        std::thread::sleep(std::time::Duration::from_millis(350));
        shot.save(
            &mut app,
            &dir,
            &format!("results-global-density-clamp-{words}"),
        );
    }

    // #328: the legend in both colourings of the Options dialog's
    // "Levels and coloring" group: Continuous (the default), then Levels
    // with contour lines between the gradations.
    let mut shot = Shot::new();
    let mut app = results(&mut shot, fixtures);
    shot.click(&mut app, "Legend options…");
    for _ in 0..3 {
        shot.frame(&mut app, vec![]);
    }
    shot.click(&mut app, "Close");
    for _ in 0..3 {
        shot.frame(&mut app, vec![]);
    }
    shot.save(&mut app, &dir, "results-legend-continuous");
    let mut shot = Shot::new();
    shot.click(&mut app, "Legend options…");
    for _ in 0..3 {
        shot.frame(&mut app, vec![]);
    }
    shot.click(&mut app, "Levels");
    shot.click(&mut app, "Contours");
    shot.click(&mut app, "Close");
    for _ in 0..3 {
        shot.frame(&mut app, vec![]);
    }
    shot.save(&mut app, &dir, "results-legend-levels");

    for (menu, name) in [("Edit", "edit-menu"), ("View", "view-menu")] {
        let mut shot = Shot::new();
        let mut app = pipe_on(fixtures, GEOMETRY, name);
        shot.click(&mut app, menu);
        shot.save(&mut app, &dir, name);
    }

    // Materials (#149): Edit material with a fluid chosen for the fluid
    // region, and with a solid chosen for a solid body.
    let mut app = pipe_on(fixtures, PHYSICS, "edit-material-fluid");
    app.open_material_dialog(vec!["body".into()], None);
    Shot::new().save(&mut app, &dir, "edit-material-fluid");

    // Its open Name list: the Default fluids under their groups' names (#66).
    let mut shot = Shot::new();
    let mut app = pipe_on(fixtures, PHYSICS, "edit-material-fluid-list");
    app.open_material_dialog(vec!["body".into()], None);
    // The modal's first frame only sizes it.
    for _ in 0..3 {
        shot.frame(&mut app, vec![]);
    }
    shot.click(&mut app, "Name: Water");
    shot.save(&mut app, &dir, "edit-material-fluid-list");

    // Its Source bubble (#66): where the chosen material's values come
    // from, per property, linked where it has a link.
    let mut app = pipe_on(fixtures, PHYSICS, "edit-material-source");
    app.open_material_dialog(vec!["body".into()], None);
    if let Some(dialog) = app.material_dialog.as_mut() {
        dialog.source_open = true;
    }
    Shot::new().save(&mut app, &dir, "edit-material-source");

    let mut app = external_on(fixtures, PHYSICS, "edit-material-solid-source");
    app.open_material_dialog(vec!["body".into()], None);
    if let Some(dialog) = app.material_dialog.as_mut() {
        dialog.kind = fluidcraft::material_library::MaterialType::Solid;
        dialog.chosen = Some("default/solid/zinc".into());
        dialog.source_open = true;
    }
    Shot::new().save(&mut app, &dir, "edit-material-solid-source");

    let mut app = external_on(fixtures, PHYSICS, "edit-material-solid");
    app.open_material_dialog(vec!["body".into()], None);
    if let Some(dialog) = app.material_dialog.as_mut() {
        dialog.chosen = Some("default/solid/stainless-steel-304".into());
    }
    Shot::new().save(&mut app, &dir, "edit-material-solid");

    let mut app = pipe_on(fixtures, PHYSICS, "edit-environment");
    app.apply_material(&["body".into()], "default/fluid/water");
    app.open_environment_dialog(None);
    Shot::new().save(&mut app, &dir, "edit-environment");

    // Each body under its material in the tree, and coloured by it.
    let mut app = external_on(fixtures, PHYSICS, "materials-tree");
    app.apply_material(&["body".into()], "default/solid/aluminium-6061-t6");
    app.apply_material(&["flow_box".into()], "default/fluid/water");
    Shot::new().save(&mut app, &dir, "materials-tree");

    // Solve held back by a body with no material: its readiness list.
    let mut app = external_on(fixtures, SOLVE, "solve-unassigned");
    app.apply_material(&["flow_box".into()], "default/fluid/dry_air");
    app.start_solve();
    Shot::new().save(&mut app, &dir, "solve-unassigned");

    // Solve's lightning bolt on the View toolbar, ready and held back, at
    // both supported sizes (#138).
    for (size, words) in [(SIZE, "1280x800"), (SMALL, "900x600")] {
        let held = format!("solve-bolt-not-ready-{words}");
        let mut app = external_on(fixtures, SOLVE, &held);
        Shot::at(size).save(&mut app, &dir, &held);
        let ready = fixtures.join(format!("solve-bolt-ready-{words}"));
        std::fs::create_dir_all(&ready).unwrap();
        let (mut app, _) = crate::stages::tests::open_case(&ready);
        app.navigate(Route::Setup(SOLVE));
        Shot::at(size).save(&mut app, &dir, &format!("solve-bolt-ready-{words}"));
    }

    // An Environment outside the fluid's data: the warning, on Materials
    // and on Solve.
    for (stage, name) in [
        (PHYSICS, "outside-data-materials"),
        (SOLVE, "outside-data-solve"),
    ] {
        let mut app = pipe_on(fixtures, stage, name);
        app.apply_material(&["body".into()], "default/fluid/water");
        let mut hot = app.materials.environment;
        hot.temperature_k = 373.15;
        app.apply_environment(hot);
        Shot::new().save(&mut app, &dir, name);
    }

    // The 3D view focused by a click (no focus ring) and by Tab (the ring),
    // on Geometry and on Results (#131). The click lands off the model.
    for (keyboard, name) in [(false, "view-clicked"), (true, "view-tab")] {
        let mut shot = Shot::new();
        let mut app = pipe_on(fixtures, GEOMETRY, name);
        if keyboard {
            shot.tab_to(&mut app, "Surface camera");
        } else {
            let view = shot.bounds(&mut app, "Surface camera");
            shot.click_and_leave(&mut app, view.right_bottom() - vec2(60.0, 60.0));
        }
        shot.save(&mut app, &dir, name);
    }
    for (keyboard, name) in [(false, "results-view-clicked"), (true, "results-view-tab")] {
        let mut shot = Shot::new();
        let mut app = results(&mut shot, fixtures);
        if keyboard {
            shot.tab_to(&mut app, "Field section view");
        } else {
            let view = shot.bounds(&mut app, "Field section view");
            shot.click_and_leave(&mut app, view.right_bottom() - vec2(60.0, 60.0));
        }
        shot.save(&mut app, &dir, name);
    }

    // Outlet gage pressure (#171): its own unit selector, Pa in a metric
    // study, psi for a liquid in the foot system; the flow box outlet of
    // External flow too.
    for (system, pressure_pa, name) in [
        (UnitSystem::Millimetre, 250.0, "outlet-pressure-pa"),
        (UnitSystem::Foot, 2.0 * 6894.757, "outlet-pressure-psi"),
    ] {
        let mut app = pipe_on(fixtures, BOUNDARY_CONDITIONS, name);
        app.unit_system = system;
        app.apply_material(&["body".into()], "default/fluid/water");
        let flow = app.domain.setup.internal.as_mut().unwrap();
        for boundary in flow.boundaries.values_mut() {
            if let Boundary::PressureOutlet { pressure_pa: p, .. } = boundary {
                *p = pressure_pa;
            }
        }
        // The outlet's Boundary condition dialog (#150).
        app.open_boundary_dialog(
            Some(super::boundary_conditions::Subject::Region {
                original: Some("outlet".into()),
            }),
            None,
        );
        Shot::new().save(&mut app, &dir, name);
    }
    let mut app = external_on(fixtures, BOUNDARY_CONDITIONS, "flow-box-outlet-pressure");
    app.apply_material(&["flow_box".into()], "default/fluid/dry_air");
    (app.domain.setup.faces).set(
        fluidcraft::domain::Face::XMax,
        fluidcraft::internal_flow::Boundary::pressure(25.0),
    );
    app.open_boundary_dialog(
        Some(super::boundary_conditions::Subject::Face(
            fluidcraft::domain::Face::XMax,
        )),
        None,
    );
    Shot::new().save(&mut app, &dir, "flow-box-outlet-pressure");

    // Results: the solver's p as static gage pressure, legend in Pa.
    let water = fluidcraft::materials::builtin("water")
        .unwrap()
        .evaluate_clamped(293.15)
        .unwrap();
    let mut shot = Shot::new();
    let mut app = results_of(&mut shot, fixtures, Some(water.density_kg_m3));
    shot.save(&mut app, &dir, "results-gage-pressure");

    // Initial conditions (#151): the branch with a velocity set on the
    // flow box, then its dialog.
    for (name, dialog) in [
        ("initial-conditions", false),
        ("initial-condition-dialog", true),
    ] {
        let mut app = external_on(fixtures, PHYSICS, name);
        app.apply_material(&["body".into()], "default/solid/aluminium-6061-t6");
        app.apply_material(&["flow_box".into()], "default/fluid/water");
        app.apply_initial(fluidcraft::initial::Initial {
            velocity: [0.25, 0.0, 0.0],
            pressure_pa: 0.0,
        });
        app.select_branch(super::study_tree::Branch::InitialConditions);
        if dialog {
            app.open_initial_dialog(None, None);
        }
        Shot::new().save(&mut app, &dir, name);
    }
    // The Material Editor (#114): a copy of water (its table), and a new
    // solid, over Edit material.
    let mut app = external_on(fixtures, PHYSICS, "material-editor-fluid");
    app.open_material_dialog(vec!["flow_box".into()], None);
    if let Some(water) = fluidcraft::material_library::lookup("default/fluid/water") {
        app.open_material_editor(&water, false, None);
    }
    Shot::new().save(&mut app, &dir, "material-editor-fluid");
    let mut app = external_on(fixtures, PHYSICS, "material-editor-solid");
    app.open_material_dialog(vec!["body".into()], None);
    if let Some(steel) = fluidcraft::material_library::lookup("default/solid/stainless-steel-304") {
        app.open_material_editor(&steel, false, None);
    }
    Shot::new().save(&mut app, &dir, "material-editor-solid");

    // Edit material when the study's copy of a My Materials material
    // differs from the library's (edited since): the notice and its
    // check box (#114 review).
    let mut app = external_on(fixtures, PHYSICS, "edit-material-library-version");
    fluidcraft::material_library::set_my_materials(Vec::new());
    let made = fluidcraft::material_library::lookup("default/fluid/water").and_then(|water| {
        let mut draft = fluidcraft::my_materials::Draft::copy_of(&water);
        draft.name = "Lab water".into();
        app.save_material_editor(&super::material_editor::MaterialEditor::new(draft, None))
    });
    if let Some(saved) = made {
        app.apply_material(&["flow_box".into()], &saved.reference);
        let mut draft = fluidcraft::my_materials::Draft::of(&saved);
        if let fluidcraft::my_materials::Properties::Fluid {
            properties: fluidcraft::my_materials::FluidProperties::PiecewiseLinear(rows),
            ..
        } = &mut draft.properties
        {
            for row in rows {
                row.density_kg_m3 += 100.0;
            }
        }
        app.save_material_editor(&super::material_editor::MaterialEditor::new(
            draft,
            Some(saved.reference.clone()),
        ));
        app.material_editor = None;
        app.open_material_dialog(vec!["flow_box".into()], None);
        if let Some(dialog) = app.material_dialog.as_mut() {
            dialog.library = fluidcraft::material_library::Library::MyMaterials;
            dialog.chosen = Some(saved.reference);
        }
    }
    Shot::new().save(&mut app, &dir, "edit-material-library-version");
    fluidcraft::material_library::set_my_materials(Vec::new());

    // Up and Down on a focused spin button (#77): Ranks on Solve stepped
    // from 1 to 3, with focus still on it; then Help → Keyboard shortcuts,
    // which lists the keys.
    let mut shot = Shot::new();
    let mut app = pipe_on(fixtures, SOLVE, "ranks-stepped");
    shot.tab_to(&mut app, "Ranks");
    let up = crate::stage_layout_tests::key(egui::Key::ArrowUp, egui::Modifiers::NONE);
    for _ in 0..2 {
        shot.frame(&mut app, vec![up.clone()]);
    }
    assert_eq!(app.ranks, 3, "Up twice steps Ranks to 3");
    shot.save(&mut app, &dir, "ranks-stepped");

    // The Solve panel's rank count in the singular (#295): a case that
    // solves on one rank says "1 rank", not "1 ranks".
    let mut app = pipe_on(fixtures, SOLVE, "ranks-single");
    assert_eq!(app.ranks, 1, "the fixture solves on one rank");
    Shot::new().save(&mut app, &dir, "ranks-single");

    // The Solve panel after a new mesh (#296): the automatic Ranks count
    // follows the case's domain size — a 50,000-cell mesh at the
    // 10,000-cell floor caps this computer's core count.
    let shot = Shot::new();
    let mut app = pipe_on(fixtures, SOLVE, "auto-ranks-after-mesh");
    let mesh = std::path::Path::new(&app.case)
        .join("constant")
        .join("polyMesh");
    std::fs::create_dir_all(&mesh).unwrap();
    std::fs::write(
        mesh.join("owner"),
        "FoamFile\n{\n    note \"nCells:50000\";\n}\n",
    )
    .unwrap();
    app.operation_succeeded(Some(Operation::Mesh));
    assert_eq!(app.ranks, app.prefs.solver_cores().min(5));
    shot.save(&mut app, &dir, "auto-ranks-after-mesh");

    // The solid-part hint (#297): an Internal flow preview whose surface
    // has a through-hole (χ = 0, as `examples/pipe/pipe.step` does) is
    // warned about in the Messages bar, not blocked. The view is set to the
    // torus itself (no STEP faces) so the picture matches the message.
    let mut app = pipe_on(fixtures, GEOMETRY, "solid-part-warning");
    app.step_faces = None;
    app.preview_mesh = Some(crate::geometry_import::gui_tests::torus_mesh());
    app.hint_solid_part();
    Shot::new().save(&mut app, &dir, "solid-part-warning");

    let shot = Shot::new();
    let mut app = pipe_on(fixtures, GEOMETRY, "keyboard-shortcuts");
    app.run_menu_command(menu_bar::MenuCommand::Shortcuts, &shot.ctx);
    shot.save(&mut app, &dir, "keyboard-shortcuts");

    // Preferences → Shortcuts (#317): the description on its own line and
    // one chip per alternative combination, at both supported sizes.
    for (size, words) in [(SIZE, "1280x800"), (SMALL, "900x600")] {
        let name = format!("preferences-shortcuts-{words}");
        let mut app = pipe_on(fixtures, GEOMETRY, &name);
        app.open_preferences_at(preferences::PAGE_SHORTCUTS_FOR_TESTS);
        Shot::at(size).save(&mut app, &dir, &name);
    }

    // Help → User guide, on its second section (#75).
    let mut shot = Shot::new();
    let mut app = pipe_on(fixtures, GEOMETRY, "user-guide");
    app.run_menu_command(menu_bar::MenuCommand::UserGuide, &shot.ctx);
    shot.frame(&mut app, vec![]);
    shot.click(&mut app, "Next section");
    shot.save(&mut app, &dir, "user-guide");

    let mut shot = Shot::new();
    let mut app = pipe_on(fixtures, GEOMETRY, "help-menu");
    shot.click(&mut app, "Help");
    shot.save(&mut app, &dir, "help-menu");

    // About names the distribution its installation names (#75).
    let shot = Shot::new();
    let mut app = pipe_on(fixtures, GEOMETRY, "about-detected-distribution");
    app.run_menu_command(menu_bar::MenuCommand::About, &shot.ctx);
    app.menu_bar.openfoam = menu_bar::Probe::Done(Ok(menu_bar::Found {
        version: "14".into(),
        distribution: Some(fluidcraft::of::install::Distribution::Foundation),
    }));
    shot.save(&mut app, &dir, "about-detected-distribution");

    // Preferences → OpenFOAM: installed versions and how each stands (#71).
    use fluidcraft::of::install::{Distribution, InstallInfo};
    let info = |root: &str, distribution, version: &str| InstallInfo {
        root: root.into(),
        bashrc: std::path::Path::new(root).join("etc/bashrc"),
        distribution,
        version: Some(version.into()),
    };
    let shot = Shot::new();
    let mut app = pipe_on(fixtures, GEOMETRY, "preferences-openfoam-versions");
    app.open_openfoam_preferences_with(vec![
        info("/opt/openfoam15", Distribution::Foundation, "15"),
        info("/opt/openfoam14", Distribution::Foundation, "14"),
        info("/opt/OpenFOAM-v2412", Distribution::DotCom, "v2412"),
    ]);
    shot.save(&mut app, &dir, "preferences-openfoam-versions");

    // Preferences → Setup: the default case folder with its Browse… button (#313).
    {
        let mut app = pipe_on(fixtures, GEOMETRY, "preferences-setup-folder");
        app.prefs.default_case_folder = "/srv/cases".into();
        app.open_preferences_at(preferences::PAGE_SETUP_FOR_TESTS);
        let shot = Shot::new();
        shot.save(&mut app, &dir, "preferences-setup-folder");
    }

    // Boundary conditions (#150): the conditions striped on their faces
    // with a legend and listed in the tree, then a new condition for a
    // selected wall face in its dialog, and the face's right-click menu.
    let mut app = pipe_on(fixtures, BOUNDARY_CONDITIONS, "boundary-conditions-striped");
    app.apply_material(&["body".into()], "default/fluid/water");
    Shot::new().save(&mut app, &dir, "boundary-conditions-striped");
    let mut app = pipe_on(fixtures, BOUNDARY_CONDITIONS, "boundary-condition-dialog");
    app.apply_material(&["body".into()], "default/fluid/water");
    app.face_selection.toggle(3);
    app.open_boundary_dialog(None, None);
    if let Some(dialog) = app.boundary_dialog.as_mut() {
        dialog.boundary = Boundary::PressureOutlet {
            pressure_pa: 0.0,
            absolute: false,
            total: true,
        };
    }
    Shot::new().save(&mut app, &dir, "boundary-condition-dialog");

    // Mesh sizes (#29): the Mesh branch after Autosize, then the dialog
    // with the wall ticked for a Size adjustment of 0.5.
    let mut app = pipe_on(fixtures, MESH, "mesh-autosized");
    app.apply_material(&["body".into()], "default/fluid/water");
    app.autosize();
    Shot::new().save(&mut app, &dir, "mesh-autosized");
    let mut app = pipe_on(fixtures, MESH, "mesh-sizes-dialog");
    app.apply_material(&["body".into()], "default/fluid/water");
    app.autosize();
    app.open_mesh_dialog(None);
    if let Some(dialog) = app.mesh_dialog.as_mut() {
        dialog.chosen = vec!["wall".into()];
        dialog.adjustment = 0.5;
    }
    Shot::new().save(&mut app, &dir, "mesh-sizes-dialog");

    // The Mesh branch's right-click menu in each flow type (#220): Internal
    // flow offers Remove all; External flow offers Autosize, which can be
    // chosen, and no Remove all. Then External flow after Autosize.
    for (internal, slug) in [
        (true, "mesh-menu-internal-flow"),
        (false, "mesh-menu-external-flow"),
    ] {
        let mut shot = Shot::new();
        let mut app = pipe_on(fixtures, MESH, slug);
        app.domain.set_internal(internal);
        if !internal {
            assert!(app.fit_volume(), "{}", app.status);
        }
        shot.frame(&mut app, vec![]);
        shot.frame(&mut app, vec![]);
        let row = app
            .branch_rect(crate::study_tree::Branch::Mesh)
            .left_center()
            + vec2(40.0, 0.0);
        shot.click_at(&mut app, row, egui::PointerButton::Secondary);
        shot.save(&mut app, &dir, slug);
    }
    let mut app = pipe_on(fixtures, MESH, "mesh-external-autosized");
    app.domain.set_internal(false);
    assert!(app.fit_volume(), "{}", app.status);
    // A coarse cell typed in Mesh sizes, which Autosize replaces.
    app.domain.setup.cell_size = 0.05;
    assert!(app.autosize(), "{}", app.status);
    Shot::new().save(&mut app, &dir, "mesh-external-autosized");

    // The wall-layer warning after a mesh (#153): Messages warns for the
    // wall whose layers miss the coverage or thickness aims, naming each
    // measure against its aim, and the warning opens Wall layers. The
    // study's own case folder holds the meshed case the check reads.
    {
        let mut app = pipe_on(fixtures, MESH, "wall-layers-warning");
        assert!(app.autosize(), "{}", app.status);
        crate::output_bar::tests::write_failing_wall_case(std::path::Path::new(&app.case));
        app.operation = Some(Operation::Mesh);
        app.output_started(Some(Operation::Mesh));
        app.output_finished(&Ok(()));
        Shot::new().save(&mut app, &dir, "wall-layers-warning");
    }

    // The check before meshing a case with code and a file outside it
    // (#118, #119): the question over the case, then the two case sections
    // of Preferences → Security.
    {
        let shot = Shot::new();
        let case = crate::test_dirs::tempdir().unwrap();
        for (name, text) in [
            (
                "0/U",
                "inlet\n{\n    type codedFixedValue;\n    code\n    #{\n        operator==(vector(1, 0, 0));\n    #};\n}\n",
            ),
            (
                "system/controlDict",
                "application foamRun;\nlibs (\"libmyBoundaryConditions.so\");\n#include \"/srv/shared/solverSettings\"\n",
            ),
        ] {
            let path = case.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let mut app = pipe_on(fixtures, GEOMETRY, "case-check-question");
        app.prefs.confirm_openfoam_environment = false;
        app.launch_command(Command::Mesh {
            path: case.path().to_path_buf(),
        });
        assert!(app.case_check_pending());
        shot.save(&mut app, &dir, "case-check-question");
    }
    {
        let mut app = pipe_on(fixtures, GEOMETRY, "security-case-settings");
        app.prefs.allowed_case_folders = vec!["/srv/shared".into()];
        app.open_security_preferences();
        let mut shot = Shot::new();
        for _ in 0..FRAMES {
            shot.frame(&mut app, vec![]);
        }
        // Scroll the page to its two case sections.
        let over = egui::pos2(680.0, 400.0);
        shot.frame(&mut app, vec![egui::Event::PointerMoved(over)]);
        for _ in 0..6 {
            shot.frame(
                &mut app,
                vec![egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -200.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                    source: egui::MouseWheelSource::Unknown,
                }],
            );
        }
        shot.save(&mut app, &dir, "security-case-settings");
    }
    // Security → Signing with a key chosen and one trusted (#120).
    {
        let mut app = pipe_on(fixtures, GEOMETRY, "security-signing");
        let key = "45B85402DC2ED2FE65894AA6A9591F8A065C19A8";
        app.prefs.sign_on_save = true;
        app.prefs.signing_key = key.into();
        app.prefs.trusted_keys = vec![key.into()];
        app.open_security_preferences_with_keys(vec![fluidcraft::signing::SecretKey {
            fingerprint: key.into(),
            user_id: "Example Signer <signer@example.invalid>".into(),
        }]);
        let mut shot = Shot::new();
        for _ in 0..FRAMES {
            shot.frame(&mut app, vec![]);
        }
        // Scroll the page to the Signing section.
        let over = egui::pos2(680.0, 400.0);
        shot.frame(&mut app, vec![egui::Event::PointerMoved(over)]);
        for _ in 0..20 {
            shot.frame(
                &mut app,
                vec![egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -200.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                    source: egui::MouseWheelSource::Unknown,
                }],
            );
        }
        shot.save(&mut app, &dir, "security-signing");
    }
}

/// Scenes are numbered when written, in order, from their slugs; a slug
/// that is numbered, malformed or used twice is refused.
#[test]
fn scenes_are_named_by_slug_and_numbered_when_written() {
    WRITTEN.with(|written| written.borrow_mut().clear());
    assert_eq!(file_name("start-page"), "01-start-page.png");
    assert_eq!(file_name("results-view-tab"), "02-results-view-tab.png");
    let numbered = format!("{:02}-geometry", 3);
    for bad in [&numbered, "Geometry", "new case", "", "a--b", "-a", "a-"] {
        assert!(
            std::panic::catch_unwind(|| file_name(bad)).is_err(),
            "{bad:?} was accepted"
        );
    }
    assert!(std::panic::catch_unwind(|| file_name("start-page")).is_err());
    WRITTEN.with(|written| written.borrow_mut().clear());
}

/// No scene in this file is given a number by hand.
#[test]
fn no_scene_is_numbered_in_the_source() {
    let source = include_str!("screenshot_scenes.rs");
    let numbered: Vec<&str> = source
        .split('"')
        .skip(1)
        .step_by(2)
        .filter(|literal| {
            let digits = literal.chars().take_while(char::is_ascii_digit).count();
            digits > 0
                && literal[digits..]
                    .trim_start_matches(|c: char| c.is_ascii_lowercase())
                    .starts_with('-')
                && literal
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        })
        .collect();
    assert_eq!(numbered, Vec::<&str>::new());
}

/// Help → Check for updates… (#107, docs/adr/0021): the menu item, then
/// each of the dialog's states against a loopback server and a throwaway
/// key, as `update-*.png`.
#[test]
#[ignore = "writes screenshots; run with FLUIDCRAFT_SHOTS_DIR set and --ignored"]
fn update_check_scenes() {
    use crate::update_check::tests::{app_at, published, Signer};
    use fluidcraft::example_pack::test_server::{serve, Gate, Reply};
    use fluidcraft::update::Install;
    let dir = std::path::PathBuf::from(
        std::env::var_os("FLUIDCRAFT_SHOTS_DIR").expect("set FLUIDCRAFT_SHOTS_DIR"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let signer = Signer::new();
    let answered = |shot: &mut Shot, app: &mut Workspace| {
        app.run_menu_command(menu_bar::MenuCommand::CheckForUpdates, &shot.ctx);
        let started = std::time::Instant::now();
        while app.update_check.checking() {
            assert!(started.elapsed().as_secs() < 20, "the check never finished");
            shot.frame(app, vec![]);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    };

    // The Help menu with the new item.
    let mut shot = Shot::new();
    let mut app = app_at(&published(&signer, "0.3.0"), signer.public());
    app.navigate(Route::Home);
    shot.click(&mut app, "Help");
    shot.save(&mut app, &dir, "update-01-help-menu");

    // Checking…, held there by a server that doesn't answer yet.
    let gate = Gate::default();
    let base = serve(vec![(
        "/latest.json".into(),
        Reply {
            gate: Some(gate.clone()),
            ..crate::update_check::tests::ok(b"{}".to_vec())
        },
    )]);
    let shot = Shot::new();
    let mut app = app_at(&base, signer.public());
    app.navigate(Route::Home);
    app.run_menu_command(menu_bar::MenuCommand::CheckForUpdates, &shot.ctx);
    shot.save(&mut app, &dir, "update-02-checking");
    gate.open();

    let scenes: [(&str, String, Install); 6] = [
        (
            "update-03-up-to-date",
            published(&signer, "0.2.0"),
            Install::CantReplace,
        ),
        (
            "update-04-available-appimage",
            published(&signer, "0.3.0"),
            Install::AppImage("/opt/apps/Fluidcraft.AppImage".into()),
        ),
        (
            "update-05-available-pacman",
            published(&signer, "0.3.0"),
            Install::PackageManaged,
        ),
        (
            "update-06-available-cant-replace",
            published(&signer, "0.3.0"),
            Install::CantReplace,
        ),
        ("update-07-no-release", serve(vec![]), Install::CantReplace),
        (
            "update-08-signature-failed",
            published(&Signer::new(), "0.3.0"),
            Install::CantReplace,
        ),
    ];
    for (name, base, install) in scenes {
        let mut shot = Shot::new();
        let mut app = app_at(&base, signer.public());
        app.update_check.install = install;
        app.navigate(Route::Home);
        answered(&mut shot, &mut app);
        shot.save(&mut app, &dir, name);
    }

    // Offline: a port nothing listens on.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut shot = Shot::new();
    let mut app = app_at(&format!("http://127.0.0.1:{port}"), signer.public());
    app.navigate(Route::Home);
    answered(&mut shot, &mut app);
    shot.save(&mut app, &dir, "update-09-offline");

    // Download and install (#109): progress, held part-way by a slow server.
    use crate::update_check::tests::{enter, installed_app, installed_update};
    let body = vec![42u8; 1024 * 4096];
    let slow = crate::update_check::tests::paced_release_at(
        &signer,
        body.clone(),
        &body,
        None,
        std::time::Duration::from_millis(25),
    );
    let mut shot = Shot::new();
    let (mut app, _folder, _image) = installed_app(&slow, signer.public());
    app.navigate(Route::Home);
    answered(&mut shot, &mut app);
    shot.frame(&mut app, vec![]);
    shot.frame(&mut app, vec![enter()]);
    assert!(app.update_check.downloading());
    let started = std::time::Instant::now();
    while app.update_check.received() < 1_600_000 {
        assert!(
            started.elapsed().as_secs() < 60,
            "the download never got going"
        );
        shot.frame(&mut app, vec![]);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    shot.save(&mut app, &dir, "update-10-downloading");

    // Installed: the restart offer, and with a run going.
    // (The download is drawn in a context of its own: a shot's context
    // must draw every frame itself.)
    let (mut app, _folder, _image) = installed_update(&crate::stage_layout_tests::context());
    app.navigate(Route::Home);
    let shot = Shot::new();
    shot.save(&mut app, &dir, "update-11-installed");
    let (mut app, _folder, _image) = installed_update(&crate::stage_layout_tests::context());
    let mut shot = Shot::new();
    app.navigate(Route::Home);
    app.job = Some(fluidcraft::workspace::Job::until_cancelled().unwrap());
    shot.frame(&mut app, vec![]);
    shot.snap(&mut app, &dir, "update-12-installed-run-in-progress");
    if let Some(job) = app.job.take() {
        job.cancel();
    }

    // A download that doesn't match the signed checksum.
    let tampered =
        crate::update_check::tests::release_at(&signer, b"tampered".to_vec(), b"signed", None);
    let mut shot = Shot::new();
    let (mut app, _folder, _image) = installed_app(&tampered, signer.public());
    app.navigate(Route::Home);
    answered(&mut shot, &mut app);
    shot.frame(&mut app, vec![]);
    shot.frame(&mut app, vec![enter()]);
    let started = std::time::Instant::now();
    while app.update_check.downloading() {
        assert!(started.elapsed().as_secs() < 20, "the download never ended");
        shot.frame(&mut app, vec![]);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    shot.save(&mut app, &dir, "update-13-checksum-mismatch");
}

#[test]
#[ignore = "writes screenshots; set FLUIDCRAFT_SHOTS_DIR and run with --ignored"]
fn solver_setup_scenes() {
    use crate::solver_setup::tests::{
        app_with, ARCH_BUILDING, ARCH_FAILED_CHECK, DOWNLOADING, FAILED, INSTALLED, INSTALLING,
        NOT_OFFERED,
    };
    use fluidcraft::solver_setup::Solver;
    let dir = std::path::PathBuf::from(
        std::env::var_os("FLUIDCRAFT_SHOTS_DIR").expect("set FLUIDCRAFT_SHOTS_DIR"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    // Draws frames until a label starts with `text`.
    let until = |shot: &mut Shot, app: &mut Workspace, text: &str| {
        let started = std::time::Instant::now();
        loop {
            let output = shot.frame(app, vec![]);
            let shown = crate::stage_layout_tests::labels(output);
            if shown.iter().any(|l| l.starts_with(text)) {
                return;
            }
            assert!(started.elapsed().as_secs() < 20, "{text}: {shown:?}");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    };

    // First start: no OpenFOAM found.
    let mut shot = Shot::new();
    let mut app = app_with(INSTALLED);
    app.solver_found(Solver::Missing, true);
    until(&mut shot, &mut app, "Fluidcraft needs OpenFOAM");
    shot.save(&mut app, &dir, "solver-01-first-start-offer");

    // First start: an older pinned pack is installed.
    let mut shot = Shot::new();
    let mut app = app_with(INSTALLED);
    app.solver_found(
        Solver::Outdated {
            installed: "20260714".into(),
        },
        true,
    );
    until(&mut shot, &mut app, "This Fluidcraft is tested");
    shot.save(&mut app, &dir, "solver-02-upgrade-offer");

    // Running: the download, then the installing step (no Cancel).
    for (name, script, step) in [
        (
            "solver-03-downloading",
            DOWNLOADING,
            "Downloading OpenFOAM 14",
        ),
        ("solver-04-installing", INSTALLING, "Installing OpenFOAM 14"),
    ] {
        let mut shot = Shot::new();
        let mut app = app_with(script);
        app.solver_found(Solver::Missing, true);
        until(&mut shot, &mut app, "Fluidcraft needs OpenFOAM");
        shot.click(&mut app, "Set up solver");
        until(&mut shot, &mut app, step);
        shot.save(&mut app, &dir, name);
    }

    // How it ended.
    for (name, script, headline) in [
        ("solver-05-installed", INSTALLED, "OpenFOAM 14 is set up."),
        ("solver-06-failed", FAILED, "Set up solver failed"),
        (
            "solver-11-not-offered",
            NOT_OFFERED,
            "openfoam.org's package source doesn't offer",
        ),
    ] {
        let mut shot = Shot::new();
        let mut app = app_with(script);
        app.solver_found(Solver::Missing, true);
        until(&mut shot, &mut app, "Fluidcraft needs OpenFOAM");
        shot.click(&mut app, "Set up solver");
        until(&mut shot, &mut app, headline);
        shot.save(&mut app, &dir, name);
    }

    // Cancelled during the download.
    let mut shot = Shot::new();
    let mut app = app_with(DOWNLOADING);
    app.solver_found(Solver::Missing, true);
    until(&mut shot, &mut app, "Fluidcraft needs OpenFOAM");
    shot.click(&mut app, "Set up solver");
    until(&mut shot, &mut app, "Downloading OpenFOAM 14");
    shot.click(&mut app, "Cancel");
    until(&mut shot, &mut app, "Set up solver was cancelled.");
    shot.save(&mut app, &dir, "solver-07-cancelled");

    // Preferences → OpenFOAM on Ubuntu, and the dialog opened from it.
    // The scan of this computer is answered with nothing found, so no
    // local folder appears in the picture.
    let mut shot = Shot::new();
    let mut app = app_with(INSTALLED);
    app.open_preferences_at(preferences::PAGE_OPENFOAM);
    app.prefs_dialog.installs = preferences::Pending::Ready(Vec::new());
    until(&mut shot, &mut app, "Set up solver…");
    shot.tab_to(&mut app, "Set up solver…");
    shot.snap(&mut app, &dir, "solver-08-preferences-ubuntu");
    shot.click(&mut app, "Set up solver…");
    until(
        &mut shot,
        &mut app,
        "Set up solver installs OpenFOAM, or repairs it",
    );
    shot.save(&mut app, &dir, "solver-09-preferences-dialog");

    // Preferences → OpenFOAM on another system.
    let mut shot = Shot::new();
    let mut app = app_with(INSTALLED);
    app.solver_setup.host = std::sync::Arc::new(crate::solver_setup::tests::Scripted {
        distro: fluidcraft::solver_setup::Distro::parse(
            "ID=fedora\nPRETTY_NAME=\"Fedora Linux 43\"\n",
        ),
        script: INSTALLED,
    });
    app.open_preferences_at(preferences::PAGE_OPENFOAM);
    app.prefs_dialog.installs = preferences::Pending::Ready(Vec::new());
    until(
        &mut shot,
        &mut app,
        "Set up solver works on Ubuntu and Arch Linux.",
    );
    shot.save(&mut app, &dir, "solver-10-preferences-other-system");

    // Arch: the package is built as the user and its libraries checked.
    let arch = |script| {
        let mut app = app_with(script);
        app.solver_setup.host = std::sync::Arc::new(crate::solver_setup::tests::Scripted {
            distro: fluidcraft::solver_setup::Distro::Arch,
            script,
        });
        app
    };
    let mut shot = Shot::new();
    let mut app = arch(ARCH_BUILDING);
    app.solver_found(Solver::Missing, true);
    until(&mut shot, &mut app, "Fluidcraft needs OpenFOAM");
    shot.click(&mut app, "Set up solver");
    until(&mut shot, &mut app, "Building the solver package");
    shot.save(&mut app, &dir, "solver-11-arch-building");

    // Arch: the library check failed (Arch's libraries changed).
    let mut shot = Shot::new();
    let mut app = arch(ARCH_FAILED_CHECK);
    app.solver_found(Solver::Missing, true);
    until(&mut shot, &mut app, "Fluidcraft needs OpenFOAM");
    shot.click(&mut app, "Set up solver");
    until(&mut shot, &mut app, "Set up solver failed");
    shot.save(&mut app, &dir, "solver-12-arch-library-check-failed");

    // Preferences → OpenFOAM on Arch.
    let mut shot = Shot::new();
    let mut app = arch(INSTALLED);
    app.open_preferences_at(preferences::PAGE_OPENFOAM);
    app.prefs_dialog.installs = preferences::Pending::Ready(Vec::new());
    until(&mut shot, &mut app, "Set up solver…");
    shot.save(&mut app, &dir, "solver-13-preferences-arch");
}

/// Animate (#139, #140) at 900 × 600 and 1280 × 800: its dialog with
/// Advanced shown, the first frame, paused, with its time over the view,
/// then a later frame after Step forward with the Plane moved. The case is a box of cells with a wave of |U| moving
/// along it, saved at nine times.
#[test]
#[ignore = "writes screenshots; run with FLUIDCRAFT_SHOTS_DIR set and --ignored"]
fn animation_scenes() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("FLUIDCRAFT_SHOTS_DIR").expect("set FLUIDCRAFT_SHOTS_DIR"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    WRITTEN.with(|written| written.borrow_mut().clear());
    let fixtures = SceneFolder::new("animation-scenes");
    let times = ["0", "0.25", "0.5", "0.75", "1", "1.25", "1.5", "1.75", "2"];
    let case = saved_case(fixtures.path(), &times);
    for (size, suffix) in [(SMALL, "900x600"), (SIZE, "1280x800")] {
        let mut shot = Shot::at(size);
        let mut app = results_read(&mut shot, &case);
        shot.click(&mut app, crate::animation::ANIMATE);
        assert_eq!(
            app.fields.animation.state(),
            crate::animation::State::Configuring,
            "{} {:?}",
            app.fields.status,
            app.fields.animate_unavailable(!app.case_editable())
        );
        for _ in 0..3 {
            shot.frame(&mut app, vec![]);
        }
        shot.click(&mut app, "Advanced");
        shot.snap(&mut app, &dir, &format!("animate-dialog-{suffix}"));
        // Read, it waits paused on the first frame for Play. Reduce motion
        // on only so later dialogs are snapped without their fade-in.
        app.prefs.reduce_motion = true;
        shot.click(&mut app, "OK");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while app.fields.animation.state() != crate::animation::State::Ready || app.fields.cutting()
        {
            assert!(
                std::time::Instant::now() < deadline,
                "{}",
                app.fields.status
            );
            shot.frame(&mut app, vec![]);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        shot.snap(&mut app, &dir, &format!("animation-first-frame-{suffix}"));
        // Stepped forward three frames, then the Plane moved (#140): the
        // moved Plane shows the same frame, in the range over all frames.
        for _ in 0..3 {
            shot.click(&mut app, crate::animation::STEP_FORWARD);
        }
        let (axis, offset) = app.fields.plane().unwrap();
        let [lo, hi] = app.fields.mesh_for(&case).unwrap().bounds;
        let a = axis as usize;
        let moved = lo[a] + 0.3 * (hi[a] - lo[a]);
        assert!((moved - offset).abs() > 1e-6);
        app.fields.set_plane(axis, moved);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while app.fields.cutting()
            || app.fields.section().unwrap().plane != app.fields.current_plane()
        {
            assert!(std::time::Instant::now() < deadline);
            shot.frame(&mut app, vec![]);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        shot.snap(
            &mut app,
            &dir,
            &format!("animation-stepped-moved-plane-{suffix}"),
        );
        // Playing from the first frame (#141), Pause shown: the clock is
        // held so it is caught on its second frame.
        while app.fields.animation.can_step(-1) {
            shot.click(&mut app, crate::animation::STEP_BACK);
        }
        let start = shot.ctx.input(|i| i.time) + 1.0;
        shot.clock = Some(start);
        shot.click(&mut app, crate::animation::PLAY);
        shot.clock = Some(start + 0.2);
        shot.snap(&mut app, &dir, &format!("animation-playing-{suffix}"));
        assert_eq!(
            app.fields.animation.state(),
            crate::animation::State::Playing
        );
        assert_eq!(app.fields.data.as_ref().unwrap().time, "0.5");
        // The Loop button pressed once (Loop) and again (Bounce) while it
        // plays (#142), the clock still held. The Results status is a live
        // region that changes at most every 0.3 s of real time: wait it out
        // so each shot shows its own announcement.
        let gap = std::time::Duration::from_millis(350);
        for name in ["loop", "bounce"] {
            std::thread::sleep(gap);
            shot.click(&mut app, crate::animation::LOOP);
            std::thread::sleep(gap);
            shot.snap(&mut app, &dir, &format!("animation-{name}-{suffix}"));
        }
        assert_eq!(
            app.fields.animation.repeat(),
            Some(fluidcraft::animation::Repeat::Bounce)
        );
        // Export video… (#143): its dialog (MP4, AV1 video, by default),
        // then writing (two of the Bounce pass's pictures handed over) with
        // progress and Cancel export, then finishing the file (every picture
        // handed over). The larger size also writes a sample MP4 file at
        // 720p.
        use crate::video_export as v;
        std::thread::sleep(gap);
        shot.click(&mut app, v::EXPORT_VIDEO);
        for _ in 0..3 {
            shot.frame(&mut app, vec![]);
        }
        shot.snap(&mut app, &dir, &format!("animation-export-dialog-{suffix}"));
        let sample = dir.join(format!("animation-export-sample-{suffix}.mp4"));
        let (open, gate) = std::sync::mpsc::channel();
        app.fields.export.gate = Some(gate);
        app.fields.export.chooser = crate::file_chooser::Chooser::choosing(sample.clone());
        shot.click(&mut app, "720p, 1280 × 720");
        shot.click(&mut app, v::EXPORT);
        open.send(()).unwrap();
        open.send(()).unwrap();
        let handed_over = |shot: &mut Shot, app: &mut Workspace, count: usize| {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
            while app
                .fields
                .export
                .progress()
                .is_none_or(|(_, done, _)| done < count)
            {
                assert!(
                    std::time::Instant::now() < deadline,
                    "{}",
                    app.fields.status
                );
                shot.frame(app, vec![]);
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            std::thread::sleep(gap);
        };
        handed_over(&mut shot, &mut app, 2);
        shot.snap(
            &mut app,
            &dir,
            &format!("animation-export-progress-{suffix}"),
        );
        // The rest handed over; the gate holds the file while it is
        // being finished.
        let (_, _, all) = app.fields.export.progress().expect("exporting");
        for _ in 2..all {
            open.send(()).unwrap();
        }
        handed_over(&mut shot, &mut app, all);
        shot.snap(
            &mut app,
            &dir,
            &format!("animation-export-finishing-{suffix}"),
        );
        drop(open);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
        while app.fields.export.progress().is_some() {
            assert!(
                std::time::Instant::now() < deadline,
                "{}",
                app.fields.status
            );
            shot.frame(&mut app, vec![]);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(
            app.fields.status.starts_with("Video exported"),
            "{}",
            app.fields.status
        );
        if size != SIZE {
            std::fs::remove_file(&sample).unwrap();
        }
    }
}

/// The study's unit system in Preferences → Units (#172), as `units-*.png`:
/// the Units page with a study open and with none, the Geometry menu
/// without unit items, and Model unit… with Resize the setup with the
/// model; each at 1280×800 and 900×600.
#[test]
#[ignore = "writes screenshots; run with FLUIDCRAFT_SHOTS_DIR set and --ignored"]
fn units_scenes() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("FLUIDCRAFT_SHOTS_DIR").expect("set FLUIDCRAFT_SHOTS_DIR"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    WRITTEN.with(|written| written.borrow_mut().clear());
    let tmp = crate::test_dirs::tempdir().unwrap();
    let fixtures = tmp.path();
    for (size, suffix) in [(SIZE, "large"), (SMALL, "small")] {
        let mut app = pipe_on(fixtures, GEOMETRY, &format!("units-{suffix}"));
        assert!(app.study_open());
        app.open_preferences_at(preferences::PAGE_UNITS_FOR_TESTS);
        Shot::at(size).save(&mut app, &dir, &format!("units-this-study-{suffix}"));

        let mut app = workspace();
        app.navigate(Route::Home);
        assert!(!app.study_open());
        app.open_preferences_at(preferences::PAGE_UNITS_FOR_TESTS);
        Shot::at(size).save(&mut app, &dir, &format!("units-no-study-{suffix}"));

        let mut shot = Shot::at(size);
        let mut app = pipe_on(fixtures, GEOMETRY, &format!("units-menu-{suffix}"));
        shot.frame(&mut app, vec![]);
        shot.frame(&mut app, vec![]);
        let row = app
            .branch_rect(crate::study_tree::Branch::Geometry)
            .left_center()
            + vec2(40.0, 0.0);
        shot.click_at(&mut app, row, egui::PointerButton::Secondary);
        shot.snap(&mut app, &dir, &format!("units-geometry-menu-{suffix}"));
        // Escape closes the menu; then Model unit… with the resize checked.
        shot.frame(
            &mut app,
            vec![crate::stage_layout_tests::key(
                egui::Key::Escape,
                egui::Modifiers::NONE,
            )],
        );
        app.open_model_unit(None);
        if let Some(dialog) = app.unit_dialog.as_mut() {
            dialog.scale = 0.0254;
            dialog.resize_setup = true;
        }
        shot.save(&mut app, &dir, &format!("units-model-unit-resize-{suffix}"));
    }

    // The Output bar (#32): Messages after a solve that converged by the
    // case's residualControl, and the convergence plot of that run.
    use output_bar::{Kind, Tab};
    let shot = Shot::new();
    let mut app = pipe_on(fixtures, SOLVE, "output-messages");
    for (kind, text, link) in [
        (Kind::Info, "Solving: Water, laminar, steady, on 4 ranks.", None),
        (Kind::Info, "Splitting the case for a parallel solve…", None),
        (Kind::Info, "Solving on 4 ranks…", None),
        (Kind::Info, "Joining the parallel results…", None),
        (Kind::Info, "Solve finished: converged by the case's own criterion (residualControl in system/fvSolution).", None),
    ] {
        app.output.push(kind, text, link);
    }
    shot.save(&mut app, &dir, "output-messages");
    let shot = Shot::new();
    let mut app = pipe_on(fixtures, SOLVE, "convergence-plot");
    app.output.history = (1..=300)
        .flat_map(|i: usize| {
            let x = i as f64;
            [
                (
                    i,
                    "Ux".to_owned(),
                    (-x / 45.0).exp() * (1.0 + 0.2 * (x / 7.0).sin()),
                ),
                (i, "Uy".to_owned(), 0.6 * (-x / 50.0).exp()),
                (
                    i,
                    "p".to_owned(),
                    0.9 * (-x / 60.0).exp() * (1.0 + 0.1 * (x / 5.0).cos()),
                ),
            ]
        })
        .collect();
    app.output.tab = Tab::Plot;
    shot.save(&mut app, &dir, "convergence-plot");
}

/// Preferences → General with old recovery snapshots deleted after 30 days
/// and with none deleted (#261), as `recovery-snapshots-*.png`.
#[test]
#[ignore = "writes screenshots; run with FLUIDCRAFT_SHOTS_DIR set and --ignored"]
fn recovery_snapshot_scenes() {
    let dir = std::env::var_os("FLUIDCRAFT_SHOTS_DIR").expect("FLUIDCRAFT_SHOTS_DIR");
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    WRITTEN.with(|written| written.borrow_mut().clear());
    text::install();
    for (size, suffix) in [(SIZE, "large"), (SMALL, "small")] {
        for (delete, state) in [(true, "on"), (false, "off")] {
            let shot = Shot::at(size);
            let mut app = Workspace::default();
            app.prefs.recovery_delete_old = delete;
            app.open_preferences_at(preferences::PAGE_GENERAL_FOR_TESTS);
            shot.save(
                &mut app,
                &dir,
                &format!("recovery-snapshots-{state}-{suffix}"),
            );
        }
    }
}

/// The Log (#251) after a mesh that fails its check, with the command that
/// ran and all it printed, as `output-log-*.png` at both window sizes.
#[test]
#[ignore = "writes screenshots; run with FLUIDCRAFT_SHOTS_DIR set and --ignored"]
fn log_scenes() {
    let dir = std::env::var_os("FLUIDCRAFT_SHOTS_DIR").expect("FLUIDCRAFT_SHOTS_DIR");
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    WRITTEN.with(|written| written.borrow_mut().clear());
    let fixtures = crate::test_dirs::tempdir().unwrap();
    for (size, suffix) in [(SIZE, "large"), (SMALL, "small")] {
        let mut shot = Shot::at(size);
        let mut app = pipe_on(fixtures.path(), MESH, &format!("output-log-{suffix}"));
        // The first recovery snapshot names a folder of this computer: it is
        // written, and recorded, before the log pictured starts.
        for _ in 0..40 {
            shot.frame(&mut app, vec![]);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        app.restart_log();
        log_a_failed_mesh(&mut app);
        app.output.tab = output_bar::Tab::Log;
        shot.save(&mut app, &dir, &format!("output-log-{suffix}"));
    }
}

/// The Log and the status after File → Close on a study whose mesh failed,
/// back in the empty setup (#254): nothing of the failure is left, as
/// `log-after-close-*.png`.
#[test]
#[ignore = "writes screenshots; run with FLUIDCRAFT_SHOTS_DIR set and --ignored"]
fn log_after_close_scenes() {
    let dir = std::env::var_os("FLUIDCRAFT_SHOTS_DIR").expect("FLUIDCRAFT_SHOTS_DIR");
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    WRITTEN.with(|written| written.borrow_mut().clear());
    for (size, suffix) in [(SIZE, "large"), (SMALL, "small")] {
        let mut shot = Shot::at(size);
        let mut app = Workspace::default();
        app.navigate(Route::Setup(MESH));
        let checkmesh_output =
            " ***Max skewness = 6.2, 3 highly skew faces detected which may impair the quality of the results\nFailed 1 mesh checks.\n";
        let quality = fluidcraft::of::parse_check_mesh(checkmesh_output);
        app.status = format!(
            "Operation failed: mesh failed quality check: {}",
            quality.failure_report()
        );
        shot.frame(&mut app, vec![]);
        // A study is open, with nothing unsaved to ask about.
        app.geometry = "model.step".into();
        app.file_close(&shot.ctx);
        assert!(app.home_page, "closed");
        app.navigate(Route::Setup(GEOMETRY));
        app.output.tab = output_bar::Tab::Log;
        shot.save(&mut app, &dir, &format!("log-after-close-{suffix}"));
    }
}

/// What the Log holds after a mesh that fails its check: the tools' records
/// as a run makes them, without running any.
fn log_a_failed_mesh(app: &mut Workspace) {
    use fluidcraft::run_log;
    let case = "/tmp/Pipe/Design 1/Scenario 1";
    let log = app.output.log.clone();
    app.output
        .push(output_bar::Kind::Info, "Meshing started.", None);
    let tool = |argv: &[&str], output: &str, end: &str| {
        let mut command = std::process::Command::new(argv[0]);
        command.args(&argv[1..]).current_dir(case);
        let mut run = run_log::scope_sync(&log, || run_log::command(&command));
        run.out(output.as_bytes());
        std::thread::sleep(std::time::Duration::from_millis(120));
        run.finish(end);
    };
    log.remark(&format!("Case lock taken: {case}"));
    tool(
        &["snappyHexMesh", "-case", case, "-overwrite"],
        "Finished meshing without any errors\nFinished meshing in = 0.11 s.\nEnd\n",
        "exit status 0",
    );
    let checkmesh_output =
        " ***Max skewness = 6.2, 3 highly skew faces detected which may impair the quality of the results\nFailed 1 mesh checks.\n";
    tool(
        &["checkMesh", "-case", case, "-latestTime"],
        checkmesh_output,
        "exit status 0",
    );
    log.remark("Case lock released");
    // The message a real run shows for this failure (#219): the parser names
    // the failed check, its measured value and the next step, instead of a
    // generic "mesh reported invalid".
    let quality = fluidcraft::of::parse_check_mesh(checkmesh_output);
    app.output.push(
        output_bar::Kind::Error,
        format!(
            "Failed: mesh failed quality check: {}",
            quality.failure_report()
        ),
        None,
    );
}

/// The External volume's faces take Boundary conditions (#182), as
/// `external-volume-*.png` at 1280×800: the Boundary conditions branch with
/// its six faces (a ground plane on z-min), the Boundary condition dialog on
/// a face, and Solve held back by faces with no flow coming in; then a new
/// study's six faces, listed open, at 900×600.
#[test]
#[ignore = "writes screenshots; run with FLUIDCRAFT_SHOTS_DIR set and --ignored"]
fn external_volume_faces_scenes() {
    use fluidcraft::domain::Face;
    let dir = std::path::PathBuf::from(
        std::env::var_os("FLUIDCRAFT_SHOTS_DIR").expect("set FLUIDCRAFT_SHOTS_DIR"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    WRITTEN.with(|written| written.borrow_mut().clear());
    let tmp = crate::test_dirs::tempdir().unwrap();
    let fixtures = tmp.path();
    // The generated box: its size not set, its faces listed all the same.
    let open = |name: &str, stage: usize| {
        let mut app = external_on(fixtures, stage, name);
        app.domain.enabled = false;
        app.apply_material(&["flow_box".into()], "default/fluid/dry_air");
        app.apply_material(&["body".into()], "default/solid/aluminium-6061-t6");
        app.domain.setup.faces.set(Face::ZMin, Boundary::Wall {});
        app
    };
    let mut app = open("external-volume-faces", BOUNDARY_CONDITIONS);
    app.condition_row_event(4, None, None);
    Shot::new().save(&mut app, &dir, "external-volume-faces");

    let mut app = open("external-volume-face-dialog", BOUNDARY_CONDITIONS);
    app.condition_row_event(3, None, None);
    app.open_boundary_dialog(None, None);
    if let Some(dialog) = app.boundary_dialog.as_mut() {
        dialog.boundary = Boundary::velocity(2.0);
    }
    Shot::new().save(&mut app, &dir, "external-volume-face-dialog");

    let mut app = open("external-volume-no-inflow", SOLVE);
    app.domain.setup.faces.set(Face::XMin, Boundary::Slip {});
    app.start_solve();
    Shot::new().save(&mut app, &dir, "external-volume-no-inflow");

    // A new study at 900×600: the six faces listed open, as they start.
    let mut app = external_on(
        fixtures,
        BOUNDARY_CONDITIONS,
        "external-volume-faces-new-study",
    );
    app.domain.enabled = false;
    app.apply_material(&["flow_box".into()], "default/fluid/dry_air");
    app.apply_material(&["body".into()], "default/solid/aluminium-6061-t6");
    // The tree scrolls: Initial conditions, under the faces, in view.
    app.browser
        .reveal(super::study_tree::Branch::InitialConditions.id());
    Shot::at(SMALL).save(&mut app, &dir, "external-volume-faces-new-study-900x600");
}

/// A field reached by Tab in a setup dialog has its whole text selected
/// (#47), at 1280×800 and 900×600: `dialog-field-selected-by-tab`, the
/// Edit scenario environment dialog with Temperature reached by Tab, and
/// `dialog-field-typed-over-by-tab`, Mesh sizes… with 8 typed into Number of
/// layers reached by Tab (3 before; not 38).
#[test]
#[ignore = "writes screenshots; run with FLUIDCRAFT_SHOTS_DIR set and --ignored"]
fn dialog_field_selected_by_tab_scenes() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("FLUIDCRAFT_SHOTS_DIR").expect("set FLUIDCRAFT_SHOTS_DIR"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    WRITTEN.with(|written| written.borrow_mut().clear());
    let tab = |shot: &mut Shot, app: &mut Workspace, name: &str| {
        for _ in 0..40 {
            shot.frame(
                app,
                vec![crate::stage_layout_tests::key(
                    egui::Key::Tab,
                    egui::Modifiers::NONE,
                )],
            );
            let output = shot.frame(app, vec![]);
            if crate::stage_layout_tests::focus_label(output).as_deref() == Some(name) {
                return;
            }
        }
        panic!("Tab never reached {name}");
    };
    for (size, suffix) in [(SIZE, "1280x800"), (SMALL, "900x600")] {
        let name = format!("dialog-field-selected-by-tab-{suffix}");
        let mut app = Workspace {
            home_page: false,
            ..Default::default()
        };
        app.navigate(Route::Setup(PHYSICS));
        app.open_environment_dialog(None);
        let mut shot = Shot::at(size);
        shot.frame(&mut app, vec![]);
        tab(&mut shot, &mut app, "Temperature [°C]");
        shot.snap(&mut app, &dir, &name);

        let name = format!("dialog-field-typed-over-by-tab-{suffix}");
        let mut app = Workspace {
            home_page: false,
            ..Default::default()
        };
        app.domain.enabled = true;
        app.domain.set_internal(true);
        app.domain.setup.internal = Some(Default::default());
        app.navigate(Route::Setup(MESH));
        app.open_mesh_dialog(None);
        let mut shot = Shot::at(size);
        shot.frame(&mut app, vec![]);
        tab(&mut shot, &mut app, "Number of layers");
        shot.frame(&mut app, vec![egui::Event::Text("8".into())]);
        let layers = (app
            .mesh_dialog
            .as_ref()
            .and_then(|d| d.draft.internal.as_ref()))
        .map(|i| i.wall_layers);
        assert_eq!(layers, Some(8), "{name}");
        shot.snap(&mut app, &dir, &name);
    }
}

/// The Solve dialog (#183) at 1280×800 and 900×600, over a meshed
/// Internal flow case: Control with a save interval that is not a whole
/// number of time steps (the warning and the estimate), Solution
/// control → Advection with First order chosen and focused, and the
/// Courant warning of a time step that lets the flow cross a cell in less
/// than one step (#241: 0.01 s steps at 1 m/s inflow over 2 mm cells).
#[test]
#[ignore = "writes screenshots; run with FLUIDCRAFT_SHOTS_DIR set and --ignored"]
fn solve_dialog_scenes() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("FLUIDCRAFT_SHOTS_DIR").expect("set FLUIDCRAFT_SHOTS_DIR"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    WRITTEN.with(|written| written.borrow_mut().clear());
    for (size, suffix) in [(SIZE, "1280x800"), (SMALL, "900x600")] {
        for scene in ["control-warning", "advection", "courant-warning"] {
            let name = format!("solve-dialog-{scene}-{suffix}");
            let folder = SceneFolder::new(&name);
            let (mut app, _case) = super::stages::tests::open_case(folder.path());
            app.select_branch(super::study_tree::Branch::Solve);
            app.open_solve_dialog(None);
            if let Some(dialog) = app.solve_dialog.as_mut() {
                dialog.fields.fixed = true;
                if scene == "courant-warning" {
                    // #241: the owner's diverged case's settings — 0.01 s
                    // steps at a 1 m/s inflow over 2 mm cells. The case
                    // stays Internal flow, so nothing disagrees with it.
                    dialog.fields.time_step = "0.01".into();
                    let internal = app.domain.setup.internal.take().unwrap_or_default();
                    app.domain.setup.internal = Some(fluidcraft::internal_flow::InternalFlow {
                        cell_size: 0.002,
                        boundaries: std::collections::BTreeMap::from([(
                            "inlet".to_owned(),
                            fluidcraft::internal_flow::Boundary::velocity(1.0),
                        )]),
                        ..internal
                    });
                } else {
                    dialog.fields.save_interval = "0.0025".into();
                }
            }
            let mut shot = Shot::at(size);
            shot.frame(&mut app, vec![]);
            if scene == "advection" {
                shot.click(&mut app, "Advection: First order");
            }
            shot.snap(&mut app, &dir, &name);
        }
    }
}

/// The View toolbar's Solve opens the Solve dialog (#221), at 1280×800 and
/// 900×600, over a meshed Internal flow case: `solve-dialog-from-toolbar`
/// right after the click (focus on Fixed time step, nothing started), and
/// `solve-dialog-solve-meshes-first`, the dialog's Solve pressed while the
/// mesh must be generated again: #48 meshes first — the stale mesh is the
/// only thing Solve needs, so the mesh is queued behind the document
/// capture and the solve waits for it; no list opens and nothing else
/// starts.
#[test]
#[ignore = "writes screenshots; run with FLUIDCRAFT_SHOTS_DIR set and --ignored"]
fn solve_dialog_from_toolbar_scenes() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("FLUIDCRAFT_SHOTS_DIR").expect("set FLUIDCRAFT_SHOTS_DIR"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    WRITTEN.with(|written| written.borrow_mut().clear());
    for (size, suffix) in [(SIZE, "1280x800"), (SMALL, "900x600")] {
        for needs in [false, true] {
            let name = if needs {
                format!("solve-dialog-solve-meshes-first-{suffix}")
            } else {
                format!("solve-dialog-from-toolbar-{suffix}")
            };
            let folder = SceneFolder::new(&name);
            let (mut app, _case) = super::stages::tests::open_case(folder.path());
            app.select_branch(super::study_tree::Branch::Solve);
            let mut shot = Shot::at(size);
            shot.frame(&mut app, vec![]);
            if needs {
                app.marks.mesh_stale = true;
            }
            shot.click(&mut app, crate::toolbar::SOLVE_NAME);
            assert!(app.solve_dialog.is_some(), "{name}: {}", app.status);
            if needs {
                // A modal's first frame lays it out unseen.
                shot.frame(&mut app, vec![]);
                shot.click(&mut app, super::solve_dialog::SOLVE_BUTTON_NAME);
                // #48: the stale mesh is the only thing Solve needs, so it
                // meshes first: the mesh is queued behind the document
                // capture and the solve waits for it. No list opens — that
                // is what the old lists-needs shot showed before #48. The
                // queued mesh is cancelled here, as in
                // `stage_layout_tests`: the scene reads state, it must not
                // run the mesher. The shot shows the mesh-first notice the
                // user sees; the cancel is test hygiene, not a user action,
                // so its status is put back.
                assert_eq!(app.status, toolbar::MESH_THEN_SOLVE, "{name}");
                assert!(app.solve_after_mesh, "{name}: the solve waits for the mesh");
                assert!(
                    !app.toolbar.readiness_open,
                    "{name}: the mesh is the only need, so no list opens"
                );
                assert!(
                    matches!(app.capture_dispatch(), Some(Command::Mesh { .. })),
                    "{name}: the mesh is queued behind the capture"
                );
                app.cancel_pending_dispatch();
                app.status = toolbar::MESH_THEN_SOLVE.to_string();
            }
            assert!(
                app.capture_dispatch().is_none(),
                "{name}: nothing is queued to run"
            );
            shot.snap(&mut app, &dir, &name);
        }
    }
}

/// The External volume's faces in the 3D view (#184), as
/// `volume-*-<size>.png` at 1280×800 and 900×600: the Boundary conditions
/// branch with the box drawn over the model, coloured by condition with
/// the legend (a ground plane on z-min); a face picked by a click, its row
/// selected in the tree; and Boundary condition… opened from the view's
/// menu on the face picked.
#[test]
#[ignore = "writes screenshots; run with FLUIDCRAFT_SHOTS_DIR set and --ignored"]
fn external_volume_view_scenes() {
    use fluidcraft::domain::Face;
    let dir = std::path::PathBuf::from(
        std::env::var_os("FLUIDCRAFT_SHOTS_DIR").expect("set FLUIDCRAFT_SHOTS_DIR"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    WRITTEN.with(|written| written.borrow_mut().clear());
    let tmp = crate::test_dirs::tempdir().unwrap();
    let fixtures = tmp.path();
    for (size, suffix) in [(SIZE, "1280x800"), (SMALL, "900x600")] {
        let open = |name: &str| {
            let mut app = external_on(fixtures, BOUNDARY_CONDITIONS, &format!("{name}-{suffix}"));
            app.domain.enabled = false;
            app.apply_material(&["flow_box".into()], "default/fluid/dry_air");
            app.apply_material(&["body".into()], "default/solid/aluminium-6061-t6");
            app.domain.setup.faces.set(Face::ZMin, Boundary::Wall {});
            app
        };
        let mut app = open("volume-faces-in-view");
        let mut shot = Shot::at(size);
        shot.frame(&mut app, vec![egui::Event::PointerGone]);
        shot.snap(&mut app, &dir, &format!("volume-faces-in-view-{suffix}"));

        // y-min, the face toward the viewer, picked by a click.
        let mut app = open("volume-face-picked");
        let mut shot = Shot::at(size);
        shot.frame(&mut app, vec![]);
        shot.frame(&mut app, vec![]);
        let at = app
            .volume_cache
            .as_ref()
            .unwrap()
            .point_inside(Face::YMin as usize);
        shot.click_and_leave(&mut app, at);
        assert_eq!(app.selected_face, Some(Face::YMin));
        for _ in 0..12 {
            shot.frame(&mut app, vec![egui::Event::PointerGone]);
        }
        shot.snap(&mut app, &dir, &format!("volume-face-picked-{suffix}"));

        // Right-click on it, then Boundary condition….
        let mut app = open("volume-face-dialog");
        let mut shot = Shot::at(size);
        shot.frame(&mut app, vec![]);
        shot.frame(&mut app, vec![]);
        let at = app
            .volume_cache
            .as_ref()
            .unwrap()
            .point_inside(Face::YMin as usize);
        shot.click_at(&mut app, at, egui::PointerButton::Secondary);
        shot.click(
            &mut app,
            super::boundary_conditions::BOUNDARY_CONDITION_ITEM,
        );
        assert!(app.boundary_dialog.is_some(), "{}", app.status);
        shot.frame(&mut app, vec![egui::Event::PointerGone]);
        shot.snap(&mut app, &dir, &format!("volume-face-dialog-{suffix}"));

        // Every face a different type: the legend's six rows, the box
        // clear of them as it is fitted and orbited with a corner down.
        for (view, yaw_pitch) in [("fit", None), ("corner-down", Some((0.785, 0.62)))] {
            let name = format!("volume-six-types-{view}-{suffix}");
            let mut app = open(&name);
            let six = [
                Boundary::velocity(1.),
                Boundary::pressure(0.),
                Boundary::Slip {},
                Boundary::MassFlowRate {
                    mass_flow_kg_s: 0.1,
                    reverse: false,
                },
                Boundary::VolumeFlowRate {
                    volume_flow_m3_s: 1e-4,
                    profile: fluidcraft::internal_flow::Profile::Constant,
                    reverse: false,
                },
                Boundary::Wall {},
            ];
            for (face, boundary) in Face::ALL.into_iter().zip(six) {
                app.domain.setup.faces.set(face, boundary);
            }
            if let Some((yaw, pitch)) = yaw_pitch {
                (app.yaw, app.pitch) = (yaw, pitch);
            }
            let mut shot = Shot::at(size);
            shot.frame(&mut app, vec![egui::Event::PointerGone]);
            shot.snap(&mut app, &dir, &name);
        }

        // A model without a current preview (an older document): the box
        // can't be sized, and the view says so.
        let mut app = open("volume-no-preview");
        app.preview_mesh = None;
        let mut shot = Shot::at(size);
        shot.frame(&mut app, vec![egui::Event::PointerGone]);
        shot.snap(&mut app, &dir, &format!("volume-no-preview-{suffix}"));
    }
}

/// An ASCII STL of a box `size` mm (x × y × z) from the origin, one unnamed
/// solid, at `path`.
fn box_stl(path: &std::path::Path, size: [f64; 3]) -> String {
    let p = |x: u8, y: u8, z: u8| {
        [
            f64::from(x) * size[0],
            f64::from(y) * size[1],
            f64::from(z) * size[2],
        ]
    };
    let quads = [
        [p(0, 0, 0), p(0, 1, 0), p(1, 1, 0), p(1, 0, 0)],
        [p(0, 0, 1), p(1, 0, 1), p(1, 1, 1), p(0, 1, 1)],
        [p(0, 0, 0), p(1, 0, 0), p(1, 0, 1), p(0, 0, 1)],
        [p(0, 1, 0), p(0, 1, 1), p(1, 1, 1), p(1, 1, 0)],
        [p(0, 0, 0), p(0, 0, 1), p(0, 1, 1), p(0, 1, 0)],
        [p(1, 0, 0), p(1, 1, 0), p(1, 1, 1), p(1, 0, 1)],
    ];
    let mut text = String::from("solid plate\n");
    for [a, b, c, d] in quads {
        for t in [[a, b, c], [a, c, d]] {
            text.push_str("facet normal 0 0 0\nouter loop\n");
            for v in t {
                text.push_str(&format!("vertex {} {} {}\n", v[0], v[1], v[2]));
            }
            text.push_str("endloop\nendfacet\n");
        }
    }
    text.push_str("endsolid plate\n");
    std::fs::write(path, text).unwrap();
    path.to_string_lossy().into_owned()
}

/// A new External flow study whose first model is a 4 × 80 × 120 mm plate
/// (x × y × z), imported as a new study's model is: its External volume is
/// fitted with #17's clearances (#169).
pub(crate) fn plate_study(fixtures: &std::path::Path, stage: usize, name: &str) -> Workspace {
    box_study(fixtures, stage, name, [4., 80., 120.])
}

/// A new External flow study, as [`plate_study`], whose first model is a
/// box `size` mm (x × y × z).
pub(crate) fn box_study(
    fixtures: &std::path::Path,
    stage: usize,
    name: &str,
    size: [f64; 3],
) -> Workspace {
    let mut app = external_on(fixtures, GEOMETRY, name);
    app.apply_setup_value(&serde_json::Value::Null, true);
    app.domain.set_internal(false);
    app.home_page = false;
    app.apply_material(&["flow_box".into()], "default/fluid/dry_air");
    app.apply_material(&["body".into()], "default/solid/aluminium-6061-t6");
    let folder = fixtures.join(format!("plate-{name}"));
    std::fs::create_dir_all(&folder).unwrap();
    let plate = box_stl(&folder.join("plate.stl"), size);
    app.import_model_command(plate, Some(0.001));
    crate::home::tests::drain(&mut app);
    assert!(!app.domain.fit_to_model, "{}", app.status);
    app.history.clear();
    app.navigate(Route::Setup(stage));
    app
}

/// The External volume as a piece of the Design (#169), as
/// `volume-*.png` at 1280×800 and 900×600: outlined on Geometry; selected,
/// with its handles and its settings beside the view; a face handle being
/// dragged, its clearance shown; a 4 × 80 × 120 mm plate after Fit to model
/// (#17's clearances), and with Below then typed as 290 mm (#198); the
/// Boundary conditions branch showing the inflow; and the cell size warning
/// on Mesh and in Messages.
#[test]
#[ignore = "writes screenshots; run with FLUIDCRAFT_SHOTS_DIR set and --ignored"]
fn external_volume_169_scenes() {
    use fluidcraft::domain::Face;
    let dir = std::path::PathBuf::from(
        std::env::var_os("FLUIDCRAFT_SHOTS_DIR").expect("set FLUIDCRAFT_SHOTS_DIR"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    WRITTEN.with(|written| written.borrow_mut().clear());
    let tmp = crate::test_dirs::tempdir().unwrap();
    let fixtures = tmp.path();
    for (size, suffix) in [(SIZE, "1280x800"), (SMALL, "900x600")] {
        let open = |name: &str, stage: usize| {
            let mut app = external_on(fixtures, stage, &format!("{name}-{suffix}"));
            app.domain.enabled = false;
            app.apply_material(&["flow_box".into()], "default/fluid/dry_air");
            app.apply_material(&["body".into()], "default/solid/aluminium-6061-t6");
            app.legacy_box_pending = true;
            app.settle_legacy_box();
            app.history.clear();
            app
        };
        // Outlined on Geometry.
        let mut app = open("volume-outlined", GEOMETRY);
        let mut shot = Shot::at(size);
        shot.frame(&mut app, vec![egui::Event::PointerGone]);
        shot.snap(
            &mut app,
            &dir,
            &format!("volume-outlined-geometry-{suffix}"),
        );

        // Selected by a click: its handles and its settings.
        let mut app = open("volume-selected", GEOMETRY);
        let mut shot = Shot::at(size);
        shot.frame(&mut app, vec![]);
        shot.frame(&mut app, vec![]);
        let at = app
            .volume_cache
            .as_ref()
            .unwrap()
            .point_inside(Face::ZMax as usize);
        shot.click_and_leave(&mut app, at);
        assert!(app.volume_selected(), "{}", app.status);
        shot.snap(&mut app, &dir, &format!("volume-selected-{suffix}"));

        // A drag of the x-max handle in progress.
        let mut app = open("volume-drag", GEOMETRY);
        app.select_volume();
        let mut shot = Shot::at(size);
        for _ in 0..4 {
            shot.frame(&mut app, vec![]);
        }
        let from = app.volume_handle(Face::XMax).expect("its handle");
        let to = app.volume_handle(Face::XMin).unwrap();
        let along = (from - to).normalized();
        shot.frame(&mut app, vec![egui::Event::PointerMoved(from)]);
        shot.frame(
            &mut app,
            vec![egui::Event::PointerButton {
                pos: from,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        for i in 1..=6 {
            shot.frame(
                &mut app,
                vec![egui::Event::PointerMoved(from + along * 10. * i as f32)],
            );
        }
        assert!(app.volume_dragging().is_some(), "{}", app.status);
        // Held: the frames of the snapshot keep the button down.
        shot.snap(&mut app, &dir, &format!("volume-handle-drag-{suffix}"));

        // The plate, fitted: 600 mm on every side, 1800 mm downstream.
        let mut app = plate_study(fixtures, GEOMETRY, &format!("volume-plate-fit-{suffix}"));
        app.select_volume();
        let mut shot = Shot::at(size);
        shot.frame(&mut app, vec![egui::Event::PointerGone]);
        shot.snap(&mut app, &dir, &format!("volume-plate-fit-{suffix}"));

        // #198: the plate fitted, then Below typed as 290 mm, less than
        // half of Fit's 600 mm, where Fit put the mesher's seed point.
        let mut app = plate_study(fixtures, GEOMETRY, &format!("volume-plate-below-{suffix}"));
        app.select_volume();
        let mut shot = Shot::at(size);
        for _ in 0..3 {
            shot.frame(&mut app, vec![]);
        }
        shot.set_value(&mut app, "Below (z-min) [mm]", 290.);
        shot.frame(&mut app, vec![egui::Event::PointerGone]);
        shot.snap(&mut app, &dir, &format!("volume-plate-below-290-{suffix}"));

        // Boundary conditions: the inflow on its line.
        let mut app = open("volume-inflow", BOUNDARY_CONDITIONS);
        let mut shot = Shot::at(size);
        shot.frame(&mut app, vec![egui::Event::PointerGone]);
        shot.snap(&mut app, &dir, &format!("volume-inflow-line-{suffix}"));

        // Boundary conditions: a double-click on a face opens its dialog.
        let mut app = open("volume-face-double-click", BOUNDARY_CONDITIONS);
        let mut shot = Shot::at(size);
        shot.frame(&mut app, vec![]);
        shot.frame(&mut app, vec![]);
        let at = app
            .volume_cache
            .as_ref()
            .unwrap()
            .point_inside(Face::XMin as usize);
        shot.click_at(&mut app, at, egui::PointerButton::Primary);
        shot.click_at(&mut app, at, egui::PointerButton::Primary);
        shot.frame(&mut app, vec![egui::Event::PointerGone]);
        assert!(app.boundary_dialog.is_some(), "{}", app.status);
        shot.snap(
            &mut app,
            &dir,
            &format!("volume-face-double-click-{suffix}"),
        );

        // The plate's cell size: on Mesh and in Messages.
        let mut app = plate_study(fixtures, MESH, &format!("volume-cell-{suffix}"));
        app.output_started(Some(Operation::Solve));
        let mut shot = Shot::at(size);
        shot.frame(&mut app, vec![egui::Event::PointerGone]);
        shot.snap(&mut app, &dir, &format!("volume-cell-warning-{suffix}"));
    }
}

/// Fit's refinement region near the model (#192), as `fit-region-*.png` at
/// 1280×800 and 900×600: the 4 × 80 × 120 mm plate after Fit to model, the
/// External volume selected with the region listed in its settings under
/// Refine near the model; the same with Refine near the model unchecked,
/// the region not used and the cell size warning back (in Messages after
/// Solve's checks too); and the Mesh branch with Messages after Solve's
/// checks, with no cell size warning.
#[test]
#[ignore = "writes screenshots; run with FLUIDCRAFT_SHOTS_DIR set and --ignored"]
fn fit_region_192_scenes() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("FLUIDCRAFT_SHOTS_DIR").expect("set FLUIDCRAFT_SHOTS_DIR"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    WRITTEN.with(|written| written.borrow_mut().clear());
    let tmp = crate::test_dirs::tempdir().unwrap();
    let fixtures = tmp.path();
    for (size, suffix) in [(SIZE, "1280x800"), (SMALL, "900x600")] {
        // As #169's Fit left the plate (cells of 21 mm, no region), then
        // Fit to model pressed.
        let mut app = plate_study(fixtures, GEOMETRY, &format!("fit-region-{suffix}"));
        app.domain.setup.refinement_regions.clear();
        app.domain.setup.cell_size = 0.021;
        app.select_volume();
        let mut shot = Shot::at(size);
        let output = shot.frame(&mut app, vec![egui::Event::PointerGone]);
        let tree = output.platform_output.accesskit_update.expect("accesskit");
        let (fit, _) = (tree.nodes.iter())
            .find(|(_, n)| n.label() == Some("Fit to model"))
            .expect("Fit to model");
        shot.frame(
            &mut app,
            vec![egui::Event::AccessKitActionRequest(
                egui::accesskit::ActionRequest {
                    action: egui::accesskit::Action::Click,
                    target_tree: egui::accesskit::TreeId::ROOT,
                    target_node: *fit,
                    data: None,
                },
            )],
        );
        assert_eq!(
            app.domain.setup.refinement_regions.len(),
            1,
            "{}",
            app.status
        );
        shot.snap(&mut app, &dir, &format!("fit-region-listed-{suffix}"));

        // Refine near the model unchecked: the region listed as not used,
        // and the cell size warning back, in the settings and in Messages.
        let output = shot.frame(&mut app, vec![egui::Event::PointerGone]);
        let tree = output.platform_output.accesskit_update.expect("accesskit");
        let (check, _) = (tree.nodes.iter())
            .find(|(_, n)| n.label() == Some(super::commands::REFINE_NEAR_MODEL))
            .expect("Refine near the model");
        let check = *check;
        shot.frame(
            &mut app,
            vec![egui::Event::AccessKitActionRequest(
                egui::accesskit::ActionRequest {
                    action: egui::accesskit::Action::Click,
                    target_tree: egui::accesskit::TreeId::ROOT,
                    target_node: check,
                    data: None,
                },
            )],
        );
        assert!(!app.domain.setup.refine_near_model, "{}", app.status);
        app.output_started(Some(Operation::Solve));
        shot.snap(&mut app, &dir, &format!("fit-region-off-{suffix}"));

        let mut app = plate_study(fixtures, MESH, &format!("fit-region-mesh-{suffix}"));
        assert!(
            app.volume_warnings().is_empty(),
            "{:?}",
            app.volume_warnings()
        );
        app.output_started(Some(Operation::Solve));
        let mut shot = Shot::at(size);
        shot.frame(&mut app, vec![egui::Event::PointerGone]);
        shot.snap(&mut app, &dir, &format!("fit-region-mesh-{suffix}"));
    }
}

/// #240: the one Home orientation every 3D view shares, as
/// `view-menu-look-at-plane.png` and `home-orientation-results.png`:
/// the View → Camera and surface menu open on the Results view, with
/// "Look at plane" beside the camera actions; and the Results view after
/// Home with an X plane selected in the slices — turned away and zoomed
/// in beforehand, Home puts it back at the Geometry view's shared
/// orientation with fit zoom and zero pan, not facing the selected plane.
#[test]
#[ignore = "writes screenshots; run with FLUIDCRAFT_SHOTS_DIR set and --ignored"]
fn home_orientation_240_scenes() {
    use fluidcraft::section::Axis;
    let dir = std::path::PathBuf::from(
        std::env::var_os("FLUIDCRAFT_SHOTS_DIR").expect("set FLUIDCRAFT_SHOTS_DIR"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    WRITTEN.with(|written| written.borrow_mut().clear());
    // The Results status line changes at most every 0.3 s.
    let settle = || std::thread::sleep(std::time::Duration::from_millis(350));
    let tmp = SceneFolder::new("home-orientation-240");

    // The View → Camera and surface menu open on the Results view: "Look
    // at plane" faces the selected plane, the action Home used to do
    // there (#240).
    let mut shot = Shot::new();
    let mut app = results(&mut shot, tmp.path());
    settle();
    shot.click(&mut app, "View");
    shot.click(&mut app, "Camera and surface");
    shot.snap(&mut app, &dir, "view-menu-look-at-plane");

    // The Results view after Home with an X plane selected in the slices:
    // the one orientation every 3D view shares — the Geometry view's —
    // whatever plane is selected, not facing the selected plane (#240).
    let mut shot = Shot::new();
    let mut app = results(&mut shot, tmp.path());
    app.fields.set_plane(Axis::X, 0.5);
    // Turned away from the plane and zoomed in, so Home's effect is the
    // whole picture.
    (app.fields.yaw, app.fields.pitch, app.fields.roll) = (2.0, 1.0, 0.7);
    app.fields.zoom = 4.0;
    settle();
    shot.tab_to(&mut app, "Field section view");
    shot.frame(
        &mut app,
        vec![egui::Event::Key {
            key: egui::Key::Home,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    // The self-check: Home gives the one shared orientation — level, at
    // fit zoom — not facing the selected plane (#240).
    assert_eq!(
        (app.fields.yaw, app.fields.pitch),
        (super::HOME_YAW, super::HOME_PITCH),
        "Home gives the one shared orientation, whatever plane is selected"
    );
    assert_eq!(app.fields.roll, 0.0, "Home is level");
    assert_eq!(app.fields.zoom, 1.0, "Home fits");
    settle();
    shot.snap(&mut app, &dir, "home-orientation-results");
}

/// #306: Changing a plane keeps the view where it was, as
/// `plane-change-keeps-view.png` at 1280×800: the Results view turned
/// away from the default plane and zoomed in, then the Plane normal
/// combo changed to another axis by keyboard — the camera stays where
/// the user left it (orientation, zoom and pan); "Look at plane" is
/// the action that faces a plane.
#[test]
#[ignore = "writes screenshots; run with FLUIDCRAFT_SHOTS_DIR set and --ignored"]
fn plane_change_keeps_view_306_scenes() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("FLUIDCRAFT_SHOTS_DIR").expect("set FLUIDCRAFT_SHOTS_DIR"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    WRITTEN.with(|written| written.borrow_mut().clear());
    // The Results status line changes at most every 0.3 s.
    let settle = || std::thread::sleep(std::time::Duration::from_millis(350));
    let tmp = SceneFolder::new("plane-change-keeps-view");

    let mut shot = Shot::new();
    let mut app = results(&mut shot, tmp.path());
    // The camera the user left somewhere of their own: turned away from
    // the default Y plane, zoomed in and panned.
    (app.fields.yaw, app.fields.pitch, app.fields.roll) = (2.0, 1.0, 0.7);
    app.fields.zoom = 4.0;
    settle();
    // The normal changes by keyboard, as the regression test does: Tab
    // to the combo, Enter opens it, ArrowDown walks the axes, Enter
    // chooses.
    shot.tab_to(&mut app, "Plane normal: Y");
    let press = |shot: &mut Shot, app: &mut Workspace, key| {
        shot.frame(
            app,
            vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
    };
    press(&mut shot, &mut app, egui::Key::Enter);
    let mut chosen = None;
    for _ in 0..4 {
        let focused = crate::stage_layout_tests::focus_label(shot.frame(&mut app, vec![]));
        if focused.as_deref().is_some_and(|f| f == "X" || f == "Z") {
            press(&mut shot, &mut app, egui::Key::Enter);
            chosen = focused;
            break;
        }
        press(&mut shot, &mut app, egui::Key::ArrowDown);
    }
    let chosen = chosen.expect("an axis chosen in the combo");
    // The self-check: the plane changed its normal; the camera did not
    // (#306).
    assert_eq!(
        (
            app.fields.yaw,
            app.fields.pitch,
            app.fields.roll,
            app.fields.zoom
        ),
        (2.0, 1.0, 0.7, 4.0),
        "the camera stays where the user left it (#306)"
    );
    assert_eq!(
        app.fields
            .slices
            .selected_slice()
            .map(|s| s.axis.name().to_owned()),
        Some(chosen),
        "the combo's choice"
    );
    settle();
    shot.snap(&mut app, &dir, "plane-change-keeps-view");
}

/// The thin-model cell warning (#224), as `fit-thin-sheet-warning*.png` at
/// 1280×800: a 2 × 200 × 300 mm sheet study, the External volume selected
/// and Fit to model run. The sheet's thickness can't be resolved within
/// the mesher's 500,000-cell limit, so the status line and the External
/// volume's settings name the thickness, the cell it needs and the finest
/// cell the mesher can make near it; the same warning in Messages after
/// Solve's checks.
#[test]
#[ignore = "writes screenshots; run with FLUIDCRAFT_SHOTS_DIR set and --ignored"]
fn thin_model_cell_warning_224_scenes() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("FLUIDCRAFT_SHOTS_DIR").expect("set FLUIDCRAFT_SHOTS_DIR"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    WRITTEN.with(|written| written.borrow_mut().clear());
    let fixtures = SceneFolder::new("thin-model-cell-warning");
    let mut app = box_study(fixtures.path(), GEOMETRY, "fit-sheet", [2., 200., 300.]);
    app.select_volume();
    app.fit_volume();
    // The scene fails loudly if the wording regresses, as the test in
    // volume_view_tests checks the same.
    let said = "the model's thinnest part is 2 mm thick and needs cells of 1 mm or finer to be resolved, but within the mesher's 500,000-cell limit it can make only cells of 8 mm near it";
    assert!(app.status.contains(said), "{}", app.status);
    let mut shot = Shot::new();
    shot.frame(&mut app, vec![egui::Event::PointerGone]);
    shot.snap(&mut app, &dir, "fit-thin-sheet-warning");

    // The same warning in Messages, after Solve's checks.
    app.output_started(Some(Operation::Solve));
    shot.frame(&mut app, vec![egui::Event::PointerGone]);
    shot.snap(&mut app, &dir, "fit-thin-sheet-warning-messages");
}

/// A Plane's handle in the Results view (#195), as `plane-handle-*.png` at
/// 1280×800 and 900×600: Plane 1 selected by a click on it in the view,
/// with its handle; a drag of the handle in progress, its offset shown as a
/// dimension; and the Plane at its new offset, its summary said.
#[test]
#[ignore = "writes screenshots; run with FLUIDCRAFT_SHOTS_DIR set and --ignored"]
fn plane_handle_195_scenes() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("FLUIDCRAFT_SHOTS_DIR").expect("set FLUIDCRAFT_SHOTS_DIR"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    WRITTEN.with(|written| written.borrow_mut().clear());
    // The Results status line changes at most every 0.3 s.
    let settle = || std::thread::sleep(std::time::Duration::from_millis(350));
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    for (size, suffix) in [(SIZE, "1280x800"), (SMALL, "900x600")] {
        let tmp = SceneFolder::new(&format!("plane-handle-{suffix}"));
        let mut shot = Shot::at(size);
        let mut app = results(&mut shot, tmp.path());
        let one = app.fields.slices.selected().unwrap();
        // A second Plane, then a click on Plane 1 (y = 0.75 m) in the view.
        app.toolbar_slice();
        // The view turned to face Plane 2; the user turns it back.
        (app.fields.yaw, app.fields.pitch) = (0.25, 0.2);
        for _ in 0..4 {
            shot.frame(&mut app, vec![]);
        }
        let at = app.fields.screen_point([0.9, 0.75, 0.5]).unwrap();
        settle();
        shot.click_and_leave(&mut app, at);
        settle();
        assert_eq!(
            app.fields.slices.selected(),
            Some(one),
            "{}",
            app.fields.status
        );
        shot.snap(&mut app, &dir, &format!("plane-handle-selected-{suffix}"));

        // A drag of its handle in progress, 0.4 m along its normal.
        let handle = app.fields.handle_drawn().expect("its handle");
        let by = app.fields.handle_points(0.4).unwrap();
        let along = handle.along.normalized();
        shot.frame(&mut app, vec![egui::Event::PointerMoved(handle.at)]);
        shot.frame(&mut app, vec![button(handle.at, true)]);
        let mut last = handle.at;
        for i in 1..=6 {
            last = handle.at + along * by * i as f32 / 6.;
            shot.frame(&mut app, vec![egui::Event::PointerMoved(last)]);
        }
        assert!(
            app.fields.plane_dragging().is_some(),
            "{}",
            app.fields.status
        );
        // Held: the frames of the snapshot keep the button down.
        shot.snap(&mut app, &dir, &format!("plane-handle-drag-{suffix}"));

        // Released: the Plane at its new offset, its summary said.
        shot.frame(&mut app, vec![button(last, false)]);
        shot.frame(&mut app, vec![egui::Event::PointerGone]);
        settle();
        shot.frame(&mut app, vec![]);
        settle();
        assert!(app.fields.plane_dragging().is_none());
        shot.snap(&mut app, &dir, &format!("plane-handle-moved-{suffix}"));
    }
}

/// The delete-results confirmation while a Solve waits on stale results
/// (#202), as `stale-solve-confirmation-<size>.png`: the modal over the
/// Solve stage, naming how many saved results and up to what time would be
/// deleted, with the safe control focused.
#[test]
#[ignore = "writes screenshots; run with FLUIDCRAFT_SHOTS_DIR set and --ignored"]
fn stale_solve_scenes() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("FLUIDCRAFT_SHOTS_DIR").expect("set FLUIDCRAFT_SHOTS_DIR"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    WRITTEN.with(|written| written.borrow_mut().clear());
    for (size, suffix) in [(SIZE, "1280x800"), (SMALL, "900x600")] {
        let name = format!("stale-solve-confirmation-{suffix}");
        let folder = SceneFolder::new(&name);
        let (mut app, _case) = super::stages::tests::open_case(folder.path());
        app.select_branch(super::study_tree::Branch::Solve);
        // The case was solved before its setup changed: the results are
        // kept and stale, so Solve asks before deleting them.
        app.marks.results_stale = true;
        app.refresh_disk();
        app.start_solve();
        let mut shot = Shot::at(size);
        shot.snap(&mut app, &dir, &name);
    }
}

/// The status a solve says before it continues a stopped run (#213), as
/// `solve-continues-from-<size>.png`: the Solve stage's status line naming
/// the last saved time the run continues from, because a stopped run's
/// steps after its last save are not saved. The scene states the line Solve
/// itself says: a real Solve starts a capture worker that dispatches the
/// solve once the frames run, and a scene must not start a run.
#[test]
#[ignore = "writes screenshots; run with FLUIDCRAFT_SHOTS_DIR set and --ignored"]
fn solve_continues_from_scenes() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("FLUIDCRAFT_SHOTS_DIR").expect("set FLUIDCRAFT_SHOTS_DIR"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    WRITTEN.with(|written| written.borrow_mut().clear());
    for (size, suffix) in [(SIZE, "1280x800"), (SMALL, "900x600")] {
        let name = format!("solve-continues-from-{suffix}");
        let folder = SceneFolder::new(&name);
        let (mut app, _case) = super::stages::tests::open_case(folder.path());
        app.select_branch(super::study_tree::Branch::Solve);
        // The saved times continue the run: the marks are current, so Solve
        // does not ask to delete them (#202's other path), and it says from
        // where the run continues (#213).
        app.marks = Default::default();
        app.refresh_disk();
        let message =
            fluidcraft::reports::continue_from_message(std::path::Path::new(&app.case), app.ranks)
                .ok()
                .flatten()
                .expect("the case holds a saved time to continue from");
        app.announce(&message);
        let mut shot = Shot::at(size);
        shot.snap(&mut app, &dir, &name);
    }
}

/// The views rolled by a 3D mouse (#258): its cap tilted to the right over
/// the setup view and over Results, as a device would report it, each beside
/// the level view it starts from.
#[test]
#[ignore = "writes screenshots; run with FLUIDCRAFT_SHOTS_DIR set and --ignored"]
fn mouse3d_roll_scenes() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("FLUIDCRAFT_SHOTS_DIR").expect("set FLUIDCRAFT_SHOTS_DIR"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    WRITTEN.with(|written| written.borrow_mut().clear());
    let tilt = |shot: &mut Shot, app: &mut Workspace| {
        let (tx, rx) = spnav::channel();
        app.spnav = Some(spnav::Listener::from_events(rx));
        app.prefs.mouse3d_enabled = true;
        for _ in 0..5 {
            tx.send(spnav::Event::Motion(spnav::Sample {
                rz: 300,
                ..spnav::Sample::default()
            }))
            .unwrap();
            shot.frame(app, vec![]);
        }
    };
    for (size, suffix) in [(SIZE, "1280x800"), (SMALL, "900x600")] {
        let tmp = SceneFolder::new(&format!("roll-{suffix}"));
        let mut shot = Shot::at(size);
        let (mut app, _) = step_pipe_in(tmp.path(), &format!("shots-roll-{suffix}"));
        app.domain.set_internal(true);
        app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
        shot.snap(&mut app, &dir, &format!("roll-setup-level-{suffix}"));
        tilt(&mut shot, &mut app);
        assert!((app.roll - 0.6).abs() < 1e-9, "{}", app.roll);
        shot.snap(&mut app, &dir, &format!("roll-setup-{suffix}"));

        let mut shot = Shot::at(size);
        let mut app = results(&mut shot, tmp.path());
        (app.fields.yaw, app.fields.pitch) = (0.65, 0.45);
        shot.snap(&mut app, &dir, &format!("roll-results-level-{suffix}"));
        tilt(&mut shot, &mut app);
        assert!((app.fields.roll - 0.6).abs() < 1e-9, "{}", app.fields.roll);
        shot.snap(&mut app, &dir, &format!("roll-results-{suffix}"));
    }
}

/// The 3D mouse stack (#226-#229): the Preferences → 3D mouse page — the
/// calibration section with its Calibrate… button and the modifier button
/// controls — and the Calibrate… wizard open on its first question, with a
/// synthetic reading live in it. The readings travel the reader's test
/// channel and drain, as a device's would: no hardware, no spacenavd.
#[test]
#[ignore = "writes screenshots; run with FLUIDCRAFT_SHOTS_DIR set and --ignored"]
fn mouse3d_scenes() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("FLUIDCRAFT_SHOTS_DIR").expect("set FLUIDCRAFT_SHOTS_DIR"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    WRITTEN.with(|written| written.borrow_mut().clear());
    // The window's own words (the search box, Restore page defaults) come
    // from Fluidcraft's catalogs (#177). The test contexts install them
    // first anyway; a catalog installs once per process.
    text::install();
    // The listener the wizard reads through, fed by a test channel instead
    // of a device: the scene injects its own readings.
    let (tx, rx) = spnav::channel();
    let mut app = Workspace {
        spnav: Some(spnav::Listener::from_events(rx)),
        ..Default::default()
    };
    let mut shot = Shot::new();
    app.open_preferences_at(preferences::PAGE_MOUSE3D_FOR_TESTS);
    // The window settles into the tree over a few frames, as the
    // preferences tests' frames do.
    let mut shown = Vec::new();
    for _ in 0..6 {
        shown = crate::stage_layout_tests::labels(shot.frame(&mut app, vec![]));
        if shown.iter().any(|label| label == "Calibrate…") {
            break;
        }
    }
    assert!(shown.iter().any(|label| label == "Calibrate…"), "{shown:?}");
    shot.snap(&mut app, &dir, "mouse3d-01-preferences");

    // A calibrated device, at both sizes: Reset calibration is there to use
    // (#267).
    let mut calibrated = Workspace::default();
    (calibrated.prefs.spnav_calibrations).insert(
        spnav::DEVICE_KEY.into(),
        spnav::test_calibration(0, 20, 350),
    );
    calibrated.open_preferences_at(preferences::PAGE_MOUSE3D_FOR_TESTS);
    for (size, suffix) in [(SIZE, "1280x800"), (SMALL, "900x600")] {
        let name = format!("mouse3d-reset-calibration-{suffix}");
        Shot::at(size).snap(&mut calibrated, &dir, &name);
    }

    // The Calibrate… wizard, open on the kind question, with a synthetic
    // reading live in it: the report travels the same channel and drain a
    // real device's would.
    shot.click(&mut app, "Calibrate…");
    tx.send(spnav::Event::Motion(spnav::Sample {
        x: 120,
        y: -60,
        z: 30,
        rx: 45,
        ry: -20,
        rz: 10,
    }))
    .unwrap();
    let mut shown = Vec::new();
    for _ in 0..6 {
        shown = crate::stage_layout_tests::labels(shot.frame(&mut app, vec![]));
        if shown
            .iter()
            .any(|label| label == "What kind of device is it?")
        {
            break;
        }
    }
    assert!(
        shown
            .iter()
            .any(|label| label == "What kind of device is it?"),
        "{shown:?}"
    );
    shot.save(&mut app, &dir, "mouse3d-02-wizard");
}
/// Change flow type is a setup command (#125): the Edit menu after a switch
/// to External flow on the Materials branch offers "Undo Change flow type",
/// as `edit-menu-undo-change-flow-type.png` at 1280×800.
#[test]
#[ignore = "writes screenshots; run with FLUIDCRAFT_SHOTS_DIR set and --ignored"]
fn flow_type_command_scenes() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("FLUIDCRAFT_SHOTS_DIR").expect("set FLUIDCRAFT_SHOTS_DIR"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    WRITTEN.with(|written| written.borrow_mut().clear());
    let tmp = crate::test_dirs::tempdir().unwrap();
    let name = "edit-menu-undo-change-flow-type";
    let mut app = pipe_on(tmp.path(), PHYSICS, name);
    assert!(app.domain.internal());
    app.set_flow_type(false);
    let mut shot = Shot::new();
    shot.frame(&mut app, vec![]);
    shot.click(&mut app, "Edit");
    shot.save(&mut app, &dir, name);
}
/// Opening another document after a solved case clears the last case's
/// residuals and plot view (#217), as `document-switch-*.png`: the first
/// case, solved, with its residuals on the Output bar's Plot tab; then the
/// Output bar after File -> Open opens a second study's document. On the
/// fixed branch the plot is empty; before the fix the last case's curves
/// stay on screen, which is the bug this scene shows. The scene uses only
/// APIs that exist on main, so it draws the bug there and the fix here.
#[test]
#[ignore = "writes screenshots; run with FLUIDCRAFT_SHOTS_DIR set and --ignored"]
fn document_switch_clears_plot_217_scenes() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("FLUIDCRAFT_SHOTS_DIR").expect("set FLUIDCRAFT_SHOTS_DIR"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    WRITTEN.with(|written| written.borrow_mut().clear());
    // The cases and the study live under the shots root, never in the
    // user's home: the views show these paths.
    let folder = SceneFolder::new("document-switch-clears-plot");
    let fixtures = folder.path();
    use output_bar::{Kind, Tab};
    // The first case, solved: residuals in the plot, messages about the run.
    let mut app = pipe_on(fixtures, SOLVE, "document-switch-first");
    app.output.history = (1..=60)
        .flat_map(|i: usize| {
            let x = i as f64;
            [
                (i, "Ux".to_owned(), 10f64.powf(-x / 12.0)),
                (i, "p".to_owned(), 0.5 * 10f64.powf(-x / 15.0)),
            ]
        })
        .collect();
    app.output.push(
        Kind::Info,
        "Solving: Water, laminar, steady, on 1 rank.",
        None,
    );
    app.output.push(
        Kind::Info,
        "Solve finished: converged by the case's own criterion.",
        None,
    );
    app.output.tab = Tab::Plot;
    let mut shot = Shot::new();
    let output = shot.frame(&mut app, vec![]);
    let described = plot_descriptions(&output);
    assert!(
        described.iter().any(|d| d.contains("Ux")),
        "the solved case's plot is not on screen: {described:?}"
    );
    shot.snap(&mut app, &dir, "document-switch-first-case-plot");

    // The second document, opened as File -> Open does.
    let mut shot = Shot::new();
    let (second, second_root) = fluidcraft::study::Study::create(fixtures, "Second").unwrap();
    let case2 = second.case_folder(&second_root);
    std::fs::create_dir_all(case2).unwrap();
    let path = second_root.join("Second.flc");
    let mut document = fluidcraft::document::Document::new("Second", Default::default()).unwrap();
    document.set_study(Some(second.located(&path, &second_root).unwrap()));
    document.save(&path).unwrap();
    app.open_document(path, false).unwrap();

    // The Output bar after the switch: on the fixed branch the plot is
    // empty and nothing of the last case's run is left; before the fix the
    // last case's curves stay on screen.
    app.output.tab = Tab::Plot;
    let output = shot.frame(&mut app, vec![]);
    let described = plot_descriptions(&output);
    let shown = crate::stage_layout_tests::labels(output);
    if app.output.history.is_empty() {
        // Fixed (#217): the plot says there are no residuals, and the
        // messages and the plot's view state are the new document's.
        assert_eq!(app.output.quantity, None, "{}", app.status);
        assert!(
            app.output.messages.is_empty(),
            "the first case's messages stayed: {:?}",
            app.output.messages
        );
        assert!(
            shown
                .iter()
                .any(|name| name == "No residuals yet. Solve to see them here, live."),
            "the plot is not empty: {shown:?}"
        );
        assert!(
            described.iter().all(|d| !d.contains("Ux")),
            "the last case's series stayed on screen: {described:?}"
        );
    } else {
        // Before the fix: the last case's curves stay beside the new
        // document, named by the plot's description (the bug).
        assert!(
            described.iter().any(|d| d.contains("Ux")),
            "the last case's curves are not on screen: {described:?}"
        );
    }
    shot.snap(&mut app, &dir, "document-switch-plot-after");
}

/// What each drawn plot node says it shows, for a screen reader: the
/// Output bar's Plot tab names the series in the node's description.
fn plot_descriptions(output: &egui::FullOutput) -> Vec<String> {
    output
        .platform_output
        .accesskit_update
        .as_ref()
        .expect("accesskit")
        .nodes
        .iter()
        .filter(|(_, n)| n.label() == Some("Convergence plot"))
        .map(|(_, n)| n.description().unwrap_or_default().to_owned())
        .collect()
}
