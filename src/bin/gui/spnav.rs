//! The 3D mouse (#210): a third path into the view's camera, beside the
//! pointer and the keyboard.
//!
//! A background thread reads motion events from spacenavd through
//! libspnav, which the GUI loads at run time when the file is present, and
//! forwards them to the window through a channel; [`Sample`] says what the
//! device reported and [`Motion`] what the view does about it. The mapping
//! is plain code over plain numbers, so tests drive it without a device or
//! the library, through the same path the device uses.
//!
//! libspnav is BSD-3-Clause (LICENSES/DEPENDENCIES.md). Nothing links
//! against it: without the library, without spacenavd running, or with the
//! Cargo `spnav` feature off, the 3D mouse does nothing.

use std::sync::mpsc;

use eframe::egui;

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
    events: mpsc::Receiver<Sample>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Listener {
    /// Starts the thread, which asks `ctx` to repaint when an event
    /// arrives. Without the `spnav` feature, off Linux, or in tests, no
    /// thread starts and the listener stays empty: the 3D mouse then
    /// does nothing, as it does without libspnav. Tests never read a
    /// real device — they drive the view through [`Listener::from_events`]
    /// instead, so no test connects to spacenavd (#210).
    pub(crate) fn start(ctx: egui::Context) -> Listener {
        let (tx, rx) = mpsc::channel();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        // Tests never read a real device — they drive the view through
        // [`Listener::from_events`] instead, so no test connects to
        // spacenavd (#210).
        #[cfg(all(feature = "spnav", target_os = "linux", not(test)))]
        let thread = {
            let stop_for_thread = std::sync::Arc::clone(&stop);
            std::thread::Builder::new()
                .name("fluidcraft-spnav".into())
                .spawn(move || live::run(tx, ctx, stop_for_thread))
                .ok()
        };
        #[cfg(not(all(feature = "spnav", target_os = "linux", not(test))))]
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
    pub(crate) fn drain(&mut self) -> Vec<Sample> {
        let mut samples = Vec::new();
        while let Ok(sample) = self.events.try_recv() {
            samples.push(sample);
        }
        samples
    }

    /// Tests: a listener fed by `events` instead of a device, so a test
    /// drives the view through the path the device uses (#210).
    #[cfg(test)]
    pub(crate) fn from_events(events: mpsc::Receiver<Sample>) -> Listener {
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
pub(crate) fn channel() -> (mpsc::Sender<Sample>, mpsc::Receiver<Sample>) {
    mpsc::channel()
}

/// The live listener: libspnav's four functions, resolved when the
/// library loads, and the thread that reads events with them. Tests
/// never compile it: they drive the view through [`Listener::from_events`]
/// instead (#210).
#[cfg(all(feature = "spnav", target_os = "linux", not(test)))]
mod live {
    use super::Sample;
    use eframe::egui;
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    };
    use std::time::Duration;

    /// spnav.h's `SPNAV_EVENT_MOTION`.
    const MOTION_EVENT: libc::c_int = 1;

    /// One motion event as libspnav reports it (spnav.h's
    /// `struct spnav_event_motion`).
    #[derive(Clone, Copy)]
    #[repr(C)]
    struct MotionEvent {
        kind: libc::c_int,
        x: libc::c_int,
        y: libc::c_int,
        z: libc::c_int,
        rx: libc::c_int,
        ry: libc::c_int,
        rz: libc::c_int,
        period: libc::c_uint,
        data: *mut libc::c_int,
    }

    /// libspnav's `spnav_event` union: its first member is the event
    /// type, so any event reads as its type number.
    #[derive(Clone, Copy)]
    #[repr(C)]
    union SpnavEvent {
        kind: libc::c_int,
        motion: MotionEvent,
    }

    type OpenFn = unsafe extern "C" fn() -> libc::c_int;
    type CloseFn = unsafe extern "C" fn() -> libc::c_int;
    type FdFn = unsafe extern "C" fn() -> libc::c_int;
    type PollEventFn = unsafe extern "C" fn(*mut SpnavEvent) -> libc::c_int;

    /// The four libspnav functions the listener uses.
    struct Lib {
        handle: *mut libc::c_void,
        open: OpenFn,
        close: CloseFn,
        fd: FdFn,
        poll_event: PollEventFn,
    }

    impl Lib {
        /// Loads libspnav and resolves its functions; None when the
        /// library is not installed, which makes the 3D mouse a silent
        /// no-op rather than a failure.
        fn load() -> Option<Lib> {
            unsafe {
                let name = std::ffi::CString::new("libspnav.so.0").ok()?;
                let handle = libc::dlopen(name.as_ptr(), libc::RTLD_LAZY);
                if handle.is_null() {
                    return None;
                }
                let symbol = |symbol: &str| -> Option<*mut libc::c_void> {
                    let name = std::ffi::CString::new(symbol).ok()?;
                    let found = libc::dlsym(handle, name.as_ptr());
                    if found.is_null() {
                        None
                    } else {
                        Some(found)
                    }
                };
                let symbols = (
                    symbol("spnav_open"),
                    symbol("spnav_close"),
                    symbol("spnav_fd"),
                    symbol("spnav_poll_event"),
                );
                let (Some(open), Some(close), Some(fd), Some(poll_event)) = symbols else {
                    // A library that lacks a function is as good as absent:
                    // close what opened rather than leak the handle.
                    libc::dlclose(handle);
                    return None;
                };
                Some(Lib {
                    handle,
                    open: std::mem::transmute::<*mut libc::c_void, OpenFn>(open),
                    close: std::mem::transmute::<*mut libc::c_void, CloseFn>(close),
                    fd: std::mem::transmute::<*mut libc::c_void, FdFn>(fd),
                    poll_event: std::mem::transmute::<*mut libc::c_void, PollEventFn>(poll_event),
                })
            }
        }
    }

    impl Drop for Lib {
        fn drop(&mut self) {
            unsafe { libc::dlclose(self.handle) };
        }
    }

    /// The listener thread: connect to spacenavd and forward its motion
    /// events until stopped.
    pub(super) fn run(tx: mpsc::Sender<Sample>, ctx: egui::Context, stop: Arc<AtomicBool>) {
        // Without the library there is nothing to listen with; the setting
        // then does nothing, as it does while spacenavd is not running.
        let Some(lib) = Lib::load() else {
            return;
        };
        while !stop.load(Ordering::Relaxed) {
            // Connect; while spacenavd is not running, try again now and
            // then, so starting it later needs no restart of Fluidcraft.
            if unsafe { (lib.open)() } != 0 {
                for _ in 0..20 {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                continue;
            }
            // spnav_wait_event blocks with no way to wake it for a stop, so
            // the thread waits on the connection's file descriptor instead.
            while !stop.load(Ordering::Relaxed) {
                let fd = unsafe { (lib.fd)() };
                if fd < 0 {
                    break;
                }
                let mut pollfd = libc::pollfd {
                    fd,
                    events: libc::POLLIN,
                    revents: 0,
                };
                let poll_result = unsafe { libc::poll(&mut pollfd, 1, 100) };
                // A daemon that exited while connected wakes poll with
                // POLLHUP/POLLERR and no events ever come again; break
                // out and reconnect rather than spin at 100% CPU.
                if poll_result <= 0 {
                    continue;
                }
                if pollfd.revents & (libc::POLLERR | libc::POLLHUP) != 0 {
                    break;
                }
                let mut event = SpnavEvent { kind: 0 };
                let got = unsafe { (lib.poll_event)(&mut event) };
                let kind = unsafe { event.kind };
                if got != 0 && kind == MOTION_EVENT {
                    let motion = unsafe { event.motion };
                    let sample = Sample {
                        x: motion.x,
                        y: motion.y,
                        z: motion.z,
                        rx: motion.rx,
                        ry: motion.ry,
                        rz: motion.rz,
                    };
                    if tx.send(sample).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            }
            unsafe { (lib.close)() };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
