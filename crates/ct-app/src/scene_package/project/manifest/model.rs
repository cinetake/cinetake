//! The typed result of an admission under `project-cut-1`, in package units: times
//! are flicks, gains are decibels, and ids are the package's own.

use crate::scene_package::reader::{InventoryFile, report::Report};
use ct_model::{FrameRate, Time};
use serde::Serialize;
use serde_json::Value;

/// A project package admitted under `project-cut-1`.
#[derive(Clone, Debug)]
pub struct Manifest {
    pub package_id: String,
    pub project_ref: String,
    pub revision: String,
    pub language: Option<String>,
    pub canvas: Canvas,
    pub disclosure: Disclosure,
    /// Video and audio media in package order. Fonts are ignored (PRF-011).
    pub media: Vec<Medium>,
    pub duration: Time,
    pub picture: PictureTrack,
    pub sound: Vec<SoundTrack>,
    pub captions: Option<CaptionTrack>,
    pub chapters: Vec<Chapter>,
    /// Ids of the writer's scenes and shots, which this reader does not keep.
    pub scenes: Vec<String>,
    pub shots: Vec<String>,
    /// Optional features the reader falls back for, in the order they are declared.
    pub approximations: Vec<Approximation>,
    pub files: Vec<InventoryFile>,
    pub raw: Value,
    pub report: Report,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    pub frame_rate: FrameRate,
    /// Always 48,000 under this profile.
    pub sample_rate: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Review {
    Yes,
    No,
    Unreviewed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disclosure {
    pub deepfake: Review,
    pub youtube_gen_ai: Review,
    /// Name and RFC 3339 time of the review, as written.
    pub reviewed_by: Option<(String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Medium {
    pub id: String,
    pub name: Option<String>,
    pub path: String,
    pub duration: Time,
    pub format: Format,
    pub provenance: Provenance,
    pub rights: Rights,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Format {
    Video {
        width: u32,
        height: u32,
        frame_rate: FrameRate,
        audio_streams: Vec<AudioFormat>,
    },
    Audio(AudioFormat),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioFormat {
    pub sample_rate: u32,
    pub channels: u8,
    pub language: Option<String>,
}

/// The provenance a medium declares, kept as written (spec 11.1): the editor's own
/// type for it, which serializes with the member names of the package and is what a
/// media item of a project carries.
pub use ct_model::provenance::{
    AssertedBy, Asserter, Provenance, ProvenanceStatus, Segment, Stream,
};

/// Declared, not interpreted by this reader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rights {
    pub redistributable: bool,
    pub license: String,
    pub source: String,
    pub attribution: Option<String>,
    pub license_path: Option<String>,
}

/// The one video track. Its items are videos of the canvas's size and frame rate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PictureTrack {
    pub id: String,
    pub name: Option<String>,
    /// A hidden track is imported hidden, with its items, and owes no marking.
    pub hidden: bool,
    pub items: Vec<PictureItem>,
    pub transitions: Vec<Transition>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PictureItem {
    pub id: String,
    pub media_id: String,
    pub start: Time,
    pub duration: Time,
    pub source_in: Time,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transition {
    pub id: String,
    pub from_item: String,
    pub to_item: String,
    pub kind: TransitionKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransitionKind {
    /// The core fade; the profile admits it with equal halves only.
    FadeThroughBlack { half: Time },
    /// Every other type needs a feature this reader lacks, or is unknown to version
    /// 1.0, and falls back to a hard cut at the cut point (spec 12.4, Appendix B).
    HardCut { declared: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SoundRole {
    Narration,
    Music,
    Effects,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SoundTrack {
    pub id: String,
    pub name: Option<String>,
    pub role: SoundRole,
    pub language: Option<String>,
    pub gain_db: f64,
    pub muted: bool,
    pub items: Vec<SoundItem>,
}

/// An item on an audio medium, played forward at speed 1 at a constant gain.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundItem {
    pub id: String,
    pub media_id: String,
    pub start: Time,
    pub duration: Time,
    pub source_in: Time,
    pub gain_db: f64,
    /// Linear ramps of the amplitude; zero where the item names none.
    pub fade_in: Time,
    pub fade_out: Time,
    pub muted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CaptionTrack {
    pub id: String,
    pub name: Option<String>,
    pub language: String,
    pub style: CaptionStyle,
    pub cues: Vec<Cue>,
    /// Cues whose words were validated and are not kept (spec 9.10).
    pub cues_with_words: usize,
}

/// The core caption style (spec 9.9) as fractions of the canvas height; colours
/// are `#RRGGBB`. It serializes with the member names of the package.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptionStyle {
    pub size_fraction: f64,
    pub bottom_fraction: f64,
    /// Always 0.9 under this profile.
    pub max_width_fraction: f64,
    pub text_color: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline_width: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cue {
    pub id: Option<String>,
    pub start: Time,
    pub end: Time,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chapter {
    pub id: String,
    pub start: Time,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Approximation {
    pub feature: String,
    /// What the reader does instead; `None` for a feature version 1.0 does not
    /// know, whose values fall back as their fields define.
    pub fallback: Option<&'static str>,
}
