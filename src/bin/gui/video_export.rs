//! Export video… (#143): saves a ready Animation as an MP4 file (AV1 video,
//! the default) or a GIF file. The 3D view is drawn offscreen, frame by
//! frame from the frames already read, with the same painting as on screen
//! (colour bar and time included), then rasterised and encoded on a worker
//! thread, so no frame is ever dropped. With Loop or Bounce on, the frames
//! are written once in that order (`fluidcraft::animation::one_pass`).
//! MP4 is written by `video_mp4` (licensing.md, Video export).
//!
//! The file follows CODING_STANDARDS.md: a link (or a folder) where the file
//! or its folder is expected is refused; the pictures go to a new hidden
//! file beside it, renamed into place when complete; on failure or Cancel
//! only that hidden file is removed.
use eframe::egui;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};

pub(super) const EXPORT_VIDEO: &str = "Export video…";
/// The kit's own `export` icon.
pub(super) const EXPORT_ICON: &str = "export";
pub(super) const EXPORT_VIDEO_TEXT: &str = "Saves the Animation as a video file: every frame once, in the Loop button's order, at its frames per second, as the view shows it with the colour bar and time.";
pub(super) const TITLE: &str = "Export video";
pub(super) const EXPORT: &str = "Export…";
pub(super) const CANCEL_EXPORT: &str = "Cancel export";
pub(super) const EXPORT_PROGRESS: &str = "Export progress";
/// What the status says after Cancel.
const CANCELLED: &str = "Export cancelled; no file was written.";
/// What each format gives, under the Format choice.
pub(super) const MP4_TEXT: &str = "MP4 with AV1 video: sharp pictures, small files and exactly the frames per second. It plays in current browsers and video players; some older phones and computers cannot play AV1 video, so use GIF for them.";
pub(super) const GIF_TEXT: &str = "GIF: plays almost anywhere and repeats on its own, in 256 colours; files are larger. Good for short loops.";
/// GIF's timing is in hundredths of a second, and players slow down
/// pictures shorter than two of them.
pub(super) const GIF_FASTEST: u32 = 50;

/// The file format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Format {
    Mp4,
    Gif,
}

impl Format {
    pub(super) const ALL: [Format; 2] = [Format::Mp4, Format::Gif];
    /// MP4 by default; GIF for short loops.
    pub(super) const DEFAULT: Format = Format::Mp4;

    /// The choice's name: MP4 says what video it holds.
    pub(super) fn label(self) -> &'static str {
        match self {
            Format::Mp4 => "MP4 (AV1 video)",
            Format::Gif => "GIF",
        }
    }
    /// The Save window's file type name.
    fn file_type(self) -> &'static str {
        match self {
            Format::Mp4 => "MP4 video (AV1)",
            Format::Gif => "GIF animation",
        }
    }
    pub(super) fn text(self) -> &'static str {
        match self {
            Format::Mp4 => MP4_TEXT,
            Format::Gif => GIF_TEXT,
        }
    }
    pub(super) fn extension(self) -> &'static str {
        match self {
            Format::Mp4 => "mp4",
            Format::Gif => "gif",
        }
    }
    /// The size of the file's pictures for `pixels` chosen: MP4's sides are
    /// even (`fluidcraft::video::even_size`); GIF takes any.
    pub(super) fn fit(self, pixels: [u32; 2]) -> [u32; 2] {
        match self {
            Format::Mp4 => fluidcraft::video::even_size(pixels),
            Format::Gif => pixels,
        }
    }
}

/// The picture size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Size {
    /// The 3D view's own size, in pixels.
    #[default]
    View,
    Hd720,
    Hd1080,
    Square,
}

impl Size {
    pub(super) const ALL: [Size; 4] = [Size::View, Size::Hd720, Size::Hd1080, Size::Square];

    /// Width and height in pixels, for a view of `view` pixels.
    pub(super) fn pixels(self, view: [u32; 2]) -> [u32; 2] {
        match self {
            Size::View => view.map(|v| v.clamp(16, u32::from(u16::MAX))),
            Size::Hd720 => [1280, 720],
            Size::Hd1080 => [1920, 1080],
            Size::Square => [1080, 1080],
        }
    }
    /// "720p, 1280 × 720", in `format`'s picture size.
    pub(super) fn label(self, view: [u32; 2], format: Format) -> String {
        let [w, h] = format.fit(self.pixels(view));
        let name = match self {
            Size::View => "View",
            Size::Hd720 => "720p",
            Size::Hd1080 => "1080p",
            Size::Square => "Square",
        };
        format!("{name}, {w} × {h}")
    }
}

/// Each picture's delay in hundredths of a second, for `count` pictures at
/// `fps`: rounded so that the delays add up to the frames' time, never
/// shorter than GIF players keep (two hundredths, [`GIF_FASTEST`]).
pub(super) fn delays(count: usize, fps: u32) -> Vec<u16> {
    let fps = f64::from(fps.max(1));
    let at = |k: usize| (100.0 * k as f64 / fps).round() as u64;
    (0..count)
        .map(|k| (at(k + 1) - at(k)).clamp(2, u64::from(u16::MAX)) as u16)
        .collect()
}

/// What the dialog says about the frames: "8 frames in Bounce order (…),
/// 12 frames per second, 0.67 s."
pub(super) fn frames_text(
    count: usize,
    fps: u32,
    repeat: fluidcraft::animation::Repeat,
    format: Format,
) -> String {
    let order = super::animation::repeat_words(repeat).export_order;
    let seconds = count as f64 / f64::from(fps.max(1));
    let mut text =
        format!("{count} pictures ({order}) at {fps} frames per second: {seconds:.2} s.");
    if format == Format::Gif && fps > GIF_FASTEST {
        text.push_str(&format!(
            " GIF plays at most {GIF_FASTEST} frames per second; this file plays slower."
        ));
    }
    text
}

// ---------------------------------------------------------------------
// Offscreen pictures.

/// One frame as egui draws it: tessellated triangles and the font atlas
/// they sample, at `size` pixels and `ppp` pixels per point.
pub(super) struct Picture {
    pub primitives: Vec<egui::ClippedPrimitive>,
    pub atlas: Arc<egui::ColorImage>,
    pub size: [u32; 2],
    pub ppp: f32,
}

/// Paints with `paint` into a layer of its own (nothing reaches the
/// screen), at `size` pixels with the context's pixels per point, and
/// tessellates it.
pub(super) fn offscreen(
    ctx: &egui::Context,
    size: [u32; 2],
    paint: impl FnOnce(&egui::Painter, egui::Rect),
) -> Picture {
    let ppp = ctx.pixels_per_point();
    let rect = egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(size[0] as f32 / ppp, size[1] as f32 / ppp),
    );
    let layer = egui::LayerId::new(egui::Order::Background, egui::Id::unique("video-export"));
    let painter = egui::Painter::new(ctx.clone(), layer, rect);
    paint(&painter, rect);
    let shapes: Vec<egui::epaint::ClippedShape> = ctx.graphics_mut(|g| {
        std::mem::take(g.entry(layer))
            .all_entries()
            .cloned()
            .collect()
    });
    let primitives = ctx.tessellate(shapes, ppp);
    // After the layout, so every glyph the text uses is in it.
    let atlas = Arc::new(ctx.fonts(|f| f.image()));
    Picture {
        primitives,
        atlas,
        size,
        ppp,
    }
}

/// Rasterises a picture on the CPU: RGBA, 4 bytes a pixel, row by row.
/// egui's colours are premultiplied; triangles blend over in draw order.
pub(super) fn raster(picture: &Picture) -> Vec<u8> {
    let [w, h] = picture.size;
    let mut pixels = vec![[0.0f32; 4]; (w * h) as usize];
    let ppp = picture.ppp;
    let atlas = &picture.atlas;
    let edge = |a: [f32; 2], b: [f32; 2], p: [f32; 2]| {
        (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
    };
    for clipped in &picture.primitives {
        let egui::epaint::Primitive::Mesh(mesh) = &clipped.primitive else {
            continue;
        };
        let clip = [
            (clipped.clip_rect.min.x * ppp).max(0.0),
            (clipped.clip_rect.min.y * ppp).max(0.0),
            (clipped.clip_rect.max.x * ppp).min(w as f32),
            (clipped.clip_rect.max.y * ppp).min(h as f32),
        ];
        let sampled = mesh.texture_id == egui::TextureId::default();
        for t in mesh.indices.as_chunks::<3>().0 {
            let v = [t[0], t[1], t[2]].map(|i| &mesh.vertices[i as usize]);
            let mut p = v.map(|v| [v.pos.x * ppp, v.pos.y * ppp]);
            let mut v = v;
            let mut area = edge(p[0], p[1], p[2]);
            if area < 0.0 {
                p.swap(1, 2);
                v.swap(1, 2);
                area = -area;
            }
            if area <= 1e-9 {
                continue;
            }
            let x0 = p.iter().map(|q| q[0]).fold(clip[2], f32::min).max(clip[0]);
            let x1 = p.iter().map(|q| q[0]).fold(clip[0], f32::max).min(clip[2]);
            let y0 = p.iter().map(|q| q[1]).fold(clip[3], f32::min).max(clip[1]);
            let y1 = p.iter().map(|q| q[1]).fold(clip[1], f32::max).min(clip[3]);
            if x0 >= x1 || y0 >= y1 {
                continue;
            }
            // The edges that own their pixels: top and left (half-open).
            let owns = |a: [f32; 2], b: [f32; 2]| {
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                dy < 0.0 || (dy == 0.0 && dx > 0.0)
            };
            let edges = [(p[1], p[2]), (p[2], p[0]), (p[0], p[1])];
            for y in
                (y0 - 0.5).floor().max(0.0) as u32..((y1 - 0.5).ceil().max(0.0) as u32 + 1).min(h)
            {
                let cy = y as f32 + 0.5;
                if cy < clip[1] || cy >= clip[3] {
                    continue;
                }
                for x in (x0 - 0.5).floor().max(0.0) as u32
                    ..((x1 - 0.5).ceil().max(0.0) as u32 + 1).min(w)
                {
                    let cx = x as f32 + 0.5;
                    if cx < clip[0] || cx >= clip[2] {
                        continue;
                    }
                    let c = [cx, cy];
                    let mut weights = [0.0f32; 3];
                    let mut inside = true;
                    for (k, (a, b)) in edges.iter().enumerate() {
                        let e = edge(*a, *b, c);
                        if e < 0.0 || (e == 0.0 && !owns(*a, *b)) {
                            inside = false;
                            break;
                        }
                        weights[k] = e / area;
                    }
                    if !inside {
                        continue;
                    }
                    let mut colour = [0.0f32; 4];
                    let (mut u, mut s) = (0.0f32, 0.0f32);
                    for (vertex, weight) in v.iter().zip(weights) {
                        for (dest, channel) in colour.iter_mut().zip(vertex.color.to_array()) {
                            *dest += f32::from(channel) * weight;
                        }
                        u += vertex.uv.x * weight;
                        s += vertex.uv.y * weight;
                    }
                    if sampled && atlas.size[0] > 0 && atlas.size[1] > 0 {
                        let tx = ((u * atlas.size[0] as f32) as usize).min(atlas.size[0] - 1);
                        let ty = ((s * atlas.size[1] as f32) as usize).min(atlas.size[1] - 1);
                        let texel = atlas.pixels[ty * atlas.size[0] + tx].to_array();
                        for (dest, channel) in colour.iter_mut().zip(texel) {
                            *dest *= f32::from(channel) / 255.0;
                        }
                    }
                    let pixel = &mut pixels[(y * w + x) as usize];
                    let keep = 1.0 - colour[3] / 255.0;
                    for (dest, channel) in pixel.iter_mut().zip(colour) {
                        *dest = channel + *dest * keep;
                    }
                }
            }
        }
    }
    pixels
        .into_iter()
        .flat_map(|p| p.map(|c| c.round().clamp(0.0, 255.0) as u8))
        .collect()
}

// ---------------------------------------------------------------------
// The file.

/// The new hidden file beside the chosen one, renamed onto it when the
/// export is complete. Dropping it before then removes it (and only it).
pub(super) struct Partial {
    temp: PathBuf,
    target: PathBuf,
    done: bool,
}

impl Drop for Partial {
    fn drop(&mut self) {
        if !self.done {
            let _ = std::fs::remove_file(&self.temp);
        }
    }
}

/// The folder `target` is in: the current folder for a bare file name.
fn folder_of(target: &Path) -> &Path {
    target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

/// Checks the chosen file and its folder, without following links.
fn check_target(target: &Path) -> Result<(), String> {
    let shown = target.display();
    match std::fs::symlink_metadata(target) {
        Ok(m) if m.file_type().is_symlink() => {
            return Err(format!("{shown} is a link. Choose another file name."))
        }
        Ok(m) if m.is_dir() => return Err(format!("{shown} is a folder. Choose a file name.")),
        _ => {}
    }
    let folder = folder_of(target);
    match std::fs::symlink_metadata(folder) {
        Ok(m) if m.file_type().is_symlink() => Err(format!(
            "its folder {} is a link. Choose a file in another folder.",
            folder.display()
        )),
        Ok(m) if m.is_dir() => Ok(()),
        _ => Err(format!(
            "the folder {} cannot be found. Choose another folder.",
            folder.display()
        )),
    }
}

/// Starts writing `target`: checks it, then creates the new hidden file
/// beside it. Returns the hidden file, open for writing.
pub(super) fn begin(target: &Path) -> Result<(Partial, std::fs::File), String> {
    check_target(target)?;
    let folder = folder_of(target);
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| "no file name was given. Choose a file name.".to_owned())?;
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    for _ in 0..100 {
        let temp = folder.join(format!(
            ".{name}.partial-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        // create_new never follows a link and never reuses a file.
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
        {
            Ok(file) => {
                return Ok((
                    Partial {
                        temp,
                        target: target.to_owned(),
                        done: false,
                    },
                    file,
                ))
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(format!(
                    "a file cannot be created in {} ({e}). Choose another folder.",
                    folder.display()
                ))
            }
        }
    }
    Err(format!(
        "a file cannot be created in {}. Choose another folder.",
        folder.display()
    ))
}

impl Partial {
    /// Renames the complete file onto the chosen one, checked again first:
    /// a link or folder put there meanwhile is refused.
    pub(super) fn commit(mut self) -> Result<(), String> {
        check_target(&self.target)?;
        std::fs::rename(&self.temp, &self.target).map_err(|e| {
            format!(
                "{} cannot be written ({e}). Choose another file name.",
                self.target.display()
            )
        })?;
        self.done = true;
        Ok(())
    }
}

/// The chosen file with the format's extension added when it has none.
pub(super) fn with_extension(path: PathBuf, format: Format) -> PathBuf {
    let has = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(format.extension()));
    if has {
        path
    } else {
        let mut name = path.into_os_string();
        name.push(".");
        name.push(format.extension());
        PathBuf::from(name)
    }
}

// ---------------------------------------------------------------------
// The worker.

/// What the worker writes: the format, picture size, number of pictures,
/// frames per second, and whether a GIF repeats.
pub(super) struct Plan {
    pub(super) format: Format,
    pub(super) size: [u32; 2],
    pub(super) count: usize,
    pub(super) fps: u32,
    pub(super) repeat: bool,
}

/// The file's encoder, on the worker.
enum Writer {
    Gif {
        encoder: Box<gif::Encoder<std::io::BufWriter<std::fs::File>>>,
        /// Width and height, as GIF takes them.
        size: [u16; 2],
        /// Each picture's delay (`delays`).
        delays: Vec<u16>,
    },
    Mp4(Box<super::video_mp4::Mp4>),
}

/// Why the worker stopped before the file was complete.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Stopped {
    /// Cancel, or the export was dropped.
    Cancelled,
    /// What went wrong, as the status says it after "Export video failed: ".
    Failed(String),
}

impl From<String> for Stopped {
    fn from(why: String) -> Self {
        Stopped::Failed(why)
    }
}

/// A write that went wrong, as the status says it.
pub(super) fn cannot_write(e: &dyn std::fmt::Display) -> Stopped {
    Stopped::Failed(format!("the file cannot be written ({e})."))
}

/// Writes out what `out` still buffers and returns the file.
pub(super) fn written_out(
    mut out: std::io::BufWriter<std::fs::File>,
) -> Result<std::fs::File, Stopped> {
    out.flush().map_err(|e| cannot_write(&e))?;
    out.into_inner().map_err(|e| cannot_write(&e.error()))
}

impl Writer {
    fn new(file: std::fs::File, plan: &Plan) -> Result<Self, Stopped> {
        Ok(match plan.format {
            Format::Mp4 => Writer::Mp4(Box::new(super::video_mp4::Mp4::new(
                file, plan.size, plan.fps,
            )?)),
            Format::Gif => {
                let size = plan.size.map(|v| v as u16);
                let mut encoder =
                    gif::Encoder::new(std::io::BufWriter::new(file), size[0], size[1], &[])
                        .map_err(|e| cannot_write(&e))?;
                encoder
                    .set_repeat(if plan.repeat {
                        gif::Repeat::Infinite
                    } else {
                        gif::Repeat::Finite(0)
                    })
                    .map_err(|e| cannot_write(&e))?;
                Writer::Gif {
                    encoder: Box::new(encoder),
                    size,
                    delays: delays(plan.count, plan.fps),
                }
            }
        })
    }
    /// Adds picture `index` (RGBA, the plan's size). `wrote` is called for
    /// each picture put into the file: GIF puts it in at once, MP4's
    /// encoder holds the last few back until [`Writer::finish`].
    fn add(
        &mut self,
        index: usize,
        mut rgba: Vec<u8>,
        stop: &dyn Fn() -> bool,
        wrote: &dyn Fn(),
    ) -> Result<(), Stopped> {
        match self {
            Writer::Gif {
                encoder,
                size,
                delays,
            } => {
                let mut frame = gif::Frame::from_rgba_speed(size[0], size[1], &mut rgba, 10);
                frame.delay = delays[index];
                encoder.write_frame(&frame).map_err(|e| cannot_write(&e))?;
                wrote();
                Ok(())
            }
            Writer::Mp4(mp4) => mp4.add(&rgba, stop, wrote),
        }
    }
    /// Completes the file and returns it.
    fn finish(self, stop: &dyn Fn() -> bool, wrote: &dyn Fn()) -> Result<std::fs::File, Stopped> {
        match self {
            Writer::Gif { encoder, .. } => {
                written_out(encoder.into_inner().map_err(|e| cannot_write(&e))?)
            }
            Writer::Mp4(mp4) => mp4.finish(stop, wrote),
        }
    }
}

/// An export running on a worker: pictures in, an MP4 or GIF file out.
/// Dropping it cancels: the worker stops, removes its hidden file and is
/// waited for.
pub(super) struct Job {
    sender: Option<mpsc::SyncSender<Picture>>,
    /// Pictures the worker has taken, so the app paints at most [`AHEAD`]
    /// more.
    taken: Arc<AtomicUsize>,
    /// Pictures in the file so far, the progress: MP4's encoder holds the
    /// last few back until the file is completed (about 2 s of a 1080p
    /// export, #143), so the progress is full only when the file is.
    written: Arc<AtomicUsize>,
    cancel: Arc<AtomicBool>,
    result: mpsc::Receiver<Result<(), Stopped>>,
    worker: Option<std::thread::JoinHandle<()>>,
    /// Pictures sent so far.
    sent: usize,
    /// Tests: every picture's RGBA as written, before it is encoded.
    #[cfg(test)]
    pub(super) rgba: Arc<std::sync::Mutex<Vec<Vec<u8>>>>,
}

/// Pictures painted ahead of the worker, at most.
const AHEAD: usize = 2;

impl Job {
    /// Starts the worker writing `plan.count` pictures to `file`.
    pub(super) fn start(
        partial: Partial,
        file: std::fs::File,
        plan: Plan,
        ctx: egui::Context,
        #[cfg(test)] gate: Option<mpsc::Receiver<()>>,
    ) -> Self {
        let (sender, pictures) = mpsc::sync_channel::<Picture>(AHEAD);
        let (done, result) = mpsc::channel();
        let taken = Arc::new(AtomicUsize::new(0));
        let written = Arc::new(AtomicUsize::new(0));
        let cancel = Arc::new(AtomicBool::new(false));
        #[cfg(test)]
        let rgba = Arc::new(std::sync::Mutex::new(Vec::new()));
        let worker = {
            let (taken, written, cancel) = (taken.clone(), written.clone(), cancel.clone());
            #[cfg(test)]
            let rgba = rgba.clone();
            std::thread::spawn(move || {
                let outcome = (|| -> Result<(), Stopped> {
                    let stop = || cancel.load(Ordering::Relaxed);
                    let wrote = || {
                        written.fetch_add(1, Ordering::Relaxed);
                        ctx.request_repaint();
                    };
                    let mut writer = Writer::new(file, &plan)?;
                    for index in 0..plan.count {
                        // Tests: one message lets one picture through
                        // (a dropped sender, all of them).
                        #[cfg(test)]
                        if let Some(gate) = &gate {
                            while let Err(mpsc::RecvTimeoutError::Timeout) =
                                gate.recv_timeout(std::time::Duration::from_millis(5))
                            {
                                if stop() {
                                    return Err(Stopped::Cancelled);
                                }
                            }
                        }
                        let Ok(picture) = pictures.recv() else {
                            return Err(Stopped::Cancelled);
                        };
                        if stop() {
                            return Err(Stopped::Cancelled);
                        }
                        let rgba_pixels = raster(&picture);
                        #[cfg(test)]
                        rgba.lock().unwrap().push(rgba_pixels.clone());
                        writer.add(index, rgba_pixels, &stop, &wrote)?;
                        taken.fetch_add(1, Ordering::Relaxed);
                        ctx.request_repaint();
                    }
                    let file = writer.finish(&stop, &wrote)?;
                    file.sync_all().map_err(|e| cannot_write(&e))?;
                    drop(file);
                    Ok(partial.commit()?)
                })();
                let _ = done.send(outcome);
                ctx.request_repaint();
            })
        };
        Self {
            sender: Some(sender),
            taken,
            written,
            cancel,
            result,
            worker: Some(worker),
            sent: 0,
            #[cfg(test)]
            rgba,
        }
    }

    /// Room for another picture: the worker is at most [`AHEAD`] behind.
    pub(super) fn has_room(&self) -> bool {
        self.sent < self.taken.load(Ordering::Relaxed) + AHEAD
    }
    /// Hands the next picture to the worker. It never waits: call only
    /// when [`Job::has_room`].
    pub(super) fn send(&mut self, picture: Picture) {
        if let Some(sender) = &self.sender {
            if sender.send(picture).is_ok() {
                self.sent += 1;
            }
        }
    }
    pub(super) fn written(&self) -> usize {
        self.written.load(Ordering::Relaxed)
    }
    pub(super) fn sent(&self) -> usize {
        self.sent
    }
    /// The outcome, once the worker has finished.
    pub(super) fn finished(&mut self) -> Option<Result<(), Stopped>> {
        match self.result.try_recv() {
            Ok(outcome) => {
                if let Some(worker) = self.worker.take() {
                    let _ = worker.join();
                }
                Some(outcome)
            }
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(Stopped::Failed(
                "the export stopped unexpectedly.".into(),
            ))),
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.sender = None;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

// ---------------------------------------------------------------------
// The dialog and the Save chooser.

/// The Save chooser, given the suggested file name: the native one in the
/// app; tests answer it.
pub(super) type Chooser =
    Arc<dyn Fn(&str, Format) -> Result<Option<PathBuf>, String> + Send + Sync>;

/// The native Save chooser, parented to the app's window by `dialog`.
pub(super) fn native_chooser(dialog: rfd::AsyncFileDialog) -> Chooser {
    Arc::new(move |name: &str, format: Format| {
        let dialog = dialog
            .clone()
            .set_title(TITLE)
            .add_filter(format.file_type(), &[format.extension()])
            .set_file_name(name);
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map(|runtime| {
                runtime
                    .block_on(dialog.save_file())
                    .map(|file| file.path().to_owned())
            })
            .map_err(|error| error.to_string())
    })
}

/// Tests: a chooser that answers `path`.
#[cfg(test)]
pub(super) fn chooser_answering(path: PathBuf) -> Chooser {
    Arc::new(move |_, _| Ok(Some(path.clone())))
}

/// The dialog's choices.
pub(super) struct Choices {
    pub(super) format: Format,
    pub(super) size: Size,
    /// The 3D view's size in pixels when the dialog opened.
    view: [u32; 2],
    /// What the frames give: count, frames per second and order.
    frames: (usize, u32, fluidcraft::animation::Repeat),
    focus: bool,
}

/// What the dialog decided this frame.
pub(super) enum Choice {
    Cancel,
    Export,
}

/// Where an export is.
#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    Choosing(Choices),
    /// The Save chooser is open on a worker.
    Picking(Choices, mpsc::Receiver<Result<Option<PathBuf>, String>>),
    Running(Box<Run>),
}

/// Export video's dialog, Save chooser and running job. The Results view
/// gives the frames and how to paint them (`fields::picture::Still`).
#[derive(Default)]
pub(super) struct Export {
    phase: Phase,
    /// The Save chooser; None: the native one (cancelled in tests).
    pub(super) chooser: Option<Chooser>,
    /// The app's file dialog, parented to its window.
    pub(super) dialog: Option<rfd::AsyncFileDialog>,
    /// Tests: the next job's worker writes a picture per message (all of
    /// them once the sender is dropped).
    #[cfg(test)]
    pub(super) gate: Option<mpsc::Receiver<()>>,
}

impl Export {
    /// A new, idle export keeping the Save chooser (a closed study stops
    /// its export).
    pub(super) fn idle_keeping_chooser(&mut self) -> Self {
        Self {
            chooser: self.chooser.take(),
            dialog: self.dialog.take(),
            ..Default::default()
        }
    }
    pub(super) fn choosing(&self) -> bool {
        matches!(self.phase, Phase::Choosing(_) | Phase::Picking(..))
    }
    pub(super) fn idle(&self) -> bool {
        matches!(self.phase, Phase::Idle)
    }
    /// Opens the dialog for a view of `view` pixels and the frames given.
    pub(super) fn open(
        &mut self,
        view: [u32; 2],
        frames: (usize, u32, fluidcraft::animation::Repeat),
    ) {
        if self.idle() {
            self.phase = Phase::Choosing(Choices {
                format: Format::DEFAULT,
                size: Size::default(),
                view,
                frames,
                focus: true,
            });
        }
    }
    /// Closes the dialog or the chooser (not a running export).
    pub(super) fn close(&mut self) -> bool {
        if self.choosing() {
            self.phase = Phase::Idle;
            true
        } else {
            false
        }
    }
    /// The dialog, while choosing. Returns what to say.
    pub(super) fn dialog(&mut self, ctx: &egui::Context, suggested: &str) -> Option<String> {
        let Phase::Choosing(choices) = &mut self.phase else {
            return None;
        };
        let (reverse, tab) = super::material_dialogs::modal_tab(ctx);
        let escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let mut choice = None;
        egui::Modal::new(egui::Id::unique("export-video-dialog")).show(ctx, |ui| {
            ui.set_max_width(460.0);
            ui.heading(TITLE);
            ui.ctx().accesskit_node_builder(ui.scope_id(), |node| {
                node.set_role(egui::accesskit::Role::Dialog);
                node.set_label(TITLE);
            });
            let first = std::mem::take(&mut choices.focus);
            let stops = choices_ui(ui, choices, &mut choice);
            super::material_dialogs::cycle_focus(ui, &stops, first, tab, reverse);
        });
        if escape {
            choice = Some(Choice::Cancel);
        }
        match choice? {
            Choice::Cancel => {
                self.phase = Phase::Idle;
                Some("Export video cancelled".into())
            }
            Choice::Export => {
                let Phase::Choosing(choices) = std::mem::take(&mut self.phase) else {
                    unreachable!()
                };
                let (tx, rx) = mpsc::channel();
                let chooser = self.chooser.clone().or_else(|| {
                    if cfg!(test) {
                        None
                    } else {
                        Some(native_chooser(self.dialog.clone().unwrap_or_default()))
                    }
                });
                let name = format!("{suggested}.{}", choices.format.extension());
                let format = choices.format;
                let ctx = ctx.clone();
                match chooser {
                    Some(chooser) => {
                        std::thread::spawn(move || {
                            let _ = tx.send(chooser(&name, format));
                            ctx.request_repaint();
                        });
                    }
                    // Tests never open a native chooser: cancelled.
                    None => {
                        let _ = tx.send(Ok(None));
                    }
                }
                self.phase = Phase::Picking(choices, rx);
                Some("Choose where to save the video".into())
            }
        }
    }
    /// The Save chooser's answer, once given: the choices and the file
    /// (with its extension), or what to say when it was cancelled.
    pub(super) fn picked(&mut self) -> Option<Result<(Choices, PathBuf), String>> {
        let Phase::Picking(_, rx) = &self.phase else {
            return None;
        };
        let answer = match rx.try_recv() {
            Ok(answer) => answer,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => Ok(None),
        };
        let Phase::Picking(choices, _) = std::mem::take(&mut self.phase) else {
            unreachable!()
        };
        Some(match answer {
            Ok(Some(path)) => {
                let format = choices.format;
                Ok((choices, with_extension(path, format)))
            }
            Ok(None) => Err("Export video cancelled".into()),
            Err(e) => Err(format!(
                "Export video failed: the Save window could not open ({e})."
            )),
        })
    }
    /// Starts writing the picked file: `frames` (each with its time label)
    /// in the order given, painted by `paint`. Returns what to say.
    pub(super) fn start(
        &mut self,
        ctx: &egui::Context,
        choices: &Choices,
        path: PathBuf,
        frames: Vec<(Arc<fluidcraft::fields::Field>, String)>,
        paint: Paint,
    ) -> Result<String, String> {
        let (count, fps, repeat) = choices.frames;
        debug_assert_eq!(count, frames.len());
        let (partial, file) = begin(&path).map_err(|why| format!("Export video refused: {why}"))?;
        let size = choices.pixels();
        let job = Job::start(
            partial,
            file,
            Plan {
                format: choices.format,
                size,
                count: frames.len(),
                fps,
                repeat: repeat != fluidcraft::animation::Repeat::Off,
            },
            ctx.clone(),
            #[cfg(test)]
            self.gate.take(),
        );
        let name = file_name(&path);
        let said = format!("Exporting {} frames to {name}…", frames.len());
        self.phase = Phase::Running(Box::new(Run {
            frames,
            job,
            name,
            fps,
            size,
            paint,
        }));
        Ok(said)
    }
    /// Paints the next pictures the worker has room for and collects the
    /// outcome. Returns what to say when the export ends.
    pub(super) fn poll(&mut self, ctx: &egui::Context) -> Option<String> {
        let Phase::Running(run) = &mut self.phase else {
            return None;
        };
        // One picture a frame keeps the app responsive.
        if run.job.sent() < run.frames.len() && run.job.has_room() {
            let (field, time) = &run.frames[run.job.sent()];
            let picture = offscreen(ctx, run.size, |painter, rect| {
                (run.paint)(painter, rect, field, time)
            });
            run.job.send(picture);
        }
        let outcome = run.job.finished();
        if outcome.is_none() {
            ctx.request_repaint();
        }
        let outcome = outcome?;
        let said = match outcome {
            Ok(()) => format!(
                "Video exported: {} ({} frames, {} frames per second).",
                run.name,
                run.frames.len(),
                run.fps
            ),
            Err(Stopped::Cancelled) => CANCELLED.into(),
            Err(Stopped::Failed(why)) => format!("Export video failed: {why} Nothing was written."),
        };
        self.phase = Phase::Idle;
        Some(said)
    }
    /// While exporting: (fraction, pictures in the file, pictures in all).
    pub(super) fn progress(&self) -> Option<(f32, usize, usize)> {
        let Phase::Running(run) = &self.phase else {
            return None;
        };
        let (done, all) = (run.job.written(), run.frames.len());
        Some((done as f32 / all.max(1) as f32, done, all))
    }
    /// Cancel: the worker stops and removes its hidden file; a file already
    /// at the chosen name is left as it was. Returns what to say.
    pub(super) fn cancel(&mut self) -> Option<String> {
        if !self.running() {
            return None;
        }
        self.phase = Phase::Idle;
        Some(CANCELLED.into())
    }
    pub(super) fn running(&self) -> bool {
        matches!(self.phase, Phase::Running(_))
    }
    /// Tests: every picture written so far, as RGBA before GIF's colours.
    #[cfg(test)]
    pub(super) fn written_rgba(&self) -> Option<Arc<std::sync::Mutex<Vec<Vec<u8>>>>> {
        match &self.phase {
            Phase::Running(run) => Some(run.job.rgba.clone()),
            _ => None,
        }
    }
}

/// Paints one frame: (painter, its rect, the frame's values, its time label).
pub(super) type Paint = Box<dyn Fn(&egui::Painter, egui::Rect, &fluidcraft::fields::Field, &str)>;

/// A running export: the frames in file order and the worker writing them.
struct Run {
    frames: Vec<(Arc<fluidcraft::fields::Field>, String)>,
    job: Job,
    /// The file's name, as the status says it.
    name: String,
    fps: u32,
    size: [u32; 2],
    paint: Paint,
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

impl Choices {
    /// The file's picture size: the chosen size, fitted to the format.
    pub(super) fn pixels(&self) -> [u32; 2] {
        self.format.fit(self.size.pixels(self.view))
    }
}

/// Format, Size, what the frames give, Cancel and Export…. Returns the
/// focus stops in order.
fn choices_ui(
    ui: &mut egui::Ui,
    choices: &mut Choices,
    choice: &mut Option<Choice>,
) -> Vec<egui::Id> {
    let mut stops = Vec::new();
    ui.label("Format");
    ui.horizontal(|ui| {
        for format in Format::ALL {
            let radio = ui.radio(choices.format == format, format.label());
            ui.ctx()
                .accesskit_node_builder(radio.id, |node| node.set_description(format.text()));
            if radio.clicked() {
                choices.format = format;
            }
            stops.push(radio.id);
        }
    });
    ui.label(egui::RichText::new(choices.format.text()).weak());
    ui.add_space(4.0);
    ui.label("Size");
    for size in Size::ALL {
        let radio = ui.radio(
            choices.size == size,
            size.label(choices.view, choices.format),
        );
        if radio.clicked() {
            choices.size = size;
        }
        stops.push(radio.id);
    }
    ui.add_space(4.0);
    let (count, fps, repeat) = choices.frames;
    super::accessibility::status(ui, &frames_text(count, fps, repeat, choices.format));
    ui.horizontal(|ui| {
        let cancel = ui.button("Cancel");
        let export = ui.button(EXPORT);
        stops.push(cancel.id);
        stops.push(export.id);
        if cancel.clicked() {
            *choice = Some(Choice::Cancel);
        }
        if export.clicked() {
            *choice = Some(Choice::Export);
        }
    });
    stops
}

#[cfg(test)]
mod unit_tests {
    use super::*;
    use egui::Color32;

    #[test]
    fn delays_add_up_to_the_frames_time() {
        for (count, fps) in [(5, 12), (8, 12), (7, 10), (13, 24), (3, 1), (60, 30)] {
            let d = delays(count, fps);
            assert_eq!(d.len(), count);
            let total: u32 = d.iter().map(|d| u32::from(*d)).sum();
            let exact = 100.0 * count as f64 / f64::from(fps);
            assert!(
                (f64::from(total) - exact).abs() <= 0.5,
                "{count} at {fps}: {d:?}"
            );
        }
        // Above 50 frames per second GIF players slow down; never under 2.
        assert!(delays(10, 60).iter().all(|d| *d == 2));
    }

    #[test]
    fn sizes_are_the_views_720p_1080p_or_square() {
        let view = [913, 457];
        let px: Vec<[u32; 2]> = Size::ALL.iter().map(|s| s.pixels(view)).collect();
        assert_eq!(px, [[913, 457], [1280, 720], [1920, 1080], [1080, 1080]]);
        assert_eq!(Size::Hd720.label(view, Format::Gif), "720p, 1280 × 720");
        assert_eq!(Size::View.label(view, Format::Gif), "View, 913 × 457");
        // MP4's pictures have even sides: an odd view loses its last pixel.
        assert_eq!(Size::View.label(view, Format::Mp4), "View, 912 × 456");
        assert_eq!(Size::Hd1080.label(view, Format::Mp4), "1080p, 1920 × 1080");
    }

    #[test]
    fn the_extension_is_added_when_missing() {
        assert_eq!(
            with_extension("a/b".into(), Format::Gif),
            PathBuf::from("a/b.gif")
        );
        assert_eq!(
            with_extension("a/b.GIF".into(), Format::Gif),
            PathBuf::from("a/b.GIF")
        );
        assert_eq!(
            with_extension("a/b.v1".into(), Format::Gif),
            PathBuf::from("a/b.v1.gif")
        );
    }

    #[test]
    fn mp4_is_the_default_and_says_it_holds_av1_video() {
        assert_eq!(Format::DEFAULT, Format::Mp4);
        assert_eq!(Format::Mp4.label(), "MP4 (AV1 video)");
        assert!(MP4_TEXT.starts_with("MP4 with AV1 video"), "{MP4_TEXT}");
        assert_eq!(
            with_extension("a/b".into(), Format::Mp4),
            PathBuf::from("a/b.mp4")
        );
        assert_eq!(
            with_extension("a/b.gif".into(), Format::Mp4),
            PathBuf::from("a/b.gif.mp4")
        );
    }

    #[test]
    fn only_gif_warns_about_more_than_fifty_frames_per_second() {
        use fluidcraft::animation::Repeat;
        let gif = frames_text(10, 60, Repeat::Off, Format::Gif);
        assert!(gif.contains("GIF plays at most 50"), "{gif}");
        let mp4 = frames_text(10, 60, Repeat::Off, Format::Mp4);
        assert!(!mp4.contains("GIF"), "{mp4}");
        assert!(mp4.contains("10 pictures"), "{mp4}");
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_complete_file_replaces_the_chosen_one_and_leaves_nothing_else() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let target = dir.path().join("a.gif");
        std::fs::write(&target, "old").unwrap();
        let (partial, mut file) = begin(&target).unwrap();
        file.write_all(b"new").unwrap();
        drop(file);
        // Until it is complete, the old file is there as it was.
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "old");
        assert_eq!(names(dir.path()).len(), 2);
        partial.commit().unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "new");
        assert_eq!(names(dir.path()), ["a.gif"]);
    }

    #[test]
    fn an_unfinished_file_removes_only_what_it_made() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let target = dir.path().join("a.gif");
        std::fs::write(&target, "old").unwrap();
        std::fs::write(dir.path().join("other"), "kept").unwrap();
        let (partial, file) = begin(&target).unwrap();
        drop(file);
        drop(partial);
        assert_eq!(names(dir.path()), ["a.gif", "other"]);
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "old");
    }

    #[test]
    fn a_folder_where_the_file_goes_or_a_missing_folder_is_refused() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let folder = dir.path().join("taken.gif");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("inside"), "kept").unwrap();
        let why = begin(&folder).err().unwrap();
        assert!(why.ends_with("is a folder. Choose a file name."), "{why}");
        let why = begin(&dir.path().join("gone").join("a.gif")).err().unwrap();
        assert!(why.contains("cannot be found"), "{why}");
        assert_eq!(names(dir.path()), ["taken.gif"]);
        assert_eq!(names(&folder), ["inside"]);
    }

    #[cfg(unix)]
    #[test]
    fn links_are_refused_for_the_file_and_its_folder_and_never_followed() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let elsewhere = crate::test_dirs::tempdir().unwrap();
        let victim = elsewhere.path().join("victim.gif");
        std::fs::write(&victim, "not ours").unwrap();
        // A link at the file, and a dangling one.
        let link = dir.path().join("a.gif");
        std::os::unix::fs::symlink(&victim, &link).unwrap();
        assert!(begin(&link)
            .err()
            .unwrap()
            .ends_with("is a link. Choose another file name."));
        let dangling = dir.path().join("b.gif");
        std::os::unix::fs::symlink(elsewhere.path().join("none.gif"), &dangling).unwrap();
        assert!(begin(&dangling).err().unwrap().contains("is a link"));
        // A link as the folder.
        let folder = dir.path().join("folder");
        std::os::unix::fs::symlink(elsewhere.path(), &folder).unwrap();
        let why = begin(&folder.join("c.gif")).err().unwrap();
        assert!(
            why.contains("is a link. Choose a file in another folder."),
            "{why}"
        );
        assert_eq!(names(elsewhere.path()), ["victim.gif"]);
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "not ours");
        assert_eq!(names(dir.path()), ["a.gif", "b.gif", "folder"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_put_where_the_file_goes_while_writing_is_refused_at_the_end() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let elsewhere = crate::test_dirs::tempdir().unwrap();
        let victim = elsewhere.path().join("victim.gif");
        std::fs::write(&victim, "not ours").unwrap();
        let target = dir.path().join("a.gif");
        let (partial, file) = begin(&target).unwrap();
        drop(file);
        std::os::unix::fs::symlink(&victim, &target).unwrap();
        let why = partial.commit().err().unwrap();
        assert!(why.contains("is a link"), "{why}");
        assert_eq!(names(dir.path()), ["a.gif"], "the hidden file is removed");
        assert!(std::fs::symlink_metadata(&target)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "not ours");
    }

    #[test]
    fn a_failed_rename_says_so_and_leaves_the_chosen_file_as_it_was() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let target = dir.path().join("a.gif");
        std::fs::write(&target, "old").unwrap();
        let (partial, file) = begin(&target).unwrap();
        drop(file);
        // The hidden file vanishes before the rename.
        for name in names(dir.path()).into_iter().filter(|n| n.starts_with('.')) {
            std::fs::remove_file(dir.path().join(name)).unwrap();
        }
        let why = partial.commit().err().unwrap();
        assert!(why.contains("cannot be written"), "{why}");
        assert_eq!(names(dir.path()), ["a.gif"]);
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "old");
    }

    #[test]
    fn a_triangle_is_rasterised_where_it_is_with_its_colour() {
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(egui::pos2(0.0, 0.0), Color32::RED);
        mesh.colored_vertex(egui::pos2(8.0, 0.0), Color32::RED);
        mesh.colored_vertex(egui::pos2(0.0, 8.0), Color32::RED);
        mesh.add_triangle(0, 1, 2);
        let picture = Picture {
            primitives: vec![egui::ClippedPrimitive {
                clip_rect: egui::Rect::EVERYTHING,
                primitive: egui::epaint::Primitive::Mesh(mesh),
            }],
            atlas: Arc::new(egui::ColorImage::new([1, 1], vec![Color32::WHITE])),
            size: [8, 8],
            ppp: 1.0,
        };
        let rgba = raster(&picture);
        let at = |x: usize, y: usize| &rgba[(y * 8 + x) * 4..(y * 8 + x) * 4 + 4];
        assert_eq!(at(1, 1), [255, 0, 0, 255]);
        assert_eq!(at(7, 7), [0, 0, 0, 0], "outside the triangle");
    }
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "video_export_tests.rs"]
mod gui_tests;
