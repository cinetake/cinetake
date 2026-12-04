//! Editor window layout.
//!
//! ```text
//! ┌──────────────────────── menu bar ─────────────────────────┐
//! ├──────────────────────── toolbar ──────────────────────────┤
//! │tabs│ drawer │            canvas             │ properties  │
//! │    │        ├──────── transport ────────────┤             │
//! ├────┴────────┴───────── timeline ──────────────┴─────────────┤
//! └────────────────────────────────────────────────────────────┘
//! ```

pub mod about;
pub mod annotation_props;
pub mod annotations;
pub mod audio_fx;
pub(crate) mod audio_stream;
pub mod backgrounds;
pub mod batch_export;
pub mod behaviors;
pub mod camera;
pub mod canvas;
pub mod captions;
pub mod clip_links;
pub mod composition_view;
pub mod cursor_edit;
pub mod cursor_effects;
pub mod dialogs;
pub mod direction;
pub mod export_dialog;
pub mod fullscreen_preview;
pub mod goto_time;
pub mod groups;
pub mod image_sequence;
pub mod library;
pub mod markers;
pub mod mattes;
pub mod media_bin;
pub mod menu_bar;
pub mod motion_canvas;
pub mod narration;
pub mod palette;
pub mod picture_region;
pub mod preferences;
pub mod project_format;
pub mod project_package;
pub mod project_props;
pub mod project_theme;
pub mod properties;
pub mod proxy_batch;
pub mod quick_layout;
#[cfg(windows)]
pub mod recorder;
pub mod recorder_palette;
pub mod recorder_region;
#[cfg(windows)]
pub mod recorder_webcam;
pub(crate) mod scene_sample_error;
pub mod speed;
pub mod stage;
pub mod timeline;
pub mod toolbar;
pub mod tools;
pub mod track_settings;
pub mod transitions;
pub mod visual_fx;
pub mod visual_fx_props;
pub mod widgets;
pub mod zoom_pan;
