use std::path::Path;

use ct_media::{
    Container, MediaWriter, MuxOptions, RateControl, VideoDecoder, VideoSettings, WriterOptions,
    ffmpeg,
};
use ct_model::FrameRate;

use crate::{capture_handshake::ValidatedFrame, oracle};

pub fn round_trip(path: &Path, frames: &[ValidatedFrame]) -> Result<(), String> {
    if frames.len() != 4 {
        return Err("four validated native buffers are required".into());
    }
    let settings = VideoSettings {
        encoder: "ffv1".into(),
        width: oracle::SIZE[0],
        height: oracle::SIZE[1],
        frame_rate: FrameRate::new(4, 1),
        rate: RateControl::Quality(0),
        keyframe_interval: Some(1),
        preset: None,
    };
    let options = WriterOptions {
        mux: Some(MuxOptions {
            container: Container::Matroska,
            fast_start: false,
        }),
        preserve_alpha: true,
        ..Default::default()
    };
    let mut writer =
        MediaWriter::create_with_options(path, Some(&settings), None, &[], None, &options)
            .map_err(|error| error.to_string())?;
    for frame in frames {
        // The writer assigns frame-index PTS at the explicit 4-fps clock. Native
        // GrabbedFrame has no timestamp; this is not an arrival-timing oracle.
        writer
            .write_video(&frame.rgba(), oracle::SIZE[0], oracle::SIZE[1])
            .map_err(|error| error.to_string())?;
    }
    writer.finish().map_err(|error| error.to_string())?;

    let info = ct_media::probe(path).map_err(|error| error.to_string())?;
    if info.video.len() != 1 || !info.audio.is_empty() {
        return Err("owned recording must contain exactly one video and no audio".into());
    }
    let stream = info.video[0].index;
    raw_packet_times(path, stream)?;
    let mut decoder = VideoDecoder::open(path, Some(stream)).map_err(|error| error.to_string())?;
    let (mut ids, mut times) = (Vec::new(), Vec::new());
    while let Some(frame) = decoder.next_frame().map_err(|error| error.to_string())? {
        if ids.len() == 4 {
            return Err("unexpected extra decoded picture".into());
        }
        ids.push(oracle::validate_rgba(
            [frame.width, frame.height],
            &frame.rgba,
        )?);
        times.push(frame.pts.to_rational(1, 1_000_000));
    }
    oracle::validate_sequence(&ids, &times)
}

fn raw_packet_times(path: &Path, video: usize) -> Result<(), String> {
    let mut input = ffmpeg::format::input(path).map_err(|error| error.to_string())?;
    if input.nb_streams() != 1 {
        return Err("unexpected raw container stream".into());
    }
    let stream = input.stream(video).ok_or("missing raw video stream")?;
    if stream.start_time() != 0 {
        return Err("raw video stream must declare origin zero".into());
    }
    let base = stream.time_base();
    if base.numerator() <= 0 || base.denominator() <= 0 {
        return Err("invalid raw packet time base".into());
    }
    let mut times = Vec::new();
    loop {
        // PacketIter can hide terminal demux errors; read packets explicitly.
        let mut packet = ffmpeg::Packet::empty();
        match packet.read(&mut input) {
            Ok(()) => {}
            Err(ffmpeg::Error::Eof) => break,
            Err(error) => return Err(format!("raw packet read failed: {error}")),
        }
        if packet.stream() != video || times.len() == 4 {
            return Err("unexpected raw packet or stream".into());
        }
        let pts = i128::from(packet.pts().ok_or("raw picture has no PTS")?);
        let numerator = pts * i128::from(base.numerator()) * 1_000_000;
        let denominator = i128::from(base.denominator());
        if numerator % denominator != 0 {
            return Err("raw PTS is not exact microseconds".into());
        }
        times.push(i64::try_from(numerator / denominator).map_err(|_| "raw PTS overflow")?);
    }
    oracle::validate_sequence(&[0, 1, 2, 3], &times)
}
