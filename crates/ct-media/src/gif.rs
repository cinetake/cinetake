//! Animated GIF output with an optimized palette (FFmpeg `palettegen`/`paletteuse`).

use std::path::Path;

use ct_model::FrameRate;
use ffmpeg_next as ffmpeg;
use ffmpeg_next::format::Pixel;
use ffmpeg_next::util::frame;
use ffmpeg_next::{Rational, codec, encoder, filter};

use crate::error::{MediaError, Result};

/// Writes RGBA frames into an animated GIF.
///
/// The palette is computed from all frames, so frames are buffered by the filter graph
/// until [`GifWriter::finish`]; keep GIFs short.
pub struct GifWriter {
    graph: filter::Graph,
    encoder: encoder::Video,
    output: ffmpeg::format::context::Output,
    width: u32,
    height: u32,
    time_base: Rational,
    index: i64,
}

impl GifWriter {
    pub fn create(path: &Path, width: u32, height: u32, frame_rate: FrameRate) -> Result<Self> {
        crate::init();
        let mut output =
            ffmpeg::format::output_as(path, "gif").map_err(|source| MediaError::Open {
                path: path.to_owned(),
                source,
            })?;
        let time_base = Rational::new(frame_rate.den as i32, frame_rate.num as i32);

        let mut graph = filter::Graph::new();
        let args = format!(
            "video_size={width}x{height}:pix_fmt={}:time_base={}/{}:pixel_aspect=1/1",
            ffmpeg::ffi::AVPixelFormat::AV_PIX_FMT_RGBA as i32,
            time_base.numerator(),
            time_base.denominator()
        );
        let buffer = filter::find("buffer")
            .ok_or_else(|| MediaError::Unsupported("buffer filter".into()))?;
        let sink = filter::find("buffersink")
            .ok_or_else(|| MediaError::Unsupported("buffersink filter".into()))?;
        graph.add(&buffer, "in", &args)?;
        graph.add(&sink, "out", "")?;
        // Full statistics include colors introduced by a final scene change.
        // FFmpeg8.1 diff statistics count the outgoing changed pixels, so a
        // terminal solid color can otherwise be absent from the global palette.
        graph
            .output("in", 0)?
            .input("out", 0)?
            .parse("split[a][b];[a]palettegen=stats_mode=full[p];[b][p]paletteuse=dither=sierra2_4a:diff_mode=rectangle")?;
        graph.validate()?;

        let codec = encoder::find_by_name("gif")
            .ok_or_else(|| MediaError::Unsupported("gif encoder".into()))?;
        let mut stream = output.add_stream(codec)?;
        let mut enc = codec::context::Context::new_with_codec(codec)
            .encoder()
            .video()?;
        enc.set_width(width);
        enc.set_height(height);
        enc.set_format(Pixel::PAL8);
        enc.set_time_base(time_base);
        let encoder = enc.open_as(codec)?;
        stream.set_parameters(&encoder);
        stream.set_time_base(time_base);
        output.write_header()?;
        Ok(Self {
            graph,
            encoder,
            output,
            width,
            height,
            time_base,
            index: 0,
        })
    }

    pub fn write_frame(&mut self, rgba: &[u8]) -> Result<()> {
        let (w, h) = (self.width as usize, self.height as usize);
        // The buffer source takes over the frame's buffers, so each frame is new.
        let mut input = frame::Video::new(Pixel::RGBA, self.width, self.height);
        let stride = input.stride(0);
        let data = input.data_mut(0);
        for y in 0..h {
            data[y * stride..y * stride + w * 4].copy_from_slice(&rgba[y * w * 4..(y + 1) * w * 4]);
        }
        input.set_pts(Some(self.index));
        self.index += 1;
        self.graph
            .get("in")
            .expect("source exists")
            .source()
            .add(&input)?;
        self.pull()
    }

    fn pull(&mut self) -> Result<()> {
        let mut filtered = frame::Video::empty();
        loop {
            let result = self
                .graph
                .get("out")
                .expect("sink exists")
                .sink()
                .frame(&mut filtered);
            match result {
                Ok(()) => {
                    self.encoder.send_frame(&filtered)?;
                    self.drain()?;
                }
                Err(ffmpeg::Error::Other { errno }) if errno == ffmpeg::util::error::EAGAIN => {
                    return Ok(());
                }
                Err(ffmpeg::Error::Eof) => return Ok(()),
                Err(err) => return Err(err.into()),
            }
        }
    }

    fn drain(&mut self) -> Result<()> {
        let stream_tb = self.output.stream(0).expect("stream exists").time_base();
        let mut packet = ffmpeg::Packet::empty();
        loop {
            match self.encoder.receive_packet(&mut packet) {
                Ok(()) => {
                    packet.set_stream(0);
                    // The GIF muxer uses the next PTS for earlier frame delays,
                    // but the final frame needs its own positive duration. One
                    // writer time-base unit is one submitted nominal frame.
                    if packet.duration() <= 0 {
                        packet.set_duration(1);
                    }
                    packet.rescale_ts(self.time_base, stream_tb);
                    packet.write_interleaved(&mut self.output)?;
                }
                Err(ffmpeg::Error::Other { errno }) if errno == ffmpeg::util::error::EAGAIN => {
                    return Ok(());
                }
                Err(ffmpeg::Error::Eof) => return Ok(()),
                Err(err) => return Err(err.into()),
            }
        }
    }

    pub fn finish(mut self) -> Result<()> {
        self.graph
            .get("in")
            .expect("source exists")
            .source()
            .flush()?;
        self.pull()?;
        self.encoder.send_eof()?;
        self.drain()?;
        self.output.write_trailer()?;
        Ok(())
    }
}
