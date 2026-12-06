use super::*;

#[test]
fn mp4_pictures_have_even_sides_never_smaller_than_sixteen() {
    let cases: [([u32; 2], [u32; 2]); 7] = [
        ([1280, 720], [1280, 720]),
        ([1920, 1080], [1920, 1080]),
        ([913, 457], [912, 456]),
        ([17, 17], [16, 16]),
        ([16, 31], [16, 30]),
        ([15, 1], [16, 16]),
        ([0, 2], [16, 16]),
    ];
    for (given, even) in cases {
        assert_eq!(even_size(given), even, "{given:?}");
    }
}

#[test]
fn frame_times_are_the_frame_number_over_the_frames_per_second() {
    let cases: [(usize, u32, f64); 6] = [
        (0, 12, 0.0),
        (1, 12, 1.0 / 12.0),
        (12, 12, 1.0),
        (7, 7, 1.0),
        (3, 60, 0.05),
        // Zero frames per second is taken as one.
        (2, 0, 2.0),
    ];
    for (index, fps, seconds) in cases {
        let t = frame_time(index, fps);
        assert!((t - seconds).abs() < 1e-12, "{index} at {fps}: {t}");
    }
}

/// One RGBA pixel as YCbCr (BT.709, limited range).
fn one(rgb: [u8; 3]) -> [u8; 3] {
    let p = yuv420_from_rgba(&[rgb[0], rgb[1], rgb[2], 255], [1, 1]);
    [p.y[0], p.u[0], p.v[0]]
}

#[test]
fn colours_become_bt709_limited_range_ycbcr() {
    let cases: [([u8; 3], [u8; 3]); 8] = [
        ([0, 0, 0], [16, 128, 128]),
        ([255, 255, 255], [235, 128, 128]),
        ([255, 0, 0], [63, 102, 240]),
        ([0, 255, 0], [173, 42, 26]),
        ([0, 0, 255], [32, 240, 118]),
        ([128, 128, 128], [126, 128, 128]),
        ([0, 255, 255], [188, 154, 16]),
        ([255, 255, 0], [219, 16, 138]),
    ];
    for (rgb, ycbcr) in cases {
        assert_eq!(one(rgb), ycbcr, "{rgb:?}");
    }
}

#[test]
fn each_pixel_keeps_its_luma_and_four_share_one_chroma() {
    // 4 × 2: a red pair, a blue pair over a white pair, a black pair.
    let (r, b, w, k) = (
        [255, 0, 0, 255],
        [0, 0, 255, 255],
        [255, 255, 255, 255],
        [0, 0, 0, 255],
    );
    let rgba: Vec<u8> = [r, r, b, b, w, w, k, k].concat();
    let p = yuv420_from_rgba(&rgba, [4, 2]);
    assert_eq!((p.width, p.height, p.chroma), (4, 2, [2, 1]));
    assert_eq!(p.y, [63, 63, 32, 32, 235, 235, 16, 16]);
    // Left block: red over white; right block: blue over black.
    let left = [(102.0 + 128.0) / 2.0, (240.0 + 128.0) / 2.0];
    let right = [(240.0 + 128.0) / 2.0, (118.0 + 128.0) / 2.0];
    for (got, want) in [
        (p.u[0], left[0]),
        (p.v[0], left[1]),
        (p.u[1], right[0]),
        (p.v[1], right[1]),
    ] {
        assert!((f64::from(got) - want).abs() <= 1.0, "{got} vs {want}");
    }
}

#[test]
fn odd_sides_round_the_chroma_up_and_repeat_the_last_pixels() {
    // 3 × 1: green, green, blue. The last chroma sample is blue's alone.
    let rgba: Vec<u8> = [[0, 255, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]].concat();
    let p = yuv420_from_rgba(&rgba, [3, 1]);
    assert_eq!(p.chroma, [2, 1]);
    assert_eq!(p.y, [173, 173, 32]);
    assert_eq!(
        (p.u.as_slice(), p.v.as_slice()),
        (&[42, 240][..], &[26, 118][..])
    );
}

#[test]
fn premultiplied_colours_are_drawn_over_black() {
    // Half-transparent white, premultiplied: mid grey.
    let p = yuv420_from_rgba(&[128, 128, 128, 128], [1, 1]);
    assert_eq!([p.y[0], p.u[0], p.v[0]], [126, 128, 128]);
}

/// An OBU: header byte for `kind` with a size field, the size, the payload.
fn obu(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![(kind << 3) | 0b10];
    out.extend(leb128(payload.len()));
    out.extend_from_slice(payload);
    out
}

fn leb128(mut n: usize) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let byte = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            out.push(byte);
            return out;
        }
        out.push(byte | 0x80);
    }
}

#[test]
fn temporal_delimiters_are_left_out_of_mp4_samples() {
    let td = obu(2, &[]);
    let seq = obu(1, &[1, 2, 3]);
    let frame = obu(6, &[9; 200]); // a two-byte size
    let mut ext = obu(6, &[7, 7]);
    ext[0] |= 0b100; // with an extension byte after the header
    ext.insert(1, 0x18);
    let cases: [(Vec<u8>, Vec<u8>); 5] = [
        (
            [td.clone(), seq.clone(), frame.clone()].concat(),
            [seq.clone(), frame.clone()].concat(),
        ),
        ([td.clone(), frame.clone()].concat(), frame.clone()),
        (frame.clone(), frame.clone()),
        (
            [seq.clone(), td.clone(), ext.clone()].concat(),
            [seq.clone(), ext.clone()].concat(),
        ),
        (td.clone(), Vec::new()),
    ];
    for (given, sample) in cases {
        assert_eq!(without_temporal_delimiters(&given), Ok(sample), "{given:?}");
    }
}

#[test]
fn an_obu_without_its_size_runs_to_the_end() {
    // The last OBU may leave its size out: it is the rest of the data.
    let mut data = obu(2, &[]);
    data.extend([6 << 3, 5, 5, 5]);
    assert_eq!(
        without_temporal_delimiters(&data),
        Ok(vec![6 << 3, 5, 5, 5])
    );
    // A temporal delimiter without a size is dropped all the same.
    assert_eq!(without_temporal_delimiters(&[2 << 3]), Ok(Vec::new()));
}

#[test]
fn cut_short_obus_are_refused() {
    let frame = obu(6, &[9; 200]);
    let cases: [&[u8]; 5] = [
        // The size says 200 bytes; 199 follow.
        &frame[..frame.len() - 1],
        // The size's second byte is missing.
        &frame[..2],
        // The extension byte is missing.
        &[(6 << 3) | 0b110],
        // A size of nine bytes with continuation bits.
        &[
            (6 << 3) | 0b10,
            0x80,
            0x80,
            0x80,
            0x80,
            0x80,
            0x80,
            0x80,
            0x80,
            0x01,
        ],
        // The size field is missing.
        &[(6 << 3) | 0b10],
    ];
    for data in cases {
        assert_eq!(without_temporal_delimiters(data), Err(ObuError), "{data:?}");
    }
}

#[test]
fn a_size_of_eight_bytes_is_read_whole() {
    // The longest size AV1 allows: eight bytes, the last without continuation.
    let mut data = vec![
        (6 << 3) | 0b10,
        0x83,
        0x80,
        0x80,
        0x80,
        0x80,
        0x80,
        0x80,
        0x00,
    ];
    data.extend([1, 2, 3]);
    assert_eq!(without_temporal_delimiters(&data), Ok(data.clone()));
}

#[test]
fn each_two_by_two_block_has_its_own_chroma_sample() {
    // 4 × 4 in four quadrants: red, green over blue, white.
    let (r, g, b, w) = (
        [255, 0, 0, 255],
        [0, 255, 0, 255],
        [0, 0, 255, 255],
        [255, 255, 255, 255],
    );
    let row = |left: [u8; 4], right: [u8; 4]| [left, left, right, right].concat();
    let rgba = [row(r, g), row(r, g), row(b, w), row(b, w)].concat();
    let p = yuv420_from_rgba(&rgba, [4, 4]);
    assert_eq!(p.chroma, [2, 2]);
    assert_eq!(p.u, [102, 42, 240, 128]);
    assert_eq!(p.v, [240, 26, 118, 128]);
    assert_eq!(&p.y[12..], [32, 32, 235, 235]);
}
