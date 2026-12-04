//! Playback engine.
//!
//! - [`MediaPlayer`] plays a single file (media bin preview).
//! - [`TimelinePlayer`] plays the project timeline (one decoder per visible clip plus
//!   the audio mixer); [`composition`] turns the project into compositor scenes.

pub mod annotations;
pub mod audio_alignment;
pub mod audio_analysis;
pub mod audio_levels;
pub mod background_masks;
pub mod backgrounds;
pub mod camera;
pub mod captions;
mod click_audio;
mod click_visual;
mod clock;
pub mod composition;
pub mod cursor_assets;
pub mod device_frames;
pub mod export;
pub mod freeze_region;
mod group_audio;
pub mod layer_style;
pub mod lut;
pub mod mattes;
pub mod media_demand;
pub mod mixer;
mod motion_blur;
mod nested;
mod nested_captions;
mod player;
pub mod preview_sources;
pub mod scene_cache;
pub mod silence_analysis;
mod svg_rasters;
mod timed_voice;
mod timeline_player;
pub mod transcription;
mod transitions;
mod video_worker;
pub mod watermark;

pub use clock::PlaybackClock;
pub use player::{MediaPlayer, PlayerEvent};
pub use timeline_player::TimelinePlayer;

#[cfg(test)]
#[path = "../tests/audio_interrupt/support.rs"]
mod audio_interrupt_support;

#[cfg(test)]
#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;
