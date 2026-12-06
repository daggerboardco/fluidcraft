//! Animation of saved times (#137, #139): which saved times become frames
//! and how much memory they need. Pure functions; the Results view reads the
//! frames and plays them.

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
    // The nearest saved time to `target` in `inside`; a tie goes to the earlier.
    let nearest = |target: f64| -> usize {
        let after = inside.partition_point(|t| *t < target);
        match after {
            0 => 0,
            n if n == inside.len() => n - 1,
            n if target - inside[n - 1] <= inside[n] - target + eps * 1e-3 => n - 1,
            n => n,
        }
    };
    let mut frames = Vec::new();
    let mut k = 0.0_f64;
    loop {
        let target = start + k * step;
        if target > end + eps {
            break;
        }
        let i = nearest(target);
        if frames.last() != Some(&(first + i)) {
            frames.push(first + i);
        }
        if i + 1 == inside.len() {
            break;
        }
        // Skip the multiples that still pick saved time i: the next one
        // past the midpoint to the next saved time.
        let mid = 0.5 * (inside[i] + inside[i + 1]);
        let next = ((mid - start) / step).floor();
        k = if next > k { next } else { k + 1.0 };
        if start + k * step <= mid {
            k += 1.0;
        }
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

#[cfg(test)]
#[path = "animation_tests.rs"]
mod tests;
