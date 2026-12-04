//! Export presets and job construction (shared by the export dialog and the CLI).

mod advanced;
mod builder;
mod publish;
mod validation;
pub use advanced::{AudioCodec, CustomEncoding, ExportOptions, ExportPreset, VideoCodec};
pub use builder::build_job;
pub(crate) use publish::localized_export_error;
pub use publish::{export_new_file, export_new_file_with_masks};
pub(crate) use validation::{GifBufferError, gif_buffer_input};
pub use validation::{ValidationError, validate_destination};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    MkvH264,
    Mp4H264,
    Mp4Hevc,
    Mp4Av1,
    WebmVp9,
    MovProRes,
    Gif,
    AudioM4a,
    AudioMp3,
    AudioWav,
    AudioFlac,
    Custom,
}

impl Format {
    pub const ALL: [Format; 12] = [
        Format::MkvH264,
        Format::Mp4H264,
        Format::Mp4Hevc,
        Format::Mp4Av1,
        Format::WebmVp9,
        Format::MovProRes,
        Format::Gif,
        Format::AudioM4a,
        Format::AudioMp3,
        Format::AudioWav,
        Format::AudioFlac,
        Format::Custom,
    ];

    /// Identifier used by the command line (`--format`).
    pub fn id(self) -> &'static str {
        match self {
            Format::MkvH264 => "mkv",
            Format::Mp4H264 => "mp4",
            Format::Mp4Hevc => "hevc",
            Format::Mp4Av1 => "av1",
            Format::WebmVp9 => "webm",
            Format::MovProRes => "prores",
            Format::Gif => "gif",
            Format::AudioM4a => "m4a",
            Format::AudioMp3 => "mp3",
            Format::AudioWav => "wav",
            Format::AudioFlac => "flac",
            Format::Custom => "custom",
        }
    }

    pub fn label_id(self) -> &'static str {
        match self {
            Format::MkvH264 => "preset-mkv-h264",
            Format::Mp4H264 => "preset-mp4-h264",
            Format::Mp4Hevc => "preset-mp4-hevc",
            Format::Mp4Av1 => "preset-mp4-av1",
            Format::WebmVp9 => "preset-webm",
            Format::MovProRes => "preset-prores",
            Format::Gif => "preset-gif",
            Format::AudioM4a => "preset-m4a",
            Format::AudioMp3 => "preset-mp3",
            Format::AudioWav => "preset-wav",
            Format::AudioFlac => "export-flac",
            Format::Custom => "export-custom",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Format::MkvH264 => "mkv",
            Format::Mp4H264 | Format::Mp4Hevc | Format::Mp4Av1 => "mp4",
            Format::WebmVp9 => "webm",
            Format::MovProRes => "mov",
            Format::Gif => "gif",
            Format::AudioM4a => "m4a",
            Format::AudioMp3 => "mp3",
            Format::AudioWav => "wav",
            Format::AudioFlac => "flac",
            Format::Custom => "mp4",
        }
    }

    pub fn has_video(self) -> bool {
        !matches!(
            self,
            Format::AudioM4a | Format::AudioMp3 | Format::AudioWav | Format::AudioFlac
        )
    }

    /// Whether a hardware encoder can be used for this format.
    pub fn supports_hardware(self) -> bool {
        matches!(
            self,
            Format::MkvH264 | Format::Mp4H264 | Format::Mp4Hevc | Format::Mp4Av1
        )
    }

    pub fn from_id(id: &str) -> Option<Format> {
        Format::ALL.into_iter().find(|f| f.id() == id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Quality {
    Best,
    #[default]
    High,
    Medium,
    Small,
}

impl Quality {
    pub const ALL: [Quality; 4] = [
        Quality::Best,
        Quality::High,
        Quality::Medium,
        Quality::Small,
    ];

    pub fn label_id(self) -> &'static str {
        match self {
            Quality::Best => "quality-best",
            Quality::High => "quality-high",
            Quality::Medium => "quality-medium",
            Quality::Small => "quality-small",
        }
    }

    fn step(self) -> u32 {
        match self {
            Quality::Best => 0,
            Quality::High => 1,
            Quality::Medium => 2,
            Quality::Small => 3,
        }
    }
}

/// The video encoder for a format, preferring a working hardware encoder when asked.
pub fn video_encoder(format: Format, hardware: bool) -> String {
    let (software, hardware_options): (&str, &[&str]) = match format {
        Format::MkvH264 | Format::Mp4H264 => ("libx264", &["h264_nvenc", "h264_amf", "h264_qsv"]),
        Format::Mp4Hevc => ("libx265", &["hevc_nvenc", "hevc_amf", "hevc_qsv"]),
        Format::Mp4Av1 => ("libsvtav1", &["av1_nvenc", "av1_amf", "av1_qsv"]),
        Format::WebmVp9 => ("libvpx-vp9", &[]),
        Format::MovProRes => ("prores_ks", &[]),
        Format::Gif
        | Format::AudioM4a
        | Format::AudioMp3
        | Format::AudioWav
        | Format::AudioFlac
        | Format::Custom => ("", &[]),
    };
    if hardware
        && let Some(hw) = hardware_options
            .iter()
            .find(|e| ct_media::video_encoder_available(e))
    {
        return (*hw).to_owned();
    }
    software.to_owned()
}

/// Encoder-specific quality value (lower = better on every scale used here).
pub fn quality_value(encoder: &str, quality: Quality) -> u32 {
    let base = match encoder {
        e if e.ends_with("_nvenc") => 17,
        e if e.ends_with("_amf") || e.ends_with("_qsv") => 18,
        "libx265" => 18,
        "libsvtav1" => 24,
        "libvpx-vp9" => 20,
        _ => 16,
    };
    let step = if encoder == "libsvtav1" || encoder == "libvpx-vp9" {
        6
    } else {
        4
    };
    base + quality.step() * step
}

/// Output size with the project's aspect ratio. `short_side`: target length of the
/// shorter side (`None` keeps the project size). Dimensions are even.
pub fn output_size(canvas: [u32; 2], short_side: Option<u32>) -> [u32; 2] {
    let [w, h] = canvas;
    let size = match short_side {
        None => [w, h],
        Some(s) if w >= h => [(s as u64 * w as u64 / h.max(1) as u64) as u32, s],
        Some(s) => [s, (s as u64 * h as u64 / w.max(1) as u64) as u32],
    };
    [size[0].max(2) & !1, size[1].max(2) & !1]
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_engine::export::ExportKind;
    use ct_model::{Project, Time};
    use std::path::PathBuf;

    #[test]
    fn sizes_keep_aspect_and_are_even() {
        assert_eq!(output_size([1920, 1080], None), [1920, 1080]);
        assert_eq!(output_size([1920, 1080], Some(720)), [1280, 720]);
        assert_eq!(output_size([1080, 1920], Some(720)), [720, 1280]);
        assert_eq!(output_size([1001, 1001], None), [1000, 1000]);
    }

    #[test]
    fn quality_values_get_worse_monotonically() {
        for encoder in [
            "libx264",
            "libx265",
            "h264_nvenc",
            "libsvtav1",
            "libvpx-vp9",
        ] {
            let values: Vec<u32> = Quality::ALL
                .iter()
                .map(|q| quality_value(encoder, *q))
                .collect();
            assert!(
                values.windows(2).all(|w| w[0] < w[1]),
                "{encoder}: {values:?}"
            );
        }
    }

    #[test]
    fn jobs_for_every_format() {
        let mut project = Project::default();
        project.timeline.add_marker(Time::from_seconds(1.0), "a");
        for format in Format::ALL {
            let options = ExportOptions {
                format,
                hardware: false,
                range: Some((Time::ZERO, Time::from_seconds(2.0))),
                ..Default::default()
            };
            let job = build_job(
                &project,
                &options,
                PathBuf::from(format!("out.{}", format.extension())),
            )
            .unwrap();
            assert_eq!(job.range.1, Time::from_seconds(2.0));
            match (&job.kind, format.has_video()) {
                (ExportKind::Audio(_), false) => {}
                (ExportKind::Video { .. } | ExportKind::Gif, true) => {}
                other => panic!("{format:?}: {other:?}"),
            }
            if format == Format::Gif {
                assert!(job.frame_rate.as_f64() <= 25.0);
                assert_eq!(job.size, [852, 480]);
            }
        }
    }

    #[test]
    fn gif_jobs_refuse_plans_whose_buffered_frames_exceed_the_memory_budget() {
        let mut project = Project::default();
        project.settings.canvas = [1920, 1080];
        project.settings.frame_rate = ct_model::FrameRate::FPS_30;
        let job = |format, end: Time| {
            let options = ExportOptions {
                format,
                hardware: false,
                range: Some((Time::ZERO, end)),
                ..Default::default()
            };
            build_job(
                &project,
                &options,
                PathBuf::from(format!("out.{}", format.extension())),
            )
        };
        // 852x480 RGBA at the 25 fps GIF cap: 1312 frames fit the 2 GiB budget.
        let short = job(Format::Gif, Time::from_seconds(5.0)).unwrap();
        assert_eq!(ct_engine::export::frame_count(&short), 125);
        let limit = job(Format::Gif, Time::from_millis(52_480)).unwrap();
        assert_eq!(ct_engine::export::frame_count(&limit), 1312);
        // The fixture sits at the budget edge: one more frame exceeds it.
        const {
            assert!(1312 * 852 * 480 * 4 <= validation::GIF_BUFFER_BUDGET_BYTES);
            assert!(1313 * 852 * 480 * 4 > validation::GIF_BUFFER_BUDGET_BYTES);
        }
        for end in [Time::from_millis(52_481), Time::from_seconds(1800.0)] {
            assert_eq!(job(Format::Gif, end), Err(ValidationError::GifTooLong));
        }
        // Encoded video streams its frames and keeps no such limit.
        assert!(job(Format::Mp4H264, Time::from_seconds(1800.0)).is_ok());
        assert_ne!(
            ValidationError::GifTooLong.localized(),
            "export-gif-too-long",
            "the refusal has a translated message"
        );
    }

    #[test]
    fn format_ids_roundtrip() {
        for format in Format::ALL {
            assert_eq!(Format::from_id(format.id()), Some(format));
        }
        assert_eq!(Format::from_id("nope"), None);
    }
}
