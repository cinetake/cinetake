//! Container and stream metadata.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use ct_model::{AudioStreamInfo, FrameRate, MediaInfo, Time, VideoStreamInfo};
use ffmpeg_next as ffmpeg;
use ffmpeg_next::format::stream::Disposition;
use ffmpeg_next::media::Type;

use crate::error::{MediaError, Result};
use crate::timebase::AV_TIME_BASE;

mod exif;
mod scan;

/// Codecs whose single-frame streams are treated as still images.
const IMAGE_CODECS: &[&str] = &[
    "png", "mjpeg", "jpegls", "bmp", "tiff", "webp", "gif", "jpeg2000", "jpegxl", "qoi", "targa",
    "ppm", "pgm", "pam", "sgi", "dds", "hdr", "exr", "psd", "avif",
];

/// Reads the metadata of a media file.
pub fn probe(path: &Path) -> Result<MediaInfo> {
    probe_cancellable(path, &AtomicBool::new(false))
}

/// Like [`probe`]. Setting `cancel` ends the packet scan of a file without a
/// duration header early with [`MediaError::Cancelled`].
pub fn probe_cancellable(path: &Path, cancel: &AtomicBool) -> Result<MediaInfo> {
    crate::init();
    let mut input = crate::restricted_input::open(path).map_err(|source| MediaError::Open {
        path: path.to_owned(),
        source,
    })?;
    let container = input.format().name().to_owned();
    // An unrepresentable header value is as unknown as a missing one.
    let declared = Some(input.duration())
        .filter(|duration| *duration > 0)
        .and_then(|duration| Time::checked_from_rational(duration, 1, AV_TIME_BASE))
        .filter(|duration| *duration > Time::ZERO);

    let mut video = Vec::new();
    let mut audio = Vec::new();
    for stream in input.streams() {
        let params = stream.parameters();
        let title = stream.metadata().get("title").map(str::to_owned);
        match params.medium() {
            Type::Video => {
                // Cover art embedded in audio files is not a video stream.
                if stream.disposition().contains(Disposition::ATTACHED_PIC) {
                    continue;
                }
                let codec = params.id().name().to_owned();
                let context = ffmpeg::codec::context::Context::from_parameters(params)?;
                let Ok(decoder) = context.decoder().video() else {
                    log::warn!("{}: no decoder for video codec {codec}", path.display());
                    continue;
                };
                let (width, height, format) = if decoder.width() > 0 && decoder.height() > 0 {
                    (decoder.width(), decoder.height(), decoder.format())
                } else {
                    // An image extension can select a decoder even for an incomplete file.
                    match crate::VideoDecoder::first_picture_format(path, stream.index()) {
                        Ok(Some((w, h, format))) if w > 0 && h > 0 => (w, h, format),
                        _ => continue,
                    }
                };
                video.push(VideoStreamInfo {
                    index: stream.index(),
                    width,
                    height,
                    frame_rate: frame_rate(stream.avg_frame_rate())
                        .or_else(|| frame_rate(stream.rate())),
                    pixel_format: format!("{format:?}").to_lowercase(),
                    codec,
                    rotation: rotation(&stream),
                    bit_rate: positive(decoder.bit_rate() as i64),
                    title,
                });
            }
            Type::Audio => {
                let codec = params.id().name().to_owned();
                let context = ffmpeg::codec::context::Context::from_parameters(params)?;
                let Ok(decoder) = context.decoder().audio() else {
                    log::warn!("{}: no decoder for audio codec {codec}", path.display());
                    continue;
                };
                audio.push(AudioStreamInfo {
                    index: stream.index(),
                    sample_rate: decoder.rate(),
                    channels: decoder.channels(),
                    codec,
                    bit_rate: positive(decoder.bit_rate() as i64),
                    title,
                });
            }
            _ => {}
        }
    }

    if video.is_empty() && audio.is_empty() {
        return Err(MediaError::Unsupported(format!(
            "{}: no decodable audio or video",
            path.display()
        )));
    }

    let single_picture = audio.is_empty()
        && video.len() == 1
        && IMAGE_CODECS.contains(&video[0].codec.as_str())
        && input
            .stream(video[0].index)
            .is_some_and(|s| s.frames() <= 1);
    // FFmpeg exposes JPEG EXIF orientation only on decoded frames; read it from
    // the picture's own packet instead of decoding the image a second time.
    let orientation = single_picture && video[0].codec == "mjpeg" && video[0].rotation == 0;
    let scan = if declared.is_none() || orientation {
        scan::scan(
            &mut input,
            video.first().map(|v| v.index),
            orientation,
            declared.is_none(),
            &scan::LIMITS,
            cancel,
        )?
    } else {
        scan::Scan::default()
    };
    if let Some(rotation) = scan.rotation {
        video[0].rotation = rotation;
    }
    // Containers without a duration header (live/MediaRecorder WebM, raw MJPEG) get
    // the scanned presentation end; a single picture packet remains a still image.
    let duration = declared.unwrap_or(scan.end);
    let is_still_image = single_picture
        && (container.contains("image2")
            || container.ends_with("_pipe")
            || (declared.is_none() && scan.pictures <= 1));

    Ok(MediaInfo {
        duration: if is_still_image { Time::ZERO } else { duration },
        container,
        video,
        audio,
        file_size: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
        is_still_image,
    })
}

fn positive(v: i64) -> Option<u64> {
    (v > 0).then_some(v as u64)
}

/// Converts a stream rate to a frame rate, rejecting unset and implausible values
/// (containers report e.g. 90000/1 for variable-rate streams).
fn frame_rate(rate: ffmpeg::Rational) -> Option<FrameRate> {
    let (num, den) = (rate.numerator(), rate.denominator());
    if num <= 0 || den <= 0 {
        return None;
    }
    let fps = num as f64 / den as f64;
    if !(1.0..=480.0).contains(&fps) {
        return None;
    }
    let g = gcd(num as u32, den as u32);
    Some(FrameRate::new(num as u32 / g, den as u32 / g))
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Clockwise rotation from the stream's display matrix, snapped to 90° steps.
fn rotation(stream: &ffmpeg::format::stream::Stream<'_>) -> i32 {
    use ffmpeg::ffi;
    // SAFETY: the stream and its codec parameters are owned by the open input context;
    // FFmpeg returns either null or a pointer to side data owned by that context.
    let ccw = unsafe {
        let par = (*stream.as_ptr()).codecpar;
        if par.is_null() {
            return 0;
        }
        let side = ffi::av_packet_side_data_get(
            (*par).coded_side_data,
            (*par).nb_coded_side_data,
            ffi::AVPacketSideDataType::AV_PKT_DATA_DISPLAYMATRIX,
        );
        if side.is_null() || (*side).size < 36 {
            return 0;
        }
        ffi::av_display_rotation_get((*side).data as *const i32)
    };
    if ccw.is_nan() {
        return 0;
    }
    ((-ccw / 90.0).round() as i32 * 90).rem_euclid(360)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_rate_reduction_and_limits() {
        assert_eq!(
            frame_rate(ffmpeg::Rational::new(60, 2)),
            Some(FrameRate::FPS_30)
        );
        assert_eq!(
            frame_rate(ffmpeg::Rational::new(30000, 1001)),
            Some(FrameRate::FPS_29_97)
        );
        assert_eq!(frame_rate(ffmpeg::Rational::new(90000, 1)), None);
        assert_eq!(frame_rate(ffmpeg::Rational::new(0, 1)), None);
    }
}
