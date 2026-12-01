use super::{ExportOptions, Quality, ValidationError, output_size, quality_value, validation};
use ct_engine::captions::CaptionExport;
use ct_engine::export::{ExportJob, ExportKind, VideoEncoding};
use ct_media::{AudioSettings, Container, MuxOptions, RateControl};
use ct_model::{FrameRate, Project, Time};
use std::path::PathBuf;

fn preset(encoder: &str) -> Option<String> {
    match encoder {
        "libx264" | "libx265" => Some("medium"),
        "libsvtav1" => Some("8"),
        name if name.ends_with("_nvenc") => Some("p5"),
        _ => None,
    }
    .map(str::to_owned)
}
fn rate(
    encoder: &str,
    software: &str,
    chosen: Option<RateControl>,
    quality: Quality,
) -> RateControl {
    match chosen {
        // Explicit quality is expressed on the software codec's scale; translate
        // the hardware preference while retaining the original fallback quality.
        Some(RateControl::Quality(value)) if encoder != software => {
            let offset = quality_value(encoder, Quality::Best) as i32
                - quality_value(software, Quality::Best) as i32;
            RateControl::Quality((value as i32 + offset).clamp(0, 51) as u32)
        }
        Some(rate) => rate,
        None => RateControl::Quality(quality_value(encoder, quality)),
    }
}

pub fn build_job(
    project: &Project,
    options: &ExportOptions,
    path: PathBuf,
) -> Result<ExportJob, ValidationError> {
    validation::protect_sources(project, None, &path)?;
    let c = options.encoding();
    validation::encoding(options, &c)?;
    let content_end = project
        .timeline
        .checked_end()
        .ok_or(ValidationError::Range)?;
    let range = options.range.unwrap_or((Time::ZERO, content_end));
    if range.0 < Time::ZERO || range.1 <= range.0 {
        return Err(ValidationError::Range);
    }
    let mut frame_rate = options.frame_rate.unwrap_or(project.settings.frame_rate);
    if frame_rate.num == 0
        || frame_rate.den == 0
        || !(1.0..=240.0).contains(&frame_rate.as_f64())
        || frame_rate.num > i32::MAX as u32
        || frame_rate.den > i32::MAX as u32
    {
        return Err(ValidationError::FrameRate);
    }
    let short_side = if c.container == Container::Gif {
        options.short_side.or(Some(480))
    } else {
        options.short_side
    };
    if short_side.is_some_and(|side| !(2..=16384).contains(&side) || side % 2 != 0) {
        return Err(ValidationError::Dimensions);
    }
    let size = options
        .exact_size
        .unwrap_or_else(|| output_size(project.settings.canvas, short_side));
    if size
        .iter()
        .any(|side| !(2..=16384).contains(side) || side % 2 != 0)
    {
        return Err(ValidationError::Dimensions);
    }
    let audio = c.audio.map(|codec| AudioSettings {
        encoder: codec.encoder().into(),
        sample_rate: 48_000,
        channels: 2,
        bitrate: codec.has_bitrate().then_some(c.audio_bitrate),
    });
    let kind = if c.container == Container::Gif {
        if frame_rate.as_f64() > 25.0 {
            frame_rate = FrameRate::FPS_25;
        }
        ExportKind::Gif
    } else if let Some(codec) = c.video {
        let software = codec.encoder();
        let encoder = if options.hardware {
            codec
                .hardware()
                .iter()
                .find(|name| ct_media::video_encoder_available(name))
                .copied()
                .unwrap_or(software)
        } else {
            software
        };
        let software_fallback = (encoder != software).then(|| VideoEncoding {
            encoder: software.into(),
            rate: rate(software, software, c.rate, options.quality),
            preset: preset(software),
        });
        ExportKind::Video {
            encoder: encoder.into(),
            rate: rate(encoder, software, c.rate, options.quality),
            preset: preset(encoder),
            keyframe_interval: Some(frame_rate.nominal_fps() * 2),
            audio,
            passes: c.passes,
            software_fallback,
        }
    } else {
        ExportKind::Audio(audio.ok_or(ValidationError::Codecs)?)
    };
    if matches!(kind, ExportKind::Gif) {
        // Every frame stays in the palette filter until the end; refuse plans that
        // would exhaust memory instead of aborting the editor during export.
        validation::gif_buffer_input(range, frame_rate, size, validation::GIF_BUFFER_BUDGET_BYTES)
            .map_err(|error| match error {
                validation::GifBufferError::OverBudget => ValidationError::GifTooLong,
                validation::GifBufferError::Unrepresentable => ValidationError::Range,
            })?;
    }
    let captions = if c.video.is_some() || c.container == Container::Gif {
        options.captions
    } else {
        CaptionExport::Off
    };
    Ok(ExportJob {
        captions,
        path,
        range,
        size,
        frame_rate,
        kind,
        chapters: options.chapters
            && matches!(
                c.container,
                Container::Mp4 | Container::Matroska | Container::Mov
            ),
        mux: MuxOptions {
            container: c.container,
            fast_start: options.fast_start,
        },
        fit: options.fit,
        mark_synthetic: options.mark_synthetic,
    })
}
