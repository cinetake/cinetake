//! Shared validation, including protection of project and dependency paths.

use super::{AudioCodec, CustomEncoding, ExportOptions, VideoCodec};
use ct_engine::captions::CaptionExport;
use ct_engine::export::PassMode;
use ct_media::{Container, RateControl};
use ct_model::{FrameRate, Project, Time, time::TICKS_PER_SECOND};
use std::path::{Path, PathBuf};

/// RGBA-equivalent bytes an ordinary GIF export may plan to buffer. The palette is
/// computed from all frames, so the filter graph holds every frame until the end.
pub(crate) const GIF_BUFFER_BUDGET_BYTES: u128 = 2 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GifBufferError {
    /// The range or frame clock cannot be represented.
    Unrepresentable,
    /// The planned frames exceed the byte budget.
    OverBudget,
}

/// Planned GIF frames for `range`, after checking that their RGBA-equivalent input
/// (which the palette filter buffers until the end) stays within `budget` bytes.
/// Matches `ct_engine::export::frame_count` with every intermediate kept wide.
pub(crate) fn gif_buffer_input(
    range: (Time, Time),
    frame_rate: FrameRate,
    size: [u32; 2],
    budget: u128,
) -> Result<u64, GifBufferError> {
    let invalid = GifBufferError::Unrepresentable;
    let ticks = range
        .1
        .ticks()
        .checked_sub(range.0.ticks())
        .and_then(|ticks| u128::try_from(ticks).ok())
        .filter(|ticks| *ticks > 0)
        .ok_or(invalid)?;
    let numerator = u128::from(frame_rate.num);
    let denominator = u128::from(frame_rate.den)
        .checked_mul(TICKS_PER_SECOND as u128)
        .filter(|value| *value > 0)
        .ok_or(invalid)?;
    if numerator == 0 {
        return Err(invalid);
    }
    let floor = ticks.checked_mul(numerator).ok_or(invalid)? / denominator;
    // Match existing frame_count: floor frames, plus one only when the rounded
    // time_of_frame(floor) is before the end.
    let rounded = floor
        .checked_mul(denominator)
        .and_then(|value| value.checked_add(numerator / 2))
        .ok_or(invalid)?
        / numerator;
    let planned = floor
        .checked_add(u128::from(rounded < ticks))
        .ok_or(invalid)?;
    if floor > i64::MAX as u128 || rounded > i64::MAX as u128 || planned > i64::MAX as u128 {
        return Err(invalid);
    }
    let bytes = planned
        .checked_mul(u128::from(size[0]))
        .and_then(|value| value.checked_mul(u128::from(size[1])))
        .and_then(|value| value.checked_mul(4))
        .ok_or(invalid)?;
    if bytes > budget {
        return Err(GifBufferError::OverBudget);
    }
    u64::try_from(planned).map_err(|_| invalid)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidationError {
    Dimensions,
    FrameRate,
    Range,
    /// The GIF's buffered frames would exceed `GIF_BUFFER_BUDGET_BYTES`.
    GifTooLong,
    Codecs,
    Rate,
    Passes,
    Captions,
    FastStart,
    Source,
    Exists(PathBuf),
    Path,
    Io(String),
}
impl ValidationError {
    pub fn localized(&self) -> String {
        ct_i18n::tr(match self {
            Self::Dimensions => "export-invalid-dimensions",
            Self::FrameRate => "export-invalid-fps",
            Self::Range => "export-invalid-range",
            Self::GifTooLong => "export-gif-too-long",
            Self::Codecs => "export-invalid-codecs",
            Self::Rate => "export-invalid-rate",
            Self::Passes => "export-invalid-passes",
            Self::Captions => "export-invalid-captions",
            Self::FastStart => "export-invalid-fast-start",
            Self::Source => "export-protected-path",
            Self::Exists(_) => "export-output-exists",
            Self::Path => "export-invalid-path",
            Self::Io(_) => "export-output-access",
        })
    }
}

pub(super) fn video_supported(container: Container, codec: VideoCodec) -> bool {
    match container {
        Container::Matroska => true,
        Container::Mp4 => matches!(codec, VideoCodec::H264 | VideoCodec::Hevc | VideoCodec::Av1),
        Container::Mov => matches!(
            codec,
            VideoCodec::H264 | VideoCodec::Hevc | VideoCodec::ProRes | VideoCodec::DnxHr
        ),
        Container::WebM => matches!(codec, VideoCodec::Vp9 | VideoCodec::Av1),
        Container::Avi => codec == VideoCodec::H264,
        _ => false,
    }
}
pub(super) fn audio_supported(container: Container, codec: AudioCodec) -> bool {
    match container {
        Container::Matroska => true,
        Container::Mp4 => matches!(codec, AudioCodec::Aac | AudioCodec::Mp3),
        Container::Mov => matches!(codec, AudioCodec::Aac | AudioCodec::Pcm | AudioCodec::Mp3),
        Container::WebM => codec == AudioCodec::Opus,
        Container::Avi => matches!(codec, AudioCodec::Mp3 | AudioCodec::Pcm),
        Container::Ogg => matches!(codec, AudioCodec::Opus | AudioCodec::Flac),
        Container::Wav => codec == AudioCodec::Pcm,
        Container::Mp3 => codec == AudioCodec::Mp3,
        Container::Flac => codec == AudioCodec::Flac,
        Container::Gif => false,
    }
}

pub(super) fn encoding(options: &ExportOptions, c: &CustomEncoding) -> Result<(), ValidationError> {
    if c.video
        .is_some_and(|codec| !video_supported(c.container, codec))
        || c.audio
            .is_some_and(|codec| !audio_supported(c.container, codec))
        || (c.video.is_none() && c.audio.is_none() && c.container != Container::Gif)
        || (c.container == Container::Gif && (c.video.is_some() || c.audio.is_some()))
    {
        return Err(ValidationError::Codecs);
    }
    if c.audio.is_some_and(AudioCodec::has_bitrate) && !(8_000..=512_000).contains(&c.audio_bitrate)
    {
        return Err(ValidationError::Rate);
    }
    if let Some(rate) = c.rate {
        if c.video.is_none_or(|video| !video.has_rate_control()) {
            return Err(ValidationError::Rate);
        }
        let valid = match rate {
            RateControl::Quality(value) => {
                value
                    <= if matches!(c.video, Some(VideoCodec::H264 | VideoCodec::Hevc)) {
                        51
                    } else {
                        63
                    }
            }
            RateControl::Cbr { bitrate, buffer } => {
                (1_000..=1_000_000_000).contains(&bitrate)
                    && (1_000..=i32::MAX as u64).contains(&buffer)
            }
            RateControl::Vbr {
                average,
                max,
                buffer,
            } => {
                (1_000..=1_000_000_000).contains(&average)
                    && max >= average
                    && max <= 1_000_000_000
                    && (1_000..=i32::MAX as u64).contains(&buffer)
            }
            RateControl::Bitrate { .. } => false,
        };
        if !valid {
            return Err(ValidationError::Rate);
        }
    }
    if c.passes == PassMode::Two
        && (options.hardware
            || !matches!(
                c.video,
                Some(VideoCodec::H264 | VideoCodec::Hevc | VideoCodec::Vp9)
            )
            || !matches!(c.rate, Some(RateControl::Vbr { .. })))
    {
        return Err(ValidationError::Passes);
    }
    let soft = matches!(options.captions, CaptionExport::Soft | CaptionExport::Ass);
    if soft
        && (c.video.is_none()
            || !matches!(
                c.container,
                Container::Mp4 | Container::Mov | Container::Matroska
            )
            || (options.captions == CaptionExport::Ass && c.container != Container::Matroska))
    {
        return Err(ValidationError::Captions);
    }
    if options.fast_start && !matches!(c.container, Container::Mp4 | Container::Mov) {
        return Err(ValidationError::FastStart);
    }
    Ok(())
}

fn identity(path: &Path) -> Option<String> {
    let absolute = path
        .canonicalize()
        .or_else(|_| std::path::absolute(path))
        .ok()?;
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            std::path::Component::ParentDir => {
                normalized.pop();
            }
            std::path::Component::CurDir => {}
            component => normalized.push(component),
        }
    }
    let text = normalized.to_string_lossy().into_owned();
    // canonicalize() uses extended-length Windows spelling, while absolute()
    // may use ordinary spelling for a missing output or source. Those names
    // must retain the same protected identity even before either file exists.
    #[cfg(windows)]
    let text = match normalized.components().next() {
        Some(std::path::Component::Prefix(prefix)) => match prefix.kind() {
            std::path::Prefix::VerbatimDisk(_) => text[4..].to_owned(),
            std::path::Prefix::VerbatimUNC(_, _) => format!("\\\\{}", &text[8..]),
            _ => text,
        },
        _ => text,
    };
    Some(if cfg!(windows) {
        text.to_lowercase()
    } else {
        text
    })
}
pub(super) fn protect_sources(
    project: &Project,
    project_path: Option<&Path>,
    output: &Path,
) -> Result<(), ValidationError> {
    if output.file_name().is_none() || output.as_os_str().is_empty() {
        return Err(ValidationError::Path);
    }
    let target = identity(output).ok_or(ValidationError::Path)?;
    if project_path
        .and_then(identity)
        .is_some_and(|path| path == target)
    {
        return Err(ValidationError::Source);
    }
    let mut protected = false;
    project.clone().for_each_path_mut(|path| {
        if !path.as_os_str().is_empty() && identity(path).is_some_and(|path| path == target) {
            protected = true;
        }
    });
    if protected {
        return Err(ValidationError::Source);
    }
    Ok(())
}

/// User destinations are always new files. This also rejects hard links/symlinks
/// to source files without relying on platform-specific file identity APIs.
pub fn validate_destination(
    project: &Project,
    project_path: Option<&Path>,
    output: &Path,
) -> Result<(), ValidationError> {
    protect_sources(project, project_path, output)?;
    match std::fs::symlink_metadata(output) {
        Ok(_) => Err(ValidationError::Exists(output.into())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(ValidationError::Io(error.to_string())),
    }
}

impl std::fmt::Display for ValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.localized())
    }
}
impl std::error::Error for ValidationError {}

#[cfg(all(test, windows))]
#[path = "validation_path_tests.rs"]
mod path_tests;
