//! The 3D mouse (#210, #226): a third path into the view's camera, beside
//! the pointer and the keyboard.
//!
//! A background thread reads spacenavd's Unix socket — plain file I/O over
//! fixed 32-byte records, no library — and forwards events to the window
//! through one channel; [`Event`] says what the device reported (a motion
//! record or a button press/release, #229), [`Sample`] what a motion record
//! carried and [`Motion`] what the view does about it. The daemon owns the device and applies what
//! its own configuration sets (axis swaps, inversions, sensitivity, dead
//! zones) before it hands motion to clients, so the reader decodes records
//! into the existing sample stream unchanged and the mapping, the gains and
//! the Preferences → 3D mouse controls stay as they are. On top of that, a
//! device's own calibration (#227) — per-axis dead zone, rest offset and the
//! settle filter from SolidCraft's space-mouse stack — is applied to the
//! sample stream before the mapping, and is saved per device with the
//! preferences; without one, samples pass through as they report. The
//! mapping is
//! plain code over plain numbers, so tests drive it without a device or a
//! daemon, through the same path the device uses.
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

/// The per-device calibration applied to the sample stream before the view
/// mapping (#227): each axis's dead zone, rest offset and axis mapping
/// from the device's [`Calibration`], then the settle filter for a device
/// that returns to center. Without a usable calibration the sample passes
/// through unchanged, so an uncalibrated device feels as it did before.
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
            self.settle = Settle::default();
            self.last = None;
        }
    }

    /// One sample from the device: dead zone, rest offset and settle
    /// filtering on the calibrated reading, `seconds` after the previous
    /// one. Without a usable calibration the sample is returned unchanged
    /// (#227).
    pub(crate) fn filter(&mut self, sample: Sample, seconds: f64) -> Sample {
        let Some(calibration) = self
            .calibration
            .filter(|calibration| calibration.is_usable())
        else {
            return sample;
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
        Sample {
            x: i32::from(filtered[0]),
            y: i32::from(filtered[1]),
            z: i32::from(filtered[2]),
            rx: i32::from(filtered[3]),
            ry: i32::from(filtered[4]),
            rz: i32::from(filtered[5]),
        }
    }

    /// [`filter`](Calibrator::filter) with the wall clock: `seconds` is the
    /// time since the previous sample (#227).
    pub(crate) fn feed(&mut self, sample: Sample) -> Sample {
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

/// Radians of orbit per unit of device rotation. Calibrated on real
/// hardware (#210): a held knob streams deltas of a few tens of units
/// many times a second, so these start an order of magnitude below the
/// first guess; the sensitivity setting scales them further, and
/// flipping a sign is a one-line change in [`Sample::motion`].
const ORBIT: f64 = 0.0004;
/// Pixels of pan per unit of device translation, as above.
const PAN: f64 = 0.06;
/// e-foldings of zoom per unit of push/pull, as above.
const ZOOM: f64 = 0.0002;
/// The pitch limit both views clamp at, as their pointer paths do.
const PITCH_LIMIT: f64 = 1.55;

/// What the device reported in one motion event: translation (x, y, z)
/// and rotation (rx, ry, rz), deltas in the device's own units as
/// spacenavd scales them. Plain numbers, so tests drive the mapping
/// without the library or a device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sample {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub rx: i32,
    pub ry: i32,
    pub rz: i32,
}

impl Sample {
    /// The camera motion this event asks for: rotation orbits (yaw from
    /// ry, pitch from rx; twist rz is ignored — the view has no roll),
    /// translation X/Y pans and push/pull Z zooms. `sensitivity` scales
    /// every part (Preferences → 3D mouse).
    pub(crate) fn motion(&self, sensitivity: f64) -> Motion {
        Motion {
            yaw: f64::from(self.ry) * ORBIT * sensitivity,
            pitch: f64::from(self.rx) * ORBIT * sensitivity,
            pan: egui::vec2(
                (f64::from(self.x) * PAN * sensitivity) as f32,
                (f64::from(self.y) * PAN * sensitivity) as f32,
            ),
            zoom: (f64::from(self.z) * ZOOM * sensitivity).exp() as f32,
        }
    }

    /// The camera motion this event asks for while the modifier button is
    /// held (#229): the two roles swap — translation X/Y orbits (yaw from
    /// x, pitch from y) and rotation rx/ry pans (pan from ry, rx), while
    /// push/pull Z still zooms. `sensitivity` scales every part, as
    /// [`Sample::motion`] does.
    pub(crate) fn swapped_motion(&self, sensitivity: f64) -> Motion {
        Motion {
            yaw: f64::from(self.x) * ORBIT * sensitivity,
            pitch: f64::from(self.y) * ORBIT * sensitivity,
            pan: egui::vec2(
                (f64::from(self.ry) * PAN * sensitivity) as f32,
                (f64::from(self.rx) * PAN * sensitivity) as f32,
            ),
            zoom: (f64::from(self.z) * ZOOM * sensitivity).exp() as f32,
        }
    }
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

/// What the view does about a [`Sample`]: orbit in radians, pan in pixels
/// and a zoom factor, ready to add to a view's camera.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Motion {
    pub yaw: f64,
    pub pitch: f64,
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
        yaw: &mut f64,
        pitch: &mut f64,
        zoom: &mut f32,
        pan: &mut egui::Vec2,
        zoom_range: std::ops::RangeInclusive<f32>,
    ) {
        *yaw += self.yaw;
        *pitch = (*pitch + self.pitch).clamp(-PITCH_LIMIT, PITCH_LIMIT);
        *zoom = (*zoom * self.zoom).clamp(*zoom_range.start(), *zoom_range.end());
        *pan += self.pan;
    }
}

/// The listener: the thread reading the device, and the events it has
/// sent. Dropping it stops the thread.
pub(crate) struct Listener {
    events: mpsc::Receiver<Event>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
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
        // Tests never read a real device — they drive the view through
        // [`Listener::from_events`] instead, so no test connects to
        // spacenavd (#210).
        #[cfg(all(target_os = "linux", not(test)))]
        let thread = {
            let stop_for_thread = std::sync::Arc::clone(&stop);
            std::thread::Builder::new()
                .name("fluidcraft-spnav".into())
                .spawn(move || live::run(tx, ctx, stop_for_thread))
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
            thread,
        }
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
    pub(super) fn run(tx: mpsc::Sender<Event>, ctx: egui::Context, stop: Arc<AtomicBool>) {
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

    /// #227: without a calibration the sample passes through unchanged —
    /// an uncalibrated device feels exactly as it did before.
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
            assert_eq!(calibrator.filter(sample, seconds), sample);
        }
    }

    /// #227: the dead zone and the rest offset — a reading within the dead
    /// zone of rest reads as no motion, and past it the reading scales to
    /// full deflection.
    #[test]
    fn the_dead_zone_and_rest_offset_apply() {
        // Rest at 10, dead zone of 5: raw 5..=15 reads as nothing.
        let mut calibrator = Calibrator::new(Some(test_calibration(10, 5, 100)));
        assert_eq!(calibrator.filter(sample(10), 0.0), Sample::default());
        assert_eq!(calibrator.filter(sample(14), 0.0), Sample::default());
        // Past the dead zone, full deflection reads as full scale.
        assert_eq!(
            calibrator.filter(sample(110), 0.0),
            sample(i32::from(FULL_SCALE))
        );
        assert_eq!(
            calibrator.filter(sample(-90), 0.0),
            sample(-i32::from(FULL_SCALE))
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
        let mut last = steady;
        for _ in 0..6 {
            last = calibrator.filter(steady, 0.1);
        }
        assert_eq!(last, Sample::default(), "a held reading settles away");
        // A reading that keeps changing is not settled away.
        let mut calibrator = Calibrator::new(Some(test_calibration(0, 0, 350)));
        let mut last = Sample::default();
        for value in [100, -100, 100, -100, 100] {
            last = calibrator.filter(sample(value), 0.1);
        }
        assert_ne!(last, Sample::default(), "a moving reading stays");
    }

    /// #227: a trackball's steady reading is its speed and is meant, so the
    /// settle filter is not applied to it.
    #[test]
    fn a_trackballs_steady_reading_stays() {
        let mut calibration = test_calibration(0, 0, 350);
        calibration.kind = Kind::Trackball;
        let mut calibrator = Calibrator::new(Some(calibration));
        let mut last = Sample::default();
        for _ in 0..6 {
            last = calibrator.filter(sample(5), 0.1);
        }
        assert_ne!(last, Sample::default(), "a trackball roll is meant");
    }

    /// #227: a calibration a hand-edited file made unusable is ignored, and
    /// the device reads as it reports.
    #[test]
    fn an_unusable_calibration_is_ignored() {
        let mut calibration = test_calibration(0, 0, 350);
        calibration.axes[0].full = [0; 2];
        let mut calibrator = Calibrator::new(Some(calibration));
        assert_eq!(calibrator.filter(sample(100), 0.0), sample(100));
    }

    /// Rotation orbits the view: yaw follows ry and pitch follows rx, and
    /// twist (rz) is ignored — the view has no roll (#210).
    #[test]
    fn rotation_orbits_and_ignores_twist() {
        let base = Sample {
            rx: 40,
            ry: 60,
            ..Sample::default()
        };
        let twisted = Sample { rz: 500, ..base };
        assert_eq!(
            base.motion(1.0),
            twisted.motion(1.0),
            "twist changes nothing"
        );
        let motion = base.motion(1.0);
        assert!((motion.yaw - 60.0 * ORBIT).abs() < f64::EPSILON);
        assert!((motion.pitch - 40.0 * ORBIT).abs() < f64::EPSILON);
        assert_eq!(motion.pan, egui::Vec2::ZERO);
        assert_eq!(motion.zoom, 1.0);
    }

    /// Translation X/Y pans and push/pull Z zooms (#210).
    #[test]
    fn translation_pans_and_push_pull_zooms() {
        let motion = Sample {
            x: 20,
            y: -10,
            z: 50,
            ..Sample::default()
        }
        .motion(1.0);
        assert!((motion.pan.x - (20.0 * PAN) as f32).abs() < 1e-4);
        assert!((motion.pan.y + (10.0 * PAN) as f32).abs() < 1e-4);
        assert!(motion.zoom > 1.0, "push/pull multiplies the zoom");
        assert_eq!(motion.yaw, 0.0);
        assert_eq!(motion.pitch, 0.0);
    }

    /// The sensitivity scales every part of the motion (#210).
    #[test]
    fn sensitivity_scales_the_motion() {
        let sample = Sample {
            x: 20,
            y: -10,
            z: 50,
            rx: 40,
            ry: 60,
            rz: 7,
        };
        let one = sample.motion(1.0);
        let two = sample.motion(2.0);
        assert!((two.yaw - 2.0 * one.yaw).abs() < 1e-12);
        assert!((two.pitch - 2.0 * one.pitch).abs() < 1e-12);
        assert!((two.pan.x - 2.0 * one.pan.x).abs() < 1e-4);
        assert!((two.pan.y - 2.0 * one.pan.y).abs() < 1e-4);
        // Zoom is a factor: doubling the exponent squares it.
        assert!((two.zoom - one.zoom * one.zoom).abs() < 1e-4);
    }

    /// While the modifier button is held the two roles swap (#229):
    /// translation X/Y orbits and rotation rx/ry pans, while push/pull Z
    /// still zooms; the sensitivity scales every part, as the default
    /// mapping does.
    #[test]
    fn the_swapped_mapping_trades_pan_and_orbit() {
        let sample = Sample {
            x: 20,
            y: -10,
            z: 50,
            rx: 40,
            ry: 60,
            ..Sample::default()
        };
        let motion = sample.swapped_motion(1.0);
        assert!(
            (motion.yaw - (20.0 * ORBIT)).abs() < f64::EPSILON,
            "translation x orbits"
        );
        assert!(
            (motion.pitch - (-10.0 * ORBIT)).abs() < f64::EPSILON,
            "translation y pitches"
        );
        assert!(
            (motion.pan.x - (60.0 * PAN) as f32).abs() < 1e-4,
            "rotation ry pans"
        );
        assert!(
            (motion.pan.y - (40.0 * PAN) as f32).abs() < 1e-4,
            "rotation rx pans"
        );
        assert!(motion.zoom > 1.0, "push/pull still zooms");
        let one = sample.swapped_motion(1.0);
        let two = sample.swapped_motion(2.0);
        assert!((two.yaw - 2.0 * one.yaw).abs() < 1e-12);
        assert!((two.pan.x - 2.0 * one.pan.x).abs() < 1e-4);
    }

    /// [`Motion::apply`] writes a view's camera the way the pointer path
    /// does: pitch and zoom clamp at the view's limits, pan adds (#210).
    #[test]
    fn apply_moves_the_camera_within_its_limits() {
        let motion = Motion {
            yaw: 0.3,
            pitch: 0.2,
            pan: egui::vec2(4.0, -6.0),
            zoom: 1.5,
        };
        let (mut yaw, mut pitch, mut zoom, mut pan) = (0.5, 1.5, 2.0, egui::vec2(1.0, 1.0));
        motion.apply(&mut yaw, &mut pitch, &mut zoom, &mut pan, 0.1..=2.5);
        assert!((yaw - 0.8).abs() < f64::EPSILON);
        assert!((pitch - PITCH_LIMIT).abs() < f64::EPSILON, "pitch clamps");
        assert!((zoom - 2.5).abs() < f32::EPSILON, "zoom clamps");
        assert_eq!(pan, egui::vec2(5.0, -5.0));
    }
}
