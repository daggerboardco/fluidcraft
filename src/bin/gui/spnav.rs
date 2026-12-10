//! The 3D mouse (#210, #226): a third path into the view's camera, beside
//! the pointer and the keyboard.
//!
//! A background thread reads spacenavd's Unix socket — plain file I/O over
//! fixed 32-byte records, no library — and forwards events to the window
//! through one channel; [`Event`] says what the device reported (a motion
//! record or a button press/release, #229), [`Sample`] what a motion record
//! carried, [`Reading`] which way the cap is moved and [`Motion`] what the
//! view does about it. The daemon owns the device and applies what its own
//! configuration sets (axis swaps, inversions, sensitivity, dead zones)
//! before it hands motion to clients, so the reader decodes records
//! unchanged.
//!
//! A [`Sample`] is in spacenavd's axis order, and a device's calibration
//! (#227) — per-axis dead zone, rest offset, axis order and the settle
//! filter from SolidCraft's space-mouse stack — names its axes another way.
//! [`Calibrator`] turns either into a [`Reading`], whose fields name the
//! cap's motions, and only a Reading moves the view: with one type for both
//! orders, a calibrated lift zoomed and a twist did nothing (#258). The
//! mapping is plain code over plain numbers, so tests drive it without a
//! device or a daemon, through the same path the device uses.
//!
//! The socket reader is ported from SolidCraft's spacenavd backend
//! (MIT OR Apache-2.0; LICENSES/DEPENDENCIES.md). Without spacenavd running —
//! or on another platform, or in tests, where no listener thread starts —
//! the 3D mouse is a silent no-op rather than a failure.

use std::sync::mpsc;

use eframe::egui;
use solidcraft_space_mouse::{Calibration, Kind, Settle};

/// The key a device's calibration is stored under (#227). The socket
/// reader's records carry no device identity, so the one device spacenavd
/// serves has this one key; the preferences hold one entry per device, so
/// a recalibrated device keeps its profile and a later wizard (#228) can
/// store more.
pub(crate) const DEVICE_KEY: &str = "spacenavd";

/// Tests (#227): a calibration of a device whose six raw axes are its own,
/// at rest at `rest`, with a dead zone of `dead_zone` and full deflection
/// of `travel` each way.
#[cfg(test)]
pub(crate) fn test_calibration(rest: i16, dead_zone: u16, travel: u16) -> Calibration {
    Calibration {
        dead_zone_share: 0.0,
        kind: Kind::ReturnToCenter,
        axes: std::array::from_fn(|axis| solidcraft_space_mouse::AxisCalibration {
            source: axis,
            reversed: false,
            rest,
            dead_zone,
            full: [travel; 2],
        }),
    }
}

/// Tests (#258): [`test_calibration`] with the axes the wizard records from
/// a spacenavd device: the crate's X, Y, Z, Rx, Ry and Rz are spacenavd's
/// x, -z, -y, rx, -rz and -ry.
#[cfg(test)]
pub(crate) fn recorded_calibration(rest: i16, dead_zone: u16, travel: u16) -> Calibration {
    let mut calibration = test_calibration(rest, dead_zone, travel);
    for (axis, (source, reversed)) in calibration.axes.iter_mut().zip([
        (0, false),
        (2, true),
        (1, true),
        (3, false),
        (5, true),
        (4, true),
    ]) {
        (axis.source, axis.reversed) = (source, reversed);
    }
    calibration
}

/// The per-device calibration applied to the sample stream before the view
/// mapping (#227): each axis's dead zone, rest offset and axis mapping
/// from the device's [`Calibration`], then the settle filter for a device
/// that returns to center. Without a usable calibration the sample is read
/// in spacenavd's axis order, at the strength it reports.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Calibrator {
    calibration: Option<Calibration>,
    settle: Settle,
    last: Option<std::time::Instant>,
}

impl Calibrator {
    /// A filter for `calibration`, if the device has one (#227).
    pub(crate) fn new(calibration: Option<Calibration>) -> Self {
        Self {
            calibration,
            settle: Settle::default(),
            last: None,
        }
    }

    /// Sets the device's calibration, starting the settle state over when
    /// it changes so a new profile never inherits an old device's settled
    /// readings (#227).
    pub(crate) fn set(&mut self, calibration: Option<Calibration>) {
        if self.calibration != calibration {
            self.calibration = calibration;
            self.restart();
        }
    }

    /// Starts the settle state over, for a device not read for a while
    /// (#259).
    pub(crate) fn restart(&mut self) {
        self.settle = Settle::default();
        self.last = None;
    }

    /// How one sample from the device moves the cap: dead zone, rest offset
    /// and settle filtering on the calibrated reading, `seconds` after the
    /// previous one. Without a usable calibration it is the sample as
    /// spacenavd reports it (#227).
    pub(crate) fn filter(&mut self, sample: Sample, seconds: f64) -> Reading {
        let Some(calibration) = self
            .calibration
            .filter(|calibration| calibration.is_usable())
        else {
            return Reading::uncalibrated(sample);
        };
        let raw = [
            to_i16(sample.x),
            to_i16(sample.y),
            to_i16(sample.z),
            to_i16(sample.rx),
            to_i16(sample.ry),
            to_i16(sample.rz),
        ];
        let calibrated = calibration.apply(raw);
        // The settle filter is for a cap that returns to center: a
        // trackball's steady reading is its speed and is meant.
        let filtered = if calibration.kind == Kind::ReturnToCenter {
            self.settle.filter(calibrated, seconds)
        } else {
            calibrated
        };
        Reading::from_canonical(filtered.map(i32::from))
    }

    /// [`filter`](Calibrator::filter) with the wall clock: `seconds` is the
    /// time since the previous sample (#227).
    pub(crate) fn feed(&mut self, sample: Sample) -> Reading {
        let now = std::time::Instant::now();
        let seconds = self
            .last
            .map_or(0.0, |last| now.duration_since(last).as_secs_f64());
        self.last = Some(now);
        self.filter(sample, seconds)
    }
}

/// A device value as the calibration reads it: the raw axes are `i16`, and
/// a value past that range clamps at its end rather than wrapping (#227).
fn to_i16(value: i32) -> i16 {
    value.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
}

/// Radians of orbit, and of roll, per unit of device rotation. Calibrated on real
/// hardware (#210): a held knob streams deltas of a few tens of units
/// many times a second, so these start an order of magnitude below the
/// first guess; the sensitivity setting scales them further, and
/// flipping a sign is a one-line change in [`Reading::motion`].
const ORBIT: f64 = 0.0004;
/// Pixels of pan per unit of device translation, as above.
const PAN: f64 = 0.06;
/// e-foldings of zoom per unit of push/pull, as above.
const ZOOM: f64 = 0.0002;

/// What the device reported in one motion event: translation (x, y, z)
/// and rotation (rx, ry, rz), deltas in the device's own units as
/// spacenavd scales them, in spacenavd's order: x to the right, y up and z
/// away from the user, and the rotations about them. The calibration's
/// sources index these six values, so saved calibrations depend on the
/// order. [`Calibrator`] makes the [`Reading`] that moves the view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sample {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub rx: i32,
    pub ry: i32,
    pub rz: i32,
}

/// Which way the cap is moved, each motion by name: what the view follows,
/// whether the device is calibrated or not (#258). The signs are the
/// calibration crate's, which the Calibrate… wizard records.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Reading {
    /// Slid to the right (negative: left).
    pub right: i32,
    /// Pulled towards the user (negative: pushed away).
    pub pull: i32,
    /// Pressed down (negative: lifted).
    pub press: i32,
    /// Its top tilted towards the user (negative: away).
    pub tilt_towards: i32,
    /// Tilted to the left (negative: right).
    pub tilt_left: i32,
    /// Twisted clockwise, seen from above (negative: counterclockwise).
    pub twist: i32,
}

impl Reading {
    /// The calibration crate's canonical axes: X right, Y towards the user,
    /// Z down, and the rotations about them.
    fn from_canonical([right, pull, press, tilt_towards, tilt_left, twist]: [i32; 6]) -> Self {
        Self {
            right,
            pull,
            press,
            tilt_towards,
            tilt_left,
            twist,
        }
    }

    /// An uncalibrated device's sample: spacenavd's y (up) and z (away) are
    /// the canonical -Z and -Y, and so are the rotations about them.
    fn uncalibrated(sample: Sample) -> Self {
        // A hostile record can hold i32::MIN, which has no negative.
        let opposite = |value: i32| value.saturating_neg();
        Self::from_canonical([
            sample.x,
            opposite(sample.z),
            opposite(sample.y),
            sample.rx,
            opposite(sample.rz),
            opposite(sample.ry),
        ])
    }

    /// The camera motion this asks for: the geometry follows the cap, as if
    /// the cap were the model. Sliding, lifting and pressing pan; pushing
    /// moves the geometry away and pulling brings it closer; a twist turns
    /// it, and tilting tips it towards or away, or rolls it to a side
    /// (#258). `sensitivity` scales every part (Preferences → 3D mouse).
    pub(crate) fn motion(&self, sensitivity: f64) -> Motion {
        let orbit = |value: i32| f64::from(value) * ORBIT * sensitivity;
        Motion {
            // Clockwise from above, the near side goes to the left.
            turn: -orbit(self.twist),
            tilt: orbit(self.tilt_towards),
            roll: -orbit(self.tilt_left),
            pan: pan(f64::from(self.right), f64::from(self.press), sensitivity),
            zoom: self.zoom(sensitivity),
        }
    }

    /// The camera motion this asks for while the modifier button is held
    /// (#229): pan and orbit trade places. Sliding, lifting and pressing
    /// orbit, and tilting pans the way it leans; a twist still turns and
    /// push/pull still zooms. `sensitivity` scales every part, as
    /// [`Reading::motion`] does.
    pub(crate) fn swapped_motion(&self, sensitivity: f64) -> Motion {
        let orbit = |value: i32| f64::from(value) * ORBIT * sensitivity;
        Motion {
            turn: orbit(self.right) - orbit(self.twist),
            tilt: orbit(self.press),
            roll: 0.0,
            pan: pan(
                -f64::from(self.tilt_left),
                f64::from(self.tilt_towards),
                sensitivity,
            ),
            zoom: self.zoom(sensitivity),
        }
    }

    /// Pulling brings the geometry closer, pushing moves it away.
    fn zoom(&self, sensitivity: f64) -> f32 {
        (f64::from(self.pull) * ZOOM * sensitivity).exp() as f32
    }
}

/// A pan to the right and down the screen, by device units.
fn pan(right: f64, down: f64, sensitivity: f64) -> egui::Vec2 {
    egui::vec2(
        (right * PAN * sensitivity) as f32,
        (down * PAN * sensitivity) as f32,
    )
}

/// What the device reported in one event: a motion record, or a button
/// going down or up (#229). Both travel through the same channel, so a
/// button and the motion around it arrive in order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Event {
    Motion(Sample),
    /// A button went down (`down: true`) or up, numbered from 0 as
    /// spacenavd numbers them.
    Button {
        button: u32,
        down: bool,
    },
}

/// What the view does about a [`Reading`]: orbit and roll in radians, pan
/// in pixels and a zoom factor, ready to add to a view's camera.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Motion {
    /// The geometry's near side goes to the right of the screen.
    pub turn: f64,
    /// The geometry's near side goes down the screen.
    pub tilt: f64,
    /// The geometry turns clockwise on screen.
    pub roll: f64,
    pub pan: egui::Vec2,
    /// Multiplied into the view's zoom (1.0 leaves it).
    pub zoom: f32,
}

impl Motion {
    /// Adds this motion to a view's camera, clamping pitch and zoom as the
    /// view's own pointer path does (`zoom_range` is its wheel-zoom
    /// limits).
    pub(crate) fn apply(
        &self,
        (yaw, pitch, roll): (&mut f64, &mut f64, &mut f64),
        zoom: &mut f32,
        pan: &mut egui::Vec2,
        zoom_range: std::ops::RangeInclusive<f32>,
    ) {
        crate::orbit_on_screen((yaw, pitch), *roll, self.turn, self.tilt);
        *roll += self.roll;
        *zoom = (*zoom * self.zoom).clamp(*zoom_range.start(), *zoom_range.end());
        *pan += self.pan;
    }
}

/// The listener: the thread reading the device, and the events it has
/// sent. Dropping it stops the thread.
pub(crate) struct Listener {
    events: mpsc::Receiver<Event>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Whether the window was active when it last drew a frame: while it was
    /// not, the thread drops what the device sends instead of waking the
    /// window for it (#259). What a window hidden before it could say so
    /// still gets is dropped by its first frame back.
    active: std::sync::Arc<std::sync::atomic::AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Listener {
    /// Starts the thread, which asks `ctx` to repaint when an event
    /// arrives. Off Linux, or in tests, no thread starts and the listener
    /// stays empty: the 3D mouse then does nothing, as it does without
    /// spacenavd running. Tests never read a real device or connect to a
    /// daemon — they drive the view through [`Listener::from_events`] and
    /// the reader through [`reader::read`] with scripted records instead
    /// (#210, #226).
    pub(crate) fn start(ctx: egui::Context) -> Listener {
        let (tx, rx) = mpsc::channel();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let active = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        // Tests never read a real device — they drive the view through
        // [`Listener::from_events`] instead, so no test connects to
        // spacenavd (#210).
        #[cfg(all(target_os = "linux", not(test)))]
        let thread = {
            let stop_for_thread = std::sync::Arc::clone(&stop);
            let active_for_thread = std::sync::Arc::clone(&active);
            std::thread::Builder::new()
                .name("fluidcraft-spnav".into())
                .spawn(move || live::run(tx, ctx, stop_for_thread, active_for_thread))
                .ok()
        };
        #[cfg(not(all(target_os = "linux", not(test))))]
        let thread: Option<std::thread::JoinHandle<()>> = {
            drop(tx);
            let _ = ctx;
            None
        };
        Listener {
            events: rx,
            stop,
            active,
            thread,
        }
    }

    /// Says whether the window is active (#259).
    pub(crate) fn set_active(&self, active: bool) {
        (self.active).store(active, std::sync::atomic::Ordering::Relaxed);
    }

    /// Tests: whether the thread forwards what the device sends.
    #[cfg(test)]
    pub(crate) fn is_active(&self) -> bool {
        self.active.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The events that arrived since the last call, in order.
    pub(crate) fn drain(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            events.push(event);
        }
        events
    }

    /// Tests: a listener fed by `events` instead of a device, so a test
    /// drives the view through the path the device uses (#210).
    #[cfg(test)]
    pub(crate) fn from_events(events: mpsc::Receiver<Event>) -> Listener {
        Listener {
            events,
            stop: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            active: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            thread: None,
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Tests (#259): an active window, as the app's is while it is used.
#[cfg(test)]
pub(crate) fn active_window() -> egui::Context {
    let ctx = solidcraft_ui_kit::test_support::context();
    window_frame(&ctx, true, false);
    ctx
}

/// Tests (#259): one frame of a window that is active or not; `changed`
/// says it became so since the last frame.
#[cfg(test)]
pub(crate) fn window_frame(ctx: &egui::Context, active: bool, changed: bool) {
    let mut input = egui::RawInput {
        focused: active,
        ..Default::default()
    };
    if changed {
        input.events.push(egui::Event::WindowFocused(active));
    }
    solidcraft_ui_kit::test_support::raw_frame(ctx, input, |_| {});
}

/// Tests: the channel a [`Listener`] is fed through (#210).
#[cfg(test)]
pub(crate) fn channel() -> (mpsc::Sender<Event>, mpsc::Receiver<Event>) {
    mpsc::channel()
}

/// The socket reader: spacenavd's protocol over its Unix socket. Compiled
/// in tests too, so the tests below drive it through a scripted stream
/// without a daemon or hardware (#226).
#[cfg(target_os = "linux")]
mod reader {
    use super::{Event, Sample};
    use std::io::{ErrorKind, Read};
    use std::os::unix::net::UnixStream;
    use std::path::Path;
    use std::time::{Duration, Instant};

    /// Where the daemon listens. `/var/run` is a link to `/run` on current
    /// systems.
    #[cfg(not(test))]
    const SOCKETS: [&str; 2] = ["/var/run/spnav.sock", "/run/spnav.sock"];

    /// One record as the daemon sends it: eight native-endian `i32` — the
    /// kind of record (0 motion, 1 button down, 2 button up, and anything
    /// else a newer daemon may add), then x, y, z, rx, ry, rz and the
    /// milliseconds since the last record.
    pub(super) const RECORD_BYTES: usize = 32;

    /// The daemon's socket, or None when spacenavd is not running (or not
    /// installed): the 3D mouse is then a silent no-op. Only the live
    /// listener connects; the tests drive [`read`] with scripted streams.
    #[cfg(not(test))]
    pub(super) fn connect() -> Option<UnixStream> {
        SOCKETS.iter().find_map(|path| connect_to(Path::new(path)))
    }

    pub(super) fn connect_to(path: &Path) -> Option<UnixStream> {
        UnixStream::connect(path).ok()
    }

    /// The event a record reports (#229): kind 0 is motion, kind 1 a
    /// button down and kind 2 a button up, each with the button number
    /// (counting from 0) in the next field; anything else is an unknown
    /// kind and gives None. The daemon has already applied what its own
    /// configuration sets, so the values pass through unchanged: the
    /// mapping and the gains (#210, calibrated on a real device's daemon
    /// stream) see exactly what they saw through libspnav.
    pub(super) fn decode(record: &[u8; RECORD_BYTES]) -> Option<Event> {
        let mut data = [0_i32; 8];
        for (slot, bytes) in data.iter_mut().zip(record.as_chunks::<4>().0) {
            *slot = i32::from_ne_bytes(*bytes);
        }
        let [kind, x, y, z, rx, ry, rz, _period] = data;
        match kind {
            0 => Some(Event::Motion(Sample {
                x,
                y,
                z,
                rx,
                ry,
                rz,
            })),
            1 | 2 => {
                // On a button record the button number (counting from 0)
                // is the first field. A number outside u32 (a hostile or
                // broken record) is dropped rather than wrapped.
                let button = u32::try_from(x).ok()?;
                Some(Event::Button {
                    button,
                    down: kind == 1,
                })
            }
            _ => None,
        }
    }

    /// Hands every record to `emit` — motion as [`Event::Motion`], button
    /// press and release as [`Event::Button`] (#229) — until the stream
    /// ends or fails, or `stop` says so. A stream with a read timeout
    /// times out when the daemon is quiet, which is no record and no
    /// disconnect: `stop` is asked, and the read goes on, with what of a
    /// record had arrived kept. `stop` is also asked at least every
    /// `check_every` while records keep arriving, so a daemon that never
    /// pauses for that long (a moving cap sends every few milliseconds)
    /// does not keep the reader from noticing the stop. A partial record
    /// at the end is dropped. Unknown kinds are ignored.
    pub(super) fn read(
        mut stream: impl Read,
        mut emit: impl FnMut(Event),
        mut stop: impl FnMut() -> bool,
        check_every: Duration,
    ) {
        let mut record = [0_u8; RECORD_BYTES];
        let mut filled = 0;
        let mut asked = Instant::now();
        loop {
            if asked.elapsed() >= check_every {
                asked = Instant::now();
                if stop() {
                    return;
                }
            }
            match stream.read(record.get_mut(filled..).unwrap_or_default()) {
                // The daemon closed the connection.
                Ok(0) => return,
                Ok(size) => {
                    filled += size;
                    if filled == RECORD_BYTES {
                        filled = 0;
                        if let Some(event) = decode(&record) {
                            emit(event);
                        }
                    }
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                // A quiet daemon: no record and no disconnect. Ask whether
                // to stop, and keep what of a record had arrived.
                Err(error)
                    if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                {
                    asked = Instant::now();
                    if stop() {
                        return;
                    }
                }
                // The connection failed or ended.
                Err(_) => return,
            }
        }
    }
}

/// The live listener: the thread's connect-and-read loop. Tests never
/// compile it: they drive the view through [`Listener::from_events`] and
/// the reader through scripted records instead (#226).
#[cfg(all(target_os = "linux", not(test)))]
mod live {
    use super::reader;
    use super::Event;
    use eframe::egui;
    use std::cell::Cell;
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    };
    use std::time::Duration;

    /// The listener thread: connect to spacenavd's socket and forward its
    /// motion records until stopped, reconnecting when the daemon ends the
    /// connection or was not running yet.
    pub(super) fn run(
        tx: mpsc::Sender<Event>,
        ctx: egui::Context,
        stop: Arc<AtomicBool>,
        active: Arc<AtomicBool>,
    ) {
        loop {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            // While spacenavd is not running, try again now and then, so
            // starting it later needs no restart of Fluidcraft.
            let Some(stream) = reader::connect() else {
                for _ in 0..20 {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                continue;
            };
            // A quiet daemon would block the read forever; the timeout
            // lets the loop ask `stop` every so often instead of hanging.
            let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
            // The receiver goes away when the listener is dropped: the
            // read then ends at the next timeout rather than sending into
            // the void forever.
            let gone = Cell::new(false);
            reader::read(
                &stream,
                |event| {
                    if !active.load(Ordering::Relaxed) {
                        return;
                    }
                    if tx.send(event).is_err() {
                        gone.set(true);
                    } else {
                        ctx.request_repaint();
                    }
                },
                || gone.get() || stop.load(Ordering::Relaxed),
                Duration::from_millis(100),
            );
            if stop.load(Ordering::Relaxed) {
                return;
            }
            // The daemon closed the connection or failed: reconnect at the
            // top of the loop.
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod reader_tests {
    use super::reader::{connect_to, decode, read, RECORD_BYTES};
    use super::{Event, Sample};
    use std::io::{Error, ErrorKind, Read, Write};
    use std::os::unix::net::UnixStream;
    use std::time::{Duration, Instant};

    /// A stream that answers reads from a script, for the timeout paths.
    struct Script(std::collections::VecDeque<Step>);

    enum Step {
        Data(Vec<u8>),
        Fail(ErrorKind),
        End,
    }

    impl Script {
        fn new() -> Self {
            Self(std::collections::VecDeque::new())
        }

        fn data(&mut self, bytes: &[u8]) -> &mut Self {
            self.0.push_back(Step::Data(bytes.to_vec()));
            self
        }

        fn timeout(&mut self, kind: ErrorKind) -> &mut Self {
            self.0.push_back(Step::Fail(kind));
            self
        }

        fn end(&mut self) -> &mut Self {
            self.0.push_back(Step::End);
            self
        }
    }

    /// Past the script's last step the stream has ended.
    impl Read for Script {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            match self.0.pop_front() {
                Some(Step::Data(bytes)) => {
                    let size = bytes.len().min(buf.len());
                    buf[..size].copy_from_slice(&bytes[..size]);
                    Ok(size)
                }
                Some(Step::Fail(kind)) => Err(Error::from(kind)),
                Some(Step::End) | None => Ok(0),
            }
        }
    }

    /// One record as the daemon sends it: eight native-endian `i32`.
    fn record(data: [i32; 8]) -> [u8; RECORD_BYTES] {
        let mut bytes = [0_u8; RECORD_BYTES];
        for (chunk, value) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(data) {
            *chunk = value.to_ne_bytes();
        }
        bytes
    }

    /// A motion record passes through unchanged as an [`Event::Motion`]:
    /// the daemon has applied its own configuration (axis swaps,
    /// inversions, sensitivity, dead zones) before it sends the record, so
    /// the reader changes nothing (#226).
    #[test]
    fn a_motion_record_passes_through_unchanged() {
        let sample =
            decode(&record([0, 100, -200, 300, 40, -50, 60, 8])).expect("a motion record decodes");
        assert_eq!(
            sample,
            Event::Motion(Sample {
                x: 100,
                y: -200,
                z: 300,
                rx: 40,
                ry: -50,
                rz: 60
            })
        );
        // Rest is a motion record of zeros.
        assert_eq!(
            decode(&record([0, 0, 0, 0, 0, 0, 0, 1200])),
            Some(Event::Motion(Sample::default()))
        );
    }

    /// Button records (1 pressed, 2 released) become [`Event::Button`]s
    /// with the button number the daemon sent, counting from 0 (#229);
    /// unknown kinds are still not events, and hostile values pass through
    /// as they came: nothing scales them, so nothing overflows (#226).
    #[test]
    fn button_records_become_button_events_and_unknown_kinds_are_dropped() {
        assert_eq!(
            decode(&record([1, 0, 1, 0, 0, 0, 0, 0])),
            Some(Event::Button {
                button: 0,
                down: true
            }),
            "button down"
        );
        assert_eq!(
            decode(&record([2, 3, 0, 0, 0, 0, 0, 0])),
            Some(Event::Button {
                button: 3,
                down: false
            }),
            "button up"
        );
        assert_eq!(
            decode(&record([7, 500, 500, 500, 500, 500, 500, 0])),
            None,
            "an unknown kind"
        );
        assert_eq!(
            decode(&record([1, -1, 0, 0, 0, 0, 0, 0])),
            None,
            "a button number that is not a number is dropped, not wrapped"
        );
        let extreme = decode(&record([
            0,
            i32::MIN,
            i32::MAX,
            i32::MIN,
            i32::MAX,
            i32::MIN,
            i32::MAX,
            -1,
        ]))
        .expect("a motion record");
        assert_eq!(
            extreme,
            Event::Motion(Sample {
                x: i32::MIN,
                y: i32::MAX,
                z: i32::MIN,
                rx: i32::MAX,
                ry: i32::MIN,
                rz: i32::MAX
            }),
            "the extremes of i32 pass through untouched"
        );
    }

    /// A stream is read record by record until it ends: motion and button
    /// records arrive in order through the one channel (#229), and a
    /// record cut short by the daemon going away is dropped (#226).
    #[test]
    fn a_stream_is_read_record_by_record_until_it_ends() {
        let (mut daemon, client) = UnixStream::pair().expect("a socket pair");
        let mut bytes = Vec::new();
        bytes.extend(record([0, 100, 0, 0, 0, 0, 0, 8]));
        bytes.extend(record([1, 4, 0, 0, 0, 0, 0, 0])); // a button press
        bytes.extend(record([0, 0, 0, 0, 50, 0, 0, 8]));
        bytes.extend(record([2, 4, 0, 0, 0, 0, 0, 0])); // its release
        bytes.extend([1, 2, 3]); // the daemon went away mid-record
        daemon.write_all(&bytes).expect("written");
        drop(daemon);
        let mut seen = Vec::new();
        read(
            client,
            |event| seen.push(event),
            || false,
            Duration::from_secs(3600),
        );
        assert_eq!(
            seen,
            [
                Event::Motion(Sample {
                    x: 100,
                    ..Sample::default()
                }),
                Event::Button {
                    button: 4,
                    down: true
                },
                Event::Motion(Sample {
                    rx: 50,
                    ..Sample::default()
                }),
                Event::Button {
                    button: 4,
                    down: false
                },
            ],
            "the partial record at the end was dropped"
        );
    }

    /// A quiet daemon times out without losing the record it was sending:
    /// a timeout is no record and no disconnect, so the read goes on with
    /// what of a record had arrived kept, and `stop` is asked at each one
    /// (#226).
    #[test]
    fn a_quiet_daemon_times_out_without_losing_the_record_it_was_sending() {
        let bytes = record([0, 100, 0, 0, 0, 0, 0, 8]);
        let mut script = Script::new();
        script
            .timeout(ErrorKind::WouldBlock)
            .data(&bytes[..10])
            .timeout(ErrorKind::TimedOut)
            .data(&bytes[10..])
            .end();
        let (mut seen, mut asked) = (Vec::new(), 0);
        read(
            script,
            |event| seen.push(event),
            || {
                asked += 1;
                false
            },
            Duration::from_secs(3600),
        );
        assert_eq!(
            seen,
            [Event::Motion(Sample {
                x: 100,
                ..Sample::default()
            })],
            "the record survived its timeouts"
        );
        assert_eq!(asked, 2, "each timeout asks whether to stop");
    }

    /// A stop ends the read at the next timeout: the record that arrived
    /// before it was emitted, the ones after never were (#226).
    #[test]
    fn a_stop_ends_the_read() {
        let bytes = record([0, 100, 0, 0, 0, 0, 0, 8]);
        let mut script = Script::new();
        script
            .data(&bytes)
            .timeout(ErrorKind::WouldBlock)
            .data(&bytes);
        let mut seen = 0;
        read(script, |_| seen += 1, || true, Duration::from_secs(3600));
        assert_eq!(seen, 1, "the stop ended the read before the second record");
    }

    /// A daemon that never goes quiet (a moving cap sends every few
    /// milliseconds) is still asked whether to stop, at the interval given,
    /// so the reader can end while the device keeps moving (#226).
    #[test]
    fn a_busy_daemon_is_asked_whether_to_stop_on_a_timer() {
        // Ends by itself after half a second, so a read that never asks
        // fails the assertion below instead of hanging the test.
        struct Busy(Instant);
        impl Read for Busy {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                if self.0.elapsed() > Duration::from_millis(500) {
                    return Ok(0);
                }
                std::thread::sleep(Duration::from_millis(2));
                let bytes = record([0, 100, 0, 0, 0, 0, 0, 8]);
                let size = bytes.len().min(buf.len());
                buf[..size].copy_from_slice(&bytes[..size]);
                Ok(size)
            }
        }
        let (mut seen, mut asked) = (0, 0);
        read(
            Busy(Instant::now()),
            |_| seen += 1,
            || {
                asked += 1;
                asked == 3
            },
            Duration::from_millis(10),
        );
        assert_eq!(
            asked, 3,
            "asked on the timer although no read ever timed out"
        );
        assert!(seen > 3, "records kept coming meanwhile: {seen}");
    }

    /// A socket path with no daemon behind it gives no connection, which is
    /// what makes the 3D mouse a silent no-op when spacenavd is absent or
    /// not running (#226).
    #[test]
    fn no_daemon_means_no_connection() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let missing = dir.path().join("fluidcraft-no-spnavd.sock");
        assert!(connect_to(&missing).is_none());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use solidcraft_space_mouse::FULL_SCALE;

    /// A sample with every axis at `value` (#227): the calibration reads
    /// all six raw axes, so a test sets them all.
    fn sample(value: i32) -> Sample {
        Sample {
            x: value,
            y: value,
            z: value,
            rx: value,
            ry: value,
            rz: value,
        }
    }

    /// The same on a reading.
    fn reading(value: i32) -> Reading {
        Reading::from_canonical([value; 6])
    }

    /// #227: without a calibration nothing is filtered: the sample is read
    /// at the strength it reports, in spacenavd's axis order (#258).
    #[test]
    fn an_uncalibrated_device_passes_its_samples_through() {
        let mut calibrator = Calibrator::default();
        let sample = Sample {
            x: 7,
            y: -9,
            z: 3,
            rx: 40,
            ry: -50,
            rz: 60,
        };
        for seconds in [0.0, 0.3, 1.0] {
            assert_eq!(
                calibrator.filter(sample, seconds),
                Reading {
                    right: 7,
                    press: 9,
                    pull: -3,
                    tilt_towards: 40,
                    twist: 50,
                    tilt_left: -60,
                }
            );
        }
    }

    /// #227: the dead zone and the rest offset — a reading within the dead
    /// zone of rest reads as no motion, and past it the reading scales to
    /// full deflection.
    #[test]
    fn the_dead_zone_and_rest_offset_apply() {
        // Rest at 10, dead zone of 5: raw 5..=15 reads as nothing.
        let mut calibrator = Calibrator::new(Some(test_calibration(10, 5, 100)));
        assert_eq!(calibrator.filter(sample(10), 0.0), Reading::default());
        assert_eq!(calibrator.filter(sample(14), 0.0), Reading::default());
        // Past the dead zone, full deflection reads as full scale.
        assert_eq!(
            calibrator.filter(sample(110), 0.0),
            reading(i32::from(FULL_SCALE))
        );
        assert_eq!(
            calibrator.filter(sample(-90), 0.0),
            reading(-i32::from(FULL_SCALE))
        );
    }

    /// #227: the settle filter drops a reading that has stopped changing
    /// close to rest — a hand leaning on the cap — while a reading that
    /// keeps changing is motion meant, and stays.
    #[test]
    fn settle_drops_a_steady_reading_near_rest() {
        let mut calibrator = Calibrator::new(Some(test_calibration(0, 0, 350)));
        // A steady reading within the settle band, held past the settle
        // time, settles to nothing.
        let steady = sample(5);
        let mut last = reading(5);
        for _ in 0..6 {
            last = calibrator.filter(steady, 0.1);
        }
        assert_eq!(last, Reading::default(), "a held reading settles away");
        // A reading that keeps changing is not settled away.
        let mut calibrator = Calibrator::new(Some(test_calibration(0, 0, 350)));
        let mut last = Reading::default();
        for value in [100, -100, 100, -100, 100] {
            last = calibrator.filter(sample(value), 0.1);
        }
        assert_ne!(last, Reading::default(), "a moving reading stays");
    }

    /// #227: a trackball's steady reading is its speed and is meant, so the
    /// settle filter is not applied to it.
    #[test]
    fn a_trackballs_steady_reading_stays() {
        let mut calibration = test_calibration(0, 0, 350);
        calibration.kind = Kind::Trackball;
        let mut calibrator = Calibrator::new(Some(calibration));
        let mut last = Reading::default();
        for _ in 0..6 {
            last = calibrator.filter(sample(5), 0.1);
        }
        assert_ne!(last, Reading::default(), "a trackball roll is meant");
    }

    /// #227: a calibration a hand-edited file made unusable is ignored, and
    /// the device reads as it reports.
    #[test]
    fn an_unusable_calibration_is_ignored() {
        let mut calibration = test_calibration(0, 0, 350);
        calibration.axes[0].full = [0; 2];
        let mut calibrator = Calibrator::new(Some(calibration));
        assert_eq!(
            calibrator.filter(sample(100), 0.0),
            Reading::uncalibrated(sample(100))
        );
    }

    /// Where `point` is drawn, right and up, by a camera that starts level
    /// in front of the model and slightly above it, after `motion`.
    fn drawn(motion: Motion, point: [f64; 3]) -> (f64, f64) {
        let (mut yaw, mut pitch, mut roll) = (0.0, 0.2, 0.0);
        let (mut zoom, mut pan) = (1.0, egui::Vec2::ZERO);
        motion.apply(
            (&mut yaw, &mut pitch, &mut roll),
            &mut zoom,
            &mut pan,
            0.1..=10.0,
        );
        let axes = crate::view_axes((yaw, pitch, roll));
        let along = |axis: [f64; 3]| -> f64 { (0..3).map(|i| axis[i] * point[i]).sum() };
        (
            along(axes.right) * f64::from(zoom) + f64::from(pan.x),
            along(axes.up) * f64::from(zoom) - f64::from(pan.y),
        )
    }

    /// #258: each of the cap's twelve motions moves the geometry its own
    /// way and no other, with and without a calibration. The samples are in
    /// spacenavd's order (x right, y up, z away from the user), and the
    /// checks are on where points of the model are drawn, so a wrong axis
    /// or a wrong sign anywhere on the way fails.
    #[test]
    fn each_motion_of_the_cap_moves_the_geometry_the_same_way() {
        const MIDDLE: [f64; 3] = [0.0; 3];
        const NEAR: [f64; 3] = [0.0, -1.0, 0.0];
        const TOP: [f64; 3] = [0.0, 0.0, 1.0];
        const SIDE: [f64; 3] = [1.0, 0.0, 0.0];
        type Moves = fn(Motion) -> f64;
        // How far each motion moves the geometry the positive way; zero
        // when it does not move it that way at all.
        let moves: [(&str, Moves); 6] = [
            ("to the right", |m| drawn(m, MIDDLE).0),
            ("up", |m| drawn(m, MIDDLE).1),
            ("closer", |m| f64::from(m.zoom) - 1.0),
            ("top towards the viewer", |m| {
                let still = drawn(
                    Motion {
                        zoom: 1.0,
                        ..Motion::default()
                    },
                    TOP,
                );
                let free = Motion {
                    zoom: 1.0,
                    pan: egui::Vec2::ZERO,
                    roll: 0.0,
                    ..m
                };
                still.1 - drawn(free, TOP).1
            }),
            ("clockwise from above", |m| {
                let free = Motion {
                    zoom: 1.0,
                    pan: egui::Vec2::ZERO,
                    roll: 0.0,
                    ..m
                };
                -drawn(free, NEAR).0
            }),
            ("clockwise on screen", |m| {
                let free = Motion {
                    zoom: 1.0,
                    pan: egui::Vec2::ZERO,
                    ..m
                };
                drawn(free, TOP).0
            }),
        ];
        let sample = |axis: usize, value: i32| {
            let mut axes = [0; 6];
            axes[axis] = value;
            let [x, y, z, rx, ry, rz] = axes;
            Sample {
                x,
                y,
                z,
                rx,
                ry,
                rz,
            }
        };
        // What the cap does, as spacenavd reports it, and the one way it
        // moves the geometry (its place in `moves`).
        let cap = [
            ("slide right", 0, 300, 0, 1.0),
            ("slide left", 0, -300, 0, -1.0),
            ("lift", 1, 300, 1, 1.0),
            ("press", 1, -300, 1, -1.0),
            ("push", 2, 300, 2, -1.0),
            ("pull", 2, -300, 2, 1.0),
            ("tilt towards", 3, 300, 3, 1.0),
            ("tilt away", 3, -300, 3, -1.0),
            ("twist clockwise", 4, -300, 4, 1.0),
            ("twist counterclockwise", 4, 300, 4, -1.0),
            ("tilt right", 5, 300, 5, 1.0),
            ("tilt left", 5, -300, 5, -1.0),
        ];
        for calibration in [None, Some(recorded_calibration(0, 10, 350))] {
            for (name, axis, value, way, sign) in cap {
                let motion = Calibrator::new(calibration)
                    .filter(sample(axis, value), 0.0)
                    .motion(1.0);
                for (index, (what, by)) in moves.iter().enumerate() {
                    let moved = by(motion);
                    let calibrated = calibration.is_some();
                    if index == way {
                        assert!(
                            moved * sign > 1e-3,
                            "{name} (calibrated: {calibrated}) moves it {what} by {moved}"
                        );
                    } else {
                        assert!(
                            moved.abs() < 1e-9,
                            "{name} (calibrated: {calibrated}) also moves it {what} by {moved}"
                        );
                    }
                }
            }
        }
        // A side of the model goes down as it rolls clockwise.
        let right = Calibrator::default().filter(sample(5, 300), 0.0);
        assert!(drawn(right.motion(1.0), SIDE).1 < 0.0);
    }

    /// The sensitivity scales every part of the motion (#210).
    #[test]
    fn sensitivity_scales_the_motion() {
        let reading = Reading::from_canonical([20, 50, -10, 40, 7, 60]);
        for motion in [Reading::motion, Reading::swapped_motion] {
            let (one, two) = (motion(&reading, 1.0), motion(&reading, 2.0));
            assert!((two.turn - 2.0 * one.turn).abs() < 1e-12);
            assert!((two.tilt - 2.0 * one.tilt).abs() < 1e-12);
            assert!((two.roll - 2.0 * one.roll).abs() < 1e-12);
            assert!((two.pan - 2.0 * one.pan).length() < 1e-4);
            // Zoom is a factor: doubling the exponent squares it.
            assert!((two.zoom - one.zoom * one.zoom).abs() < 1e-4);
        }
        assert_ne!(reading.motion(1.0).roll, 0.0);
    }

    /// While the modifier button is held, pan and orbit trade places
    /// (#229), each the way the cap goes; a twist still turns and push/pull
    /// still zooms (#258).
    #[test]
    fn the_swapped_mapping_trades_pan_and_orbit() {
        let still = Motion {
            zoom: 1.0,
            ..Motion::default()
        };
        let swapped = |reading: Reading| reading.swapped_motion(1.0);
        let orbit = 100.0 * ORBIT;
        let pan = (100.0 * PAN) as f32;
        let rest = Reading::default();
        for (name, reading, motion) in [
            (
                "slide right",
                Reading { right: 100, ..rest },
                Motion {
                    turn: orbit,
                    ..still
                },
            ),
            (
                "press",
                Reading { press: 100, ..rest },
                Motion {
                    tilt: orbit,
                    ..still
                },
            ),
            (
                "twist",
                Reading { twist: 100, ..rest },
                Motion {
                    turn: -orbit,
                    ..still
                },
            ),
            (
                "tilt right",
                Reading {
                    tilt_left: -100,
                    ..rest
                },
                Motion {
                    pan: egui::vec2(pan, 0.0),
                    ..still
                },
            ),
            (
                "tilt towards",
                Reading {
                    tilt_towards: 100,
                    ..rest
                },
                Motion {
                    pan: egui::vec2(0.0, pan),
                    ..still
                },
            ),
        ] {
            assert_eq!(swapped(reading), motion, "{name}");
        }
        assert!(
            swapped(Reading { pull: 100, ..rest }).zoom > 1.0,
            "pull zooms in"
        );
    }

    /// A hostile record's extremes are read without overflowing.
    #[test]
    fn the_extremes_are_read_without_overflowing() {
        let reading = Calibrator::default().filter(sample(i32::MIN), 0.0);
        assert_eq!((reading.press, reading.twist), (i32::MAX, i32::MAX));
    }

    /// [`Motion::apply`] writes a view's camera the way the pointer path
    /// does: pitch and zoom clamp at the view's limits, pan and roll add
    /// (#210, #258).
    #[test]
    fn apply_moves_the_camera_within_its_limits() {
        let motion = Motion {
            turn: 0.3,
            tilt: 0.2,
            roll: 0.4,
            pan: egui::vec2(4.0, -6.0),
            zoom: 1.5,
        };
        let (mut yaw, mut pitch, mut roll) = (0.5, 1.5, 0.0);
        let (mut zoom, mut pan) = (2.0, egui::vec2(1.0, 1.0));
        let mut apply = |yaw: &mut f64, pitch: &mut f64, roll: &mut f64| {
            motion.apply((yaw, pitch, roll), &mut zoom, &mut pan, 0.1..=2.5);
        };
        apply(&mut yaw, &mut pitch, &mut roll);
        assert!((yaw - 0.8).abs() < 1e-12);
        assert!((pitch - crate::PITCH_LIMIT).abs() < 1e-12, "pitch clamps");
        assert!((roll - 0.4).abs() < 1e-12, "roll adds");
        // On its side, a turn on screen tilts the view.
        let (mut yaw, mut pitch, mut roll) = (0.5, 0.0, std::f64::consts::FRAC_PI_2);
        apply(&mut yaw, &mut pitch, &mut roll);
        assert!((yaw - 0.7).abs() < 1e-12, "{yaw}");
        assert!((pitch + 0.3).abs() < 1e-12, "{pitch}");
        assert!((zoom - 2.5).abs() < f32::EPSILON, "zoom clamps");
        assert_eq!(pan, egui::vec2(9.0, -11.0));
    }
}
