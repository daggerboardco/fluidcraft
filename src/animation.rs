//! Animation of saved times (#137, #139, #141): which saved times become
//! frames, how much memory they need, and the order and pace they play in.
//! Pure functions; the Results view reads the frames and plays them.

/// How many of the saved times a preset shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Resolution {
    /// Every saved time.
    High,
    /// Every 2nd saved time (the default).
    #[default]
    Medium,
    /// Every 4th saved time.
    Low,
}

impl Resolution {
    /// High, Medium, Low: the slider's order.
    pub const ALL: [Resolution; 3] = [Resolution::High, Resolution::Medium, Resolution::Low];

    /// Every how many saved times a frame is taken.
    pub fn every(self) -> usize {
        match self {
            Resolution::High => 1,
            Resolution::Medium => 2,
            Resolution::Low => 4,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Resolution::High => "High",
            Resolution::Medium => "Medium",
            Resolution::Low => "Low",
        }
    }

    /// What the preset shows, in words.
    pub fn description(self) -> &'static str {
        match self {
            Resolution::High => "every saved time",
            Resolution::Medium => "every 2nd saved time",
            Resolution::Low => "every 4th saved time",
        }
    }
}

/// The frames a preset gives: the indices of every 1st, 2nd or 4th of the
/// sorted saved `times`, from the first. With two saved times or more there
/// are always two frames at least: the last is added when the preset would
/// leave one.
pub fn preset(times: &[f64], resolution: Resolution) -> Vec<usize> {
    let mut frames: Vec<usize> = (0..times.len()).step_by(resolution.every()).collect();
    if frames.len() == 1 && times.len() >= 2 {
        frames.push(times.len() - 1);
    }
    frames
}

/// The frames an Advanced time step gives: for each multiple of `step` from
/// `start` up to `end`, the nearest of the sorted saved `times` between
/// `start` and `end` (a tie goes to the earlier), each saved time once.
/// Empty when the step is not above 0, the range is reversed or holds no
/// saved time.
pub fn by_step(times: &[f64], start: f64, end: f64, step: f64) -> Vec<usize> {
    if !(step.is_finite() && step > 0.0 && start.is_finite() && end.is_finite() && start <= end) {
        return Vec::new();
    }
    // Times compared as typed: 0.1 × 3 is 0.30000000000000004.
    let eps = 1e-9 * start.abs().max(end.abs()).max(1.0);
    let first = times.partition_point(|t| *t < start - eps);
    let last = times.partition_point(|t| *t <= end + eps);
    if first >= last {
        return Vec::new();
    }
    let inside = &times[first..last];
    // Within `tie` of halfway between two saved times is halfway.
    let tie = eps * 1e-3;
    // The nearest saved time to `target` in `inside`; a tie goes to the earlier.
    let nearest = |target: f64| -> usize {
        let after = inside.partition_point(|t| *t < target);
        match after {
            0 => 0,
            n if n == inside.len() => n - 1,
            n if target - inside[n - 1] <= inside[n] - target + tie => n - 1,
            n => n,
        }
    };
    // The multiples are start + k × step for k up to `multiples`.
    let multiples = ((end + eps - start) / step).floor() as u64;
    let mut frames = Vec::new();
    let mut k = 0_u64;
    // One pass per frame, each a later saved time than the last: at most
    // one per saved time, so the loop ends whatever the numbers.
    for _ in 0..inside.len() {
        if k > multiples {
            break;
        }
        let i = nearest(start + k as f64 * step);
        if frames.last() != Some(&(first + i)) {
            frames.push(first + i);
        }
        if i + 1 == inside.len() {
            break;
        }
        // The multiples up to the tie point between saved times i and
        // i + 1 still pick i: the next frame is the first one past it.
        let tie_point = 0.5 * (inside[i] + inside[i + 1] + tie);
        k = (((tie_point - start) / step).floor() as u64).saturating_add(1);
    }
    frames
}

/// Advanced's start time, end time and time step (seconds).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Advanced {
    pub start: f64,
    pub end: f64,
    pub step: f64,
}

impl Advanced {
    /// The values a preset's `frames` give: its first and last saved times
    /// and the mean step between them.
    pub fn from_frames(times: &[f64], frames: &[usize]) -> Self {
        let (Some(&a), Some(&b)) = (frames.first(), frames.last()) else {
            return Self {
                start: 0.0,
                end: 0.0,
                step: 0.0,
            };
        };
        let (start, end) = (times[a], times[b]);
        let step = if frames.len() > 1 {
            (end - start) / (frames.len() - 1) as f64
        } else {
            0.0
        };
        Self { start, end, step }
    }
}

/// The smallest and largest step between the chosen saved times; None for
/// fewer than two frames.
pub fn steps_given(times: &[f64], frames: &[usize]) -> Option<[f64; 2]> {
    frames
        .windows(2)
        .map(|w| times[w[1]] - times[w[0]])
        .fold(None, |r: Option<[f64; 2]>, d| {
            Some(r.map_or([d, d], |[lo, hi]| [lo.min(d), hi.max(d)]))
        })
}

/// Bytes kept per cell per frame: one value (a vector result as its
/// magnitude), as the Results view holds it (`f64`).
pub const BYTES_PER_VALUE: u64 = std::mem::size_of::<f64>() as u64;

/// The memory the frames need: frames × cells × bytes per value, plus the
/// shared mesh (`mesh_bytes`), read once for every frame.
pub fn memory_needed(frames: usize, cells: usize, mesh_bytes: u64) -> u64 {
    (frames as u64)
        .saturating_mul(cells as u64)
        .saturating_mul(BYTES_PER_VALUE)
        .saturating_add(mesh_bytes)
}

/// The most the frames may need without a warning: a third of the memory
/// the system reports as available (owner-approved in #137).
pub fn memory_limit(available: u64) -> u64 {
    available / 3
}

/// Whether `needed` is more than a third of `available`.
pub fn over_limit(needed: u64, available: u64) -> bool {
    u128::from(needed) * 3 > u128::from(available)
}

/// What playback does after the last frame, chosen with the Loop button.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Repeat {
    /// Stop on the last frame; Play starts again from the first.
    #[default]
    Off,
    /// After the last frame, the first again.
    Loop,
    /// Forward to the last frame, then backward to the first, and again.
    Bounce,
}

impl Repeat {
    /// The mode after a press of the Loop button: Loop, Bounce, off.
    pub fn cycled(self) -> Self {
        match self {
            Repeat::Off => Repeat::Loop,
            Repeat::Loop => Repeat::Bounce,
            Repeat::Bounce => Repeat::Off,
        }
    }
}

/// Where playback is: the frame shown, and the way the next frame goes
/// (Bounce plays backward too; it turns on arriving at an end, so an end
/// frame is shown once).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Playhead {
    pub index: usize,
    pub forward: bool,
}

impl Playhead {
    /// The first frame, going forward.
    pub fn first() -> Self {
        Self {
            index: 0,
            forward: true,
        }
    }
}

/// The frame played after `at` among `count` frames; None where playback
/// stops (the last frame with repeat Off, fewer than two frames, or `at`
/// out of range).
pub fn next(at: Playhead, count: usize, repeat: Repeat) -> Option<Playhead> {
    if count < 2 || at.index >= count {
        return None;
    }
    let last = count - 1;
    match repeat {
        Repeat::Off => {
            let index = at.index.checked_add(1).filter(|i| *i < count)?;
            Some(Playhead { index, ..at })
        }
        Repeat::Loop => Some(Playhead {
            index: if at.index == last { 0 } else { at.index + 1 },
            forward: true,
        }),
        Repeat::Bounce => {
            // Away from an end even when stepped onto it going the other way.
            let forward = at.index == 0 || (at.index != last && at.forward);
            let index = if forward { at.index + 1 } else { at.index - 1 };
            Some(Playhead {
                index,
                forward: index == 0 || (index != last && forward),
            })
        }
    }
}

/// Where Play starts from `at`: the frame shown, or the first again where
/// playback has stopped at the end.
pub fn play_from(at: Playhead, count: usize, repeat: Repeat) -> Playhead {
    if next(at, count, repeat).is_some() {
        at
    } else {
        Playhead::first()
    }
}

/// The frames of one pass, in playing order from the first: what playback
/// shows before it stops or the first frame comes round again, without a
/// clock (an export, #143, records these). Played over and over, a Bounce
/// pass (0 1 2 1) repeats seamlessly.
pub fn one_pass(count: usize, repeat: Repeat) -> Vec<usize> {
    if count == 0 {
        return Vec::new();
    }
    std::iter::once(0)
        .chain(
            std::iter::successors(next(Playhead::first(), count, repeat), |at| {
                next(*at, count, repeat)
            })
            .take_while(|at| *at != Playhead::first())
            // A pass is never longer than a Bounce's 2 × count - 2 frames:
            // a bound so a wrong `next` can never make an endless export.
            .take(2 * count)
            .map(|at| at.index),
        )
        .collect()
}

/// Seconds a frame is shown at `fps` frames per second (at least 1 fps).
pub fn period(fps: u32) -> f64 {
    1.0 / f64::from(fps.max(1))
}

/// What the playback clock does now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tick {
    /// The frame shown is not due to give way yet: look again in this
    /// many seconds.
    Wait(f64),
    /// Due, but the cut for the current Planes is not ready: the frame
    /// stays until it is, so a frame never mixes times.
    Hold,
    /// Show the next frame; the one after it is due at `due`.
    Advance { due: f64 },
}

/// The playback clock, on wall-clock seconds: the frame shown gives way at
/// `due` if the cuts for the current Planes are `ready`. One frame at a
/// time: a late frame keeps the beat, one more than a period late (a slow
/// draw or a held cut) restarts it, so no frame is ever skipped or rushed.
pub fn tick(due: f64, now: f64, fps: u32, ready: bool) -> Tick {
    let period = period(fps);
    if now < due {
        Tick::Wait(due - now)
    } else if !ready {
        Tick::Hold
    } else if due + period > now {
        Tick::Advance { due: due + period }
    } else {
        Tick::Advance { due: now + period }
    }
}

#[cfg(test)]
#[path = "animation_tests.rs"]
mod tests;
