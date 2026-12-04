//! Cinetake desktop application: editor UI, recorder UI and command-line entry points.

pub mod actions;
pub mod alignment_review;
pub mod app;
pub mod app_icon;
pub mod asset_library;
mod background_model;
pub mod batch_export;
pub mod canvas_render;
mod caption_notices;
pub mod cli;
pub mod composition_levels;
pub mod custom_color;
pub mod document;
pub mod duplication;
mod embedded_artwork;
pub mod export_delivery;
pub mod export_marking;
pub mod export_presets;
pub mod filmstrip;
pub mod fonts;
pub mod fuzzy;
pub mod html_export;
pub mod image_sequence_import;
pub mod lottie_artwork;
mod mask_analysis;
pub mod media_browser;
pub mod media_cache;
pub mod media_library;
pub mod media_replace;
mod model_fetch;
pub mod palette_commands;
pub mod preferences;
pub mod preview;
pub mod project_format;
pub mod project_package;
pub mod proxies;
pub mod quick_layout;
pub mod recording_drawings;
pub mod recording_layout;
mod recording_paths;
pub mod recording_placement;
pub mod recording_recovery;
pub mod scene_package;
pub mod scoped_editor;
pub mod screenshot_tutorial;
pub mod settings;
pub mod shortcuts;
pub mod silence_review;
pub mod svg_artwork;
pub mod theme;
pub mod timed_layout;
pub mod timed_layout_review;
pub mod training_review;
pub mod transcription_review;
pub mod ui;
mod update_check;
#[cfg(windows)]
mod win_http;

pub use app::EditorApp;

#[cfg(test)]
#[path = "../../../tools/test_support/p4_joint_stream.rs"]
mod p4_joint_stream;

#[cfg(test)]
mod isolated_ui_test;

#[cfg(test)]
#[path = "../../ct-engine/tests/audio_spectrum_integration/fixture.rs"]
pub(crate) mod spectrum_test_fixture;

#[cfg(test)]
#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;

pub mod automation;
#[cfg(test)]
#[path = "../../../tools/test_support/failure_artifacts.rs"]
pub(crate) mod test_failure_artifacts;
