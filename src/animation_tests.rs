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
