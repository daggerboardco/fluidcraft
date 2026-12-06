//! Export video through the Results view as the user drives it (#143): the
//! View toolbar's Export video…, its dialog, the file it writes, progress
//! and Cancel.
use super::*;
use crate::animation::tests::{animated, click, node, saved_case, set_repeat, settle, tree, TIMES};
use crate::stage_layout_tests::{context, frame_at, SIZES};
use crate::Workspace;
use egui::accesskit::Role;
use fluidcraft::animation::Repeat;
use std::sync::Arc;

/// A decoded GIF: its size, and each picture's RGBA pixels and delay
/// (hundredths of a second).
struct Decoded {
    size: [u32; 2],
    pictures: Vec<(Vec<u8>, u16)>,
    repeats: bool,
}

fn decode(path: &std::path::Path) -> Decoded {
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    let mut decoder = options
        .read_info(std::fs::File::open(path).unwrap())
        .unwrap();
    let size = [u32::from(decoder.width()), u32::from(decoder.height())];
    let mut pictures = Vec::new();
    while let Some(frame) = decoder.read_next_frame().unwrap() {
        assert_eq!(
            [u32::from(frame.width), u32::from(frame.height)],
            size,
            "every picture fills the whole file"
        );
        pictures.push((frame.buffer.to_vec(), frame.delay));
    }
    let repeats = decoder.repeat() == gif::Repeat::Infinite;
    Decoded {
        size,
        pictures,
        repeats,
    }
}

/// Where the middle half of a picture sits on the colour scale, from 0
/// (lowest) to 1: the mean over its pixels coloured from the scale. The test
/// case's speed grows with time, so each later frame sits higher.
fn on_scale(rgba: &[u8], size: [u32; 2]) -> f64 {
    let scale: Vec<[i32; 3]> = (0..=255)
        .map(|k| {
            let c = crate::fields::color(f64::from(k) / 255.0);
            [c.r(), c.g(), c.b()].map(i32::from)
        })
        .collect();
    let [w, h] = size;
    let (mut sum, mut n) = (0.0, 0.0);
    for y in (h / 4..h * 3 / 4).step_by(4) {
        for x in (w / 4..w * 3 / 4).step_by(4) {
            let i = ((y * w + x) * 4) as usize;
            let p = [rgba[i], rgba[i + 1], rgba[i + 2]].map(i32::from);
            let (k, d) = scale
                .iter()
                .enumerate()
                .map(|(k, c)| (k, (0..3).map(|j| (c[j] - p[j]).abs()).sum::<i32>()))
                .min_by_key(|(_, d)| *d)
                .unwrap();
            if d < 24 {
                sum += k as f64 / 255.0;
                n += 1.0;
            }
        }
    }
    assert!(n > 50.0, "the slices are drawn in the middle");
    sum / n
}

/// Draws frames until the export has finished, returning its status.
fn finish(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2) -> String {
    for _ in 0..20_000 {
        frame_at(app, ctx, size, vec![]);
        if !app.fields.exporting() {
            frame_at(app, ctx, size, vec![]);
            return app.fields.status.clone();
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("the export did not finish");
}

/// Export video… on the toolbar, `size_choice` in its dialog, then Export…
/// answered with `path`.
fn export(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    size_choice: &str,
    path: &std::path::Path,
) -> String {
    app.fields.export.chooser = Some(answer(path.to_owned()));
    click(app, ctx, size, EXPORT_VIDEO);
    frame_at(app, ctx, size, vec![]);
    click(app, ctx, size, size_choice);
    click(app, ctx, size, EXPORT);
    finish(app, ctx, size)
}

#[test]
fn an_export_writes_one_picture_per_frame_in_the_loop_order_at_the_chosen_size() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    let out = crate::test_dirs::tempdir().unwrap();
    let size = SIZES[0];
    let ctx = context();
    let mut app = animated(&ctx, size, &case);
    let fps = 12;
    let mut off = Vec::new();
    for (repeat, order) in [
        (Repeat::Off, vec![0, 1, 2, 3, 4]),
        (Repeat::Loop, vec![0, 1, 2, 3, 4]),
        (Repeat::Bounce, vec![0, 1, 2, 3, 4, 3, 2, 1]),
    ] {
        set_repeat(&mut app, &ctx, size, repeat);
        let path = out.path().join(format!("{repeat:?}.gif"));
        let said = export(&mut app, &ctx, size, "720p, 1280 × 720", &path);
        assert!(said.starts_with("Video exported"), "{repeat:?}: {said}");
        let gif = decode(&path);
        assert_eq!(gif.size, [1280, 720], "{repeat:?}");
        assert_eq!(
            gif.pictures.len(),
            order.len(),
            "{repeat:?}: one picture per frame"
        );
        // Played over and over, Loop and Bounce repeat cleanly; off plays once.
        assert_eq!(gif.repeats, repeat != Repeat::Off, "{repeat:?}");
        // The chosen frames per second: the delays add up to the frames'
        // time, to the hundredth of a second.
        let total: u32 = gif.pictures.iter().map(|(_, d)| u32::from(*d)).sum();
        let exact = 100.0 * order.len() as f64 / f64::from(fps);
        assert!(
            (f64::from(total) - exact).abs() <= 0.5,
            "{repeat:?}: {total}"
        );
        let red: Vec<f64> = gif
            .pictures
            .iter()
            .map(|(p, _)| on_scale(p, gif.size))
            .collect();
        if repeat == Repeat::Off {
            assert!(
                red.windows(2).all(|w| w[1] > w[0] + 0.05),
                "first to last in time order: {red:?}"
            );
            off = red;
            continue;
        }
        for (k, frame) in order.iter().enumerate() {
            let nearest = (0..off.len())
                .min_by(|a, b| {
                    (off[*a] - red[k])
                        .abs()
                        .total_cmp(&(off[*b] - red[k]).abs())
                })
                .unwrap();
            assert_eq!(
                nearest, *frame,
                "{repeat:?} picture {k}: {red:?} vs {off:?}"
            );
        }
    }
    // Nothing else is left beside the files.
    let mut names: Vec<String> = std::fs::read_dir(out.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["Bounce.gif", "Loop.gif", "Off.gif"]);
}

#[test]
fn export_video_is_on_the_view_toolbar_only_while_animation_is_active() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    for size in SIZES {
        let ctx = context();
        let mut app = animated(&ctx, size, &case);
        let t = tree(&mut app, &ctx, size);
        let button = node(&t, EXPORT_VIDEO).unwrap_or_else(|| panic!("{size:?}"));
        assert_eq!(button.role(), Role::Button);
        assert!(!button.is_disabled());
        let view = node(&t, "Field section view").unwrap().bounds().unwrap();
        let at = button.bounds().unwrap();
        assert!(at.y1 <= view.y0 + 1.0, "{size:?}: on the View toolbar");
        // Animate again ends the Animation: Export video… goes with it.
        click(&mut app, &ctx, size, crate::animation::ANIMATE);
        settle(&mut app, &ctx, size);
        let t = tree(&mut app, &ctx, size);
        assert!(node(&t, EXPORT_VIDEO).is_none(), "{size:?}");
    }
}

/// The view on screen now, rasterised as the export rasterises, at its
/// size in pixels; and the compass's rect in those pixels.
fn screen_view(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
) -> (Vec<u8>, [u32; 2], egui::Rect) {
    let output = frame_at(app, ctx, size, vec![]);
    let (rect, _) = app.fields.layout.unwrap();
    let ppp = output.pixels_per_point;
    let px = [rect.width(), rect.height()].map(|v| (v * ppp).round() as u32);
    let offset = -rect.min.to_vec2();
    let shapes: Vec<egui::epaint::ClippedShape> = output
        .shapes
        .into_iter()
        .filter(|c| c.clip_rect.intersects(rect))
        .map(|mut c| {
            c.shape.translate(offset);
            c.clip_rect = c.clip_rect.translate(offset);
            c
        })
        .collect();
    let picture = Picture {
        primitives: ctx.tessellate(shapes, ppp),
        atlas: Arc::new(ctx.fonts(|f| f.image())),
        size: px,
        ppp,
    };
    let compass = crate::compass_rect(rect).translate(offset);
    let compass = egui::Rect::from_min_max(
        (compass.min.to_vec2() * ppp).to_pos2(),
        (compass.max.to_vec2() * ppp).to_pos2(),
    )
    .expand(2.0);
    (raster(&picture), px, compass)
}

#[test]
fn each_picture_is_the_view_as_it_shows_that_frame_with_colour_bar_and_time() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    let out = crate::test_dirs::tempdir().unwrap();
    for size in SIZES {
        let ctx = context();
        let mut app = animated(&ctx, size, &case);
        // Frame 3 of 5 on screen.
        app.fields.step_animation(1);
        app.fields.step_animation(1);
        settle(&mut app, &ctx, size);
        let (screen, px, compass) = screen_view(&mut app, &ctx, size);
        let painted = crate::animation::tests::painted(&mut app, &ctx, size);
        assert!(
            painted.iter().any(|t| t == "t = 1 s, frame 3 of 5"),
            "{painted:?}"
        );
        // Export at the view's size; the worker waits until the pictures
        // are in hand.
        let (open, gate) = std::sync::mpsc::channel();
        app.fields.export.gate = Some(gate);
        app.fields.export.chooser = Some(answer(out.path().join("view.gif")));
        click(&mut app, &ctx, size, EXPORT_VIDEO);
        frame_at(&mut app, &ctx, size, vec![]);
        click(&mut app, &ctx, size, &Size::View.label(px));
        click(&mut app, &ctx, size, EXPORT);
        let written = app.fields.export.written_rgba().expect("exporting");
        open.send(()).unwrap();
        let said = finish(&mut app, &ctx, size);
        assert!(said.starts_with("Video exported"), "{said}");
        let pictures = written.lock().unwrap();
        assert_eq!(pictures.len(), 5);
        let gif = decode(&out.path().join("view.gif"));
        assert_eq!(gif.size, px, "{size:?}: the view's size");
        // Picture 3 is the screen, pixel for pixel, but the compass (a
        // control, not part of the picture).
        let [w, h] = px;
        let (mut differ, mut compared) = (0usize, 0usize);
        for y in 0..h {
            for x in 0..w {
                if compass.contains(egui::pos2(x as f32 + 0.5, y as f32 + 0.5)) {
                    continue;
                }
                let i = ((y * w + x) * 4) as usize;
                compared += 1;
                if (0..3).any(|k| pictures[2][i + k].abs_diff(screen[i + k]) > 2) {
                    differ += 1;
                }
            }
        }
        assert!(
            differ * 1000 <= compared,
            "{size:?}: {differ} of {compared} pixels differ from the screen"
        );
        // And another frame does not match it.
        let other = (0..pictures[0].len())
            .step_by(4)
            .filter(|i| (0..3).any(|k| pictures[0][i + k].abs_diff(screen[i + k]) > 2))
            .count();
        assert!(other * 100 > compared, "{size:?}: frame 1 differs");
    }
}
