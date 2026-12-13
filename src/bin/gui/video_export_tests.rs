//! Export video through the Results view as the user drives it (#143): the
//! View toolbar's Export video…, its dialog, the file it writes, progress
//! and Cancel.
use super::*;
use crate::animation::tests::{
    animated, click, node, saved_case, set_repeat, settle, statuses, tree, TIMES,
};
use crate::stage_layout_tests::{context, focus_label, frame_at, key, tab_to_at, SIZES};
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

/// An MP4 file as the tests read it back: the boxes Export video writes,
/// parsed here (ISO/IEC 14496-12), and the AV1 samples decoded by rav1d.
struct Mp4 {
    /// The sample entry's type: `av01` for AV1.
    codec: [u8; 4],
    /// Width and height in the sample entry and in the track header.
    size: [u32; 2],
    track_size: [u32; 2],
    /// The media timescale (ticks per second), and each sample's duration.
    timescale: u32,
    durations: Vec<u32>,
    /// The media duration in ticks, as the media header says.
    duration: u64,
    /// Samples that are key frames, from 1 (`stss`).
    keys: Vec<u32>,
    samples: Vec<Vec<u8>>,
}

/// The boxes in `data`: (type, payload).
fn boxes(mut data: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let mut out = Vec::new();
    while data.len() >= 8 {
        let size = u32::from_be_bytes(data[..4].try_into().unwrap()) as usize;
        let kind: [u8; 4] = data[4..8].try_into().unwrap();
        let (header, size) = match size {
            1 => (
                16,
                u64::from_be_bytes(data[8..16].try_into().unwrap()) as usize,
            ),
            0 => (8, data.len()),
            size => (8, size),
        };
        out.push((kind, &data[header..size]));
        data = &data[size..];
    }
    assert!(data.is_empty(), "a box runs past its parent");
    out
}

fn child<'a>(data: &'a [u8], path: &[&[u8; 4]]) -> &'a [u8] {
    let mut at = data;
    for kind in path {
        at = boxes(at)
            .into_iter()
            .find(|(k, _)| k == *kind)
            .unwrap_or_else(|| panic!("no {}", String::from_utf8_lossy(*kind)))
            .1;
    }
    at
}

fn be32(data: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(data[at..at + 4].try_into().unwrap())
}

fn read_mp4(path: &std::path::Path) -> Mp4 {
    let file = std::fs::read(path).unwrap();
    let top: Vec<[u8; 4]> = boxes(&file).iter().map(|(k, _)| *k).collect();
    assert_eq!(&top[0], b"ftyp", "{top:?}");
    let trak = child(&file, &[b"moov", b"trak"]);
    let tkhd = child(trak, &[b"tkhd"]);
    // Version 0 or 1; width and height are 16.16 fixed point at the end.
    let track_size = [be32(tkhd, tkhd.len() - 8), be32(tkhd, tkhd.len() - 4)].map(|v| v >> 16);
    let mdhd = child(trak, &[b"mdia", b"mdhd"]);
    let (timescale, duration) = if mdhd[0] == 1 {
        (
            be32(mdhd, 20),
            u64::from_be_bytes(mdhd[24..32].try_into().unwrap()),
        )
    } else {
        (be32(mdhd, 12), u64::from(be32(mdhd, 16)))
    };
    let stbl = child(trak, &[b"mdia", b"minf", b"stbl"]);
    let stsd = child(stbl, &[b"stsd"]);
    // Full box header and entry count, then the one sample entry.
    let entry = boxes(&stsd[8..])[0];
    let size = [entry.1[24], entry.1[25], entry.1[26], entry.1[27]];
    let size = [
        u32::from(u16::from_be_bytes([size[0], size[1]])),
        u32::from(u16::from_be_bytes([size[2], size[3]])),
    ];
    let stts = child(stbl, &[b"stts"]);
    let mut durations = Vec::new();
    for k in 0..be32(stts, 4) as usize {
        let (count, delta) = (be32(stts, 8 + 8 * k), be32(stts, 12 + 8 * k));
        durations.extend(std::iter::repeat_n(delta, count as usize));
    }
    let stsz = child(stbl, &[b"stsz"]);
    let count = be32(stsz, 8) as usize;
    let sizes: Vec<usize> = (0..count)
        .map(|k| match be32(stsz, 4) {
            0 => be32(stsz, 12 + 4 * k) as usize,
            all => all as usize,
        })
        .collect();
    let stco = child(stbl, &[b"stco"]);
    let chunks: Vec<usize> = (0..be32(stco, 4) as usize)
        .map(|k| be32(stco, 8 + 4 * k) as usize)
        .collect();
    let stsc = child(stbl, &[b"stsc"]);
    let runs: Vec<(usize, usize)> = (0..be32(stsc, 4) as usize)
        .map(|k| {
            (
                be32(stsc, 8 + 12 * k) as usize,
                be32(stsc, 12 + 12 * k) as usize,
            )
        })
        .collect();
    let mut samples = Vec::new();
    for (c, offset) in chunks.iter().enumerate() {
        let per_chunk = runs
            .iter()
            .rev()
            .find(|(first, _)| *first <= c + 1)
            .unwrap()
            .1;
        let mut at = *offset;
        for _ in 0..per_chunk {
            let size = sizes[samples.len()];
            samples.push(file[at..at + size].to_vec());
            at += size;
        }
    }
    assert_eq!(samples.len(), count, "every sample is in a chunk");
    let keys = boxes(stbl)
        .into_iter()
        .find(|(k, _)| k == b"stss")
        .map(|(_, stss)| {
            (0..be32(stss, 4) as usize)
                .map(|k| be32(stss, 8 + 4 * k))
                .collect()
        })
        .unwrap_or_default();
    Mp4 {
        codec: entry.0,
        size,
        track_size,
        timescale,
        durations,
        duration,
        keys,
        samples,
    }
}

/// Decodes AV1 samples, one picture each, to RGBA (BT.709 limited range,
/// as written), with rav1d's C interface.
fn decode_av1(samples: &[Vec<u8>]) -> Vec<(Vec<u8>, [u32; 2])> {
    use rav1d::include::dav1d::{
        data::Dav1dData, dav1d::Dav1dContext, dav1d::Dav1dSettings, picture::Dav1dPicture,
    };
    use rav1d::src::lib::{
        dav1d_close, dav1d_data_create, dav1d_default_settings, dav1d_get_picture, dav1d_open,
        dav1d_picture_unref, dav1d_send_data,
    };
    use std::ptr::NonNull;
    const EAGAIN: i32 = -libc::EAGAIN;
    let mut settings = std::mem::MaybeUninit::<Dav1dSettings>::uninit();
    // SAFETY: rav1d's C interface, used as documented by dav1d: settings
    // written before use, data created by dav1d_data_create and filled
    // within its size, each picture unreferenced after it is copied, the
    // context closed once.
    unsafe {
        dav1d_default_settings(NonNull::new(settings.as_mut_ptr()).unwrap());
        let mut settings = settings.assume_init();
        settings.n_threads = 1;
        settings.max_frame_delay = 1;
        let mut context: Option<Dav1dContext> = None;
        assert_eq!(
            dav1d_open(
                Some(NonNull::from(&mut context)),
                Some(NonNull::from(&mut settings))
            )
            .0,
            0
        );
        let mut pictures = Vec::new();
        let take = |context: Option<Dav1dContext>, pictures: &mut Vec<(Vec<u8>, [u32; 2])>| loop {
            let mut picture = Dav1dPicture::default();
            let result = dav1d_get_picture(context, Some(NonNull::from(&mut picture))).0;
            if result == EAGAIN {
                return;
            }
            assert_eq!(result, 0, "a picture decodes");
            let [w, h] = [picture.p.w as usize, picture.p.h as usize];
            let plane = |k: usize, x: usize, y: usize| -> f64 {
                let stride = picture.stride[k.min(1)] as usize;
                let base = picture.data[k].unwrap().as_ptr() as *const u8;
                f64::from(*base.add(y * stride + x))
            };
            let mut rgba = Vec::with_capacity(w * h * 4);
            for y in 0..h {
                for x in 0..w {
                    let luma = (plane(0, x, y) - 16.0) / 219.0;
                    let cb = (plane(1, x / 2, y / 2) - 128.0) / 224.0;
                    let cr = (plane(2, x / 2, y / 2) - 128.0) / 224.0;
                    let r = luma + 1.5748 * cr;
                    let b = luma + 1.8556 * cb;
                    let g = (luma - 0.2126 * r - 0.0722 * b) / 0.7152;
                    for c in [r, g, b] {
                        rgba.push((c * 255.0).round().clamp(0.0, 255.0) as u8);
                    }
                    rgba.push(255);
                }
            }
            pictures.push((rgba, [w as u32, h as u32]));
            dav1d_picture_unref(Some(NonNull::from(&mut picture)));
        };
        for sample in samples {
            let mut data = Dav1dData::default();
            let at = dav1d_data_create(Some(NonNull::from(&mut data)), sample.len());
            assert!(!at.is_null());
            std::ptr::copy_nonoverlapping(sample.as_ptr(), at, sample.len());
            while data.sz > 0 {
                let result = dav1d_send_data(context, Some(NonNull::from(&mut data))).0;
                if result == EAGAIN {
                    take(context, &mut pictures);
                } else {
                    assert_eq!(result, 0, "a sample is taken");
                }
            }
            take(context, &mut pictures);
        }
        dav1d_close(Some(NonNull::from(&mut context)));
        pictures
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

/// Export video… on the toolbar, `format` and `size_choice` in its dialog,
/// then Export… answered with `path`. Returns the status and every picture
/// as it was handed to the encoder (RGBA).
fn export(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    format: Format,
    size_choice: &str,
    path: &std::path::Path,
) -> (String, Vec<Vec<u8>>) {
    app.fields.export.chooser = crate::file_chooser::Chooser::choosing(path.to_owned());
    // A gate whose sender is gone lets every picture through.
    app.fields.export.gate = Some(std::sync::mpsc::channel().1);
    click(app, ctx, size, EXPORT_VIDEO);
    frame_at(app, ctx, size, vec![]);
    click(app, ctx, size, format.label());
    click(app, ctx, size, size_choice);
    click(app, ctx, size, EXPORT);
    // The export reports it started on a later frame; reading its
    // pictures before that can find no export at all (#156). Wait
    // until the Save chooser's answer is settled — the export running
    // (its pictures exist) or a refusal — then read.
    frame_until(app, ctx, size, |app| !app.fields.export.choosing());
    let written = app.fields.export.written_rgba();
    let said = finish(app, ctx, size);
    let pictures = written
        .map(|w| w.lock().unwrap().clone())
        .unwrap_or_default();
    (said, pictures)
}

/// The frame of `off` (one value per frame, first to last) nearest to each
/// of `got`.
fn nearest_frames(off: &[f64], got: &[f64]) -> Vec<usize> {
    got.iter()
        .map(|g| {
            (0..off.len())
                .min_by(|a, b| (off[*a] - g).abs().total_cmp(&(off[*b] - g).abs()))
                .unwrap()
        })
        .collect()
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
        let (said, _) = export(&mut app, &ctx, size, Format::Gif, "720p, 1280 × 720", &path);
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
        assert_eq!(
            nearest_frames(&off, &red),
            order,
            "{repeat:?}: {red:?} vs {off:?}"
        );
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
fn an_mp4_export_reads_back_as_av1_one_picture_per_frame_in_order_at_the_exact_rate() {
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
        (Repeat::Bounce, vec![0, 1, 2, 3, 4, 3, 2, 1]),
    ] {
        set_repeat(&mut app, &ctx, size, repeat);
        let path = out.path().join(format!("{repeat:?}.mp4"));
        let (said, written) = export(&mut app, &ctx, size, Format::Mp4, "720p, 1280 × 720", &path);
        assert!(said.starts_with("Video exported"), "{repeat:?}: {said}");
        assert_eq!(written.len(), order.len(), "{repeat:?}");
        let mp4 = read_mp4(&path);
        assert_eq!(&mp4.codec, b"av01", "AV1 video");
        assert_eq!(mp4.size, [1280, 720], "{repeat:?}");
        assert_eq!(mp4.track_size, [1280, 720], "{repeat:?}");
        assert_eq!(
            mp4.samples.len(),
            order.len(),
            "{repeat:?}: one sample per frame"
        );
        assert_eq!(mp4.keys.first(), Some(&1), "it starts on a key frame");
        // Exactly the chosen frames per second: every frame lasts one
        // twelfth of a second, in the file's own ticks.
        assert_eq!(mp4.timescale % fps, 0, "{}", mp4.timescale);
        let tick = mp4.timescale / fps;
        assert!(
            mp4.durations.iter().all(|d| *d == tick),
            "{:?}",
            mp4.durations
        );
        assert_eq!(mp4.durations.len(), order.len());
        assert_eq!(mp4.duration, u64::from(tick) * order.len() as u64);
        // Decoded, each picture is the one written, in the Loop order.
        let decoded = decode_av1(&mp4.samples);
        assert_eq!(
            decoded.len(),
            order.len(),
            "{repeat:?}: every sample decodes"
        );
        for (k, (picture, px)) in decoded.iter().enumerate() {
            assert_eq!(*px, [1280, 720], "{repeat:?} picture {k}");
            let error: f64 = picture
                .iter()
                .zip(&written[k])
                .enumerate()
                .filter(|(i, _)| i % 4 != 3)
                .map(|(_, (a, b))| f64::from(a.abs_diff(*b)))
                .sum::<f64>()
                / (picture.len() / 4 * 3) as f64;
            assert!(error < 2.0, "{repeat:?} picture {k}: mean error {error:.2}");
        }
        let red: Vec<f64> = decoded.iter().map(|(p, px)| on_scale(p, *px)).collect();
        if repeat == Repeat::Off {
            assert!(
                red.windows(2).all(|w| w[1] > w[0] + 0.05),
                "first to last in time order: {red:?}"
            );
            off = red;
            continue;
        }
        assert_eq!(
            nearest_frames(&off, &red),
            order,
            "{repeat:?}: {red:?} vs {off:?}"
        );
    }
    assert_eq!(
        files(out.path()),
        ["Bounce.mp4", "Off.mp4"],
        "nothing else is left"
    );
}

/// Writes `count` small pictures at `fps` frames per second to an MP4 file
/// and reads it back.
fn mp4_at(dir: &std::path::Path, count: usize, fps: u32) -> Mp4 {
    let path = dir.join(format!("{fps}.mp4"));
    let size = [64, 48];
    let file = std::fs::File::create(&path).unwrap();
    let mut writer = crate::video_mp4::Mp4::new(file, size, fps).unwrap();
    for k in 0..count {
        let shade = (k * 255 / count) as u8;
        let rgba = [shade, 128, 255 - shade, 255].repeat((size[0] * size[1]) as usize);
        writer.add(&rgba, &|| false).unwrap();
    }
    drop(writer.finish(&|| false).unwrap());
    read_mp4(&path)
}

#[test]
fn every_mp4_frame_lasts_one_over_the_frames_per_second_to_within_a_tick() {
    let dir = crate::test_dirs::tempdir().unwrap();
    // 7 and 24 do not divide the file's ticks per second; 12 and 60 do.
    for fps in [7, 24, 12, 60] {
        let count = 23;
        let mp4 = mp4_at(dir.path(), count, fps);
        assert_eq!(mp4.samples.len(), count, "{fps}: one sample per frame");
        assert_eq!(mp4.durations.len(), count, "{fps}");
        let exact = f64::from(mp4.timescale) / f64::from(fps);
        for (k, d) in mp4.durations.iter().enumerate() {
            assert!(
                (f64::from(*d) - exact).abs() < 1.0,
                "{fps}: frame {k} lasts {d} ticks of {}, not {exact:.2}",
                mp4.timescale
            );
        }
        // Frame k starts at k / fps to within a tick, the file lasts
        // count / fps, and the durations add up to it.
        let mut start = 0u64;
        for (k, d) in mp4.durations.iter().enumerate() {
            let at = k as f64 * exact;
            assert!(
                (start as f64 - at).abs() <= 1.0,
                "{fps}: frame {k} at {start}, not {at:.2}"
            );
            start += u64::from(*d);
        }
        let total = count as f64 * exact;
        assert!(
            (start as f64 - total).abs() <= 1.0,
            "{fps}: {start} ticks, not {total:.2}"
        );
        assert_eq!(mp4.duration, start, "{fps}: the media header's duration");
        if mp4.timescale.is_multiple_of(fps) {
            assert!(
                mp4.durations
                    .iter()
                    .all(|d| u64::from(*d) * u64::from(fps) == u64::from(mp4.timescale)),
                "{fps}: {:?}",
                mp4.durations
            );
        }
    }
}

#[test]
fn an_odd_view_size_is_written_to_mp4_one_pixel_smaller() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    let out = crate::test_dirs::tempdir().unwrap();
    let size = egui::vec2(901.0, 603.0);
    let ctx = context();
    let mut app = animated(&ctx, size, &case);
    frame_at(&mut app, &ctx, size, vec![]);
    let view = app.fields.view_pixels.unwrap();
    let even = fluidcraft::video::even_size(view);
    assert!(view != even, "the test needs an odd side: {view:?}");
    let path = out.path().join("odd.mp4");
    let label = Size::View.label(view, Format::Mp4);
    assert_eq!(label, format!("View, {} × {}", even[0], even[1]));
    let (said, _) = export(&mut app, &ctx, size, Format::Mp4, &label, &path);
    assert!(said.starts_with("Video exported"), "{said}");
    let mp4 = read_mp4(&path);
    assert_eq!(mp4.size, even);
    let decoded = decode_av1(&mp4.samples[..1]);
    assert_eq!(decoded[0].1, even);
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

/// What the screen draws over the picture, in the view's pixels: the
/// compass's corner, the selected Plane's handle with its arrow, and its
/// outline's sides (#195). Export video draws none of them.
struct Controls {
    rects: Vec<egui::Rect>,
    lines: Vec<[egui::Pos2; 2]>,
}

impl Controls {
    fn contain(&self, at: egui::Pos2) -> bool {
        let near = |[a, b]: &[egui::Pos2; 2]| {
            let (ab, ap) = (*b - *a, at - *a);
            let t = (ap.dot(ab) / ab.length_sq().max(1e-6)).clamp(0., 1.);
            (*a + ab * t).distance(at) < 4.0
        };
        self.rects.iter().any(|r| r.contains(at)) || self.lines.iter().any(near)
    }
}

/// The view on screen now, rasterised as the export rasterises, at its
/// size in pixels; and its controls in those pixels.
fn screen_view(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
) -> (Vec<u8>, [u32; 2], Controls) {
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
    let handle = (app.fields.handle_drawn())
        .map(|h| egui::Rect::from_center_size(h.at, egui::vec2(80., 80.)));
    let to_pixels = |p: egui::Pos2| ((p + offset).to_vec2() * ppp).to_pos2();
    let rects = std::iter::once(crate::compass_rect(rect))
        .chain(handle)
        .map(|control| {
            egui::Rect::from_min_max(to_pixels(control.min), to_pixels(control.max)).expand(2.0)
        })
        .collect();
    let lines = (app.fields.outline_drawn().into_iter())
        .flat_map(|c| (0..4).map(move |k| [c[k], c[(k + 1) % 4]]))
        .map(|line| line.map(to_pixels))
        .collect();
    (raster(&picture), px, Controls { rects, lines })
}

#[test]
fn each_picture_is_the_view_as_it_shows_that_frame_with_colour_bar_and_time() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    let out = crate::test_dirs::tempdir().unwrap();
    for size in SIZES {
        let ctx = context();
        let mut app = animated(&ctx, size, &case);
        // A rolled view is exported as it is shown (#258).
        app.fields.roll = 0.5;
        // Frame 3 of 5 on screen.
        app.fields.step_animation(1);
        app.fields.step_animation(1);
        settle(&mut app, &ctx, size);
        let (screen, px, controls) = screen_view(&mut app, &ctx, size);
        assert_eq!(
            (controls.rects.len(), controls.lines.len()),
            (2, 4),
            "{size:?}: the compass, the handle and the outline"
        );
        let painted = crate::animation::tests::painted(&mut app, &ctx, size);
        assert!(
            painted.iter().any(|t| t == "t = 1 s, frame 3 of 5"),
            "{painted:?}"
        );
        // Export at the view's size; the worker waits until the pictures
        // are in hand.
        let (open, gate) = std::sync::mpsc::channel();
        app.fields.export.gate = Some(gate);
        app.fields.export.chooser =
            crate::file_chooser::Chooser::choosing(out.path().join("view.gif"));
        click(&mut app, &ctx, size, EXPORT_VIDEO);
        frame_at(&mut app, &ctx, size, vec![]);
        click(&mut app, &ctx, size, Format::Gif.label());
        click(&mut app, &ctx, size, &Size::View.label(px, Format::Gif));
        click(&mut app, &ctx, size, EXPORT);
        // The export reports it started on a later frame; reading its
        // pictures before that can find no export at all (#156, #303).
        frame_until(&mut app, &ctx, size, |app| {
            app.fields.export.written_rgba().is_some()
        });
        let written = app.fields.export.written_rgba().expect("exporting");
        drop(open);
        let said = finish(&mut app, &ctx, size);
        assert!(said.starts_with("Video exported"), "{said}");
        let pictures = written.lock().unwrap();
        assert_eq!(pictures.len(), 5);
        let gif = decode(&out.path().join("view.gif"));
        assert_eq!(gif.size, px, "{size:?}: the view's size");
        // Picture 3 is the screen, pixel for pixel, but the compass and the
        // selected Plane's handle and outline (controls, not the picture).
        let [w, h] = px;
        let (mut differ, mut compared) = (0usize, 0usize);
        for y in 0..h {
            for x in 0..w {
                let at = egui::pos2(x as f32 + 0.5, y as f32 + 0.5);
                if controls.contain(at) {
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

/// Tab once in the open dialog; the name of the control focused.
fn tab(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2) -> String {
    frame_at(
        app,
        ctx,
        size,
        vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
    );
    focus_label(frame_at(app, ctx, size, vec![])).unwrap_or_default()
}

#[test]
fn the_dialog_offers_mp4_by_default_saying_it_is_av1_video_then_gif_and_four_sizes() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    for size in SIZES {
        let ctx = context();
        let mut app = animated(&ctx, size, &case);
        set_repeat(&mut app, &ctx, size, Repeat::Bounce);
        // By keyboard: Tab to Export video…, Enter.
        assert!(tab_to_at(&mut app, &ctx, size, EXPORT_VIDEO), "{size:?}");
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        frame_at(&mut app, &ctx, size, vec![]);
        let t = tree(&mut app, &ctx, size);
        assert!(
            t.nodes
                .iter()
                .any(|(_, n)| n.role() == Role::Dialog && n.label() == Some(TITLE)),
            "{size:?}: no dialog"
        );
        let mp4 = node(&t, "MP4 (AV1 video)").expect("MP4");
        assert!(!mp4.is_disabled(), "{size:?}");
        assert_eq!(mp4.description(), Some(MP4_TEXT));
        assert_eq!(
            mp4.toggled(),
            Some(egui::accesskit::Toggled::True),
            "MP4 chosen"
        );
        let gif = node(&t, "GIF").expect("GIF");
        assert!(!gif.is_disabled());
        assert_eq!(gif.description(), Some(GIF_TEXT));
        assert_eq!(gif.toggled(), Some(egui::accesskit::Toggled::False));
        // The chosen format's text is shown under the choice.
        let painted = crate::animation::tests::painted(&mut app, &ctx, size);
        assert!(painted.iter().any(|p| p == MP4_TEXT), "{painted:?}");
        let view = app.fields.view_pixels.unwrap();
        let even = fluidcraft::video::even_size(view);
        let sizes = [
            format!("View, {} × {}", even[0], even[1]),
            "720p, 1280 × 720".into(),
            "1080p, 1920 × 1080".into(),
            "Square, 1080 × 1080".into(),
        ];
        for name in &sizes {
            assert!(node(&t, name).is_some(), "{size:?}: no {name}");
        }
        assert_eq!(
            node(&t, &sizes[0]).unwrap().toggled(),
            Some(egui::accesskit::Toggled::True),
            "the view's size first"
        );
        // Bounce writes its one pass: 5 frames forward, 3 back.
        let said = statuses(&t);
        assert!(
            said.iter().any(|s| s
                == "8 pictures (forward to the last, then back, repeating) at 12 frames per second: 0.67 s."),
            "{said:?}"
        );
        // Tab walks MP4, GIF, the sizes, Cancel and Export….
        let mut walked =
            vec![focus_label(frame_at(&mut app, &ctx, size, vec![])).unwrap_or_default()];
        for _ in 0..8 {
            walked.push(tab(&mut app, &ctx, size));
        }
        let mut expected = vec!["MP4 (AV1 video)".to_owned(), "GIF".to_owned()];
        expected.extend(sizes.iter().cloned());
        expected.extend(["Cancel".into(), EXPORT.into(), "MP4 (AV1 video)".into()]);
        assert_eq!(walked, expected, "{size:?}");
        // GIF: its text, and the view's own size.
        click(&mut app, &ctx, size, "GIF");
        let painted = crate::animation::tests::painted(&mut app, &ctx, size);
        assert!(painted.iter().any(|p| p == GIF_TEXT), "{painted:?}");
        let t = tree(&mut app, &ctx, size);
        assert!(
            node(&t, &format!("View, {} × {}", view[0], view[1])).is_some(),
            "{size:?}"
        );
        // Escape closes it without writing anything.
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
        );
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(!app.fields.exporting(), "{size:?}");
        assert_eq!(app.fields.status, "Export video cancelled");
    }
}

/// The files in `dir`, sorted, hidden ones included.
fn files(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn progress_shows_while_writing_and_cancel_leaves_the_existing_file_as_it_was() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    let out = crate::test_dirs::tempdir().unwrap();
    let target = out.path().join("flow.gif");
    std::fs::write(&target, "an older file").unwrap();
    let size = SIZES[1];
    let ctx = context();
    let mut app = animated(&ctx, size, &case);
    let (open, gate) = std::sync::mpsc::channel();
    app.fields.export.gate = Some(gate);
    app.fields.export.chooser = crate::file_chooser::Chooser::choosing(target.clone());
    click(&mut app, &ctx, size, EXPORT_VIDEO);
    frame_at(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, Format::Gif.label());
    click(&mut app, &ctx, size, EXPORT);
    // The export reports it started on a later frame; reading the status
    // before that shows the step before it (#205). Wait for the report.
    frame_until(&mut app, &ctx, size, |app| app.fields.export.running());
    assert_eq!(app.fields.status, "Exporting 5 frames to flow.gif…");
    // Two pictures through, then it waits.
    open.send(()).unwrap();
    open.send(()).unwrap();
    for _ in 0..2000 {
        frame_at(&mut app, &ctx, size, vec![]);
        if app
            .fields
            .export
            .progress()
            .is_some_and(|(_, done, _)| done == 2)
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let t = tree(&mut app, &ctx, size);
    let bar = node(&t, EXPORT_PROGRESS).expect("progress");
    assert_eq!(bar.numeric_value(), Some(40.0));
    let painted = crate::animation::tests::painted(&mut app, &ctx, size);
    assert!(
        painted.iter().any(|p| p == "Exporting video… 2 of 5"),
        "{painted:?}"
    );
    // The hidden file is beside the chosen one while it is written.
    assert_eq!(files(out.path()).len(), 2, "{:?}", files(out.path()));
    let cancel = node(&t, CANCEL_EXPORT).expect("Cancel export");
    assert_eq!(cancel.role(), Role::Button);
    click(&mut app, &ctx, size, CANCEL_EXPORT);
    assert!(!app.fields.exporting());
    assert_eq!(app.fields.status, "Export cancelled; no file was written.");
    assert_eq!(
        files(out.path()),
        ["flow.gif"],
        "only the file there before"
    );
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "an older file");
    let t = tree(&mut app, &ctx, size);
    assert!(node(&t, EXPORT_PROGRESS).is_none());
    assert!(node(&t, CANCEL_EXPORT).is_none());
}

/// Frames until `ready`, or panics after a while.
fn frame_until(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    ready: impl Fn(&Workspace) -> bool,
) {
    for _ in 0..5000 {
        frame_at(app, ctx, size, vec![]);
        if ready(app) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("{}", app.fields.status);
}

#[test]
fn mp4_progress_counts_pictures_handed_over_then_says_the_file_is_being_finished_and_cancel_still_works(
) {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    let out = crate::test_dirs::tempdir().unwrap();
    let target = out.path().join("flow.mp4");
    std::fs::write(&target, "an older file").unwrap();
    let size = SIZES[0];
    let ctx = context();
    let mut app = animated(&ctx, size, &case);
    let (open, gate) = std::sync::mpsc::channel();
    app.fields.export.gate = Some(gate);
    app.fields.export.chooser = crate::file_chooser::Chooser::choosing(target.clone());
    click(&mut app, &ctx, size, EXPORT_VIDEO);
    frame_at(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, EXPORT);
    // The export reports it started on a later frame; reading the status
    // before that shows the step before it (#205). Wait for the report.
    frame_until(&mut app, &ctx, size, |app| app.fields.export.running());
    assert_eq!(app.fields.status, "Exporting 5 frames to flow.mp4…");
    // Two pictures go to the encoder, which holds them back from the
    // file; the progress still moves.
    open.send(()).unwrap();
    open.send(()).unwrap();
    frame_until(&mut app, &ctx, size, |app| {
        app.fields
            .export
            .progress()
            .is_some_and(|(_, done, _)| done == 2)
    });
    let t = tree(&mut app, &ctx, size);
    assert_eq!(
        node(&t, EXPORT_PROGRESS).unwrap().numeric_value(),
        Some(40.0)
    );
    let painted = crate::animation::tests::painted(&mut app, &ctx, size);
    assert!(
        painted.iter().any(|p| p == "Exporting video… 2 of 5"),
        "{painted:?}"
    );
    // Every picture handed over: the file is being finished (the gate
    // holds it there), and the bar is not full until the file is complete.
    for _ in 0..3 {
        open.send(()).unwrap();
    }
    frame_until(&mut app, &ctx, size, |app| {
        app.fields
            .export
            .progress()
            .is_some_and(|(_, done, _)| done == 5)
    });
    let t = tree(&mut app, &ctx, size);
    assert_eq!(
        node(&t, EXPORT_PROGRESS).unwrap().numeric_value(),
        Some(80.0)
    );
    let painted = crate::animation::tests::painted(&mut app, &ctx, size);
    assert!(
        painted.iter().any(|p| p == "Finishing the file…"),
        "{painted:?}"
    );
    assert!(
        !painted.iter().any(|p| p.starts_with("Exporting video…")),
        "{painted:?}"
    );
    assert_eq!(files(out.path()).len(), 2, "{:?}", files(out.path()));
    // Cancel while finishing.
    click(&mut app, &ctx, size, CANCEL_EXPORT);
    assert!(!app.fields.exporting());
    assert_eq!(app.fields.status, "Export cancelled; no file was written.");
    assert_eq!(
        files(out.path()),
        ["flow.mp4"],
        "only the file there before"
    );
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "an older file");
}

#[test]
fn export_progress_stays_on_the_toolbar_after_the_animation_controls_at_every_size() {
    use crate::animation::{ANIMATE, LOOP, PLAY, STEP_BACK, STEP_FORWARD};
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    for size in SIZES {
        let out = crate::test_dirs::tempdir().unwrap();
        let ctx = context();
        let mut app = animated(&ctx, size, &case);
        let (open, gate) = std::sync::mpsc::channel();
        app.fields.export.gate = Some(gate);
        app.fields.export.chooser =
            crate::file_chooser::Chooser::choosing(out.path().join("flow.gif"));
        click(&mut app, &ctx, size, EXPORT_VIDEO);
        frame_at(&mut app, &ctx, size, vec![]);
        click(&mut app, &ctx, size, EXPORT);
        open.send(()).unwrap();
        // The export reports it started on a later frame; reading its
        // pictures before that can find no export at all (#156, #303).
        // Wait until the Save chooser's answer is settled and the export
        // is running, then read.
        frame_until(&mut app, &ctx, size, |app| {
            app.fields.export.written_rgba().is_some()
        });
        let written = app.fields.export.written_rgba().expect("exporting");
        for _ in 0..2000 {
            frame_at(&mut app, &ctx, size, vec![]);
            if !written.lock().unwrap().is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        frame_at(&mut app, &ctx, size, vec![]);
        let t = tree(&mut app, &ctx, size);
        let bounds = |name: &str| {
            node(&t, name)
                .and_then(|n| n.bounds())
                .unwrap_or_else(|| panic!("{size:?}: no {name}"))
        };
        let (slice, view) = (bounds("Plane"), bounds("Field section view"));
        let controls = [ANIMATE, EXPORT_VIDEO, LOOP, STEP_BACK, PLAY, STEP_FORWARD].map(&bounds);
        let (bar, cancel) = (bounds(EXPORT_PROGRESS), bounds(CANCEL_EXPORT));
        // Nothing runs off the toolbar or over Solve and Slice: the group
        // sits right of them, or on a row below when the slider makes it
        // too wide for the row (900 × 600).
        for b in controls.iter().chain([&bar, &cancel]) {
            assert!(
                b.x1 <= view.x1 + 1.0 && (b.x0 > slice.x1 || b.y0 >= slice.y1 - 1.0),
                "{size:?}: {b:?} outside {slice:?}..{view:?}"
            );
        }
        // Animate leads; the progress and its Cancel come after Step
        // forward, on its row or the next.
        assert!(controls.windows(2).all(|p| p[0].x1 <= p[1].x0), "{size:?}");
        let forward = controls[5];
        assert!(
            bar.x0 >= forward.x1 || bar.y0 >= forward.y1,
            "{size:?}: {bar:?} vs {forward:?}"
        );
        assert!(bar.x1 <= cancel.x0, "{size:?}");
        click(&mut app, &ctx, size, CANCEL_EXPORT);
        assert!(!app.fields.exporting());
    }
}

#[cfg(unix)]
#[test]
fn a_link_where_the_file_goes_is_refused_and_nothing_is_written() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    let size = SIZES[0];
    let ctx = context();
    let mut app = animated(&ctx, size, &case);
    for format in Format::ALL {
        let out = crate::test_dirs::tempdir().unwrap();
        let elsewhere = crate::test_dirs::tempdir().unwrap();
        let name = format!("flow.{}", format.extension());
        let victim = elsewhere.path().join("victim");
        std::fs::write(&victim, "not ours").unwrap();
        let link = out.path().join(&name);
        std::os::unix::fs::symlink(&victim, &link).unwrap();
        let (said, _) = export(&mut app, &ctx, size, format, "720p, 1280 × 720", &link);
        assert_eq!(
            said,
            format!(
                "Export video refused: {} is a link. Choose another file name.",
                link.display()
            ),
            "{format:?}"
        );
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "not ours");
        assert_eq!(files(out.path()), [name]);
        assert!(std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink());
    }
}

#[test]
fn the_dialog_closes_when_the_animation_ends() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    let size = SIZES[0];
    let ctx = context();
    let mut app = animated(&ctx, size, &case);
    click(&mut app, &ctx, size, EXPORT_VIDEO);
    frame_at(&mut app, &ctx, size, vec![]);
    assert!(app.fields.exporting());
    // Leaving Results ends the Animation, and the dialog with it.
    app.navigate(crate::Route::Setup(crate::GEOMETRY));
    frame_at(&mut app, &ctx, size, vec![]);
    frame_at(&mut app, &ctx, size, vec![]);
    assert!(!app.fields.exporting());
    assert!(
        app.fields
            .status
            .contains("Export video closed: the Animation ended"),
        "{}",
        app.fields.status
    );
    let t = tree(&mut app, &ctx, size);
    assert!(!t
        .nodes
        .iter()
        .any(|(_, n)| n.role() == Role::Dialog && n.label() == Some(TITLE)));
}
