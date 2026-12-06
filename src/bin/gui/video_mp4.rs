//! Export video's MP4 writer (#143): AV1 video, encoded by rav1e and
//! written into an MP4 file by muxide (licensing.md, Video export). It runs
//! on the export's worker thread, a picture at a time.
use fluidcraft::video::{frame_time, without_temporal_delimiters, yuv420_from_rgba};
use rav1e::prelude::*;
use std::io::{BufWriter, Write};

/// rav1e's speed preset (0 slowest and best, 10 fastest). 10 keeps a
/// 1080p export of about a hundred frames to seconds on a desktop
/// (measured in #143); the pictures are flat colours and text, which the
/// fast tools code well.
pub(super) const SPEED: u8 = 10;
/// rav1e's quantizer (0 lossless to 255): lower than its default of 100,
/// so the colour bar's text and the slices' edges stay sharp.
pub(super) const QUANTIZER: usize = 80;
/// A key frame at least every this many frames, so players can seek.
const KEY_FRAMES_EVERY: u64 = 120;

/// An MP4 file being written: the encoder, and the muxer collecting its
/// frames.
pub(super) struct Mp4 {
    encoder: Context<u8>,
    muxer: muxide::api::Muxer<BufWriter<std::fs::File>>,
    size: [u32; 2],
    fps: u32,
    /// Frames in the file so far.
    muxed: usize,
}

fn failed(e: &dyn std::fmt::Display) -> String {
    format!("the video cannot be written ({e}).")
}

impl Mp4 {
    /// Starts an MP4 file of `size` pixels (even sides, `even_size`) at
    /// `fps` frames per second, written to `file`.
    pub(super) fn new(file: std::fs::File, size: [u32; 2], fps: u32) -> Result<Self, String> {
        let fps = fps.max(1);
        let mut settings = EncoderConfig::with_speed_preset(SPEED);
        settings.width = size[0] as usize;
        settings.height = size[1] as usize;
        settings.time_base = Rational::new(1, u64::from(fps));
        settings.bit_depth = 8;
        settings.chroma_sampling = ChromaSampling::Cs420;
        settings.pixel_range = PixelRange::Limited;
        settings.color_description = Some(ColorDescription {
            color_primaries: ColorPrimaries::BT709,
            transfer_characteristics: TransferCharacteristics::BT709,
            matrix_coefficients: MatrixCoefficients::BT709,
        });
        settings.quantizer = QUANTIZER;
        settings.max_key_frame_interval = KEY_FRAMES_EVERY;
        // One packet per picture, in order, as soon as it is encoded.
        settings.low_latency = true;
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let encoder = Config::new()
            .with_encoder_config(settings)
            .with_threads(threads)
            .new_context::<u8>()
            .map_err(|e| failed(&e))?;
        let muxer = muxide::api::MuxerBuilder::new(BufWriter::new(file))
            .video(
                muxide::api::VideoCodec::Av1,
                size[0],
                size[1],
                f64::from(fps),
            )
            .build()
            .map_err(|e| failed(&e))?;
        Ok(Self {
            encoder,
            muxer,
            size,
            fps,
            muxed: 0,
        })
    }

    /// Frames in the file so far.
    pub(super) fn muxed(&self) -> usize {
        self.muxed
    }

    /// Encodes one picture (RGBA, `size` pixels) and writes the frames the
    /// encoder has finished. `stop` is asked between frames.
    pub(super) fn add(&mut self, rgba: &[u8], stop: &dyn Fn() -> bool) -> Result<(), String> {
        let yuv = yuv420_from_rgba(rgba, self.size);
        let mut frame = self.encoder.new_frame();
        let planes = [
            (&yuv.y, yuv.width),
            (&yuv.u, yuv.chroma[0]),
            (&yuv.v, yuv.chroma[0]),
        ];
        for (plane, (data, stride)) in frame.planes.iter_mut().zip(planes) {
            plane.copy_from_raw_u8(data, stride, 1);
        }
        self.encoder.send_frame(frame).map_err(|e| failed(&e))?;
        self.drain(stop)
    }

    /// Writes the frames the encoder has finished; with nothing more to
    /// come (after a flush), all of them.
    fn drain(&mut self, stop: &dyn Fn() -> bool) -> Result<(), String> {
        loop {
            if stop() {
                return Err("cancelled".into());
            }
            match self.encoder.receive_packet() {
                Ok(packet) => {
                    let sample = without_temporal_delimiters(&packet.data)
                        .map_err(|_| failed(&"the encoder gave incomplete data"))?;
                    let at = frame_time(packet.input_frameno as usize, self.fps);
                    self.muxer
                        .write_video(at, &sample, packet.frame_type == FrameType::KEY)
                        .map_err(|e| failed(&e))?;
                    self.muxed += 1;
                }
                Err(EncoderStatus::Encoded) => continue,
                Err(EncoderStatus::NeedMoreData | EncoderStatus::LimitReached) => return Ok(()),
                Err(e) => return Err(failed(&e)),
            }
        }
    }

    /// Encodes what is left and completes the file, returning it.
    pub(super) fn finish(mut self, stop: &dyn Fn() -> bool) -> Result<std::fs::File, String> {
        self.encoder.flush();
        self.drain(stop)?;
        self.muxer.finish_in_place().map_err(|e| failed(&e))?;
        let mut out = self.muxer.into_writer();
        out.flush().map_err(|e| failed(&e))?;
        out.into_inner().map_err(|e| failed(&e.error()))
    }
}
