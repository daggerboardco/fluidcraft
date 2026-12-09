//! The Calibrate… flow for the 3D mouse (#228): a guided calibration that
//! mirrors SolidCraft's wizard (owner decision on #228). The sequence, the
//! stages and the settle/rest timing are the `solidcraft-space-mouse`
//! crate's [`Wizard`] state machine — Fluidcraft does not reinvent them:
//! ask what kind of device it is, record it at rest, then a hand resting on
//! the cap (caps only), then each of the crate's twelve motions held out
//! and let go, moving on by itself. The result is saved for the device
//! that started it, under the reader's key ([`spnav::DEVICE_KEY`]), and
//! applies to the sample stream at once (#227 reads the map every drain).
//!
//! The wizard observes the RAW device readings (pre-calibration) to record
//! rest and dead zones, a distinct path from the calibrated sample stream
//! the running view uses: while the wizard is open, readings go to it and
//! the view stays put. Problems the recording reports (an axis that never
//! responds, a motion never recorded) are shown to the user, not swallowed.
//! The flow mirrors SolidCraft's own calibration window; the presentation
//! is Fluidcraft's (its dialog framework and preferences page).

use solidcraft_space_mouse::{Calibration, Kind, Problem, Stage, MAX_DEAD_ZONE_SHARE};

use super::spnav::Sample;
use super::{egui, Color32, Workspace};

/// A calibration in progress (#228): the crate's [`Wizard`], the device's
/// latest raw reading for the live display, and when the last frame was
/// fed, so frames without a new report still advance the wizard's timers.
pub(crate) struct Session {
    wizard: solidcraft_space_mouse::Wizard,
    /// The latest raw reading, before calibration: what the live display
    /// shows, and what a frame with no new report repeats (spacenavd sends
    /// only on change, and a quiet daemon sends nothing at all).
    raw: Sample,
    /// The cap let go: its latest reading of the rest stage, then where it
    /// settled after the last step recorded.
    still: Sample,
    /// When the last frame was fed.
    last: Option<std::time::Instant>,
}

impl Session {
    /// Starts calibrating the device being read: first asks what kind of
    /// device it is, as SolidCraft's wizard does.
    pub(crate) fn start() -> Self {
        Self {
            wizard: solidcraft_space_mouse::Wizard::choosing(),
            raw: Sample::default(),
            still: Sample::default(),
            last: None,
        }
    }

    /// One reading, `seconds` after the previous one; `fresh` says a report
    /// arrived since the previous reading (a value kept with nothing
    /// arriving is not fresh).
    pub(crate) fn feed(&mut self, sample: Sample, seconds: f64, fresh: bool) {
        self.raw = sample;
        if self.stage() == Stage::Rest {
            self.still = sample;
        }
        let step = self.stage();
        self.wizard.feed_reading(raw_axes(sample), seconds, fresh);
        if matches!(step, Stage::Step(_)) && self.stage() != step {
            self.still = sample;
        }
    }

    /// One frame of the device path while the wizard is open: a new report
    /// is fresh; with no report the last reading stands, and the timers go
    /// on by the wall clock — the rest and touch stages are measured in
    /// seconds, and a quiet device sends nothing new.
    pub(crate) fn frame(&mut self, latest: Option<Sample>) {
        let now = std::time::Instant::now();
        let seconds = self
            .last
            .map_or(0.0, |last| now.duration_since(last).as_secs_f64());
        self.last = Some(now);
        match latest {
            Some(sample) => self.feed(sample, seconds, true),
            None => self.feed(self.raw, seconds, false),
        }
    }

    /// The window is not active, so the device is not read (#259): nothing
    /// is recorded until it is again. The cap's release is not seen
    /// meanwhile, and a push left standing would go on recording itself:
    /// the reading goes back to the cap at rest.
    pub(crate) fn forget_push(&mut self) {
        self.raw = self.still;
    }

    /// The live reading on the canonical axes, as the wizard records it:
    /// the raw device values, so the jitter at rest is there to see.
    pub(crate) fn reading(&self) -> [i16; 6] {
        raw_axes(self.raw)
    }

    pub(crate) fn stage(&self) -> Stage {
        self.wizard.stage()
    }
    pub(crate) fn kind(&self) -> Kind {
        self.wizard.kind()
    }
    /// How far through the current stage, 0..=1.
    pub(crate) fn progress(&self) -> f64 {
        self.wizard.progress()
    }
    /// Which of the steps asked for this device the current one is, from 1,
    /// and how many there are.
    pub(crate) fn counter(&self) -> (usize, usize) {
        self.wizard.counter()
    }
    pub(crate) fn can_skip(&self) -> bool {
        self.wizard.can_skip()
    }
    /// What the device has done that the kind picked doesn't behave like.
    pub(crate) fn mismatch(&self) -> Option<Kind> {
        self.wizard.mismatch()
    }
    /// What the recording gives once every step is recorded: the
    /// calibration, or the problem that stopped it.
    pub(crate) fn result(&self) -> Option<Result<Calibration, Problem>> {
        self.wizard.result()
    }
    pub(crate) fn dead_zone_share(&self) -> f32 {
        self.wizard.dead_zone_share()
    }

    /// Answers the kind question (or switches kind, as [`mismatch`]
    /// suggests); the dead zone set so far stays.
    pub(crate) fn choose(&mut self, kind: Kind) {
        self.wizard.choose(kind);
    }
    /// Skips the current step's motion: the device doesn't have it.
    pub(crate) fn skip(&mut self) {
        self.wizard.skip();
    }
    /// Goes back one step and records it again.
    pub(crate) fn back(&mut self) {
        self.wizard.back();
    }
    /// Sets the dead zone the result carries, a share of full deflection
    /// (the slider before saving).
    pub(crate) fn set_dead_zone_share(&mut self, share: f32) {
        self.wizard.set_dead_zone_share(share);
    }

    /// The calibration to save, once every step is recorded: what the
    /// recording gives, with the dead zone set here.
    pub(crate) fn save(&self) -> Option<Calibration> {
        self.wizard.result().and_then(Result::ok)
    }
}

/// A sample as the calibration reads it: the raw axes are `i16`, and a
/// value past that range clamps at its end rather than wrapping, as #227's
/// path does.
fn raw_axes(sample: Sample) -> [i16; 6] {
    let clamp = |value: i32| value.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
    [
        clamp(sample.x),
        clamp(sample.y),
        clamp(sample.z),
        clamp(sample.rx),
        clamp(sample.ry),
        clamp(sample.rz),
    ]
}

/// What each of the crate's twelve steps asks for, in order, for a device
/// that returns to center: a cap on springs. The sequence is the crate's
/// [`solidcraft_space_mouse::STEPS`]; the words are Fluidcraft's.
const STEP_PROMPTS: [&str; 12] = [
    "Slide the cap to the right",
    "Slide the cap to the left",
    "Pull the cap towards you",
    "Push the cap away from you",
    "Press the cap down",
    "Lift the cap up",
    "Tilt the top towards you",
    "Tilt the top away from you",
    "Tilt to the left",
    "Tilt to the right",
    "Twist clockwise",
    "Twist counterclockwise",
];

/// The same for a trackball: it has nothing to tilt, so those steps are
/// not asked; its scroll ring is Z and spinning it is the twist.
const TRACKBALL_PROMPTS: [&str; 12] = [
    "Roll the ball to the right",
    "Roll the ball to the left",
    "Roll the ball towards you",
    "Roll the ball away from you",
    "Turn the scroll ring clockwise",
    "Turn the scroll ring counterclockwise",
    "",
    "",
    "",
    "",
    "Spin the ball clockwise",
    "Spin the ball counterclockwise",
];

/// The prompts for the kind of device being calibrated.
fn prompts(kind: Kind) -> &'static [&'static str; 12] {
    match kind {
        Kind::ReturnToCenter => &STEP_PROMPTS,
        Kind::Trackball => &TRACKBALL_PROMPTS,
    }
}

/// A canonical axis in plain words, for the kind picked.
fn motion_name(axis: usize, kind: Kind) -> &'static str {
    const NAMES: [&str; 6] = ["X", "Y", "Z", "Rx", "Ry", "Rz"];
    match (axis, kind) {
        (2, Kind::Trackball) => "the scroll ring",
        (5, Kind::Trackball) => "the spin",
        _ => NAMES.get(axis).copied().unwrap_or("an axis"),
    }
}

/// Why a recording didn't give a calibration, in the app's own words: the
/// problem the wizard reports is shown to the user, not swallowed (#228).
pub(crate) fn problem_text(problem: Problem, kind: Kind) -> String {
    match problem {
        Problem::NoRest => {
            "Nothing was recorded with the 3D mouse at rest. Start over and keep your hands off the device until the recording moves on.".to_string()
        }
        Problem::NotRecorded(step) => {
            // The step's place in the sequence: positive first, then negative.
            let index = 2 * step.axis + usize::from(!step.positive);
            let prompt = prompts(kind).get(index).copied().unwrap_or("a motion");
            format!(
                "The recording is missing the motion: {prompt}. Start over and give it another try."
            )
        }
        Problem::NoResponse(axis) => format!(
            "{} barely responded: it moved less than the 3D mouse wanders at rest, so scaling it up would turn noise into full speed. Move it further along that axis, or skip the motion if the device does not have it.",
            motion_name(axis, kind)
        ),
    }
}

/// The Calibrate… dialog (#228), drawn above Preferences while the wizard
/// is open: it mirrors SolidCraft's calibration window — the kind question,
/// the prompt for each stage, the step counter, the live raw reading, the
/// dead-zone slider, Back / Skip / Start over, and Save once every step is
/// recorded. A problem the recording reports is shown here, not swallowed.
impl Workspace {
    /// Starts the calibration (#228) from Preferences → 3D mouse.
    pub(super) fn start_spnav_calibration(&mut self) {
        self.spnav_wizard = Some(Session::start());
    }

    /// Saves the calibration the wizard recorded (#228) for the device that
    /// started it: into the per-device map under the reader's key, written
    /// to the file at once, and kept through the preferences window's
    /// Cancel. It applies to the sample stream at the next drain — #227's
    /// filter reads the map every drain — so no restart is needed.
    pub(super) fn save_spnav_calibration(&mut self, calibration: Calibration) {
        self.prefs
            .spnav_calibrations
            .insert(super::spnav::DEVICE_KEY.into(), calibration);
        self.spnav_wizard = None;
        self.persist_now();
        self.status = "3D mouse calibrated — it applies at once".into();
    }

    /// The dialog itself.
    pub(super) fn spnav_wizard_dialog(&mut self, ctx: &egui::Context) {
        let Some(session) = self.spnav_wizard.as_mut() else {
            return;
        };
        // What the window shows this frame; the actions are applied after.
        let (stage, kind, progress, (step_number, steps), can_skip, mismatch, result) = (
            session.stage(),
            session.kind(),
            session.progress(),
            session.counter(),
            session.can_skip(),
            session.mismatch(),
            session.result(),
        );
        let reading = session.reading();
        let mut dead_zone_percent = session.dead_zone_share() * 100.0;
        let mut chosen = None;
        let (mut back, mut skip, mut start_over, mut save, mut close) =
            (false, false, false, false, false);
        let modal = egui::Modal::new(egui::Id::unique("spnav-calibration")).show(ctx, |ui| {
            ui.set_max_width(560.0);
            ui.heading("Calibrate the 3D mouse");
            ui.ctx().accesskit_node_builder(ui.scope_id(), |node| {
                node.set_role(egui::accesskit::Role::Dialog);
                node.set_label("Calibrate the 3D mouse");
            });
            // The prompt for what the wizard asks now.
            let prompt = match stage {
                Stage::Choose => "What kind of device is it?",
                Stage::Rest if kind == Kind::Trackball => {
                    "Leave the ball still — do not touch it."
                }
                Stage::Rest => "Take your hands off the 3D mouse and leave it still.",
                Stage::Touch => {
                    "Rest a hand lightly on the cap without pushing. This sets the dead zone."
                }
                Stage::Step(index) => prompts(kind).get(index).copied().unwrap_or(""),
                Stage::Done => match result {
                    Some(Ok(_)) => "Calibration recorded. Adjust the dead zone if the view creeps at rest, then Save.",
                    _ => "The calibration did not finish.",
                },
            };
            ui.label(prompt);
            // A problem the recording reports, shown and not swallowed (#228).
            if let Some(Err(problem)) = result {
                ui.colored_label(Color32::LIGHT_RED, problem_text(problem, kind));
            }
            // The device doesn't behave like the kind picked: say so, and
            // offer the other.
            if let Some(other) = mismatch {
                ui.label(match other {
                    Kind::Trackball => "This device behaves like a trackball: its readings drop back to rest between strokes.",
                    Kind::ReturnToCenter => "This device behaves like a cap that returns to center: its reading stays while it is held out.",
                });
                let switch = match other {
                    Kind::Trackball => "Switch to trackball",
                    Kind::ReturnToCenter => "Switch to returns to center",
                };
                if ui.button(switch).clicked() {
                    chosen = Some(other);
                }
            }
            if stage == Stage::Choose {
                ui.horizontal(|ui| {
                    if ui.button("Returns to center").clicked() {
                        chosen = Some(Kind::ReturnToCenter);
                    }
                    if ui.button("Trackball").clicked() {
                        chosen = Some(Kind::Trackball);
                    }
                });
                ui.label("A cap on springs comes back to the middle when let go. A ball stays where it is left and reads how fast it moves.");
            } else {
                ui.add(
                    egui::ProgressBar::new(progress as f32).desired_width(320.0),
                );
                if !matches!(stage, Stage::Rest | Stage::Touch) {
                    ui.label(format!("{step_number} / {steps}"));
                }
            }
            // The device's six raw axes as they come, so the jitter at rest
            // is there to see while the device moves.
            ui.label("Live reading (raw):");
            ui.horizontal(|ui| {
                for (name, value) in
                    ["X", "Y", "Z", "Rx", "Ry", "Rz"].into_iter().zip(reading)
                {
                    ui.label(format!("{name} {value}"));
                }
            });
            // The dead zone, adjustable before saving (#228).
            ui.add(
                egui::Slider::new(&mut dead_zone_percent, 0.0..=(MAX_DEAD_ZONE_SHARE * 100.0))
                    .step_by(1.0)
                    .text("Dead zone (%)"),
            );
            ui.horizontal(|ui| {
                back = ui
                    .add_enabled_ui(stage != Stage::Choose, |ui| ui.button("Back"))
                    .inner
                    .clicked();
                if can_skip && ui.button("Skip").clicked() {
                    skip = true;
                }
                if matches!(result, Some(Err(_))) && ui.button("Start over").clicked() {
                    start_over = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let done = matches!(result, Some(Ok(_)));
                    if ui
                        .add_enabled_ui(done, |ui| ui.button("Save"))
                        .inner
                        .clicked()
                    {
                        save = true;
                    }
                    if ui.button("Close").clicked() {
                        close = true;
                    }
                });
            });
        });
        if modal.should_close() || close {
            // Cancel: nothing is saved, and the device reads as it reports.
            self.spnav_wizard = None;
            return;
        }
        let Some(session) = self.spnav_wizard.as_mut() else {
            return;
        };
        session.set_dead_zone_share(dead_zone_percent / 100.0);
        // Save takes the calibration out first, ending the session's borrow,
        // so the save can run through the whole app (write the file, close
        // the session) while the rest of the actions drive the session.
        let recorded = if save { session.save() } else { None };
        if let Some(calibration) = recorded {
            self.save_spnav_calibration(calibration);
        } else if let Some(kind) = chosen {
            session.choose(kind);
        } else if start_over {
            // A new recording of the same kind; the dead zone set so far stays.
            let kind = session.kind();
            session.choose(kind);
        } else if skip {
            session.skip();
        } else if back {
            session.back();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use solidcraft_space_mouse::{FULL_SCALE, NO_SOURCE, STEPS};

    /// A sample from raw axes, as the device reports them.
    fn sample(raw: [i16; 6]) -> Sample {
        Sample {
            x: i32::from(raw[0]),
            y: i32::from(raw[1]),
            z: i32::from(raw[2]),
            rx: i32::from(raw[3]),
            ry: i32::from(raw[4]),
            rz: i32::from(raw[5]),
        }
    }

    /// Feeds `reading` for `seconds`, a frame every 20 ms, as a device that
    /// keeps reporting would.
    fn hold(session: &mut Session, reading: [i16; 6], seconds: f64) {
        for _ in 0..(seconds / 0.02).round() as usize {
            session.feed(sample(reading), 0.02, true);
        }
    }

    /// The cap jittering at rest: two readings either side of zero.
    const STILL: [i16; 6] = [-3, 2, 0, 1, -2, 0];
    const STILL_ALT: [i16; 6] = [3, -2, 0, -1, 2, 0];

    /// Twelve synthetic motions, one canonical axis each at ±300 with a
    /// little cross-talk on the next axis, in [`STEPS`] order.
    fn motions() -> [[i16; 6]; 12] {
        std::array::from_fn(|index| {
            let axis = index / 2;
            let value = if index % 2 == 0 { 300 } else { -300 };
            let mut reading = [0; 6];
            reading[axis] = value;
            reading[(axis + 1) % 6] = value / 10;
            reading
        })
    }

    /// The rest and touch stages of a cap: the cap still, then a hand
    /// resting on it without pushing.
    fn rest_then_touch(session: &mut Session) {
        for _ in 0..105 {
            hold(session, STILL, 0.02);
            hold(session, STILL_ALT, 0.02);
        }
        assert_eq!(session.stage(), Stage::Step(0));
    }

    /// #228: the wizard walks SolidCraft's sequence — the kind, rest, the
    /// hand on the cap, then each of the twelve motions held out and let
    /// go — by itself, and ends with the calibration the recording gives.
    #[test]
    fn the_wizard_walks_its_steps_and_ends_with_the_calibration() {
        let mut session = Session::start();
        assert_eq!(
            session.stage(),
            Stage::Choose,
            "nothing is recorded before the kind is picked"
        );
        session.choose(Kind::ReturnToCenter);
        assert_eq!(session.stage(), Stage::Rest);
        rest_then_touch(&mut session);
        for (index, reading) in motions().into_iter().enumerate() {
            assert_eq!(session.stage(), Stage::Step(index), "step {index}");
            hold(&mut session, reading, 0.5);
            assert_eq!(session.progress(), 1.0, "held out for the whole step");
            hold(&mut session, STILL, 0.1);
        }
        assert_eq!(session.stage(), Stage::Done);
        let calibration = session.save().expect("a calibration to save");
        assert!(
            calibration
                .axes
                .iter()
                .enumerate()
                .all(|(axis, axis_calibration)| axis_calibration.source == axis
                    && !axis_calibration.reversed),
            "{calibration:?}"
        );
        assert!(calibration.is_usable());
    }

    /// #228: a trackball is asked only for the motions it has — no touch
    /// stage, eight steps — and its calibration records the two it lacks as
    /// absent.
    #[test]
    fn a_trackball_is_asked_only_for_the_motions_it_has() {
        let mut session = Session::start();
        session.choose(Kind::Trackball);
        // A ball rests at exactly zero: 1.6 s of stillness ends the rest.
        for _ in 0..80 {
            hold(&mut session, [0; 6], 0.02);
        }
        assert_eq!(
            session.stage(),
            Stage::Step(0),
            "a trackball has no touch stage"
        );
        assert_eq!(session.counter(), (1, 8));
        // The eight asked motions as strokes with pauses: roll right and
        // left, roll towards you and away, the scroll ring both ways, the
        // spin both ways.
        let strokes: [([i16; 6], usize); 8] = [
            ([40, 3, 0, 0, 0, 0], 0),
            ([-40, -2, 0, 0, 0, 0], 1),
            ([2, 40, 0, 0, 0, 0], 2),
            ([-3, -40, 0, 0, 0, 0], 3),
            ([0, 0, 1, 0, 0, 0], 4),
            ([0, 0, -1, 0, 0, 0], 5),
            ([0, 0, 0, 0, 0, 30], 10),
            ([0, 0, 0, 0, 0, -30], 11),
        ];
        for (reading, index) in strokes {
            assert_eq!(session.stage(), Stage::Step(index));
            for _ in 0..20 {
                if session.stage() != Stage::Step(index) {
                    break;
                }
                hold(&mut session, reading, 0.14);
                hold(&mut session, [0; 6], 0.1);
            }
        }
        assert_eq!(session.stage(), Stage::Done);
        let calibration = session.save().expect("a calibration to save");
        assert_eq!(calibration.kind, Kind::Trackball);
        assert_eq!(
            (calibration.axes[3].source, calibration.axes[4].source),
            (NO_SOURCE, NO_SOURCE),
            "a trackball has nothing to tilt"
        );
        assert!(calibration.is_usable());
    }

    /// #228: the dead zone is adjustable before saving, and the share set
    /// here goes with the saved calibration: a reading inside it reads as no
    /// motion where share 0 would move, and full deflection still reads full
    /// scale.
    #[test]
    fn the_dead_zone_can_be_adjusted_before_saving() {
        let walk = |share: f32| {
            let mut session = Session::start();
            session.choose(Kind::ReturnToCenter);
            rest_then_touch(&mut session);
            session.set_dead_zone_share(share);
            for reading in motions() {
                hold(&mut session, reading, 0.5);
                hold(&mut session, STILL, 0.1);
            }
            assert_eq!(session.stage(), Stage::Done);
            session.save().expect("a calibration to save")
        };
        let plain = walk(0.0);
        let widened = walk(0.2);
        assert_eq!(widened.dead_zone_share, 0.2);
        // A modest push: the wider dead zone reads less of it.
        let modest = [80, 0, 0, 0, 0, 0];
        assert!(
            widened.apply(modest)[0] < plain.apply(modest)[0],
            "the wider dead zone reads less: {:?} vs {:?}",
            widened.apply(modest),
            plain.apply(modest)
        );
        // Full deflection still reaches full scale with the dead zone on:
        // the travel past it stretches back to full scale.
        let axis = widened.axes[0];
        let full_deflection = [axis.rest.saturating_add(axis.full[1] as i16), 0, 0, 0, 0, 0];
        assert_eq!(
            widened.apply(full_deflection)[0],
            FULL_SCALE,
            "full deflection reads full scale past the dead zone: {widened:?}"
        );
    }

    /// #228: a motion the device barely makes is reported, not swallowed:
    /// the wizard ends with the problem, and the text shown names it.
    #[test]
    fn an_axis_that_never_responds_is_reported_not_swallowed() {
        let mut session = Session::start();
        session.choose(Kind::ReturnToCenter);
        // A quiet device: exactly still at rest, a hand resting on it, then
        // every motion but the twist pushed far enough to record and the
        // twist barely at all.
        for _ in 0..80 {
            hold(&mut session, [0; 6], 0.02);
        }
        assert_eq!(session.stage(), Stage::Touch);
        for _ in 0..130 {
            hold(&mut session, [1, 0, 0, 0, 0, 0], 0.02);
        }
        assert_eq!(session.stage(), Stage::Step(0));
        let mut readings = motions();
        readings[10] = [0, 0, 0, 0, 0, 10];
        readings[11] = [0, 0, 0, 0, 0, -10];
        for (index, reading) in readings.into_iter().enumerate() {
            assert_eq!(session.stage(), Stage::Step(index), "step {index}");
            hold(&mut session, reading, 0.5);
            hold(&mut session, [0; 6], 0.1);
        }
        assert_eq!(session.stage(), Stage::Done);
        let problem = match session.result() {
            Some(Err(problem)) => problem,
            other => panic!("the problem is reported, not swallowed: {other:?}"),
        };
        assert_eq!(problem, Problem::NoResponse(5));
        assert!(session.save().is_none(), "a failed recording saves nothing");
        let text = problem_text(problem, Kind::ReturnToCenter);
        assert!(text.contains("Rz"), "the text names the motion: {text}");
        // The other problems are named too.
        assert!(!problem_text(Problem::NoRest, Kind::ReturnToCenter).is_empty());
        assert!(
            problem_text(Problem::NotRecorded(STEPS[3]), Kind::ReturnToCenter).contains("Push"),
            "the missing motion is named"
        );
    }
}
/// The device path (#228), driven through the same channel and drain the
/// device thread feeds, with no hardware: what the wizard records is what
/// gets saved for the device, it persists, and it applies to the sample
/// stream at once.
#[cfg(all(test, feature = "gui-tests"))]
mod device_path {
    use super::super::*;
    use super::{Sample, Session};
    use solidcraft_space_mouse::{Kind, Stage};

    /// A sample from raw axes, as the device reports them.
    fn sample(raw: [i16; 6]) -> Sample {
        Sample {
            x: i32::from(raw[0]),
            y: i32::from(raw[1]),
            z: i32::from(raw[2]),
            rx: i32::from(raw[3]),
            ry: i32::from(raw[4]),
            rz: i32::from(raw[5]),
        }
    }

    /// Feeds `reading` for `seconds`, a frame every 20 ms.
    fn hold(session: &mut Session, reading: [i16; 6], seconds: f64) {
        for _ in 0..(seconds / 0.02).round() as usize {
            session.feed(sample(reading), 0.02, true);
        }
    }

    /// The cap jittering at rest: two readings either side of zero.
    const STILL: [i16; 6] = [-3, 2, 0, 1, -2, 0];
    const STILL_ALT: [i16; 6] = [3, -2, 0, -1, 2, 0];

    /// Twelve synthetic motions, one canonical axis each at ±300 with a
    /// little cross-talk, in the crate's step order.
    fn motions() -> [[i16; 6]; 12] {
        std::array::from_fn(|index| {
            let axis = index / 2;
            let value = if index % 2 == 0 { 300 } else { -300 };
            let mut reading = [0; 6];
            reading[axis] = value;
            reading[(axis + 1) % 6] = value / 10;
            reading
        })
    }

    /// A Workspace with the 3D mouse on, fed through a channel instead of a
    /// device, and its preferences on a file so saving is observable.
    fn app_with_device() -> anyhow::Result<(
        Workspace,
        std::sync::mpsc::Sender<spnav::Event>,
        std::path::PathBuf,
    )> {
        let mut app = Workspace::default();
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join("fluidcraft").join(preferences::FILE_NAME);
        app.prefs_store = preferences::Store::File(path.clone());
        let (tx, rx) = spnav::channel();
        app.spnav = Some(spnav::Listener::from_events(rx));
        app.prefs.mouse3d_enabled = true;
        Ok((app, tx, path))
    }

    /// #228: while the wizard is open, the device's RAW readings go to it
    /// and the view stays put — a distinct path from the calibrated sample
    /// stream the running view uses.
    #[test]
    fn while_the_wizard_is_open_the_raw_readings_go_to_it_and_the_view_stays() {
        let ctx = spnav::active_window();
        let (mut app, tx, _path) = app_with_device().unwrap();
        app.start_spnav_calibration();
        tx.send(spnav::Event::Motion(sample([100, 0, 0, 0, 0, 0])))
            .unwrap();
        let (yaw, pitch, pan) = (app.yaw, app.pitch, app.pan);
        app.drain_spnav(&ctx);
        assert_eq!(
            (app.yaw, app.pitch, app.pan),
            (yaw, pitch, pan),
            "the view stays put while calibrating"
        );
        assert_eq!(
            app.spnav_wizard.as_ref().unwrap().reading(),
            [100, 0, 0, 0, 0, 0],
            "the raw reading reaches the wizard for the live display"
        );
    }

    /// #228: what the wizard records is what gets saved for the device that
    /// started it — into the per-device map under the reader's key and
    /// written to the file at once — and it applies to the sample stream at
    /// the next drain with no restart (#227's filter reads the map every
    /// drain): a touch inside the dead zone moves nothing, a push past it
    /// orbits.
    #[test]
    fn the_recorded_calibration_is_saved_for_the_device_and_applies_at_once() -> anyhow::Result<()>
    {
        let ctx = spnav::active_window();
        let (mut app, tx, path) = app_with_device()?;
        app.start_spnav_calibration();
        // Scripted samples, no hardware: the kind, rest, the hand on the
        // cap, then each motion held out and let go.
        {
            let session = app.spnav_wizard.as_mut().expect("the wizard is open");
            session.choose(Kind::ReturnToCenter);
            for _ in 0..105 {
                hold(session, STILL, 0.02);
                hold(session, STILL_ALT, 0.02);
            }
            for reading in motions() {
                hold(session, reading, 0.5);
                hold(session, STILL, 0.1);
            }
        }
        assert_eq!(
            app.spnav_wizard.as_ref().map(Session::stage),
            Some(Stage::Done)
        );
        let calibration = app
            .spnav_wizard
            .as_ref()
            .unwrap()
            .save()
            .expect("a calibration to save");
        app.save_spnav_calibration(calibration);
        assert!(app.spnav_wizard.is_none(), "saving closes the wizard");

        // Saved for the device that started it, under the reader's key...
        let saved = app
            .prefs
            .spnav_calibrations
            .get(spnav::DEVICE_KEY)
            .copied()
            .expect("saved for the device");
        assert_eq!(saved, calibration);
        // ...and written to the file at once: it survives a restart.
        let (reloaded, notice, _) = preferences::load(&path);
        assert_eq!(notice, None, "saving announces nothing wrong");
        assert_eq!(
            reloaded.spnav_calibrations.get(spnav::DEVICE_KEY),
            Some(&calibration)
        );

        // Applied to the sample stream at the next drain, with no restart:
        // a touch inside the dead zone reads as no motion...
        tx.send(spnav::Event::Motion(sample([2, 0, 0, 0, 0, 0])))
            .unwrap();
        let pitch = app.pitch;
        app.drain_spnav(&ctx);
        assert_eq!(app.pitch, pitch, "the dead zone drops a touch at rest");
        // ...while a push past it orbits, through the calibrated path.
        tx.send(spnav::Event::Motion(sample([0, 0, 0, 300, 0, 0])))
            .unwrap();
        app.drain_spnav(&ctx);
        assert!(app.pitch != pitch, "a push past the dead zone orbits");
        Ok(())
    }

    /// #228: closing the wizard without saving records nothing — the
    /// device keeps reading as it reports, and no calibration is written.
    #[test]
    fn closing_the_wizard_without_saving_records_nothing() -> anyhow::Result<()> {
        let (mut app, _tx, path) = app_with_device()?;
        app.start_spnav_calibration();
        {
            let session = app.spnav_wizard.as_mut().expect("the wizard is open");
            session.choose(Kind::ReturnToCenter);
            for _ in 0..10 {
                hold(session, STILL, 0.02);
            }
        }
        // Close, as the dialog's × or Escape does: the session goes away.
        app.spnav_wizard = None;
        assert!(app.prefs.spnav_calibrations.is_empty());
        let (reloaded, _, _) = preferences::load(&path);
        assert!(
            reloaded.spnav_calibrations.is_empty(),
            "nothing was written"
        );
        Ok(())
    }

    /// #259: the wizard records nothing while another window is active, and
    /// a push held when the window was left does not go on recording itself
    /// on return, as its release was never seen.
    #[test]
    fn the_wizard_records_nothing_while_another_window_is_active() {
        let ctx = spnav::active_window();
        let (mut app, tx, _path) = app_with_device().unwrap();
        app.start_spnav_calibration();
        let session = app.spnav_wizard.as_mut().unwrap();
        session.choose(Kind::ReturnToCenter);
        for _ in 0..105 {
            hold(session, STILL, 0.02);
            hold(session, STILL_ALT, 0.02);
        }
        assert_eq!(session.stage(), Stage::Step(0));
        // Half of the first motion, then the window is left.
        hold(session, motions()[0], 0.2);
        let (progress, reading) = (session.progress(), session.reading());
        assert!(progress > 0.0 && progress < 1.0, "{progress}");
        spnav::window_frame(&ctx, false, true);
        app.drain_spnav(&ctx);
        for _ in 0..50 {
            tx.send(spnav::Event::Motion(sample(motions()[0]))).unwrap();
            spnav::window_frame(&ctx, false, false);
            app.drain_spnav(&ctx);
        }
        let session = app.spnav_wizard.as_ref().unwrap();
        assert_eq!(session.stage(), Stage::Step(0));
        assert_eq!(session.progress(), progress, "nothing was recorded");
        // Back, with no report from the cap: it is at rest.
        spnav::window_frame(&ctx, true, true);
        app.drain_spnav(&ctx);
        spnav::window_frame(&ctx, true, false);
        app.drain_spnav(&ctx);
        let session = app.spnav_wizard.as_ref().unwrap();
        assert_ne!(session.reading(), reading, "the old push is gone");
        assert!([STILL, STILL_ALT].contains(&session.reading()));
    }

    /// #259 review: a cap that settles off its rest after a step is still
    /// untouched when the window is active again: its jitter there does not
    /// record the next motion.
    #[test]
    fn a_cap_settled_off_rest_stays_untouched_after_the_window_was_left() {
        let mut session = Session::start();
        session.choose(Kind::ReturnToCenter);
        for _ in 0..105 {
            hold(&mut session, STILL, 0.02);
            hold(&mut session, STILL_ALT, 0.02);
        }
        hold(&mut session, motions()[0], 0.5);
        let settled = [40, 0, 0, 0, 0, 0];
        hold(&mut session, settled, 1.0);
        assert_eq!(session.stage(), Stage::Step(1));
        session.forget_push();
        assert_eq!(session.reading(), settled);
        session.feed(sample(session.reading()), 0.02, false);
        for x in [40, 41, 40, 41].repeat(20) {
            hold(&mut session, [x, 0, 0, 0, 0, 0], 0.02);
        }
        assert_eq!((session.stage(), session.progress()), (Stage::Step(1), 0.0));
    }

    /// #228: the dialog asks the kind first, in the app's own words, and
    /// the Preferences → 3D mouse page offers Calibrate… beside the state
    /// of the device's calibration.
    #[test]
    fn the_dialog_asks_the_kind_and_the_page_offers_calibration() {
        let ctx = crate::stage_layout_tests::context();
        let mut app = Workspace::default();
        // The page: the action, and the state of the saved calibration.
        // The window settles into the tree over a few frames, as the
        // preferences tests' `until` does.
        app.open_preferences_at(preferences::PAGE_MOUSE3D_FOR_TESTS);
        let mut names = Vec::new();
        for _ in 0..4 {
            names = crate::stage_layout_tests::labels(crate::stage_layout_tests::frame_at(
                &mut app,
                &ctx,
                crate::stage_layout_tests::SIZES[0],
                vec![],
            ));
            if names.iter().any(|n| n == "Calibrate…") {
                break;
            }
        }
        assert!(names.iter().any(|n| n == "Calibrate…"), "{names:?}");
        assert!(
            names.iter().any(|n| n.starts_with("Not calibrated")),
            "the state of the device is said: {names:?}"
        );
        // The dialog: the kind question, as SolidCraft's wizard asks it first.
        app.start_spnav_calibration();
        let mut names = Vec::new();
        for _ in 0..4 {
            names = crate::stage_layout_tests::labels(crate::stage_layout_tests::frame_at(
                &mut app,
                &ctx,
                crate::stage_layout_tests::SIZES[0],
                vec![],
            ));
            if names.iter().any(|n| n == "What kind of device is it?") {
                break;
            }
        }
        assert!(
            names.iter().any(|n| n == "Calibrate the 3D mouse"),
            "{names:?}"
        );
        assert!(
            names.iter().any(|n| n == "What kind of device is it?"),
            "{names:?}"
        );
        assert!(
            names.iter().any(|n| n == "Returns to center")
                && names.iter().any(|n| n == "Trackball"),
            "both kinds are offered: {names:?}"
        );
    }

    /// #228 + #229: a modifier press or release that happens while the
    /// wizard is open is not lost — the held state tracks the button
    /// inside the wizard too, so closing it leaves no stale swap behind,
    /// and Fit does not run while the view stays put.
    #[test]
    fn a_modifier_press_or_release_inside_the_wizard_is_not_lost() {
        let ctx = spnav::active_window();
        let (mut app, tx, _path) = app_with_device().unwrap();
        let button = app.prefs.mouse3d_modifier_button;

        // Held before the wizard opens, as if the user pressed it first.
        tx.send(spnav::Event::Button { button, down: true })
            .unwrap();
        app.drain_spnav(&ctx);
        assert!(app.spnav_modifier_held, "the press is held");

        // The wizard opens; the button is released inside it.
        app.start_spnav_calibration();
        tx.send(spnav::Event::Button {
            button,
            down: false,
        })
        .unwrap();
        app.drain_spnav(&ctx);
        assert!(
            !app.spnav_modifier_held,
            "a release inside the wizard is not lost"
        );

        // The wizard closes: no stale swap — rotation orbits by the
        // default mapping at once.
        app.spnav_wizard = None;
        tx.send(spnav::Event::Motion(sample([0, 0, 0, 0, 100, 0])))
            .unwrap();
        let yaw = app.yaw;
        app.drain_spnav(&ctx);
        assert!(
            app.yaw != yaw,
            "rotation orbits again once the wizard is closed"
        );

        // With Fit on press, a press inside the wizard does not fit the
        // view (it stays put while recording); the press is still held,
        // matching the button that is physically down.
        app.prefs.mouse3d_modifier = preferences::Mouse3dModifier::FitOnPress;
        app.start_spnav_calibration();
        let (yaw, pitch, zoom, pan) = (app.yaw, app.pitch, app.zoom, app.pan);
        tx.send(spnav::Event::Button { button, down: true })
            .unwrap();
        app.drain_spnav(&ctx);
        assert!(app.spnav_modifier_held, "a press inside the wizard is held");
        assert_eq!(
            (app.yaw, app.pitch, app.zoom, app.pan),
            (yaw, pitch, zoom, pan),
            "the view stays put: Fit does not run while the wizard is open"
        );

        // Its release is not lost either.
        tx.send(spnav::Event::Button {
            button,
            down: false,
        })
        .unwrap();
        app.drain_spnav(&ctx);
        assert!(
            !app.spnav_modifier_held,
            "and its release is not lost either"
        );
    }

    /// #228: with the 3D mouse off, Calibrate… is unavailable and says
    /// why — the wizard reads the device through the listener, so with it
    /// off the dialog would never receive a reading and would sit frozen
    /// at its first stage.
    #[test]
    fn calibrate_is_unavailable_while_the_device_is_off() {
        let ctx = crate::stage_layout_tests::context();
        let mut app = Workspace::default();
        app.prefs.mouse3d_enabled = false;
        app.open_preferences_at(preferences::PAGE_MOUSE3D_FOR_TESTS);
        // The window settles into the tree over a few frames, as the
        // preferences tests' `until` does.
        let mut names = Vec::new();
        let mut disabled = None;
        for _ in 0..4 {
            let output = crate::stage_layout_tests::frame_at(
                &mut app,
                &ctx,
                crate::stage_layout_tests::SIZES[0],
                vec![],
            );
            let tree = output.platform_output.accesskit_update.unwrap();
            // A label's text is its value; its text runs repeat it in pieces.
            names = tree
                .nodes
                .iter()
                .filter(|(_, n)| n.role() != egui::accesskit::Role::TextRun)
                .filter_map(|(_, n)| n.label().or(n.value()).map(str::to_owned))
                .collect();
            disabled = tree
                .nodes
                .iter()
                .find(|(_, n)| n.label() == Some("Calibrate…"))
                .map(|(_, n)| n.is_disabled());
            if disabled.is_some() {
                break;
            }
        }
        assert_eq!(
            disabled,
            Some(true),
            "Calibrate… is unavailable while the 3D mouse is off"
        );
        assert!(
            names.iter().any(|n| n.contains("Turn on the 3D mouse")),
            "and it says why: {names:?}"
        );
    }
}
