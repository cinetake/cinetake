//! Project data model.
//!
//! This crate is pure Rust without I/O dependencies on media libraries, so every
//! editing operation can be unit-tested in isolation.

pub mod animation;
pub mod annotation;
pub mod audio;
pub mod background;
pub mod behavior;
pub mod callouts;
pub mod camera;
pub mod captions;
pub mod cursor;
pub mod cursor_edit;
pub mod cursor_effects;
pub mod custom_color;
pub mod effects;
pub mod history;
pub mod lottie;
pub mod matte;
pub mod media;
pub mod media_replacement;
pub mod motion;
pub mod project;
pub mod project_theme;
pub mod provenance;
pub mod recording_drawing;
pub mod sketch;
pub mod snap;
pub mod speed;
pub mod svg;
pub mod time;
pub mod timed_layout;
pub mod timeline;
pub mod training;
pub mod transcript;
pub mod transition;
pub mod zoom;

#[cfg(test)]
mod motion_tests;

pub use animation::{Animatable, Easing, Keyframe, Lerp};
pub use annotation::Annotation;
pub use background::{Background, BackgroundKind};
pub use captions::CaptionTypewriter;
pub use effects::VisualEffects;
pub use history::{Editor, Gesture};
pub use media::{AudioStreamInfo, MediaId, MediaInfo, MediaItem, MediaKind, VideoStreamInfo};
pub use project::{Project, ProjectError, ProjectSettings};
pub use speed::Speed;
pub use time::{FrameRate, Time};
pub use timeline::{
    AudioProps, Clip, ClipId, ClipMarker, ClipRef, ClipSource, ClipboardContent,
    CompositionExtract, Edge, EditError, EditLinkId, EditResult, Group, LinkId, Marker,
    MarkerAddress, MarkerId, ResolvedMarker, ResolvedMarkerRef, SyncGroupId, Timeline, Track,
    TrackId, Transform,
};
