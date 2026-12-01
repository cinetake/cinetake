//! Typed custom export choices; legacy formats remain convenient combinations.

use super::{Format, Quality};
use ct_engine::captions::CaptionExport;
use ct_engine::export::{OutputFit, PassMode};
use ct_media::{Container, RateControl};
use ct_model::{FrameRate, Time};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoCodec {
    H264,
    Hevc,
    Av1,
    Vp9,
    ProRes,
    DnxHr,
}

impl VideoCodec {
    pub const ALL: [Self; 6] = [
        Self::H264,
        Self::Hevc,
        Self::Av1,
        Self::Vp9,
        Self::ProRes,
        Self::DnxHr,
    ];
    pub fn id(self) -> &'static str {
        match self {
            Self::H264 => "h264",
            Self::Hevc => "hevc",
            Self::Av1 => "av1",
            Self::Vp9 => "vp9",
            Self::ProRes => "prores",
            Self::DnxHr => "dnxhr",
        }
    }
    pub fn encoder(self) -> &'static str {
        match self {
            Self::H264 => "libx264",
            Self::Hevc => "libx265",
            Self::Av1 => "libsvtav1",
            Self::Vp9 => "libvpx-vp9",
            Self::ProRes => "prores_ks",
            Self::DnxHr => "dnxhd",
        }
    }
    pub fn hardware(self) -> &'static [&'static str] {
        match self {
            Self::H264 => &["h264_nvenc", "h264_amf", "h264_qsv"],
            Self::Hevc => &["hevc_nvenc", "hevc_amf", "hevc_qsv"],
            Self::Av1 => &["av1_nvenc", "av1_amf", "av1_qsv"],
            _ => &[],
        }
    }
    pub fn from_id(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|codec| codec.id() == value)
    }
    pub fn has_rate_control(self) -> bool {
        !matches!(self, Self::ProRes | Self::DnxHr)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioCodec {
    Aac,
    Opus,
    Mp3,
    Flac,
    Pcm,
}
impl AudioCodec {
    pub const ALL: [Self; 5] = [Self::Aac, Self::Opus, Self::Mp3, Self::Flac, Self::Pcm];
    pub fn id(self) -> &'static str {
        match self {
            Self::Aac => "aac",
            Self::Opus => "opus",
            Self::Mp3 => "mp3",
            Self::Flac => "flac",
            Self::Pcm => "pcm",
        }
    }
    pub fn encoder(self) -> &'static str {
        match self {
            Self::Aac => "aac",
            Self::Opus => "libopus",
            Self::Mp3 => "libmp3lame",
            Self::Flac => "flac",
            Self::Pcm => "pcm_s16le",
        }
    }
    pub fn from_id(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|codec| codec.id() == value)
    }
    pub fn has_bitrate(self) -> bool {
        !matches!(self, Self::Flac | Self::Pcm)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExportPreset {
    #[default]
    Current,
    Hd1080,
    Uhd4k,
    Hd720,
    Vertical,
    Web,
    Archive,
    Custom,
}
impl ExportPreset {
    pub const ALL: [Self; 8] = [
        Self::Current,
        Self::Hd1080,
        Self::Uhd4k,
        Self::Hd720,
        Self::Vertical,
        Self::Web,
        Self::Archive,
        Self::Custom,
    ];
    pub fn id(self) -> &'static str {
        match self {
            Self::Current => "project",
            Self::Hd1080 => "1080p",
            Self::Uhd4k => "4k",
            Self::Hd720 => "720p",
            Self::Vertical => "vertical",
            Self::Web => "web",
            Self::Archive => "archive",
            Self::Custom => "custom",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Current => "export-preset-project",
            Self::Hd1080 => "export-preset-1080",
            Self::Uhd4k => "export-preset-4k",
            Self::Hd720 => "export-preset-720",
            Self::Vertical => "export-preset-vertical",
            Self::Web => "export-preset-web",
            Self::Archive => "export-preset-archive",
            Self::Custom => "export-custom",
        }
    }
    pub fn from_id(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|preset| preset.id() == value)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CustomEncoding {
    pub container: Container,
    pub video: Option<VideoCodec>,
    pub audio: Option<AudioCodec>,
    /// None retains the ordinary quality presets; Some is explicit rate control.
    pub rate: Option<RateControl>,
    pub passes: PassMode,
    pub audio_bitrate: u64,
}
impl Default for CustomEncoding {
    fn default() -> Self {
        Self {
            container: Container::Mp4,
            video: Some(VideoCodec::H264),
            audio: Some(AudioCodec::Aac),
            rate: None,
            passes: PassMode::Single,
            audio_bitrate: 192_000,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExportOptions {
    pub captions: CaptionExport,
    pub format: Format,
    pub quality: Quality,
    pub hardware: bool,
    pub short_side: Option<u32>,
    pub exact_size: Option<[u32; 2]>,
    pub frame_rate: Option<FrameRate>,
    pub range: Option<(Time, Time)>,
    pub chapters: bool,
    pub preset: ExportPreset,
    pub custom: CustomEncoding,
    pub fit: OutputFit,
    pub fast_start: bool,
    /// Say in the file that it contains synthetic media when it does. On unless
    /// the person switches it off for an export.
    pub mark_synthetic: bool,
}
impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            captions: Default::default(),
            format: Format::Mp4H264,
            quality: Quality::High,
            hardware: true,
            short_side: None,
            exact_size: None,
            frame_rate: None,
            range: None,
            chapters: true,
            preset: ExportPreset::Current,
            custom: Default::default(),
            fit: OutputFit::Contain,
            fast_start: false,
            mark_synthetic: true,
        }
    }
}

impl ExportOptions {
    pub fn encoding(&self) -> CustomEncoding {
        if self.format == Format::Custom {
            return self.custom.clone();
        }
        let mut c = CustomEncoding::default();
        match self.format {
            Format::MkvH264 => c.container = Container::Matroska,
            Format::Mp4H264 => {}
            Format::Mp4Hevc => c.video = Some(VideoCodec::Hevc),
            Format::Mp4Av1 => c.video = Some(VideoCodec::Av1),
            Format::WebmVp9 => {
                c.container = Container::WebM;
                c.video = Some(VideoCodec::Vp9);
                c.audio = Some(AudioCodec::Opus);
                c.audio_bitrate = 160_000;
            }
            Format::MovProRes => {
                c.container = Container::Mov;
                c.video = Some(VideoCodec::ProRes);
                c.audio = Some(AudioCodec::Pcm);
            }
            Format::Gif => {
                c.container = Container::Gif;
                c.video = None;
                c.audio = None;
            }
            Format::AudioM4a => {
                c.video = None;
                c.audio_bitrate = 256_000;
            }
            Format::AudioMp3 => {
                c.container = Container::Mp3;
                c.video = None;
                c.audio = Some(AudioCodec::Mp3);
                c.audio_bitrate = 256_000;
            }
            Format::AudioWav => {
                c.container = Container::Wav;
                c.video = None;
                c.audio = Some(AudioCodec::Pcm);
            }
            Format::AudioFlac => {
                c.container = Container::Flac;
                c.video = None;
                c.audio = Some(AudioCodec::Flac);
            }
            Format::Custom => unreachable!(),
        }
        c
    }
    pub fn customize(&mut self) {
        self.custom = self.encoding();
        self.format = Format::Custom;
        self.preset = ExportPreset::Custom;
    }
    /// UI codec changes must not retain flags whose controls become unavailable.
    /// CLI requests are validated as supplied, and explicit captions stay visible.
    pub fn normalize_ui_flags(&mut self) {
        let encoding = self.encoding();
        if !matches!(encoding.container, Container::Mp4 | Container::Mov) {
            self.fast_start = false;
        }
        if encoding
            .video
            .is_none_or(|codec| codec.hardware().is_empty())
        {
            self.hardware = false;
        }
    }
    pub fn has_video(&self) -> bool {
        let c = self.encoding();
        c.video.is_some() || c.container == Container::Gif
    }
    pub fn extension(&self) -> &'static str {
        let c = self.encoding();
        match c.container {
            Container::Mp4 if c.video.is_none() => "m4a",
            Container::Mp4 => "mp4",
            Container::Matroska => "mkv",
            Container::Mov => "mov",
            Container::WebM => "webm",
            Container::Avi => "avi",
            Container::Gif => "gif",
            Container::Wav => "wav",
            Container::Mp3 => "mp3",
            Container::Flac => "flac",
            Container::Ogg => "ogg",
        }
    }
    pub fn apply_preset(&mut self, preset: ExportPreset) {
        if preset == ExportPreset::Custom {
            self.customize();
            return;
        }
        let range = self.range;
        let captions = self.captions;
        let chapters = self.chapters;
        *self = Self {
            preset,
            range,
            captions,
            chapters,
            ..Self::default()
        };
        self.exact_size = match preset {
            ExportPreset::Hd1080 => Some([1920, 1080]),
            ExportPreset::Uhd4k => Some([3840, 2160]),
            ExportPreset::Hd720 | ExportPreset::Web => Some([1280, 720]),
            ExportPreset::Vertical => Some([1080, 1920]),
            _ => None,
        };
        self.fast_start = preset == ExportPreset::Web;
        if preset == ExportPreset::Archive {
            self.format = Format::MovProRes;
            self.quality = Quality::Best;
            self.hardware = false;
        }
    }
}
