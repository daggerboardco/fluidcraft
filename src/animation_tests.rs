use super::*;

/// Saved times 0, 0.1, … 0.9 (ten, evenly spaced).
fn even() -> Vec<f64> {
    (0..10).map(|i| i as f64 / 10.0).collect()
}

#[test]
fn presets_pick_every_first_second_or_fourth_saved_time() {
    let uneven = [0.0, 0.05, 0.2, 0.25, 0.7, 1.0, 1.1];
    let cases: [(&[f64], Resolution, &[usize]); 9] = [
        (&even(), Resolution::High, &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]),
        (&even(), Resolution::Medium, &[0, 2, 4, 6, 8]),
        (&even(), Resolution::Low, &[0, 4, 8]),
        // Uneven saved times: by position, not by time.
        (&uneven, Resolution::Medium, &[0, 2, 4, 6]),
        (&uneven, Resolution::Low, &[0, 4]),
        // Two saved times only: never fewer than two frames.
        (&[1.0, 2.0], Resolution::High, &[0, 1]),
        (&[1.0, 2.0], Resolution::Medium, &[0, 1]),
        (&[1.0, 2.0], Resolution::Low, &[0, 1]),
        // Three with Low: the first, and the last so there are two.
        (&[1.0, 2.0, 3.0], Resolution::Low, &[0, 2]),
    ];
    for (times, resolution, expected) in cases {
        assert_eq!(
            preset(times, resolution),
            expected,
            "{times:?} {resolution:?}"
        );
    }
    assert_eq!(Resolution::default(), Resolution::Medium);
    assert_eq!(preset(&[], Resolution::High), Vec::<usize>::new());
    assert_eq!(preset(&[3.0], Resolution::High), vec![0]);
}

#[test]
fn a_time_step_picks_the_nearest_saved_time_for_each_multiple_without_repeats() {
    let uneven = [0.0, 0.05, 0.2, 0.25, 0.7, 1.0, 1.1];
    #[allow(clippy::type_complexity)]
    let cases: [(&[f64], f64, f64, f64, &[usize]); 9] = [
        // A step that is a multiple of the saving interval.
        (&even(), 0.0, 0.9, 0.2, &[0, 2, 4, 6, 8]),
        // A step between saved times: nearest ones (0, 0.3, 0.6 → 0.6 is
        // 0.6; 0.15 → 0.1 or 0.2, a tie goes to the earlier).
        (&even(), 0.0, 0.9, 0.15, &[0, 1, 3, 4, 6, 7, 9]),
        // Start and end at the edges, and inside.
        (&even(), 0.0, 0.9, 0.1, &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]),
        (&even(), 0.3, 0.6, 0.1, &[3, 4, 5, 6]),
        // Start and end between saved times: only times inside them.
        (&even(), 0.25, 0.65, 0.1, &[3, 4, 5, 6]),
        // Uneven saved times: 0, 0.3 → 0.25, 0.6 → 0.7, 0.9 → 1.0 (0.9 is
        // 0.2 from 0.7 and 0.1 from 1.0).
        (&uneven, 0.0, 1.1, 0.3, &[0, 3, 4, 5]),
        // A step finer than the saving: each saved time once.
        (&uneven, 0.0, 1.1, 0.01, &[0, 1, 2, 3, 4, 5, 6]),
        // Two frames only.
        (&[1.0, 2.0], 1.0, 2.0, 1.0, &[0, 1]),
        // A step larger than the span: the start only.
        (&even(), 0.0, 0.9, 5.0, &[0]),
    ];
    for (times, start, end, step, expected) in cases {
        assert_eq!(
            by_step(times, start, end, step),
            expected,
            "{times:?} from {start} to {end} by {step}"
        );
    }
    // Nothing sensible to pick from.
    assert!(by_step(&even(), 0.0, 0.9, 0.0).is_empty());
    assert!(by_step(&even(), 0.0, 0.9, -1.0).is_empty());
    assert!(by_step(&even(), 0.0, 0.9, f64::NAN).is_empty());
    assert!(by_step(&even(), 0.6, 0.3, 0.1).is_empty());
    assert!(by_step(&even(), 2.0, 3.0, 0.1).is_empty());
    // A tiny step over a long run stays quick: one pick per saved time.
    let many: Vec<f64> = (0..4000).map(|i| i as f64).collect();
    assert_eq!(by_step(&many, 0.0, 3999.0, 1e-9).len(), 4000);
}

#[test]
fn advanced_starts_from_what_the_preset_gives() {
    let times = even();
    let advanced = Advanced::from_frames(&times, &preset(&times, Resolution::Medium));
    assert_eq!(advanced.start, 0.0);
    assert!((advanced.end - 0.8).abs() < 1e-12, "{advanced:?}");
    assert!((advanced.step - 0.2).abs() < 1e-12, "{advanced:?}");
    // The prefilled step gives the preset's frames back.
    assert_eq!(
        by_step(&times, advanced.start, advanced.end, advanced.step),
        preset(&times, Resolution::Medium)
    );
}

#[test]
fn the_steps_given_are_the_spacing_of_the_chosen_saved_times() {
    let times = even();
    let near = |a: f64, b: f64| (a - b).abs() < 1e-12;
    let [lo, hi] = steps_given(&times, &[0, 2, 4]).unwrap();
    assert!(near(lo, 0.2) && near(hi, 0.2));
    let [lo, hi] = steps_given(&times, &[0, 1, 3, 4]).unwrap();
    assert!(near(lo, 0.1) && near(hi, 0.2));
    assert_eq!(steps_given(&times, &[3]), None);
    assert_eq!(steps_given(&times, &[]), None);
}

#[test]
fn memory_is_frames_times_cells_times_bytes_per_value_plus_the_mesh() {
    let cases: [(usize, usize, u64, u64); 4] = [
        (12, 1000, 0, 12 * 1000 * BYTES_PER_VALUE),
        (12, 1000, 5000, 12 * 1000 * BYTES_PER_VALUE + 5000),
        (2, 8, 100, 2 * 8 * BYTES_PER_VALUE + 100),
        (0, 1000, 100, 100),
    ];
    for (frames, cells, mesh, expected) in cases {
        assert_eq!(memory_needed(frames, cells, mesh), expected);
    }
    assert_eq!(BYTES_PER_VALUE, std::mem::size_of::<f64>() as u64);
    // Never wraps.
    assert_eq!(memory_needed(usize::MAX, usize::MAX, 1), u64::MAX);
}

#[test]
fn more_than_a_third_of_the_available_memory_is_over_the_limit() {
    let cases: [(u64, u64, bool); 6] = [
        (100, 300, false),
        // Exactly at the third: not over.
        (1000, 3000, false),
        (1001, 3000, true),
        (1, 3, false),
        (2, 3, true),
        (0, 0, false),
    ];
    for (needed, available, over) in cases {
        assert_eq!(
            over_limit(needed, available),
            over,
            "{needed} of {available}"
        );
    }
    assert_eq!(memory_limit(3000), 1000);
    assert!(!over_limit(u64::MAX / 3, u64::MAX));
}

fn at(index: usize) -> Playhead {
    Playhead {
        index,
        forward: true,
    }
}

#[test]
fn playback_goes_forward_one_frame_and_stops_on_the_last_with_repeat_off() {
    // (frame shown, frames, the next one: None where playback stops)
    let cases: [(usize, usize, Option<usize>); 6] = [
        (0, 5, Some(1)),
        (3, 5, Some(4)),
        (4, 5, None),
        // Two frames only.
        (0, 2, Some(1)),
        (1, 2, None),
        // Out of range (frames freed under it): stops.
        (7, 5, None),
    ];
    for (index, count, expected) in cases {
        assert_eq!(
            next(at(index), count, Repeat::Off),
            expected.map(at),
            "{index} of {count}"
        );
    }
    assert_eq!(next(at(0), 0, Repeat::Off), None);
    assert_eq!(Repeat::default(), Repeat::Off);
}

#[test]
fn play_starts_where_it_is_or_from_the_first_frame_after_the_last() {
    let cases: [(usize, usize, usize); 5] = [
        (0, 5, 0),
        (2, 5, 2),
        // On the last frame with repeat off: again from the first.
        (4, 5, 0),
        (1, 2, 0),
        (0, 2, 0),
    ];
    for (index, count, expected) in cases {
        assert_eq!(
            play_from(at(index), count, Repeat::Off),
            at(expected),
            "{index} of {count}"
        );
    }
}

#[test]
fn one_pass_lists_the_frames_in_playing_order_without_a_clock() {
    let cases: [(usize, &[usize]); 4] = [(0, &[]), (1, &[0]), (2, &[0, 1]), (5, &[0, 1, 2, 3, 4])];
    for (count, expected) in cases {
        assert_eq!(one_pass(count, Repeat::Off), expected, "{count}");
    }
}

#[test]
fn the_clock_advances_on_wall_clock_time_and_holds_until_the_cut_is_ready() {
    // 4 frames per second: a frame every 0.25 s. (due, now, ready, tick)
    let cases: [(f64, f64, bool, Tick); 8] = [
        // Not due yet: wait the rest of the period, ready or not.
        (10.25, 10.0, true, Tick::Wait(0.25)),
        (10.25, 10.2, false, Tick::Wait(0.05)),
        // Due: one frame, the next due one period after this one was,
        // so a late frame keeps the beat.
        (10.25, 10.25, true, Tick::Advance { due: 10.5 }),
        (10.25, 10.3, true, Tick::Advance { due: 10.5 }),
        // More than a period late (a slow frame, or a held one): one
        // frame only, never a burst, the next a full period from now.
        (10.25, 10.5, true, Tick::Advance { due: 10.75 }),
        (10.25, 13.0, true, Tick::Advance { due: 13.25 }),
        // Due but the cut for the current Planes is not ready: hold.
        (10.25, 10.3, false, Tick::Hold),
        (10.25, 13.0, false, Tick::Hold),
    ];
    for (due, now, ready, expected) in cases {
        let got = tick(due, now, 4, ready);
        match (got, expected) {
            (Tick::Wait(a), Tick::Wait(b))
            | (Tick::Advance { due: a }, Tick::Advance { due: b }) => {
                assert!((a - b).abs() < 1e-9, "{due} {now} {ready}: {got:?}")
            }
            _ => assert_eq!(got, expected, "{due} {now} {ready}"),
        }
    }
    assert!((period(12) - 1.0 / 12.0).abs() < 1e-12);
    assert!((period(60) - 1.0 / 60.0).abs() < 1e-12);
    // Never a zero period.
    assert_eq!(period(0), 1.0);
}
