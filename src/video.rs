//! Export video's MP4 pictures and samples (#143), as plain data: the
//! picture size AV1 takes, each frame's time, RGBA to the YCbCr the AV1
//! encoder takes, and the encoder's output made into MP4 samples. The GUI
//! paints the pictures and runs the encoder; this is what can be checked
//! without either.

/// An MP4 picture's size for a picture of `size` pixels: even sides (each
/// colour sample covers two by two pixels, and players expect whole ones),
/// never smaller than 16 pixels.
pub fn even_size(size: [u32; 2]) -> [u32; 2] {
    size.map(|side| (side & !1).max(16))
}

/// When frame `index` starts, in seconds, at `fps` frames per second (taken
/// as at least one).
pub fn frame_time(index: usize, fps: u32) -> f64 {
    index as f64 / f64::from(fps.max(1))
}

/// A picture as 8-bit YCbCr 4:2:0: a luma sample per pixel, and a blue and
/// a red difference sample per two by two pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Yuv420 {
    pub width: usize,
    pub height: usize,
    /// Width and height of the colour planes: half, rounded up.
    pub chroma: [usize; 2],
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
}

/// Converts premultiplied RGBA pixels (row by row, as the GUI rasterises
/// them) of a `size` picture to BT.709 limited-range YCbCr 4:2:0. Colours
/// are taken as drawn over black. An odd last column or row has colour
/// samples of its own pixels only.
pub fn yuv420_from_rgba(rgba: &[u8], size: [u32; 2]) -> Yuv420 {
    let [width, height] = size.map(|side| side as usize);
    let chroma = [width.div_ceil(2), height.div_ceil(2)];
    let mut y = Vec::with_capacity(width * height);
    // Sums of each colour sample's pixels: blue and red differences, count.
    let mut sums = vec![[0.0f64; 3]; chroma[0] * chroma[1]];
    for (k, [r, g, b, _]) in rgba
        .as_chunks::<4>()
        .0
        .iter()
        .take(width * height)
        .enumerate()
    {
        let [r, g, b] = [*r, *g, *b].map(|c| f64::from(c) / 255.0);
        // BT.709 (ITU-R BT.709-6, table 3), limited range: 16-235 and 16-240.
        let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        y.push(sample(16.0 + 219.0 * luma));
        let (col, row) = (k % width / 2, k / width / 2);
        let sum = &mut sums[row * chroma[0] + col];
        sum[0] += (b - luma) / 1.8556;
        sum[1] += (r - luma) / 1.5748;
        sum[2] += 1.0;
    }
    let difference = |part: usize| -> Vec<u8> {
        sums.iter()
            .map(|sum| sample(128.0 + 224.0 * sum[part] / sum[2]))
            .collect()
    };
    let (u, v) = (difference(0), difference(1));
    Yuv420 {
        width,
        height,
        chroma,
        y,
        u,
        v,
    }
}

/// An 8-bit sample, rounded to the nearest.
fn sample(value: f64) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

/// AV1 data that is not a whole sequence of OBUs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObuError;

/// One encoded frame (a temporal unit of OBUs) as an MP4 sample: the same
/// OBUs without temporal delimiters, which the AV1 binding for MP4 leaves
/// out of samples.
pub fn without_temporal_delimiters(data: &[u8]) -> Result<Vec<u8>, ObuError> {
    /// The OBU type of a temporal delimiter (AV1 specification, 6.2.2).
    const TEMPORAL_DELIMITER: u8 = 2;
    let mut sample = Vec::with_capacity(data.len());
    let mut rest = data;
    while let Some(&header) = rest.first() {
        let kind = (header >> 3) & 0b1111;
        // The header byte, and the extension byte when it has one.
        let header_len = 1 + usize::from(header & 0b100 != 0);
        let after_header = rest.get(header_len..).ok_or(ObuError)?;
        // Each OBU takes at least its header byte, so this always moves on.
        let len = if header & 0b10 != 0 {
            let (size, read) = leb128(after_header)?;
            header_len
                .checked_add(read)
                .and_then(|n| n.checked_add(size))
                .ok_or(ObuError)?
        } else {
            rest.len()
        };
        let (obu, tail) = rest.split_at_checked(len).ok_or(ObuError)?;
        if kind != TEMPORAL_DELIMITER {
            sample.extend_from_slice(obu);
        }
        rest = tail;
    }
    Ok(sample)
}

/// An OBU size (AV1 specification, 4.10.5): its value and how many bytes
/// it takes, at most eight.
fn leb128(data: &[u8]) -> Result<(usize, usize), ObuError> {
    let mut value = 0usize;
    for (i, byte) in data.iter().take(8).enumerate() {
        value |= usize::from(byte & 0x7f) << (7 * i);
        if byte & 0x80 == 0 {
            return Ok((value, i + 1));
        }
    }
    Err(ObuError)
}

#[cfg(test)]
#[path = "video_tests.rs"]
mod tests;
