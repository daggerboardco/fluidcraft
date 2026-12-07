//! The README's pictures (`docs/images/readme/`), drawn by the app at
//! 1280×800 as the README shows them. They are regenerated for each release
//! (CONTRIBUTING.md, Releases).
//!
//! - [`readme_pictures_from_step_files`] runs with every GUI test run: the
//!   Home page, the pipe example's Geometry and Boundary conditions, and the
//!   logo's flow box in External flow. Without the STEP converter (as on CI)
//!   only Home is drawn.
//! - [`readme_pictures_from_solved_cases`] needs solved cases, named by
//!   [`PIPE_ENV`] and [`LOGO_ENV`]: the pipe example's results, the logo's
//!   cells (the slice through the letters, zoomed in) and the animation at
//!   the top of the README. Skipped without them.
//!
//! The pictures are written only when [`IMAGES_ENV`] names a folder. With
//! the OpenFOAM environment loaded and the STEP converter on `PATH`:
//!
//! ```sh
//! TMPDIR=/tmp FLUIDCRAFT_README_IMAGES=docs/images/readme \
//!   FLUIDCRAFT_README_PIPE=<downloaded pipe example>/pipe.flc \
//!   FLUIDCRAFT_README_LOGO=<solved logo study>/'FC Logo Flow.flc' \
//!   cargo test --features gui-tests --bin fluidcraft-gui readme_pictures -- --test-threads=1
//! ```
//!
//! A picture shows the study's folder, so studies are then made in a folder
//! with a fixed name in the temporary folder (`/tmp/Fluidcraft studies`
//! with `TMPDIR=/tmp`), never a test folder's random one.
use super::*;
use crate::screenshot_scenes::{workspace, Shot, FRAMES};

/// The folder the pictures are written to; none: drawn and checked only.
const IMAGES_ENV: &str = "FLUIDCRAFT_README_IMAGES";
/// The pipe example's document as Home → Examples downloads it
/// (`pipe.flc`), solved.
const PIPE_ENV: &str = "FLUIDCRAFT_README_PIPE";
/// The solved logo study's document: the FC letters
/// (`tests/fixtures/readme/FC-exo2-italic.step`) in a flow box, with saved
/// times over at least one shedding period in [`HERO_TIMES`].
const LOGO_ENV: &str = "FLUIDCRAFT_README_LOGO";
/// The saved times (s) the animation is made from: the shedding wake.
const HERO_TIMES: [f64; 2] = [2.3, 2.5];
/// The slice through the middle of the letters: Z = 15 mm.
const HERO_SLICE_Z: f64 = 0.015;
/// How long the animation's loop lasts, in hundredths of a second.
const HERO_LOOP_CS: u32 = 500;
/// The logo's letters beside the External volume dialog: the preview's
/// zoom and pan (points).
const LOGO_DOMAIN_ZOOM: f32 = 0.7;
const LOGO_DOMAIN_PAN: egui::Vec2 = egui::vec2(300.0, 20.0);
/// The logo's cells: the Results view's zoom, and its pan in Shift+arrow
/// steps (right, down), that frame the letters and the start of their wake.
const LOGO_CELLS_ZOOM: f32 = 5.0;
const LOGO_CELLS_PAN: [usize; 2] = [62, 0];
/// The pipe example's slice through its bends, at Y = 0.
const PIPE_SLICE_Y: f64 = 0.0;

/// Where the pictures go: the README's folder, or a test folder.
fn pictures() -> (std::path::PathBuf, Option<tempfile::TempDir>) {
    match std::env::var_os(IMAGES_ENV) {
        Some(dir) => {
            let dir = std::path::PathBuf::from(dir);
            std::fs::create_dir_all(&dir).unwrap();
            (dir, None)
        }
        None => {
            let tmp = crate::test_dirs::tempdir().unwrap();
            (tmp.path().to_owned(), Some(tmp))
        }
    }
}

/// The folder studies are made in: one with a fixed name when the pictures
/// are kept (they show it), else a test folder. Removed when dropped.
enum Place {
    Fixed(std::path::PathBuf),
    Test(tempfile::TempDir),
}
impl Place {
    fn new(name: &str) -> Self {
        if std::env::var_os(IMAGES_ENV).is_none() {
            return Self::Test(crate::test_dirs::tempdir().unwrap());
        }
        // The pictures show this folder: a fixed name, not a test folder's.
        #[allow(clippy::disallowed_methods)]
        let path = std::env::temp_dir().join(name);
        assert!(
            !path.exists(),
            "{} is in the way: remove it, then run again",
            path.display()
        );
        std::fs::create_dir(&path).unwrap();
        Self::Fixed(path)
    }
    fn path(&self) -> &std::path::Path {
        match self {
            Self::Fixed(path) => path,
            Self::Test(dir) => dir.path(),
        }
    }
}
impl Drop for Place {
    fn drop(&mut self) {
        if let Self::Fixed(path) = self {
            let _ = std::fs::remove_dir_all(path);
        }
    }
}

/// A picture of the window: RGBA rows, top first.
struct Picture {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

/// Draws frames until the app is idle, then the last one as a picture,
/// also written as the PNG `png` when given.
fn picture(shot: &mut Shot, app: &mut Workspace, png: Option<&std::path::Path>) -> Picture {
    // Nothing keeps keyboard focus (a menu a save left focused).
    shot.ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
    // Drawn again if a document write (a recovery snapshot) started while
    // it was drawn.
    let output = loop {
        settle(shot, app);
        let mut last = None;
        for _ in 0..FRAMES {
            last = Some(shot.frame(app, vec![]));
        }
        if !app.documents.persisting() {
            break last.unwrap();
        }
    };
    assert!(!output.shapes.is_empty(), "drew nothing");
    let image = kit::test_support::raster(
        &shot.ctx,
        output.shapes,
        output.pixels_per_point,
        Rect::from_min_size(egui::Pos2::ZERO, shot.size),
        &shot.textures,
    );
    if let Some(png) = png {
        image
            .save(png)
            .unwrap_or_else(|e| panic!("writing {}: {e}", png.display()));
    }
    Picture {
        width: image.width(),
        height: image.height(),
        rgba: image.into_raw(),
    }
}

/// Draws until no job, preview read or document write is running: a
/// picture never shows "Processing document…" or a spinner.
fn settle(shot: &mut Shot, app: &mut Workspace) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(300);
    loop {
        shot.frame(app, vec![]);
        let busy = app.job.is_some()
            || app.preview_read.is_some()
            || app.documents.persisting()
            || app.fields.reading()
            || app.fields.cutting();
        if !busy {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "still busy: {}",
            app.status
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(!app.documents.persisting());
}

fn save(shot: &mut Shot, app: &mut Workspace, dir: &std::path::Path, file: &str) {
    picture(shot, app, Some(&dir.join(file)));
}

/// A new study named `name` in `place`, from `template`, with `model`
/// imported into Design 1.
fn new_study(place: &std::path::Path, template: usize, model: String, name: &str) -> Workspace {
    let mut app = workspace();
    app.start_new_study(crate::home::NewStudy {
        model,
        name: name.into(),
        location: place.to_string_lossy().into_owned(),
        template: Some(template),
    });
    if let Some(dialog) = app.unit_dialog.as_mut() {
        dialog.wait();
    }
    if app.unit_dialog.is_some() {
        app.accept_import();
    }
    crate::home::tests::drain(&mut app);
    app
}

/// File → Save, as the user would: the study then has its own folder and
/// no recovery snapshot runs while pictures are drawn. Changing the view
/// afterwards marks the document changed again, so a picture can say
/// Unsaved at the top.
fn file_save(shot: &mut Shot, app: &mut Workspace) {
    let ctx = shot.ctx.clone();
    app.file_save(&ctx);
    settle(shot, app);
    assert!(app.documents.error.is_empty(), "{}", app.documents.error);
    assert!(!app.documents.document.as_ref().unwrap().dirty());
}

/// The logo's letters as the converter's STL, in `place`: two bodies, so
/// imported as a surface (a STEP model with more than one body is not split
/// into named faces), as External flow needs no named faces.
fn logo_stl(place: &std::path::Path, converter: &std::path::Path) -> String {
    let step = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/readme/FC-exo2-italic.step"
    );
    let stl = place.join("FC logo.stl");
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(fluidcraft::geometry::step_to_stl(
            std::path::Path::new(step),
            &stl,
            converter,
            1.0,
        ))
        .unwrap();
    stl.to_string_lossy().into_owned()
}

/// Home, then the pipe example's model in Internal flow (Geometry, then
/// Boundary conditions with water assigned) and the logo's letters in
/// External flow, their flow box around them.
#[test]
fn readme_pictures_from_step_files() {
    let (dir, _kept) = pictures();
    let mut app = workspace();
    app.navigate(Route::Home);
    save(&mut Shot::new(), &mut app, &dir, "home.png");

    let Ok(converter) = fluidcraft::geometry::locate_solidcraft(None) else {
        eprintln!("No STEP converter (solidcraft-cli): only the Home picture was drawn");
        return;
    };
    let place = Place::new("Fluidcraft studies");

    // The pipe example's fluid region, from the Internal flow template:
    // its faces named inlet, outlet and wall, water assigned.
    let pipe = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/pipe/fluid.step").to_string();
    let mut app = new_study(
        place.path(),
        fluidcraft::template::INTERNAL_FLOW,
        pipe,
        "Pipe flow",
    );
    assert!(app.preview_ready(), "{}", app.status);
    let mut shot = Shot::new();
    file_save(&mut shot, &mut app);
    app.navigate(Route::Setup(GEOMETRY));
    // Facing the pipe's bends (they lie in the XZ plane).
    app.yaw = 0.0;
    app.pitch = 0.0;
    save(&mut shot, &mut app, &dir, "pipe-geometry.png");
    app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
    // Turned a little, so the inlet and outlet caps show.
    app.yaw = 0.5;
    app.pitch = 0.35;
    save(&mut shot, &mut app, &dir, "pipe-boundary-conditions.png");

    // The logo's letters in External flow.
    let stl = logo_stl(place.path(), &converter);
    let mut app = new_study(
        place.path(),
        fluidcraft::template::EXTERNAL_FLOW,
        stl,
        "FC logo",
    );
    assert!(app.preview_ready(), "{}", app.status);
    assert!(app.domain.setup.internal.is_none(), "External flow");
    app.apply_material(&["flow_box".into()], "default/fluid/dry_air");
    let mut shot = Shot::new();
    file_save(&mut shot, &mut app);
    app.navigate(Route::Setup(GEOMETRY));
    // From above, so the letters read; the flow box, which is drawn only
    // once meshed, set in External volume around them. The dialog is a
    // modal in the middle of the window, so the letters are moved to the
    // clear space beside it.
    app.yaw = 0.0;
    app.pitch = 1.1;
    app.zoom = LOGO_DOMAIN_ZOOM;
    app.pan = LOGO_DOMAIN_PAN;
    app.open_geometry_dialog(
        crate::geometry_dialogs::GeometryDialog::ExternalVolume,
        None,
    );
    for _ in 0..3 {
        shot.frame(&mut app, vec![]);
    }
    shot.click(&mut app, "Fit envelope around preview bounds");
    save(&mut shot, &mut app, &dir, "logo-domain.png");
}

/// The pipe example's results, the logo's cells and the README's animation,
/// from solved cases; each skipped unless its variable names one.
#[test]
fn readme_pictures_from_solved_cases() {
    let pipe = std::env::var_os(PIPE_ENV).map(std::path::PathBuf::from);
    let logo = std::env::var_os(LOGO_ENV).map(std::path::PathBuf::from);
    if pipe.is_none() && logo.is_none() {
        eprintln!("Neither {PIPE_ENV} nor {LOGO_ENV} is set: no solved-case pictures drawn");
        return;
    }
    let (dir, _kept) = pictures();
    let place = Place::new("Fluidcraft examples");
    if let Some(pipe) = pipe {
        pipe_results(&pipe, place.path(), &dir);
    }
    if let Some(logo) = logo {
        logo_pictures(&logo, place.path(), &dir);
    }
}

/// Waits for the saved field and its slice.
fn loaded(shot: &mut Shot, app: &mut Workspace) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(600);
    while app.fields.data.is_none()
        || app.fields.section().is_none()
        || app.fields.reading()
        || app.fields.cutting()
    {
        assert!(
            std::time::Instant::now() < deadline,
            "not loaded: {} | {}",
            app.status,
            app.fields.status
        );
        shot.frame(app, vec![]);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

fn key(shot: &mut Shot, app: &mut Workspace, key: egui::Key, shift: bool, times: usize) {
    for _ in 0..times {
        app.fields.camera_key(key, shift);
    }
    shot.frame(app, vec![]);
}

/// The pipe example opened from Home → Examples, saved as a study, at
/// Results: |U| on the slice through its bends, zoomed to them.
fn pipe_results(pipe: &std::path::Path, place: &std::path::Path, dir: &std::path::Path) {
    let mut shot = Shot::new();
    let mut app = workspace();
    let ctx = shot.ctx.clone();
    app.request_document_action(crate::documents::Action::OpenExample(pipe.to_owned()), &ctx);
    settle(&mut shot, &mut app);
    assert!(app.documents.error.is_empty(), "{}", app.documents.error);
    // Saved as the user would before working on it: the case is then in
    // its own study folder.
    app.save_document(place.join("Pipe flow.flc")).unwrap();
    settle(&mut shot, &mut app);
    assert!(app.documents.error.is_empty(), "{}", app.documents.error);
    let case = app.case.clone();
    app.select_branch(crate::study_tree::Branch::Results);
    app.fields.auto_load(&ctx, &case);
    loaded(&mut shot, &mut app);
    app.fields
        .set_plane(fluidcraft::section::Axis::Y, PIPE_SLICE_Y);
    loaded(&mut shot, &mut app);
    // Facing the slice, zoomed to the bends (above the middle of the pipe).
    app.fields.look_from([0.0, -1.0, 0.0]);
    key(&mut shot, &mut app, egui::Key::Plus, false, 4);
    key(&mut shot, &mut app, egui::Key::ArrowDown, true, 4);
    save(&mut shot, &mut app, dir, "pipe-results.png");
}

/// Copies the solved logo study into `place`, without the saved times
/// outside [`HERO_TIMES`] (but 0) or decomposed processor folders: the
/// pictures then show a neutral folder, and the copy stays small.
fn copy_study(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        let text = name.to_string_lossy();
        let kind = entry.file_type().unwrap();
        if kind.is_symlink() || text.starts_with("processor") || text.ends_with(".log") {
            continue;
        }
        if kind.is_dir() {
            if let Ok(time) = text.parse::<f64>() {
                if time != 0.0 && !(HERO_TIMES[0]..=HERO_TIMES[1]).contains(&time) {
                    continue;
                }
            }
            copy_study(&entry.path(), &to.join(&name));
        } else {
            std::fs::copy(entry.path(), to.join(&name)).unwrap();
        }
    }
}

/// The logo study at Results: the README's animation of the wake.
fn logo_pictures(logo: &std::path::Path, place: &std::path::Path, dir: &std::path::Path) {
    let root = logo.parent().unwrap();
    let study = place.join(root.file_name().unwrap());
    copy_study(root, &study);
    let document = study.join(logo.file_name().unwrap());
    let mut shot = Shot::new();
    let mut app = workspace();
    let ctx = shot.ctx.clone();
    app.open_document(document, false).unwrap();
    settle(&mut shot, &mut app);
    assert!(app.documents.error.is_empty(), "{}", app.documents.error);
    // Air in the flow box (a study from before the flow box was named),
    // then saved: no recovery snapshot runs while the pictures are drawn.
    app.apply_material(&["flow_box".into()], "default/fluid/dry_air");
    file_save(&mut shot, &mut app);

    let case = app.case.clone();
    app.select_branch(crate::study_tree::Branch::Results);
    app.fields.auto_load(&ctx, &case);
    loaded(&mut shot, &mut app);
    app.fields
        .set_plane(fluidcraft::section::Axis::Z, HERO_SLICE_Z);
    loaded(&mut shot, &mut app);
    // One step closer: the flow box fills the view.
    key(&mut shot, &mut app, egui::Key::Plus, false, 1);
    logo_cells(&mut shot, &mut app, dir);
    hero(&mut shot, &mut app, dir);
}

/// The logo's mesh, seen in Results: the slice through the letters from
/// above, zoomed to them. Each cell is drawn in one flat colour, so the
/// smaller cells at the letters and in their wake show.
/// Drawn before the animation, and the view is then put back as it was.
fn logo_cells(shot: &mut Shot, app: &mut Workspace, dir: &std::path::Path) {
    let view = (app.fields.yaw, app.fields.pitch, app.fields.zoom);
    app.fields.look_from([0.0, -1e-6, 1.0]);
    app.fields.zoom = LOGO_CELLS_ZOOM;
    // Panned as Shift+arrow keys do, 10 points a step.
    let [right, down] = LOGO_CELLS_PAN;
    key(shot, app, egui::Key::ArrowRight, true, right);
    key(shot, app, egui::Key::ArrowDown, true, down);
    save(shot, app, dir, "logo-mesh.png");
    key(shot, app, egui::Key::ArrowLeft, true, right);
    key(shot, app, egui::Key::ArrowUp, true, down);
    (app.fields.yaw, app.fields.pitch, app.fields.zoom) = view;
    shot.frame(app, vec![]);
}

/// The README's animation: the full window at Results, one frame per saved
/// time of [`HERO_TIMES`], cut to one shedding period so it loops
/// seamlessly, written as a GIF.
fn hero(shot: &mut Shot, app: &mut Workspace, dir: &std::path::Path) {
    shot.click(app, crate::animation::ANIMATE);
    for _ in 0..3 {
        shot.frame(app, vec![]);
    }
    app.prefs.reduce_motion = true;
    shot.click(app, "OK");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(900);
    while app.fields.animation.state() != crate::animation::State::Ready || app.fields.cutting() {
        assert!(
            std::time::Instant::now() < deadline,
            "{}",
            app.fields.status
        );
        shot.frame(app, vec![]);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let times = app.fields.animation.frame_times();
    eprintln!("animation frames: {times:?}");
    // From the first frame in the window.
    while app.fields.animation.can_step(-1) {
        shot.click(app, crate::animation::STEP_BACK);
    }
    let mut frames = Vec::new();
    for time in &times {
        let t: f64 = time.parse().unwrap();
        if (HERO_TIMES[0]..=HERO_TIMES[1]).contains(&t) {
            std::thread::sleep(std::time::Duration::from_millis(350));
            frames.push(picture(shot, app, None));
        }
        if app.fields.animation.can_step(1) {
            shot.click(app, crate::animation::STEP_FORWARD);
        }
    }
    assert!(frames.len() >= 8, "too few saved times: {}", frames.len());
    let period = period(&frames);
    eprintln!("{} frames, one period {period}", frames.len());
    frames.truncate(period);
    write_gif(&frames, &dir.join("hero.gif"));
}

/// The frame count after which the picture comes back closest to the
/// first: one shedding period.
fn period(frames: &[Picture]) -> usize {
    let distance = |a: &Picture, b: &Picture| -> u64 {
        a.rgba
            .iter()
            .zip(&b.rgba)
            .map(|(x, y)| u64::from(x.abs_diff(*y)))
            .sum()
    };
    let shortest = (frames.len() / 3).max(4);
    (shortest..frames.len())
        .min_by_key(|&k| distance(&frames[0], &frames[k]))
        .unwrap_or(frames.len())
}

/// A looping GIF of `frames` lasting [`HERO_LOOP_CS`]: the first frame
/// whole, every later one only where it changed.
fn write_gif(frames: &[Picture], path: &std::path::Path) {
    let (w, h) = (frames[0].width, frames[0].height);
    let delay = (HERO_LOOP_CS / frames.len() as u32).clamp(2, 50) as u16;
    let file = std::fs::File::create(path).unwrap();
    let mut encoder =
        gif::Encoder::new(std::io::BufWriter::new(file), w as u16, h as u16, &[]).unwrap();
    encoder.set_repeat(gif::Repeat::Infinite).unwrap();
    // The last frame goes back to the first: changes against the previous
    // frame in the loop, the first one whole.
    for (i, pic) in frames.iter().enumerate() {
        let changed = if i == 0 {
            Some([0, 0, w, h])
        } else {
            changed(&frames[i - 1], pic)
        };
        let [x0, y0, x1, y1] = changed.unwrap_or([0, 0, 1, 1]);
        let mut rgba = Vec::with_capacity(((x1 - x0) * (y1 - y0) * 4) as usize);
        for y in y0..y1 {
            let row = (y * w) as usize * 4;
            rgba.extend_from_slice(&pic.rgba[row + x0 as usize * 4..row + x1 as usize * 4]);
        }
        let mut frame =
            gif::Frame::from_rgba_speed((x1 - x0) as u16, (y1 - y0) as u16, &mut rgba, 1);
        frame.left = x0 as u16;
        frame.top = y0 as u16;
        frame.delay = delay;
        frame.dispose = gif::DisposalMethod::Keep;
        encoder.write_frame(&frame).unwrap();
    }
}

/// The smallest rectangle `[x0, y0, x1, y1)` holding every pixel that
/// differs between `a` and `b`; None when none does.
fn changed(a: &Picture, b: &Picture) -> Option<[u32; 4]> {
    let w = a.width;
    let mut bounds: Option<[u32; 4]> = None;
    for (i, (p, q)) in a.rgba.chunks(4).zip(b.rgba.chunks(4)).enumerate() {
        if p != q {
            let (x, y) = (i as u32 % w, i as u32 / w);
            bounds = Some(match bounds {
                None => [x, y, x + 1, y + 1],
                Some([x0, y0, x1, y1]) => [x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1)],
            });
        }
    }
    bounds
}
