//! Animation of the active Scenario's saved times (#137, #139). Animate, first
//! in the Animation controls at the right of the View toolbar on Results
//! (a labelled button like Solve), opens a short dialog that
//! chooses the saved times; OK reads them on a worker thread, with progress
//! and Cancel, and the view then plays them from the first frame (#141), or
//! waits on it for Play with Reduce motion on.
//!
//! [`Animation`] is a state machine: Inactive → Configuring (the dialog) →
//! Reading → Ready (paused on a frame) ⇄ Playing. Playing advances on the
//! wall clock at the chosen frames per second, by the pure sequencing in
//! `fluidcraft::animation` ([`pick::tick`], [`pick::next`]), and holds a
//! frame while a cut for the current Planes is still being made, so a frame
//! never mixes times. Ending it from any state goes back to
//! Inactive: the dialog closes, a read is cancelled, or the frames are freed
//! and the result loaded before is shown again. Each frame keeps the chosen
//! result for every cell of the fluid (one value per cell, a vector as its
//! magnitude); the mesh is read once and shared by every frame, so Plane cuts
//! are made from the frame's values and playback never reads from disk.
use eframe::egui::{self, vec2, Color32, Sense};
use fluidcraft::{
    animation::{self as pick, Advanced, Playhead, Repeat, Resolution, Tick},
    fields::{self, Field, Limits, Mesh, Progress},
};
use solidcraft_ui_kit as kit;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    mpsc, Arc,
};

/// Animate's accessible name and tooltip.
pub(super) const ANIMATE: &str = "Animate";
/// The Animate icon: Fluidcraft's film strip, drawn for Fluidcraft in the
/// UI kit's model style (owner's choice, #137; licensing.md). Its master is
/// `icons/animate.svg`, installed with Fluidcraft's icons (`icons.rs`).
pub(super) const ICON: &str = "animate";
/// The same film strip as one even-odd silhouette (`icons/animate_ink.svg`),
/// its perforations and frames cut out: the labelled Animate button paints
/// its icon in one ink, as Solve's, which would fill the holes of [`ICON`].
pub(super) const INK_ICON: &str = "animate_ink";
/// Step back and Step forward: one frame, after Animate while it is Ready
/// (#140); comma and period on the focused view do the same.
pub(super) const STEP_BACK: &str = "Step back";
pub(super) const STEP_FORWARD: &str = "Step forward";
/// Their icons: bar and triangle in Play's round button, drawn for
/// Fluidcraft (#137; `icons/step_back.svg`, `icons/step_forward.svg`).
pub(super) const STEP_BACK_ICON: &str = "step_back";
pub(super) const STEP_FORWARD_ICON: &str = "step_forward";
/// Play and Pause: one button between the Step buttons, named for what it
/// does next (#141); Space on the focused view does the same.
pub(super) const PLAY: &str = "Play";
pub(super) const PAUSE: &str = "Pause";
/// Play is the pinned UI kit's `play` icon, used only for an Animation;
/// Pause is two bars in Play's round button, drawn for Fluidcraft (#137;
/// `icons/pause.svg`).
pub(super) const PLAY_ICON: &str = "play";
pub(super) const PAUSE_ICON: &str = "pause";
/// The Loop button, left of Step back (#142): each press cycles Loop,
/// Bounce, off. It is named for the mode and shown pressed while Loop or
/// Bounce is on; off shows the Loop icon unpressed.
pub(super) const LOOP: &str = "Loop";
pub(super) const BOUNCE: &str = "Bounce";
/// Their icons: a rounded loop with one arrow, and two opposed arrows,
/// drawn for Fluidcraft (#137; `icons/loop.svg`, `icons/bounce.svg`).
pub(super) const LOOP_ICON: &str = "loop";
pub(super) const BOUNCE_ICON: &str = "bounce";
/// The Loop button's description in each mode, and what a press says.
pub(super) const LOOP_OFF_TEXT: &str =
    "Loop is off: the Animation stops on the last frame. Press for Loop.";
pub(super) const LOOP_TEXT: &str =
    "Loop: after the last frame, the Animation goes back to the first. Press for Bounce.";
pub(super) const BOUNCE_TEXT: &str = "Bounce: the Animation plays forward to the last frame, then backward to the first, and again. Press to turn looping off.";
pub(super) const LOOP_OFF_SAID: &str = "Loop off: the Animation stops on the last frame.";
pub(super) const LOOP_SAID: &str =
    "Loop: after the last frame, the Animation goes back to the first.";
pub(super) const BOUNCE_SAID: &str =
    "Bounce: the Animation plays forward to the last frame, then backward to the first.";
/// The dialog's title.
pub(super) const TITLE: &str = "Animate";
/// Why Animate is greyed out with fewer than two saved times.
pub(super) const TOO_FEW_TIMES: &str =
    "Animate needs two saved times or more; this Scenario has fewer.";
/// Why Animate is greyed out before a result is shown.
pub(super) const NOTHING_LOADED: &str = "Load a saved field first, then animate it.";
/// Why Animate is greyed out while an operation holds the case.
pub(super) const BUSY: &str = "Animate is unavailable: wait for the current operation to finish.";
/// Cancel on the View toolbar while frames are read.
pub(super) const CANCEL_READING: &str = "Cancel reading frames";
/// The reading progress bar's name.
pub(super) const READING_PROGRESS: &str = "Reading frames progress";
/// The frames-per-second slider on the View toolbar: 1 to 60, 12 by
/// default (#137; moved out of the Animate dialog by owner's request).
pub(super) const FPS_RANGE: std::ops::RangeInclusive<u32> = 1..=60;
pub(super) const DEFAULT_FPS: u32 = 12;

/// Where an Animation is (see the module documentation).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum State {
    Inactive,
    Configuring,
    Reading,
    /// Paused on a frame.
    Ready,
    Playing,
}

pub(super) struct Animation {
    phase: Phase,
    /// The frames per second for playback and Export video, set by the
    /// View toolbar's slider right of Step forward. It stays for the next
    /// Animation of this run; a restart brings back [`DEFAULT_FPS`].
    fps: u32,
    /// Tests: the memory the system reports as available, instead of
    /// /proc/meminfo's.
    #[cfg(test)]
    pub(super) available: Option<u64>,
    /// Tests: how many times the range over all frames was computed.
    #[cfg(test)]
    pub(super) ranges_computed: usize,
    /// Tests: a reading worker waits for this before it reads.
    #[cfg(test)]
    pub(super) gate: Option<mpsc::Receiver<()>>,
}

impl Default for Animation {
    fn default() -> Self {
        Self {
            phase: Phase::default(),
            fps: DEFAULT_FPS,
            #[cfg(test)]
            available: None,
            #[cfg(test)]
            ranges_computed: 0,
            #[cfg(test)]
            gate: None,
        }
    }
}

#[derive(Default)]
enum Phase {
    #[default]
    Inactive,
    Configuring(Box<Dialog>),
    Reading(Reading),
    Ready(Frames),
}

/// What reading the frames needs: the case, its shared mesh and the result.
#[derive(Clone)]
pub(super) struct Source {
    pub case: std::path::PathBuf,
    pub mesh: Arc<Mesh>,
    /// The result's name in the case ("U", "p").
    pub name: String,
    /// The result as the view shows it ("|U|").
    pub label: String,
}

/// The dialog's choices.
pub(super) struct Dialog {
    source: Source,
    times: Vec<String>,
    values: Vec<f64>,
    resolution: Resolution,
    advanced: bool,
    start: f64,
    end: f64,
    step: f64,
    /// OK found the frames over the memory limit: (needed, limit), shown
    /// with Cancel and Continue.
    warning: Option<(u64, u64)>,
    /// Focus the first control on the next frame.
    focus: bool,
}

impl Dialog {
    fn new(source: Source, times: Vec<String>) -> Self {
        let values = times.iter().map(|t| t.parse().unwrap_or(0.0)).collect();
        let mut dialog = Self {
            source,
            times,
            values,
            resolution: Resolution::default(),
            advanced: false,
            start: 0.0,
            end: 0.0,
            step: 0.0,
            warning: None,
            focus: true,
        };
        dialog.follow_preset();
        dialog
    }
    /// Advanced's values from the chosen preset.
    fn follow_preset(&mut self) {
        let frames = pick::preset(&self.values, self.resolution);
        let Advanced { start, end, step } = Advanced::from_frames(&self.values, &frames);
        (self.start, self.end, self.step) = (start, end, step);
    }
    /// The saved times chosen, as indices of `times`.
    fn frames(&self) -> Vec<usize> {
        if self.advanced {
            pick::by_step(&self.values, self.start, self.end, self.step)
        } else {
            pick::preset(&self.values, self.resolution)
        }
    }
    fn memory(&self, frames: usize) -> u64 {
        pick::memory_needed(
            frames,
            self.source.mesh.cells,
            self.source.mesh.memory_bytes() as u64,
        )
    }
    /// "5 frames, 1.2 MB of memory".
    fn cost(&self) -> String {
        let n = self.frames().len();
        format!(
            "{n} frame{}, {} of memory",
            if n == 1 { "" } else { "s" },
            memory_text(self.memory(n))
        )
    }
    /// What an Advanced step actually gives.
    fn steps_text(&self) -> String {
        let frames = self.frames();
        match pick::steps_given(&self.values, &frames) {
            None => "Gives fewer than two frames.".into(),
            Some([lo, hi]) if hi - lo <= 1e-9 * hi.abs().max(1.0) => {
                let exact = (lo - self.step).abs() <= 1e-9 * lo.abs().max(1.0);
                if exact {
                    format!("Gives a time step of {} s.", seconds(lo))
                } else {
                    format!(
                        "Gives a time step of {} s: the nearest saved times.",
                        seconds(lo)
                    )
                }
            }
            Some([lo, hi]) => format!(
                "Gives time steps of {} s to {} s: the nearest saved times.",
                seconds(lo),
                seconds(hi)
            ),
        }
    }
}

/// A read of the chosen saved times on a worker thread; dropping it cancels
/// the read.
struct Reading {
    progress: Arc<Progress>,
    read: Arc<AtomicUsize>,
    total: usize,
    fps: u32,
    receiver: mpsc::Receiver<anyhow::Result<Vec<Arc<Field>>>>,
}
impl Drop for Reading {
    fn drop(&mut self) {
        self.progress.cancel();
    }
}

/// The frames read, in time order, and the one shown.
pub(super) struct Frames {
    frames: Vec<Arc<Field>>,
    /// The frame shown, and the way playback goes.
    head: Playhead,
    /// Frames per second while playing.
    fps: u32,
    /// What playing does after the last frame: the Loop button's mode.
    repeat: Repeat,
    /// While playing: the wall-clock time (seconds, egui's input time) the
    /// frame shown gives way to the next. None while paused.
    due: Option<f64>,
    /// The result shown before, shown again when the Animation ends.
    previous: Option<Arc<Field>>,
    /// The colour range over every frame, and what it was computed over
    /// (the Planes drawn and the colour range choice, as the view keys
    /// them): computed again only when that changes (#140).
    range: Option<(Vec<usize>, ColourRange)>,
}

/// What Export video writes: each frame with its time label, in file
/// order; the frames per second; the Loop button's mode.
pub(super) type ExportFrames = (Vec<(Arc<Field>, String)>, u32, Repeat);

/// A colour range and its legend label.
pub(super) type ColourRange = ([f64; 2], String);

/// What the dialog decided this frame.
enum Choice {
    Cancel,
    Ok,
    Continue,
    Back,
}

impl Animation {
    pub(super) fn state(&self) -> State {
        match self.phase {
            Phase::Inactive => State::Inactive,
            Phase::Configuring(_) => State::Configuring,
            Phase::Reading(_) => State::Reading,
            Phase::Ready(Frames { due: Some(_), .. }) => State::Playing,
            Phase::Ready(_) => State::Ready,
        }
    }
    pub(super) fn active(&self) -> bool {
        self.state() != State::Inactive
    }
    /// The frames per second for playback and Export video.
    pub(super) fn fps(&self) -> u32 {
        self.fps
    }
    /// Sets the frames per second from the View toolbar's slider, clamped
    /// to [`FPS_RANGE`]. While Ready or Playing it re-times playback from
    /// the next frame on; the value stays for the next Animation of this
    /// run.
    pub(super) fn set_fps(&mut self, fps: u32) {
        self.fps = fps.clamp(*FPS_RANGE.start(), *FPS_RANGE.end());
        if let Phase::Ready(f) = &mut self.phase {
            f.fps = self.fps;
        }
    }
    /// Frames are being read on a worker.
    pub(super) fn reading(&self) -> bool {
        self.state() == State::Reading
    }

    /// Animate pressed while Inactive: open the dialog for the saved
    /// `times` (sorted) of `source`'s result.
    pub(super) fn configure(&mut self, source: Source, times: Vec<String>) {
        if self.active() || times.len() < 2 {
            return;
        }
        self.phase = Phase::Configuring(Box::new(Dialog::new(source, times)));
    }

    /// Close the Animation's dialog while it configures, if it is open
    /// (#326): opening the Global panel closes the other open results
    /// dialogs. Returns whether a dialog was closed.
    pub(super) fn cancel_configuring(&mut self) -> bool {
        if matches!(self.phase, Phase::Configuring(_)) {
            self.phase = Phase::Inactive;
            true
        } else {
            false
        }
    }

    /// Ends the Animation from any state, freeing its frames: `shown` gets
    /// back the result shown before. Returns what to say, if anything was
    /// active.
    pub(super) fn end(&mut self, shown: &mut Option<Arc<Field>>) -> Option<String> {
        match std::mem::take(&mut self.phase) {
            Phase::Inactive => None,
            Phase::Configuring(_) => Some("Animate cancelled".into()),
            Phase::Reading(_) => {
                Some("Reading frames cancelled; the result shown before stays".into())
            }
            Phase::Ready(frames) => {
                *shown = frames.previous;
                Some(match shown {
                    Some(field) => format!(
                        "Animation ended; showing {} at time {} again",
                        field.label(),
                        field.time
                    ),
                    None => "Animation ended".into(),
                })
            }
        }
    }

    /// The frame shown, while Ready.
    pub(super) fn frame(&self) -> Option<&Arc<Field>> {
        match &self.phase {
            Phase::Ready(f) => f.frames.get(f.head.index),
            _ => None,
        }
    }
    /// The colour range over every frame while Ready: the one computed for
    /// `over` (what the view draws and how it chooses the range), or
    /// `compute`d from all frames when `over` changed. None when not Ready.
    pub(super) fn range_over_frames(
        &mut self,
        over: Vec<usize>,
        compute: impl FnOnce(&[Arc<Field>]) -> ColourRange,
    ) -> Option<ColourRange> {
        let Phase::Ready(f) = &mut self.phase else {
            return None;
        };
        match &f.range {
            Some((key, range)) if *key == over => Some(range.clone()),
            _ => {
                #[cfg(test)]
                {
                    self.ranges_computed += 1;
                }
                let range = compute(&f.frames);
                f.range = Some((over, range.clone()));
                Some(range)
            }
        }
    }
    /// Every frame's saved time, in order, while Ready.
    #[cfg(test)]
    pub(super) fn frame_times(&self) -> Vec<String> {
        match &self.phase {
            Phase::Ready(f) => f.frames.iter().map(|f| f.time.clone()).collect(),
            _ => Vec::new(),
        }
    }
    /// The frame shown and how many there are, while Ready: (index, count).
    fn at(&self) -> Option<(usize, usize)> {
        match &self.phase {
            Phase::Ready(f) => Some((f.head.index, f.frames.len())),
            _ => None,
        }
    }
    /// What the view shows over the frame: "t = 2.735 s, frame 3 of 9".
    pub(super) fn time_label(&self) -> Option<String> {
        let (index, count) = self.at()?;
        Some(frame_label(self.frame()?, index, count))
    }
    /// The frames Export video writes (#143): one pass in the Loop
    /// button's order (`one_pass`), each with the time label the view shows
    /// on it; with the frames per second and the mode. While Ready or
    /// Playing.
    pub(super) fn export_frames(&self) -> Option<ExportFrames> {
        let Phase::Ready(f) = &self.phase else {
            return None;
        };
        let count = f.frames.len();
        let frames = pick::one_pass(count, f.repeat)
            .into_iter()
            .map(|i| (f.frames[i].clone(), frame_label(&f.frames[i], i, count)))
            .collect();
        Some((frames, f.fps, f.repeat))
    }
    /// The Loop button's mode, while Ready or Playing.
    pub(super) fn repeat(&self) -> Option<Repeat> {
        match &self.phase {
            Phase::Ready(f) => Some(f.repeat),
            _ => None,
        }
    }
    /// The Loop button pressed: the next mode (Loop, Bounce, off), which
    /// takes effect at once, playing or not. Returns what to say; None
    /// when not Ready or Playing.
    pub(super) fn cycle_repeat(&mut self) -> Option<&'static str> {
        let Phase::Ready(f) = &mut self.phase else {
            return None;
        };
        f.repeat = f.repeat.cycled();
        Some(repeat_words(f.repeat).said)
    }
    /// Whether a step `by` frames moves at all (false at the first or last
    /// frame, or when not Ready).
    pub(super) fn can_step(&self, by: isize) -> bool {
        self.at().is_some_and(|(index, count)| {
            index
                .checked_add_signed(by)
                .is_some_and(|next| next < count)
        })
    }
    /// Step back (`by` = -1) or forward (1) while Ready or Playing (it
    /// pauses first): the frame `by` away, stopping at the first and last,
    /// goes into `shown`. Returns what to say (the frame and its time, and
    /// that it is the first or last), and whether the frame shown changed;
    /// None when there are no frames.
    pub(super) fn step(
        &mut self,
        by: isize,
        shown: &mut Option<Arc<Field>>,
    ) -> Option<(String, bool)> {
        let Phase::Ready(f) = &mut self.phase else {
            return None;
        };
        let last = f.frames.len().checked_sub(1)?;
        let paused = f.due.take().is_some();
        let next = f.head.index.saturating_add_signed(by).min(last);
        let moved = next != f.head.index;
        f.head.index = next;
        let frame = f.frames[next].clone();
        let place = format!("{} of {}, t = {} s.", next + 1, last + 1, frame.time);
        if moved {
            *shown = Some(frame);
        }
        let text = match (next, moved) {
            (0, false) => format!("First frame: frame {place}"),
            (n, false) if n == last => format!("Last frame: frame {place}"),
            _ => format!("Frame {place}"),
        };
        Some((
            if paused {
                format!("Paused. {text}")
            } else {
                text
            },
            moved,
        ))
    }
    /// Play while Ready, from the frame shown, or from the first frame
    /// again where playback stopped at the end (it goes into `shown`);
    /// Pause while Playing. `now` is the wall clock (seconds). Returns what
    /// to say and whether the frame shown changed; None when not Ready or
    /// Playing.
    pub(super) fn play_pause(
        &mut self,
        now: f64,
        shown: &mut Option<Arc<Field>>,
    ) -> Option<(String, bool)> {
        let Phase::Ready(f) = &mut self.phase else {
            return None;
        };
        let count = f.frames.len();
        if f.due.take().is_some() {
            let frame = f.frames.get(f.head.index)?;
            return Some((
                format!(
                    "Paused at t = {} s, frame {} of {count}.",
                    frame.time,
                    f.head.index + 1
                ),
                false,
            ));
        }
        let from = pick::play_from(f.head, count, f.repeat);
        let moved = from.index != f.head.index;
        f.head = from;
        let frame = f.frames.get(from.index)?.clone();
        f.due = Some(now + pick::period(f.fps));
        let text = format!(
            "Playing from t = {} s at {} frames per second.",
            frame.time, f.fps
        );
        if moved {
            *shown = Some(frame);
        }
        Some((text, moved))
    }
    /// Playback's clock, every frame: while Playing and the frame shown is
    /// due to give way, the next frame goes into `shown` if the cuts for
    /// the current Planes are `ready` (else it holds); at the end it stops.
    /// Asks for a repaint when the next frame is due. Returns whether the
    /// frame shown changed, and what to say (only when it stops: playing
    /// frames are not announced one by one).
    pub(super) fn tick(
        &mut self,
        ctx: &egui::Context,
        ready: bool,
        shown: &mut Option<Arc<Field>>,
    ) -> (bool, Option<String>) {
        let Phase::Ready(f) = &mut self.phase else {
            return (false, None);
        };
        let Some(due) = f.due else {
            return (false, None);
        };
        let now = ctx.input(|i| i.time);
        let wake = |seconds: f64| {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(seconds.max(0.0)))
        };
        match pick::tick(due, now, f.fps, ready) {
            Tick::Wait(seconds) => {
                wake(seconds);
                (false, None)
            }
            // A finished cut asks for a repaint.
            Tick::Hold => (false, None),
            Tick::Advance { due } => match pick::next(f.head, f.frames.len(), f.repeat) {
                Some(head) => {
                    f.head = head;
                    f.due = Some(due);
                    *shown = Some(f.frames[head.index].clone());
                    wake(due - now);
                    (true, None)
                }
                None => {
                    f.due = None;
                    let frame = &f.frames[f.head.index];
                    (
                        false,
                        Some(format!(
                            "Last frame: the Animation stopped at t = {} s, frame {} of {}. Play starts again from the first.",
                            frame.time,
                            f.head.index + 1,
                            f.frames.len()
                        )),
                    )
                }
            },
        }
    }
    /// What the view says about the frame: playing or paused, its time
    /// and place, and the keys.
    pub(super) fn description(&self) -> Option<String> {
        let Phase::Ready(f) = &self.phase else {
            return None;
        };
        let field = f.frames.get(f.head.index)?;
        let (index, count) = (f.head.index + 1, f.frames.len());
        Some(match f.due {
            Some(_) => format!(
                "Animation playing at t = {} s, frame {index} of {count}, {} frames per second. Space pauses; comma and period step a frame.",
                field.time, f.fps
            ),
            None => format!(
                "Animation paused at t = {} s, frame {index} of {count}. Space plays; comma and period step a frame.",
                field.time
            ),
        })
    }
    /// Reading's progress: the fraction of bytes, frames read and total.
    pub(super) fn progress(&self) -> Option<(f32, usize, usize)> {
        match &self.phase {
            Phase::Reading(r) => Some((
                r.progress.fraction(),
                r.read.load(Ordering::Relaxed),
                r.total,
            )),
            _ => None,
        }
    }

    /// Collects a finished read: on success the first frame goes into
    /// `shown` (the result shown before is kept to restore) and the
    /// Animation waits on it, paused, for Play. Returns what to say.
    pub(super) fn poll(
        &mut self,
        ctx: &egui::Context,
        shown: &mut Option<Arc<Field>>,
    ) -> Option<String> {
        let Phase::Reading(reading) = &self.phase else {
            return None;
        };
        let result = match reading.receiver.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
                return None;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                Err(anyhow::anyhow!("reading frames stopped unexpectedly"))
            }
        };
        let Phase::Reading(reading) = std::mem::take(&mut self.phase) else {
            unreachable!()
        };
        match result {
            Ok(frames) if !frames.is_empty() => {
                let previous = shown.replace(frames[0].clone());
                let text = format!(
                    "Animation ready: {} frames of {} from t = {} s to t = {} s. Paused at t = {} s, frame 1 of {}.",
                    frames.len(),
                    frames[0].label(),
                    frames[0].time,
                    frames[frames.len() - 1].time,
                    frames[0].time,
                    frames.len(),
                );
                self.phase = Phase::Ready(Frames {
                    frames,
                    head: Playhead::first(),
                    fps: reading.fps,
                    repeat: Repeat::default(),
                    due: None,
                    previous,
                    range: None,
                });
                Some(text)
            }
            Ok(_) => Some("No frames were read".into()),
            Err(e) if e.is::<fields::Cancelled>() => {
                Some("Reading frames cancelled; the result shown before stays".into())
            }
            Err(e) => Some(format!("Reading frames failed: {e:#}")),
        }
    }

    /// Starts reading the dialog's frames on a worker thread.
    fn read(&mut self, ctx: &egui::Context, dialog: &Dialog) {
        let times: Vec<String> = dialog
            .frames()
            .into_iter()
            .map(|i| dialog.times[i].clone())
            .collect();
        let progress = Arc::new(Progress::default());
        let read = Arc::new(AtomicUsize::new(0));
        let (sender, receiver) = mpsc::channel();
        let source = dialog.source.clone();
        let (worker, count, ctx2) = (progress.clone(), read.clone(), ctx.clone());
        let total = times.len();
        #[cfg(test)]
        let gate = self.gate.take();
        std::thread::spawn(move || {
            #[cfg(test)]
            if let Some(gate) = gate {
                let _ = gate.recv();
            }
            let result = (|| {
                // The whole total first, so the bar never goes back.
                fields::presize_times(&worker, &source.case, &times, &source.name, false)?;
                let limits = Limits::default();
                let mut frames = Vec::with_capacity(times.len());
                for time in &times {
                    if worker.cancelled() {
                        return Err(fields::Cancelled.into());
                    }
                    let field = super::fields::read_result(
                        &source.case,
                        &source.mesh,
                        time,
                        &source.name,
                        &limits,
                        &worker,
                    )?;
                    frames.push(Arc::new(field));
                    count.fetch_add(1, Ordering::Relaxed);
                    ctx2.request_repaint();
                }
                Ok(frames)
            })();
            let _ = sender.send(result);
            ctx2.request_repaint();
        });
        self.phase = Phase::Reading(Reading {
            progress,
            read,
            total,
            fps: self.fps,
            receiver,
        });
    }

    /// The memory the system reports as available now.
    fn available(&self) -> Option<u64> {
        #[cfg(test)]
        if self.available.is_some() {
            return self.available;
        }
        std::fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|text| fluidcraft::hardware::parse_meminfo(&text).1)
    }

    /// The dialog, while Configuring. Returns what to say.
    pub(super) fn dialog(&mut self, ctx: &egui::Context) -> Option<String> {
        let Phase::Configuring(dialog) = &mut self.phase else {
            return None;
        };
        let (reverse, tab) = super::material_dialogs::modal_tab(ctx);
        let escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let mut choice = None;
        egui::Modal::new(egui::Id::unique("animate-dialog")).show(ctx, |ui| {
            ui.set_max_width(460.0);
            ui.heading(TITLE);
            ui.ctx().accesskit_node_builder(ui.scope_id(), |node| {
                node.set_role(egui::accesskit::Role::Dialog);
                node.set_label(TITLE);
            });
            let first = std::mem::take(&mut dialog.focus);
            let stops = match dialog.warning {
                Some((needed, limit)) => warning_ui(ui, needed, limit, &mut choice),
                None => settings_ui(ui, dialog, &mut choice),
            };
            super::material_dialogs::cycle_focus(ui, &stops, first, tab, reverse);
        });
        if escape {
            choice = Some(if dialog.warning.is_some() {
                Choice::Back
            } else {
                Choice::Cancel
            });
        }
        match choice? {
            Choice::Cancel => {
                self.phase = Phase::Inactive;
                Some("Animate cancelled".into())
            }
            Choice::Back => {
                dialog.warning = None;
                dialog.focus = true;
                Some("Choose fewer frames, or Continue anyway".into())
            }
            Choice::Ok => {
                let frames = dialog.frames().len();
                let needed = dialog.memory(frames);
                match self.available() {
                    Some(available) if pick::over_limit(needed, available) => {
                        let Phase::Configuring(dialog) = &mut self.phase else {
                            unreachable!()
                        };
                        let limit = pick::memory_limit(available);
                        dialog.warning = Some((needed, limit));
                        dialog.focus = true;
                        Some(warning_text(needed, limit))
                    }
                    _ => Some(self.start_reading(ctx)),
                }
            }
            Choice::Continue => Some(self.start_reading(ctx)),
        }
    }

    fn start_reading(&mut self, ctx: &egui::Context) -> String {
        let Phase::Configuring(dialog) = std::mem::take(&mut self.phase) else {
            return String::new();
        };
        let n = dialog.frames().len();
        self.read(ctx, &dialog);
        format!("Reading {n} frames of {}…", dialog.source.label)
    }
}

/// The settings: Resolution, Advanced and its values, the cost, Cancel and
/// OK. Returns the focus stops in order.
fn settings_ui(
    ui: &mut egui::Ui,
    dialog: &mut Dialog,
    choice: &mut Option<Choice>,
) -> Vec<egui::Id> {
    let mut stops = Vec::new();
    let (first, last) = (
        dialog.times.first().cloned().unwrap_or_default(),
        dialog.times.last().cloned().unwrap_or_default(),
    );
    ui.label(format!(
        "{} saved times of {}, from t = {first} s to t = {last} s.",
        dialog.times.len(),
        dialog.source.label
    ));
    ui.add_space(4.0);
    // Resolution: Low, Medium, High from left to right.
    let order = [Resolution::Low, Resolution::Medium, Resolution::High];
    let mut at = order
        .iter()
        .position(|r| *r == dialog.resolution)
        .unwrap_or(1) as u32;
    ui.add_enabled_ui(!dialog.advanced, |ui| {
        ui.horizontal(|ui| {
            let label = ui.label("Resolution");
            let slider = ui
                .add(
                    egui::Slider::new(&mut at, 0..=2)
                        .show_value(false)
                        .step_by(1.0),
                )
                .labelled_by(label.id);
            let chosen = order[at as usize];
            let text = format!("{}: {}", chosen.label(), chosen.description());
            ui.ctx().accesskit_node_builder(slider.id, |node| {
                node.set_label("Resolution");
                node.set_value(text.clone());
            });
            ui.label(text);
            if !dialog.advanced {
                stops.push(slider.id);
            }
            if slider.changed() && order[at as usize] != dialog.resolution {
                dialog.resolution = order[at as usize];
                dialog.follow_preset();
            }
        });
    });
    let advanced = ui.checkbox(&mut dialog.advanced, "Advanced");
    stops.push(advanced.id);
    if advanced.changed() && !dialog.advanced {
        dialog.follow_preset();
    }
    if dialog.advanced {
        let span = dialog.values.last().copied().unwrap_or(0.0);
        let lo = dialog.values.first().copied().unwrap_or(0.0);
        let speed = ((span - lo) / 200.0).max(1e-6);
        egui::Grid::new("animate-advanced")
            .num_columns(2)
            .show(ui, |ui| {
                for (name, value, range) in [
                    ("Start time [s]", &mut dialog.start, lo..=span),
                    ("End time [s]", &mut dialog.end, lo..=span),
                    (
                        "Time step [s]",
                        &mut dialog.step,
                        0.0..=(span - lo).max(0.0),
                    ),
                ] {
                    let label = ui.label(name);
                    let value = ui
                        .add(
                            egui::DragValue::new(value)
                                .speed(speed)
                                .range(range)
                                .max_decimals(6),
                        )
                        .labelled_by(label.id);
                    ui.ctx()
                        .accesskit_node_builder(value.id, |node| node.set_label(name));
                    stops.push(value.id);
                    ui.end_row();
                }
            });
        ui.label(dialog.steps_text());
    }
    ui.add_space(4.0);
    let frames = dialog.frames().len();
    super::accessibility::status(ui, &dialog.cost());
    let enough = frames >= 2;
    if !enough {
        ui.label("Choose a start, end and step that give two frames or more.");
    }
    ui.horizontal(|ui| {
        let cancel = ui.button("Cancel");
        let ok = ui.add_enabled(enough, egui::Button::new("OK"));
        stops.push(cancel.id);
        if enough {
            stops.push(ok.id);
        }
        if cancel.clicked() {
            *choice = Some(Choice::Cancel);
        }
        if ok.clicked() {
            *choice = Some(Choice::Ok);
        }
    });
    stops
}

/// The memory warning: what the frames need, the limit, Cancel and
/// Continue. Returns the focus stops in order.
fn warning_ui(
    ui: &mut egui::Ui,
    needed: u64,
    limit: u64,
    choice: &mut Option<Choice>,
) -> Vec<egui::Id> {
    super::accessibility::status(ui, &warning_text(needed, limit));
    ui.horizontal(|ui| {
        let cancel = ui.button("Cancel");
        let go = ui.button("Continue");
        if cancel.clicked() {
            *choice = Some(Choice::Back);
        }
        if go.clicked() {
            *choice = Some(Choice::Continue);
        }
        vec![cancel.id, go.id]
    })
    .inner
}

fn warning_text(needed: u64, limit: u64) -> String {
    format!(
        "The frames need {} of memory, more than a third of the memory available now (the limit is {}). Cancel to choose fewer frames, or Continue.",
        memory_text(needed),
        memory_text(limit)
    )
}

/// Bytes as "1.2 GB", "35.0 MB" or "512 kB" (decimal, as operating systems
/// show memory).
pub(super) fn memory_text(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1e9 {
        format!("{:.1} GB", b / 1e9)
    } else if b >= 1e6 {
        format!("{:.1} MB", b / 1e6)
    } else {
        format!("{} kB", (b / 1e3).ceil() as u64)
    }
}

/// A time in seconds with up to six significant decimals, trailing zeros
/// dropped.
fn seconds(v: f64) -> String {
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}

/// Animate on the View toolbar: Solve's labelled button (the film strip and
/// "Animate", #137), first in the Animation controls. It is a toggle, shown
/// pressed (filled as Solve is when ready) while Animation is active, and
/// greyed out with `unavailable`'s reason. Returns whether it was pressed.
pub(super) fn animate_button(
    ui: &mut egui::Ui,
    pressed: bool,
    unavailable: Option<&str>,
) -> egui::Response {
    let description = match unavailable {
        Some(why) => why,
        None if pressed => "Animation is on; press to end it and show the result loaded before.",
        None => "Animate the saved times of this Scenario.",
    };
    let enabled = unavailable.is_none();
    let response = kit::icon_label_action(ui, ANIMATE, Some(INK_ICON), enabled, pressed);
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_label(ANIMATE);
        node.set_description(description);
        node.set_toggled(if pressed {
            egui::accesskit::Toggled::True
        } else {
            egui::accesskit::Toggled::False
        });
        if !enabled {
            node.set_disabled();
        }
    });
    if enabled {
        response.on_hover_text(ANIMATE)
    } else {
        response.on_disabled_hover_text(format!("{ANIMATE}: {description}"))
    }
}

/// Step back or Step forward on the View toolbar, while Ready. At the first
/// or last frame it stays pressable (focus stays on it) and says so.
pub(super) fn step_button(
    ui: &mut egui::Ui,
    animation: &Animation,
    by: isize,
    size: f32,
) -> egui::Response {
    let (label, icon) = if by < 0 {
        (STEP_BACK, STEP_BACK_ICON)
    } else {
        (STEP_FORWARD, STEP_FORWARD_ICON)
    };
    let description = match (by < 0, animation.can_step(by)) {
        (true, true) => "Show the frame before this one (comma on the view).",
        (false, true) => "Show the next frame (period on the view).",
        (true, false) => "This is the first frame.",
        (false, false) => "This is the last frame.",
    };
    tool_button(
        ui,
        Tool {
            id: label,
            icon,
            label,
            description,
            pressed: None,
            enabled: true,
        },
        size,
    )
}

/// Play or Pause on the View toolbar, between the Step buttons while Ready
/// or Playing: one button, named for what it does next.
pub(super) fn play_button(ui: &mut egui::Ui, animation: &Animation, size: f32) -> egui::Response {
    let playing = animation.state() == State::Playing;
    let (label, icon, description) = if playing {
        (PAUSE, PAUSE_ICON, "Hold this frame (Space on the view).")
    } else if animation.can_step(1) {
        (
            PLAY,
            PLAY_ICON,
            "Play the frames in time order (Space on the view).",
        )
    } else {
        (
            PLAY,
            PLAY_ICON,
            "Play again from the first frame (Space on the view).",
        )
    };
    tool_button(
        ui,
        Tool {
            // One id for both, so focus stays on it as it toggles.
            id: "animation-play-pause",
            icon,
            label,
            description,
            pressed: None,
            enabled: true,
        },
        size,
    )
}

/// How a Loop mode is shown and said: the Loop button's name, icon and
/// description, what a press says, and the order Export video describes.
pub(super) struct RepeatWords {
    pub(super) label: &'static str,
    pub(super) icon: &'static str,
    pub(super) description: &'static str,
    pub(super) said: &'static str,
    pub(super) export_order: &'static str,
}

/// The words and icon for `repeat`, in one place. Off shows the Loop icon
/// (unpressed).
pub(super) fn repeat_words(repeat: Repeat) -> RepeatWords {
    match repeat {
        Repeat::Off => RepeatWords {
            label: LOOP,
            icon: LOOP_ICON,
            description: LOOP_OFF_TEXT,
            said: LOOP_OFF_SAID,
            export_order: "first to last, played once",
        },
        Repeat::Loop => RepeatWords {
            label: LOOP,
            icon: LOOP_ICON,
            description: LOOP_TEXT,
            said: LOOP_SAID,
            export_order: "first to last, repeating",
        },
        Repeat::Bounce => RepeatWords {
            label: BOUNCE,
            icon: BOUNCE_ICON,
            description: BOUNCE_TEXT,
            said: BOUNCE_SAID,
            export_order: "forward to the last, then back, repeating",
        },
    }
}

/// The Loop button on the View toolbar, left of Step back while Ready or
/// Playing: named and drawn for the mode, pressed while Loop or Bounce is
/// on.
pub(super) fn loop_button(ui: &mut egui::Ui, animation: &Animation, size: f32) -> egui::Response {
    let repeat = animation.repeat().unwrap_or_default();
    let words = repeat_words(repeat);
    tool_button(
        ui,
        Tool {
            // One id for every mode, so focus stays on it as it cycles.
            id: "animation-loop",
            icon: words.icon,
            label: words.label,
            description: words.description,
            pressed: Some(repeat != Repeat::Off),
            enabled: true,
        },
        size,
    )
}

/// A View toolbar button that paints its Fluidcraft icon in full colour
/// (the kit's icon buttons paint a single ink).
struct Tool<'a> {
    id: &'a str,
    icon: &'a str,
    label: &'a str,
    description: &'a str,
    /// A toggle's state; None for a plain button.
    pressed: Option<bool>,
    enabled: bool,
}

fn tool_button(ui: &mut egui::Ui, tool: Tool, size: f32) -> egui::Response {
    let t = solidcraft_theme::Tokens::get();
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let Tool {
        enabled, pressed, ..
    } = tool;
    let response = ui.interact(
        rect,
        ui.make_persistent_id(tool.id),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if response.clicked() {
        response.request_focus();
    }
    let painter = ui.painter();
    if pressed == Some(true) {
        painter.rect_filled(rect, t.control_radius, t.accent_soft);
        painter.rect_stroke(
            rect,
            t.control_radius,
            egui::Stroke::new(1.0, t.accent),
            egui::StrokeKind::Inside,
        );
    } else if enabled && response.hovered() {
        painter.rect_filled(rect, t.control_radius, t.hover);
    }
    kit::icons::paint_icon(
        painter,
        rect.shrink(t.form_icon_inset),
        tool.icon,
        if enabled { 1.0 } else { 0.35 },
    );
    if response.has_focus() {
        super::accessibility::focus_ring(painter, rect);
    }
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_role(egui::accesskit::Role::Button);
        // egui gives bounds only to focusable widgets; a greyed-out one
        // still has its place on the toolbar.
        node.set_bounds(egui::accesskit::Rect {
            x0: rect.min.x.into(),
            y0: rect.min.y.into(),
            x1: rect.max.x.into(),
            y1: rect.max.y.into(),
        });
        node.set_label(tool.label);
        node.set_description(tool.description);
        if let Some(pressed) = pressed {
            node.set_toggled(if pressed {
                egui::accesskit::Toggled::True
            } else {
                egui::accesskit::Toggled::False
            });
        }
        if !enabled {
            node.set_disabled();
        }
    });
    let tip = if enabled {
        tool.label.to_owned()
    } else {
        format!("{}: {}", tool.label, tool.description)
    };
    response.on_hover_text(tip)
}

/// "t = 2.735 s, frame 3 of 9": frame `index` (from 0) of `count`.
fn frame_label(field: &Field, index: usize, count: usize) -> String {
    format!("t = {} s, frame {} of {count}", field.time, index + 1)
}

/// Export video… on the View toolbar while Animation is active (#143):
/// the kit's export icon; unavailable while an export is chosen or written.
pub(super) fn export_button(ui: &mut egui::Ui, idle: bool, size: f32) -> egui::Response {
    use super::video_export as v;
    tool_button(
        ui,
        Tool {
            id: "animation-export-video",
            icon: v::EXPORT_ICON,
            label: v::EXPORT_VIDEO,
            description: if idle {
                v::EXPORT_VIDEO_TEXT
            } else {
                "Export video is unavailable: an export is already running."
            },
            pressed: None,
            enabled: idle,
        },
        size,
    )
}

/// The time label painted over the view while Ready: top centre, on a dark
/// plate so it reads over any colour.
pub(super) fn paint_time(painter: &egui::Painter, rect: egui::Rect, text: &str) {
    let galley = painter.layout_no_wrap(
        text.to_owned(),
        egui::FontId::proportional(15.0),
        Color32::WHITE,
    );
    let at = egui::pos2(rect.center().x - galley.size().x / 2.0, rect.top() + 10.0);
    let plate = egui::Rect::from_min_size(at, galley.size()).expand2(vec2(8.0, 4.0));
    painter.rect_filled(plate, 4.0, Color32::from_black_alpha(170));
    painter.galley(at, galley, Color32::WHITE);
}

#[cfg(test)]
impl Animation {
    /// The dialog's choices, for tests that set them directly.
    pub(super) fn dialog_mut(&mut self) -> Option<&mut Dialog> {
        match &mut self.phase {
            Phase::Configuring(d) => Some(d),
            _ => None,
        }
    }
}

#[cfg(test)]
impl Dialog {
    pub(super) fn chosen_times(&self) -> Vec<String> {
        self.frames()
            .into_iter()
            .map(|i| self.times[i].clone())
            .collect()
    }
    pub(super) fn set_advanced(&mut self, start: f64, end: f64, step: f64) {
        self.advanced = true;
        (self.start, self.end, self.step) = (start, end, step);
    }
    pub(super) fn resolution(&self) -> Resolution {
        self.resolution
    }
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "animation_tests.rs"]
pub(crate) mod tests;
