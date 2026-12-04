//! Project: settings, media list and timeline, with JSON persistence.

use std::io::Write;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::media::{MediaId, MediaItem};
use crate::time::FrameRate;
use crate::timeline::Timeline;

/// Current project file schema version. Files are written with the oldest version
/// that holds everything they use (see [`Project::required_version`]).
pub const PROJECT_VERSION: u32 = BACKGROUND_REMOVAL_VERSION;
const MEDIA_PROVENANCE_VERSION: u32 = 50;
const CONTENT_MOTION_BLUR_VERSION: u32 = 51;
const BACKGROUND_REMOVAL_VERSION: u32 = 52;

#[cfg(test)]
mod audio_format_tests;
#[cfg(test)]
mod background_removal_format_tests;
mod clipboard;
mod media_ids;
#[cfg(test)]
mod spectrum_style_format_tests;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectSettings {
    /// Canvas (output) size in pixels.
    pub canvas: [u32; 2],
    pub frame_rate: FrameRate,
    pub sample_rate: u32,
    /// Canvas background color (RGBA).
    pub background: [u8; 4],
    /// Image drawn over every frame (preview and export).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watermark: Option<Watermark>,
}

impl Default for ProjectSettings {
    fn default() -> Self {
        Self {
            canvas: [1920, 1080],
            frame_rate: FrameRate::FPS_30,
            sample_rate: 48_000,
            background: [0, 0, 0, 255],
            watermark: None,
        }
    }
}

impl ProjectSettings {
    /// The editor and render clocks require a nonempty canvas and positive rates.
    fn validate(&self) -> Result<(), ProjectError> {
        if self.canvas.contains(&0) {
            return Err(ProjectError::Invalid(
                "project canvas dimensions must be positive".into(),
            ));
        }
        if self.frame_rate.num == 0 || self.frame_rate.den == 0 {
            return Err(ProjectError::Invalid(
                "project frame rate must be positive".into(),
            ));
        }
        if self.sample_rate == 0 {
            return Err(ProjectError::Invalid(
                "project audio sample rate must be positive".into(),
            ));
        }
        Ok(())
    }
}

/// Where a watermark sits on the canvas.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Anchor {
    TopLeft,
    TopRight,
    BottomLeft,
    #[default]
    BottomRight,
    Center,
}

impl Anchor {
    pub const ALL: [Anchor; 5] = [
        Anchor::TopLeft,
        Anchor::TopRight,
        Anchor::BottomLeft,
        Anchor::BottomRight,
        Anchor::Center,
    ];
}

/// An image (logo) drawn over every frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Watermark {
    /// Off keeps the settings without drawing the image.
    pub enabled: bool,
    pub path: PathBuf,
    pub anchor: Anchor,
    /// Image width as a fraction of the canvas width.
    pub size: f32,
    pub opacity: f32,
    /// Distance from the canvas edges in canvas pixels.
    pub margin: f32,
}

impl Default for Watermark {
    fn default() -> Self {
        Self {
            enabled: true,
            path: PathBuf::new(),
            anchor: Anchor::BottomRight,
            size: 0.12,
            opacity: 0.7,
            margin: 32.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub version: u32,
    pub settings: ProjectSettings,
    pub media: Vec<MediaItem>,
    pub timeline: Timeline,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<crate::project_theme::ProjectTheme>,
    /// Absolute root-composition quiz and navigation metadata.
    #[serde(default, skip_serializing_if = "crate::training::Training::is_default")]
    pub training: crate::training::Training,
    /// Reviewed source analysis survives missing/replaced media without becoming captions.
    #[serde(
        default,
        skip_serializing_if = "crate::transcript::TranscriptStore::is_empty"
    )]
    pub transcripts: crate::transcript::TranscriptStore,
    #[serde(default)]
    next_media_id: u64,
    #[serde(skip)]
    reserved_media_ids: crate::media::MediaIdReservations,
    #[serde(skip)]
    pub(crate) media_replacements: clipboard::MediaReplacements,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            version: PROJECT_VERSION,
            settings: ProjectSettings::default(),
            media: Vec::new(),
            timeline: Timeline::with_tracks(2),
            theme: None,
            training: crate::training::Training::default(),
            transcripts: crate::transcript::TranscriptStore::default(),
            next_media_id: 0,
            reserved_media_ids: Default::default(),
            media_replacements: Default::default(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("invalid project file: {0}")]
    Format(#[from] serde_json::Error),
    #[error("project was created by a newer version (format {0})")]
    TooNew(u32),
    #[error("project is inconsistent: {0}")]
    Invalid(String),
}

impl Project {
    pub fn media(&self, id: MediaId) -> Option<&MediaItem> {
        self.media.iter().find(|m| m.id == id)
    }

    /// Screen input metadata for this exact video source, excluding camera/audio parts.
    pub fn cursor_path(&self, clip: &crate::Clip) -> Option<&Path> {
        let crate::ClipSource::Media {
            media,
            video_stream: Some(stream),
            ..
        } = clip.source
        else {
            return None;
        };
        self.media(media)?.cursor_for_video(stream)
    }

    /// Whether any clip uses the media item.
    pub fn is_media_used(&self, id: MediaId) -> bool {
        self.timeline
            .clips_recursive()
            .into_iter()
            .any(|clip| clip.media_references().any(|media| media == id))
    }

    pub fn used_media_ids(&self) -> std::collections::HashSet<MediaId> {
        self.timeline
            .clips_recursive()
            .into_iter()
            .flat_map(crate::Clip::media_references)
            .collect()
    }

    /// Strict referential integrity for imported assets. Ordinary project loading
    /// keeps its legacy behavior for unresolved media so users can recover files.
    pub fn validate_media_references(&self) -> Result<(), String> {
        self.timeline.validate_group_nesting()?;
        let mut ids = std::collections::HashSet::new();
        for media in &self.media {
            if !ids.insert(media.id) {
                return Err(format!("duplicate media id {:?}", media.id));
            }
        }
        for clip in self.timeline.clips_recursive() {
            let matte = clip.effects.matte.and_then(|m| match m.source {
                crate::matte::MatteSource::Media(id) => Some(id),
                crate::matte::MatteSource::Track(_) => None,
            });
            for id in [clip.source.media_id(), matte].into_iter().flatten() {
                if !ids.contains(&id) {
                    return Err(format!(
                        "clip {:?} refers to missing media {:?}",
                        clip.id, id
                    ));
                }
            }
        }
        Ok(())
    }

    /// The oldest file version that can hold this project: 52 for background
    /// removal; 51 for content-inclusive motion blur; 50 for media provenance; 49 for quiz question
    /// types (multiple answers, true/false) or question weights;
    /// 48 for radial or line spectrum styles;
    /// 47 for caption entrance motion (Pop, Grow, Bounce, Rise);
    /// 46 for audio channel modes or the voice equalizer;
    /// 45 for animated sibling Lottie groups;
    /// 44 for custom waveform windows;
    /// 43 for caption Slide In;
    /// 42 for local SVG rectangle clips;
    /// 41 for authored SVG stop opacity;
    /// 40 for an authored radial SVG focus;
    /// 39 for radial SVG gradients;
    /// 38 for camera-inclusive motion blur;
    /// 37 for SVG gradient repeat/reflect;
    /// 36 for SVG linear gradients;
    /// 35 for combined Lottie group motion and animated opacity;
    /// 34 for animated Lottie group opacity;
    /// 33 for Lottie group motion;
    /// 32 for Lottie paint opacity;
    /// 31 for caption typewriter;
    /// 30 for SVG opacity ranges;
    /// 29 for SVG dash state;
    /// 28 for static Lottie group opacity;
    /// 27 for Lottie paint animation;
    /// 26 for estimated word points;
    /// 25 for source transcripts;
    /// 24 for Lottie layer opacity;
    /// 23 for custom color effects;
    /// 22 for Lottie artwork;
    /// 21 for SVG artwork;
    /// 20 for training metadata;
    /// 19 for timed layout recipes;
    /// 18 for custom spectrum bands;
    /// 17 for transform motion blur; 16 for freehand geometry;
    /// 15 for explicit visualizer sources;
    /// 14 for spectrum annotations;
    /// 13 for caption fade curves;
    /// 12 for signed waveforms;
    /// 11 for audio level bars;
    /// 10 for animated crop,
    /// extended transitions, explicit transition easing or click targets/sounds;
    /// Composition cameras and their explicit track/caption roles also require 10.
    /// 9 for sync groups or
    /// recording links (from version 9 on, a link no longer makes clips one recording;
    /// older versions derive that from the links, so a file with links needs 9); 8 for
    /// clip markers or custom track heights; 7 for explicit edit links
    /// or disabled automatic synchronization; 6 for cursor images or
    /// source-time path edits; 5 for a project theme;
    /// 4 for groups;
    /// 3 for captions, behaviors,
    /// motion paths, corner pins, mattes or sketches; 2 for speed, pitch or freeze
    /// regions; otherwise 1. Unused new fields never upgrade an older project.
    pub fn required_version(&self) -> u32 {
        // An older editor would drop the effect when saving and export the clip with
        // its background.
        if self
            .timeline
            .clips_recursive()
            .iter()
            .any(|clip| clip.effects.background_removal.is_some())
        {
            return BACKGROUND_REMOVAL_VERSION;
        }
        // An editor that does not know the statement must refuse the file: opening
        // and saving it would drop the statement, and with it the marking of what
        // is exported from the project.
        if self.uses_content_motion_blur() {
            return CONTENT_MOTION_BLUR_VERSION;
        }
        if self.uses_media_provenance() {
            return MEDIA_PROVENANCE_VERSION;
        }
        if self.training.uses_question_types_or_weights() {
            return 49;
        }
        if self.timeline.uses_spectrum_styles() {
            return 48;
        }
        if self.timeline.uses_caption_motion() {
            return 47;
        }
        if self.uses_audio_channels_or_equalizer() {
            return 46;
        }
        if self.timeline.clips_recursive().iter().any(
            |clip| matches!(&clip.source, crate::ClipSource::Lottie(artwork) if artwork.uses_sibling_group_animation()),
        ) {
            return 45;
        }
        if self.timeline.uses_custom_waveform_window() {
            return 44;
        }
        if self.timeline.uses_caption_slide_in() {
            return 43;
        }
        if self.timeline.clips_recursive().iter().any(|clip| matches!(&clip.source, crate::ClipSource::Svg(artwork) if artwork.uses_clip_rects())) { return 42; }
        if self.timeline.clips_recursive().iter().any(|clip| matches!(&clip.source, crate::ClipSource::Svg(artwork) if artwork.uses_stop_opacity())) { return 41; }
        if self.timeline.clips_recursive().iter().any(|clip| matches!(&clip.source, crate::ClipSource::Svg(artwork) if artwork.uses_radial_focal())) { return 40; }
        if self.timeline.clips_recursive().iter().any(|clip| matches!(&clip.source, crate::ClipSource::Svg(artwork) if artwork.uses_radial_gradients())) { return 39; }
        if self.uses_camera_motion_blur() {
            return 38;
        }
        if self.timeline.clips_recursive().iter().any(
            |clip| matches!(&clip.source, crate::ClipSource::Svg(artwork) if artwork.uses_gradient_spread()),
        ) {
            return 37;
        }
        if self.timeline.clips_recursive().iter().any(
            |clip| matches!(&clip.source, crate::ClipSource::Svg(artwork) if artwork.uses_gradients()),
        ) { return 36; }
        if self.timeline.clips_recursive().iter().any(
            |clip| matches!(&clip.source, crate::ClipSource::Lottie(artwork) if artwork.uses_combined_group_animation()),
        ) { return 35; }
        if self.timeline.clips_recursive().iter().any(
            |clip| matches!(&clip.source, crate::ClipSource::Lottie(artwork) if artwork.uses_animated_group_opacity()),
        ) { return 34; }
        if self.timeline.clips_recursive().iter().any(
            |clip| matches!(&clip.source, crate::ClipSource::Lottie(artwork) if artwork.uses_group_motion()),
        ) {
            return 33;
        }
        if self.timeline.clips_recursive().iter().any(
            |clip| matches!(&clip.source, crate::ClipSource::Lottie(artwork) if artwork.uses_paint_opacity()),
        ) {
            return 32;
        }
        if self.uses_caption_typewriters() {
            return 31;
        }
        let clips = self.timeline.clips_recursive();
        if clips.iter().any(|clip| matches!(&clip.source, crate::ClipSource::Svg(artwork) if artwork.uses_opacity_groups())) {
            return 30;
        }
        if clips.iter().any(|clip| match &clip.source {
            crate::ClipSource::Svg(artwork) => artwork.uses_dashes(),
            crate::ClipSource::Lottie(artwork) => artwork.uses_dashes(),
            _ => false,
        }) {
            return 29;
        }
        if clips.iter().any(
            |clip| matches!(&clip.source, crate::ClipSource::Lottie(artwork) if artwork.uses_group_opacity()),
        ) {
            return 28;
        }
        if clips.iter().any(
            |clip| matches!(&clip.source, crate::ClipSource::Lottie(artwork) if artwork.uses_paint_animation()),
        ) {
            return 27;
        }
        if self
            .transcripts
            .records()
            .iter()
            .any(|record| record.analysis.word_points.is_some())
        {
            return 26;
        }
        if !self.transcripts.is_empty() {
            return 25;
        }
        if clips.iter().any(
            |clip| matches!(&clip.source, crate::ClipSource::Lottie(artwork) if artwork.uses_layer_opacity()),
        ) {
            return 24;
        }
        if clips.iter().any(|clip| clip.effects.custom_color.is_some()) {
            return 23;
        }
        if clips
            .iter()
            .any(|clip| matches!(clip.source, crate::ClipSource::Lottie(_)))
        {
            return 22;
        }
        if clips
            .iter()
            .any(|clip| matches!(clip.source, crate::ClipSource::Svg(_)))
        {
            return 21;
        }
        if !self.training.is_default() {
            return 20;
        }
        if self
            .timeline
            .clips_recursive()
            .iter()
            .any(|clip| clip.timed_layout.is_some())
        {
            return 19;
        }
        if self.timeline.clips_recursive().iter().any(
            |clip| matches!(&clip.source, crate::ClipSource::Annotation(a) if !a.spectrum_bands.is_default()),
        ) {
            return 18;
        }
        if self
            .timeline
            .clips_recursive()
            .iter()
            .any(|clip| clip.effects.motion_blur.is_some())
        {
            return 17;
        }
        if self.timeline.clips_recursive().iter().any(
            |clip| matches!(&clip.source, crate::ClipSource::Annotation(a) if a.freehand.is_some()),
        ) {
            return 16;
        }
        if self.uses_audio_source_bindings() {
            return 15;
        }
        if self.uses_audio_spectrum() {
            return 14;
        }
        if self.uses_caption_fades() {
            return 13;
        }
        if self.uses_audio_waveform() {
            return 12;
        }
        if self.uses_audio_levels() {
            return 11;
        }
        if self.timeline.uses_composition_camera()
            || self.timeline.clips_recursive().iter().any(|clip| {
                clip.transform.crop.is_animated()
                    || clip.cursor.click_sound.is_some()
                    || clip.cursor.clicks.is_some_and(|clicks| {
                        clicks.style != crate::cursor_effects::ClickStyle::Rings
                    })
                    || [clip.transitions.start, clip.transitions.end]
                        .into_iter()
                        .flatten()
                        .any(|transition| transition.requires_version_10())
            })
        {
            return 10;
        }
        if self
            .timeline
            .clips_recursive()
            .iter()
            .any(|clip| clip.sync_group.is_some() || clip.link.is_some())
        {
            return 9;
        }
        if self.timeline.has_track_heights() || self.timeline.has_clip_markers() {
            return 8;
        }
        if self
            .timeline
            .clips_recursive()
            .iter()
            .any(|clip| clip.edit_link.is_some() || clip.auto_sync_disabled)
        {
            return 7;
        }
        if self
            .timeline
            .clips_recursive()
            .iter()
            .any(|c| c.cursor.replacement.is_some() || !c.cursor.path.is_empty())
        {
            return 6;
        }
        if self.theme.is_some() {
            return 5;
        }
        if self
            .timeline
            .tracks
            .iter()
            .flat_map(|t| &t.clips)
            .any(|c| matches!(c.source, crate::ClipSource::Group(_)))
        {
            return 4;
        }
        if !self.timeline.captions.is_empty()
            || self.timeline.tracks.iter().flat_map(|t| &t.clips).any(|c| {
                !c.transform.behaviors.is_empty()
                    || c.transform.motion_path.is_some()
                    || c.transform.corner_pin.is_some()
                    || c.effects.matte.is_some()
                    || matches!(&c.source, crate::ClipSource::Annotation(a) if a.sketch.is_some())
            })
        {
            return 3;
        }
        let uses_version_2 = self.timeline.tracks.iter().flat_map(|t| &t.clips).any(|c| {
            !c.speed.is_normal()
                || c.audio.pitch != 0.0
                || !c.audio.keep_pitch
                || c.effects.freeze.is_some()
        });
        if uses_version_2 { 2 } else { 1 }
    }

    /// Whether a clip (nested ones included, and whatever its source: an effect preset
    /// keeps the audio settings on a color clip) maps its channels or has an equalizer.
    fn uses_audio_channels_or_equalizer(&self) -> bool {
        self.timeline
            .clips_recursive()
            .iter()
            .any(|clip| clip.audio.uses_channels_or_equalizer())
    }

    /// Whether a media item carries a statement about where its content comes from.
    pub fn uses_media_provenance(&self) -> bool {
        self.media.iter().any(|item| item.provenance.is_some())
    }

    /// Whether a clip's motion blur re-evaluates its complete animated picture.
    pub fn uses_content_motion_blur(&self) -> bool {
        self.timeline.clips_recursive().iter().any(|clip| {
            clip.effects
                .motion_blur
                .is_some_and(|blur| blur.include_content)
        })
    }

    fn uses_camera_motion_blur(&self) -> bool {
        self.timeline.clips_recursive().iter().any(|clip| {
            clip.effects
                .motion_blur
                .is_some_and(|blur| blur.include_camera)
        })
    }

    fn validate_provenance(&self) -> Result<(), ProjectError> {
        for statement in self.media.iter().filter_map(|m| m.provenance.as_ref()) {
            statement.validate().map_err(ProjectError::Invalid)?;
        }
        Ok(())
    }

    /// Serializes with media paths relative to `dir` where possible, so a project
    /// folder can be moved together with its media.
    pub fn to_json(&self, dir: Option<&Path>) -> Result<String, ProjectError> {
        self.settings.validate()?;
        self.transcripts
            .validate()
            .map_err(|error| ProjectError::Invalid(error.to_string()))?;
        self.training.validate().map_err(ProjectError::Invalid)?;
        if let Some(theme) = &self.theme {
            theme
                .validate()
                .map_err(|error| ProjectError::Invalid(error.to_string()))?;
        }
        self.timeline
            .validate_group_nesting()
            .map_err(ProjectError::Invalid)?;
        self.timeline
            .validate_audio_sources()
            .map_err(ProjectError::Invalid)?;
        self.timeline
            .validate_cameras()
            .map_err(|error| ProjectError::Invalid(error.to_string()))?;
        self.timeline
            .validate_caption_fades()
            .map_err(ProjectError::Invalid)?;
        for clip in self.timeline.clips_recursive() {
            clip.validate_timed_layout()
                .map_err(|error| ProjectError::Invalid(error.into()))?;
            clip.validate_motion_blur()
                .map_err(|error| ProjectError::Invalid(error.into()))?;
            if let crate::ClipSource::Annotation(annotation) = &clip.source {
                annotation
                    .validate_audio_level_dimensions()
                    .map_err(|error| ProjectError::Invalid(error.into()))?;
                annotation
                    .validate_freehand()
                    .map_err(|error| ProjectError::Invalid(error.into()))?;
            }
            if let crate::ClipSource::Svg(artwork) = &clip.source {
                artwork
                    .validate()
                    .map_err(|error| ProjectError::Invalid(error.to_string()))?;
            }
            clip.validate_lottie().map_err(ProjectError::Invalid)?;
            if let Some(effect) = &clip.effects.custom_color {
                effect
                    .validate_for_source(&clip.source)
                    .map_err(|error| ProjectError::Invalid(error.to_string()))?;
            }
            clip.cursor
                .path
                .validate()
                .map_err(|error| ProjectError::Invalid(error.into()))?;
            if let Some(replacement) = &clip.cursor.replacement {
                replacement
                    .validate()
                    .map_err(|error| ProjectError::Invalid(error.into()))?;
            }
        }
        self.validate_provenance()?;
        let mut copy = self.clone();
        copy.version = self.required_version();
        if let Some(dir) = dir {
            copy.for_each_path_mut(|path| {
                if let Some(rel) = relative_path(path, dir) {
                    *path = rel;
                }
            });
        }
        Ok(serde_json::to_string_pretty(&copy)?)
    }

    /// Parses a project; relative media paths are resolved against `dir`.
    pub fn from_json(json: &str, dir: Option<&Path>) -> Result<Self, ProjectError> {
        let value: serde_json::Value = serde_json::from_str(json)?;
        let version = value.get("version").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        if version > PROJECT_VERSION {
            return Err(ProjectError::TooNew(version));
        }
        let mut project: Project = serde_json::from_value(value)?;
        project.settings.validate()?;
        if version < CONTENT_MOTION_BLUR_VERSION && project.uses_content_motion_blur() {
            return Err(ProjectError::Invalid(
                "content-inclusive motion blur requires format 51".into(),
            ));
        }
        if version < MEDIA_PROVENANCE_VERSION && project.uses_media_provenance() {
            return Err(ProjectError::Invalid(
                "media provenance requires format 50".into(),
            ));
        }
        project.validate_provenance()?;
        if version < 49 && project.training.uses_question_types_or_weights() {
            return Err(ProjectError::Invalid(
                "quiz question types and weights require format 49".into(),
            ));
        }
        if version < 48 && project.timeline.uses_spectrum_styles() {
            return Err(ProjectError::Invalid(
                "radial and line spectrum styles require format 48".into(),
            ));
        }
        if version < 47 && project.timeline.uses_caption_motion() {
            return Err(ProjectError::Invalid(
                "caption entrance motion requires format 47".into(),
            ));
        }
        if version < 46 && project.uses_audio_channels_or_equalizer() {
            return Err(ProjectError::Invalid(
                "audio channel modes and the equalizer require format 46".into(),
            ));
        }
        if version < 45 && project.timeline.clips_recursive().iter().any(
            |clip| matches!(&clip.source, crate::ClipSource::Lottie(artwork) if artwork.uses_sibling_group_animation()),
        ) {
            return Err(ProjectError::Invalid("animated sibling Lottie groups require format 45".into()));
        }
        if version < 44 && project.timeline.uses_custom_waveform_window() {
            return Err(ProjectError::Invalid(
                "custom waveform windows require format 44".into(),
            ));
        }
        if version < 43 && project.timeline.uses_caption_slide_in() {
            return Err(ProjectError::Invalid(
                "caption slide in requires format 43".into(),
            ));
        }
        if version < 42 && project.timeline.clips_recursive().iter().any(|clip| matches!(&clip.source, crate::ClipSource::Svg(artwork) if artwork.uses_clip_rects())) { return Err(ProjectError::Invalid("SVG rectangle clips require format 42".into())); }
        if version < 41 && project.timeline.clips_recursive().iter().any(|clip| matches!(&clip.source, crate::ClipSource::Svg(artwork) if artwork.uses_stop_opacity())) { return Err(ProjectError::Invalid("SVG gradient stop opacity requires format 41".into())); }
        if version < 40 && project.timeline.clips_recursive().iter().any(|clip| matches!(&clip.source, crate::ClipSource::Svg(artwork) if artwork.uses_radial_focal())) { return Err(ProjectError::Invalid("SVG radial focus requires format 40".into())); }
        if version < 39 && project.timeline.clips_recursive().iter().any(|clip| matches!(&clip.source, crate::ClipSource::Svg(artwork) if artwork.uses_radial_gradients())) { return Err(ProjectError::Invalid("SVG radial gradients require format 39".into())); }
        if version < 38 && project.uses_camera_motion_blur() {
            return Err(ProjectError::Invalid(
                "camera-inclusive motion blur requires format 38".into(),
            ));
        }
        if version < 37
            && project.timeline.clips_recursive().iter().any(
                |clip| matches!(&clip.source, crate::ClipSource::Svg(artwork) if artwork.uses_gradient_spread()),
            )
        {
            return Err(ProjectError::Invalid(
                "SVG gradient spread modes require format 37".into(),
            ));
        }
        if version < 36 && project.timeline.clips_recursive().iter().any(
            |clip| matches!(&clip.source, crate::ClipSource::Svg(artwork) if artwork.uses_gradients()),
        ) { return Err(ProjectError::Invalid("SVG linear gradients require format 36".into())); }
        if version < 35 && project.timeline.clips_recursive().iter().any(
            |clip| matches!(&clip.source, crate::ClipSource::Lottie(artwork) if artwork.uses_combined_group_animation()),
        ) { return Err(ProjectError::Invalid("combined Lottie group motion and animated opacity requires format 35".into())); }
        if version < 34 && project.timeline.clips_recursive().iter().any(
            |clip| matches!(&clip.source, crate::ClipSource::Lottie(artwork) if artwork.uses_animated_group_opacity()),
        ) { return Err(ProjectError::Invalid("animated Lottie group opacity requires format 34".into())); }
        if version < 33 && project.timeline.clips_recursive().iter().any(
            |clip| matches!(&clip.source, crate::ClipSource::Lottie(artwork) if artwork.uses_group_motion()),
        ) {
            return Err(ProjectError::Invalid(
                "Lottie group motion requires format 33".into(),
            ));
        }
        if version < 32 && project.timeline.clips_recursive().iter().any(
            |clip| matches!(&clip.source, crate::ClipSource::Lottie(artwork) if artwork.uses_paint_opacity()),
        ) {
            return Err(ProjectError::Invalid(
                "Lottie paint opacity requires format 32".into(),
            ));
        }
        if version < 31 && project.uses_caption_typewriters() {
            return Err(ProjectError::Invalid(
                "caption typewriter requires format 31".into(),
            ));
        }
        project
            .transcripts
            .validate()
            .map_err(|error| ProjectError::Invalid(error.to_string()))?;
        project.training.validate().map_err(ProjectError::Invalid)?;
        if let Some(theme) = &project.theme {
            theme
                .validate()
                .map_err(|error| ProjectError::Invalid(error.to_string()))?;
        }
        if let Some(dir) = dir {
            project.for_each_path_mut(|path| {
                if path.is_relative() && !path.as_os_str().is_empty() {
                    *path = normalize(&dir.join(&*path));
                }
            });
        }
        if version <= 8 {
            // Version 8 and older derive which clips are edited together from their links.
            project.timeline.assign_sync_groups_from_links();
        }
        // Hand-edited files, and clips that loading repaired: members on another clock
        // leave, lone members lose their id.
        project.timeline.repair_sync_groups();
        project.timeline.validate().map_err(ProjectError::Invalid)?;
        project.version = PROJECT_VERSION;
        Ok(project)
    }

    /// Calls `f` with every file path the project refers to: media files, cursor
    /// logs, LUT filters and the watermark image.
    pub fn for_each_path_mut(&mut self, mut f: impl FnMut(&mut PathBuf)) {
        for item in &mut self.media {
            f(&mut item.path);
            if let Some(cursor) = &mut item.cursor {
                f(cursor);
            }
        }
        self.timeline.for_each_clip_mut(|clip| {
            if let Some(crate::cursor_edit::CursorReplacement::Custom { path, .. }) =
                &mut clip.cursor.replacement
            {
                f(path);
            }
            if let Some(lut) = &mut clip.effects.lut {
                f(&mut lut.path);
            }
        });
        if let Some(watermark) = &mut self.settings.watermark {
            f(&mut watermark.path);
        }
    }

    /// Writes the project atomically (temporary file + rename).
    pub fn save(&self, path: &Path) -> Result<(), ProjectError> {
        let path = std::path::absolute(path)?;
        let json = self.to_json(path.parent())?;
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        // Own a unique sibling, so unrelated files and concurrent saves never
        // share staging. Failed writes/publication remove only this temporary.
        let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
        temporary.write_all(json.as_bytes())?;
        temporary.as_file().sync_all()?;
        temporary.persist(path).map_err(|error| error.error)?;
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Self, ProjectError> {
        let path = std::path::absolute(path)?;
        let json = std::fs::read_to_string(&path)?;
        Self::from_json(&json, path.parent())
    }

    /// Media items whose files are missing on disk.
    pub fn missing_media(&self) -> Vec<MediaId> {
        self.media
            .iter()
            .filter(|m| !m.path.is_file())
            .map(|m| m.id)
            .collect()
    }

    /// Media items whose cursor log is missing on disk. Screen recordings have no
    /// pointer in their pixels, so they render without one.
    pub fn missing_cursor_files(&self) -> Vec<MediaId> {
        self.media
            .iter()
            .filter(|m| m.cursor.as_ref().is_some_and(|c| !c.is_file()))
            .map(|m| m.id)
            .collect()
    }

    /// Missing effect resources, each once: color tables, custom cursor images and
    /// the enabled watermark. Missing cursor images use the recorded shape.
    pub fn missing_effect_files(&self) -> Vec<PathBuf> {
        let luts = self
            .timeline
            .clips_recursive()
            .into_iter()
            .filter_map(|clip| clip.effects.lut.as_ref().map(|lut| &lut.path));
        let watermark = self
            .settings
            .watermark
            .as_ref()
            .filter(|w| w.enabled && !w.path.as_os_str().is_empty())
            .map(|w| &w.path);
        let cursors = self
            .timeline
            .clips_recursive()
            .into_iter()
            .filter_map(|clip| {
                if let Some(crate::cursor_edit::CursorReplacement::Custom { path, .. }) =
                    &clip.cursor.replacement
                {
                    Some(path)
                } else {
                    None
                }
            });
        let mut missing: Vec<PathBuf> = Vec::new();
        for path in luts.chain(cursors).chain(watermark) {
            if !path.is_file() && !missing.contains(path) {
                missing.push(path.clone());
            }
        }
        missing
    }
}

/// `path` relative to `base` when both are on the same root (drive), else `None`.
pub fn relative_path(path: &Path, base: &Path) -> Option<PathBuf> {
    let path = normalize(path);
    let base = normalize(base);
    if !path.is_absolute() || !base.is_absolute() {
        return None;
    }
    let mut p = path.components().peekable();
    let mut b = base.components().peekable();
    // Different drive or root: keep absolute.
    if p.peek() != b.peek() {
        return None;
    }
    while let (Some(x), Some(y)) = (p.peek(), b.peek()) {
        if !components_equal(x, y) {
            break;
        }
        p.next();
        b.next();
    }
    let mut result = PathBuf::new();
    for _ in b {
        result.push("..");
    }
    for c in p {
        result.push(c.as_os_str());
    }
    Some(result)
}

fn components_equal(a: &Component<'_>, b: &Component<'_>) -> bool {
    if cfg!(windows) {
        a.as_os_str().to_string_lossy().to_lowercase()
            == b.as_os_str().to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

/// Resolves `.` and `..` lexically.
pub fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                    out.pop();
                } else if !out.has_root() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::{MediaInfo, MediaItem};
    use crate::time::Time;
    use crate::timeline::{Clip, ClipId, ClipSource};

    fn abs(p: &str) -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(format!("C:\\{p}"))
        } else {
            PathBuf::from(format!("/{p}"))
        }
    }

    fn sample_project() -> Project {
        let mut project = Project::default();
        let id = project.new_media_id();
        project.media.push(MediaItem {
            id,
            path: abs("work/videos/a.mp4"),
            name: "a.mp4".into(),
            info: MediaInfo {
                duration: Time::from_seconds(10.0),
                container: "mp4".into(),
                video: vec![],
                audio: vec![],
                file_size: 1,
                is_still_image: false,
            },
            cursor: Some(abs("work/videos/a.ctcursor")),
            provenance: None,
        });
        project
            .timeline
            .insert_clip(
                0,
                Clip {
                    id: ClipId(0),
                    start: Time::ZERO,
                    duration: Time::from_seconds(2.0),
                    source: ClipSource::Media {
                        media: id,
                        video_stream: Some(0),
                        audio_stream: None,
                    },
                    source_in: Time::ZERO,
                    source_len: Some(Time::from_seconds(10.0)),
                    speed: Default::default(),
                    link: None,
                    sync_group: None,
                    edit_link: None,
                    auto_sync_disabled: false,
                    markers: Vec::new(),
                    name: None,
                    timed_layout: None,
                    transform: Default::default(),
                    audio: Default::default(),
                    transitions: Default::default(),
                    cursor: Default::default(),
                    effects: Default::default(),
                },
            )
            .unwrap();
        project
    }

    #[test]
    fn relative_paths() {
        assert_eq!(
            relative_path(&abs("work/videos/a.mp4"), &abs("work/projects")),
            Some(PathBuf::from("../videos/a.mp4"))
        );
        assert_eq!(
            relative_path(&abs("work/a.mp4"), &abs("work")),
            Some(PathBuf::from("a.mp4"))
        );
        assert_eq!(relative_path(Path::new("rel/a.mp4"), &abs("work")), None);
        if cfg!(windows) {
            assert_eq!(
                relative_path(Path::new("D:\\x\\a.mp4"), Path::new("C:\\work")),
                None
            );
            assert_eq!(
                relative_path(Path::new("C:\\Work\\A.mp4"), Path::new("c:\\work")),
                Some(PathBuf::from("A.mp4"))
            );
        }
    }

    #[test]
    fn json_roundtrip_with_relative_media() {
        let project = sample_project();
        let json = project.to_json(Some(&abs("work/projects"))).unwrap();
        assert!(
            json.contains("../videos/a.mp4") || json.contains("..\\\\videos\\\\a.mp4"),
            "{json}"
        );
        assert!(json.contains("a.ctcursor") && !json.contains("work/videos/a.ctcursor"));
        let loaded = Project::from_json(&json, Some(&abs("work/projects"))).unwrap();
        assert_eq!(loaded, project);
    }

    #[test]
    fn rejects_newer_versions_and_broken_timelines() {
        let project = sample_project();
        let json = project
            .to_json(None)
            .unwrap()
            .replace("\"version\": 1", "\"version\": 99");
        assert!(matches!(
            Project::from_json(&json, None),
            Err(ProjectError::TooNew(99))
        ));
        let mut broken = sample_project();
        let clip = broken.timeline.tracks[0].clips[0].clone();
        let mut dup = clip.clone();
        dup.start = Time::from_seconds(1.0);
        broken.timeline.tracks[0].clips.push(dup);
        let json = serde_json::to_string(&broken).unwrap();
        assert!(matches!(
            Project::from_json(&json, None),
            Err(ProjectError::Invalid(_))
        ));
    }

    #[test]
    fn save_and_load_file() {
        let dir = std::env::temp_dir().join(format!("ct-project-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.ctproj");
        let project = sample_project();
        project.save(&path).unwrap();
        assert_eq!(Project::load(&path).unwrap(), project);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn relative_project_open_then_save_as_keeps_external_sources() {
        let cwd = std::env::current_dir().unwrap();
        let dir = tempfile::tempdir_in(&cwd).unwrap();
        let nested = dir.path().join("projects").join("nested");
        std::fs::create_dir_all(&nested).unwrap();
        let mut project = sample_project();
        project.media[0].path = dir.path().join("voice.mka");
        project.media[0].cursor = Some(dir.path().join("cursor.ctcursor"));
        let relative = nested.join("first.ctproj");
        project.save(relative.strip_prefix(&cwd).unwrap()).unwrap();
        let loaded = Project::load(relative.strip_prefix(&cwd).unwrap()).unwrap();
        assert_eq!(loaded, project);
        let moved = dir.path().join("copy.ctproj");
        loaded.save(&moved).unwrap();
        assert_eq!(Project::load(&moved).unwrap(), project);
        assert_eq!(normalize(Path::new("../../a/../b")), Path::new("../../b"));
    }

    #[test]
    fn missing_files_include_cursor_logs() {
        let dir = std::env::temp_dir().join(format!("ct-project-missing-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut project = sample_project();
        let id = project.media[0].id;
        let video = dir.join("a.mp4");
        let cursor = dir.join("a.ctcursor");
        std::fs::write(&video, "").unwrap();
        project.media[0].path = video;
        project.media[0].cursor = Some(cursor.clone());
        // The video was copied without its cursor log.
        assert!(project.missing_media().is_empty());
        assert_eq!(project.missing_cursor_files(), vec![id]);
        std::fs::write(&cursor, "").unwrap();
        assert!(project.missing_cursor_files().is_empty());
        // Media without cursor data never count.
        project.media[0].cursor = None;
        assert!(project.missing_cursor_files().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resource_paths_replaced_by_directories_are_reported_as_missing() {
        let dir = tempfile::tempdir().unwrap();
        let mut project = sample_project();
        let id = project.media[0].id;
        project.media[0].path = dir.path().to_owned();
        project.media[0].cursor = Some(dir.path().to_owned());
        project.settings.watermark = Some(Watermark {
            path: dir.path().to_owned(),
            ..Default::default()
        });
        assert_eq!(project.missing_media(), [id]);
        assert_eq!(project.missing_cursor_files(), [id]);
        assert_eq!(project.missing_effect_files(), [dir.path()]);
    }

    #[test]
    fn missing_effect_files_are_listed_once() {
        let dir = std::env::temp_dir().join(format!("ct-project-effects-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut project = sample_project();
        assert!(project.missing_effect_files().is_empty());
        let (film, logo) = (dir.join("film.cube"), dir.join("logo.png"));
        project.timeline.tracks[0].clips[0].effects.lut = Some(crate::effects::LutFilter {
            path: film.clone(),
            strength: 1.0,
        });
        let mut second = project.timeline.tracks[0].clips[0].clone();
        second.start = Time::from_seconds(5.0);
        project.timeline.insert_clip(0, second).unwrap();
        project.settings.watermark = Some(Watermark {
            path: logo.clone(),
            ..Watermark::default()
        });
        // Two clips use the same table: it is named once.
        assert_eq!(project.missing_effect_files(), [film.clone(), logo.clone()]);
        std::fs::write(&film, "").unwrap();
        assert_eq!(project.missing_effect_files(), [logo]);
        // A watermark that is switched off is not drawn, so it is not missed.
        project.settings.watermark.as_mut().unwrap().enabled = false;
        assert!(project.missing_effect_files().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A project that uses most features of the format except clip speed, pitch and
    /// freeze regions: two media files (one with cursor data), keyframes, fades, audio
    /// and visual effects, transitions, cursor effects, an annotation, a background, a
    /// magnetic track with ducking, a marker and a watermark. Paths are relative, so
    /// the file is the same on every platform.
    fn untouched_project() -> Project {
        use crate::annotation::{Annotation, ShapeKind};
        use crate::audio::{Ducking, Leveling, NoiseRemoval};
        use crate::background::{Background, BackgroundKind};
        use crate::cursor_effects::{ClickRings, CursorHighlight};
        use crate::effects::{ColorAdjust, Mask, RoundedCorners};
        use crate::media::{AudioStreamInfo, VideoStreamInfo};
        use crate::timeline::Edge;
        use crate::transition::{Transition, TransitionKind};
        let s = Time::from_seconds;
        let mut project = Project::default();
        let video = project.new_media_id();
        project.media.push(MediaItem {
            id: video,
            path: PathBuf::from("media/recording.mp4"),
            name: "recording.mp4".into(),
            info: MediaInfo {
                duration: s(30.0),
                container: "mov,mp4,m4a,3gp,3g2,mj2".into(),
                video: vec![VideoStreamInfo {
                    index: 0,
                    width: 1920,
                    height: 1080,
                    frame_rate: Some(FrameRate::FPS_30),
                    codec: "h264".into(),
                    pixel_format: "yuv420p".into(),
                    rotation: 0,
                    bit_rate: Some(8_000_000),
                    title: Some("Screen".into()),
                }],
                audio: vec![AudioStreamInfo {
                    index: 1,
                    sample_rate: 48_000,
                    channels: 2,
                    codec: "aac".into(),
                    bit_rate: Some(160_000),
                    title: Some("Microphone".into()),
                }],
                file_size: 12_345_678,
                is_still_image: false,
            },
            cursor: Some(PathBuf::from("media/recording.ctcursor")),
            provenance: None,
        });
        let music = project.new_media_id();
        project.media.push(MediaItem {
            id: music,
            path: PathBuf::from("media/music.wav"),
            name: "music.wav".into(),
            info: MediaInfo {
                duration: s(60.0),
                container: "wav".into(),
                video: vec![],
                audio: vec![AudioStreamInfo {
                    index: 0,
                    sample_rate: 44_100,
                    channels: 2,
                    codec: "pcm_s16le".into(),
                    bit_rate: None,
                    title: None,
                }],
                file_size: 10_584_044,
                is_still_image: false,
            },
            cursor: None,
            provenance: None,
        });
        project.settings.watermark = Some(Watermark {
            path: PathBuf::from("logo.png"),
            ..Watermark::default()
        });
        let timeline = &mut project.timeline;
        let media = |media, video_stream, audio_stream| ClipSource::Media {
            media,
            video_stream,
            audio_stream,
        };
        let mut screen = Clip::new(
            Time::ZERO,
            s(8.0),
            media(video, Some(0), Some(1)),
            s(2.0),
            Some(s(30.0)),
        );
        screen.name = Some("Intro".into());
        screen.transform.scale.set_at(s(1.0), 1.0, true);
        screen.transform.scale.set_at(s(2.5), 1.8, true);
        screen
            .transform
            .position
            .set_at(s(2.5), [120.0, -40.0], true);
        screen.transform.crop = crate::Animatable::constant([0.0, 0.05, 0.0, 0.0]);
        screen.audio.fade_in = s(0.5);
        screen.audio.volume.set_at(s(4.0), 0.8, true);
        screen.audio.effects.noise_removal = Some(NoiseRemoval::default());
        screen.audio.effects.leveling = Some(Leveling::default());
        screen.cursor.scale = 1.5;
        screen.cursor.highlight = Some(CursorHighlight::default());
        screen.cursor.clicks = Some(ClickRings::default());
        screen.effects.color = Some(ColorAdjust {
            saturation: 0.25,
            ..ColorAdjust::NEUTRAL
        });
        screen.effects.mask = Some(Mask::default());
        screen.effects.corners = Some(RoundedCorners::default());
        let screen = timeline.insert_clip(0, screen).unwrap();
        let rest = Clip::new(
            s(8.0),
            s(4.0),
            media(video, Some(0), Some(1)),
            s(12.0),
            Some(s(30.0)),
        );
        timeline.insert_clip(0, rest).unwrap();
        let fade = Transition {
            kind: TransitionKind::Fade,
            duration: s(1.0),
            easing: None,
        };
        timeline
            .set_transition(screen, Edge::End, Some(fade))
            .unwrap();
        let mut title = Clip::new(
            s(1.0),
            s(3.0),
            ClipSource::Annotation(Box::new(Annotation::shape(
                ShapeKind::Rectangle,
                [255, 200, 0, 255],
            ))),
            Time::ZERO,
            None,
        );
        title.transform.opacity.set_at(Time::ZERO, 0.0, true);
        title.transform.opacity.set_at(s(0.5), 1.0, true);
        timeline.insert_clip(1, title).unwrap();
        let backdrop = Clip::new(
            Time::ZERO,
            s(12.0),
            ClipSource::Background(Background::new(BackgroundKind::Gradient)),
            Time::ZERO,
            None,
        );
        timeline.add_track(0);
        timeline.insert_clip(0, backdrop).unwrap();
        let bed = timeline.tracks.len();
        timeline.add_track(bed);
        let mut song = Clip::new(
            Time::ZERO,
            s(12.0),
            media(music, None, Some(0)),
            s(5.0),
            Some(s(60.0)),
        );
        song.audio.fade_out = s(2.0);
        timeline.insert_clip(bed, song).unwrap();
        timeline.set_magnetic(bed, true).unwrap();
        timeline.tracks[bed].ducking = Some(Ducking::default());
        timeline.tracks[bed].volume = 0.6;
        timeline.tracks[bed].name = Some("Music".into());
        timeline.add_marker(s(6.0), "Chapter 2");
        project
    }

    /// The file an earlier version saved for [`untouched_project`]: projects that use
    /// no new feature must keep saving exactly this (byte for byte).
    const UNTOUCHED_PROJECT_JSON: &str = include_str!("testdata/untouched_project.json");

    #[test]
    fn untouched_projects_save_byte_identically() {
        let json = untouched_project().to_json(None).unwrap();
        assert_eq!(json, UNTOUCHED_PROJECT_JSON.replace("\r\n", "\n"));
        // Loading and saving again changes nothing either.
        let loaded = Project::from_json(&json, None).unwrap();
        assert_eq!(loaded.to_json(None).unwrap(), json);
    }

    #[test]
    fn new_features_need_the_new_version() {
        use crate::effects::FreezeRegion;
        use crate::speed::Speed;
        let untouched = untouched_project();
        assert_eq!(untouched.required_version(), 1);
        assert!(untouched.to_json(None).unwrap().contains("\"version\": 1,"));
        let changes: [fn(&mut Clip); 5] = [
            |c| c.speed = Speed::from_factor(2.0),
            |c| c.speed = Speed::STILL,
            |c| c.audio.pitch = -3.0,
            |c| c.audio.keep_pitch = false,
            |c| c.effects.freeze = Some(FreezeRegion::default()),
        ];
        for (i, change) in changes.into_iter().enumerate() {
            let mut project = untouched.clone();
            change(&mut project.timeline.tracks[1].clips[0]);
            assert_eq!(project.required_version(), 2, "{i}");
            let json = project.to_json(None).unwrap();
            assert!(json.contains("\"version\": 2,"), "{i}");
            // This version reads what it writes.
            assert!(Project::from_json(&json, None).is_ok(), "{i}");
        }
    }

    #[test]
    fn links_need_version_9() {
        // From version 9 on a link alone couples no clips; older versions derive that
        // from the links, and this one would derive it again from an older file.
        let mut project = untouched_project();
        let link = project.timeline.new_link_id();
        for clip in &mut project.timeline.tracks[1].clips {
            clip.link = Some(link);
        }
        assert_eq!(project.required_version(), 9);
        let json = project.to_json(None).unwrap();
        assert!(json.contains(&format!("\"link\": {},", link.0)), "{json}");
        let loaded = Project::from_json(&json, None).unwrap();
        assert_eq!(loaded, project);
    }

    /// Two colors on one clock sharing a sync group.
    fn synced_project() -> (Project, [ClipId; 2]) {
        let mut project = Project::default();
        let timeline = &mut project.timeline;
        let color = || {
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Color([1, 2, 3, 255]),
                Time::ZERO,
                None,
            )
        };
        let ids = [0, 1].map(|track| timeline.insert_clip(track, color()).unwrap());
        let group = timeline.new_sync_group_id();
        for track in &mut timeline.tracks {
            track.clips[0].sync_group = Some(group);
        }
        (project, ids)
    }

    #[test]
    fn sync_groups_need_version_9() {
        let (mut project, ids) = synced_project();
        assert_eq!(project.required_version(), 9);
        let json = project.to_json(None).unwrap();
        assert!(json.contains("\"sync_group\": "), "{json}");
        assert!(json.contains("\"version\": 9,"));
        assert_eq!(Project::from_json(&json, None).unwrap(), project);
        // Inside a Group clip too.
        project.timeline.group_clips(&ids).unwrap();
        assert_eq!(project.required_version(), 9);
        let json = project.to_json(None).unwrap();
        assert_eq!(Project::from_json(&json, None).unwrap(), project);
    }

    #[test]
    fn files_of_a_newer_version_are_refused() {
        let (project, _) = synced_project();
        let future = PROJECT_VERSION + 1;
        let json = project
            .to_json(None)
            .unwrap()
            .replace("\"version\": 9", &format!("\"version\": {future}"));
        assert!(matches!(
            Project::from_json(&json, None),
            Err(ProjectError::TooNew(version)) if version == future
        ));
    }

    #[test]
    fn hand_edited_sync_groups_are_repaired_when_loading() {
        // A member moved to another clock, and a group of one.
        let (mut project, _) = synced_project();
        let timeline = &mut project.timeline;
        let group = timeline.tracks[0].clips[0].sync_group;
        for start in [0.0, 1.0] {
            let track = timeline.tracks.len();
            timeline.add_track(track);
            let mut clip = Clip::new(
                Time::from_seconds(start),
                Time::from_seconds(1.0),
                ClipSource::Color([0; 4]),
                Time::ZERO,
                None,
            );
            clip.id = timeline.new_clip_id();
            clip.sync_group = if start == 0.0 {
                group
            } else {
                Some(crate::SyncGroupId(77))
            };
            timeline.tracks[track].clips.push(clip.clone());
            let mut moved = clip;
            moved.id = timeline.new_clip_id();
            moved.start = Time::from_seconds(3.0 + start);
            moved.sync_group = group;
            timeline.tracks[0].clips.push(moved);
        }
        let mut value = serde_json::to_value(&project).unwrap();
        value["version"] = 9.into();
        let loaded = Project::from_json(&value.to_string(), None).unwrap();
        loaded.timeline.validate().unwrap();
        let groups: Vec<Vec<Option<crate::SyncGroupId>>> = loaded
            .timeline
            .tracks
            .iter()
            .map(|track| track.clips.iter().map(|clip| clip.sync_group).collect())
            .collect();
        // The three on one clock keep the group; the moved ones and the lone one lose it.
        assert_eq!(
            groups,
            [
                vec![group, None, None],
                vec![group],
                vec![group],
                vec![None]
            ]
        );
    }

    #[test]
    fn new_fields_round_trip() {
        use crate::effects::{FreezeRegion, MaskShape};
        use crate::speed::Speed;
        let mut project = untouched_project();
        let track = &mut project.timeline.tracks[1];
        let clip = &mut track.clips[1];
        clip.speed = Speed::from_ppm(1_428_571);
        clip.duration = Time::from_seconds(2.0);
        clip.audio.pitch = 3.5;
        clip.audio.keep_pitch = false;
        clip.effects.freeze = Some(FreezeRegion {
            shape: MaskShape::Ellipse,
            rect: [0.1, 0.2, 0.3, 0.4],
            radius: 6.0,
            feather: 2.5,
            frame: Time(1_411_200_000),
        });
        let mut still = clip.clone();
        still.id = ClipId(0);
        still.speed = Speed::STILL;
        still.start = Time::from_seconds(20.0);
        still.source = ClipSource::Media {
            media: project.media[0].id,
            video_stream: Some(0),
            audio_stream: None,
        };
        project.timeline.insert_clip(1, still).unwrap();
        project.timeline.validate().unwrap();
        let json = project.to_json(None).unwrap();
        assert!(json.contains("\"speed\": 1.428571,"), "{json}");
        assert!(json.contains("\"speed\": 0.0,"));
        assert!(json.contains("\"pitch\": 3.5,") && json.contains("\"keep_pitch\": false"));
        let loaded = Project::from_json(&json, None).unwrap();
        assert_eq!(loaded, project);
        assert_eq!(loaded.to_json(None).unwrap(), json);
    }

    #[test]
    fn old_files_load_with_the_defaults() {
        let json = r#"{
          "version": 1,
          "settings": { "canvas": [1280, 720], "frame_rate": { "num": 30, "den": 1 },
                        "sample_rate": 48000, "background": [0, 0, 0, 255] },
          "media": [],
          "timeline": { "tracks": [ { "id": 1, "clips": [ {
            "id": 2, "start": 0, "duration": 705600000,
            "source": { "Media": { "media": 1, "video_stream": 0, "audio_stream": 1 } },
            "source_in": 0, "source_len": 7056000000,
            "audio": { "volume": { "value": 1.0 } },
            "effects": { "corners": { "radius": 8.0 } } } ] } ] }
        }"#;
        let project = Project::from_json(json, None).unwrap();
        let clip = &project.timeline.tracks[0].clips[0];
        assert!(clip.speed.is_normal());
        assert_eq!(clip.audio.pitch, 0.0);
        assert!(clip.audio.keep_pitch);
        assert_eq!(clip.effects.freeze, None);
        assert_eq!(clip.link, None);
        assert_eq!(project.required_version(), 1);
    }

    #[test]
    fn broken_speeds_and_stills_are_repaired_when_loading() {
        let clip = |source: &str, speed: &str, extra: &str| {
            format!(
                r#"{{ "id": 2, "start": 0, "duration": 1411200000, "source": {source},
                     "source_in": 0, "source_len": 2822400000 {speed} {extra} }}"#
            )
        };
        let media = r#"{ "Media": { "media": 1, "video_stream": 0, "audio_stream": 1 } }"#;
        let load = |clip: String| {
            let json = format!(
                r#"{{ "version": 2,
                     "settings": {{ "canvas": [1280, 720], "frame_rate": {{ "num": 30, "den": 1 }},
                                    "sample_rate": 48000, "background": [0, 0, 0, 255] }},
                     "media": [], "timeline": {{ "tracks": [ {{ "id": 1, "clips": [ {clip} ] }} ] }} }}"#
            );
            let project = Project::from_json(&json, None).unwrap();
            project.timeline.tracks[0].clips[0].clone()
        };
        // A garbage speed plays at normal speed.
        let c = load(clip(media, r#", "speed": -3"#, ""));
        assert!(c.speed.is_normal());
        let c = load(clip(media, r#", "speed": "fast""#, ""));
        assert!(c.speed.is_normal());
        // Colors cannot change speed.
        let c = load(clip(
            r#"{ "Color": [1, 2, 3, 255] }"#,
            r#", "speed": 2.0"#,
            "",
        ));
        assert!(c.speed.is_normal());
        // A still with sound is made silent.
        let c = load(clip(media, r#", "speed": 0.0"#, ""));
        assert!(c.is_still() && !c.source.has_audio() && c.source.has_video());
        // An audio-only still plays normally.
        let audio = r#"{ "Media": { "media": 1, "video_stream": null, "audio_stream": 1 } }"#;
        let c = load(clip(audio, r#", "speed": 0.0"#, ""));
        assert!(c.speed.is_normal() && c.source.has_audio());
        // Pitch out of range is clamped.
        let c = load(clip(
            media,
            "",
            r#", "audio": { "volume": { "value": 1.0 }, "pitch": 40.0 }"#,
        ));
        assert_eq!(c.audio.pitch, 12.0);
        // A clip reading past the end of its media is shortened: 2 s of a 4 s file at 3×.
        let c = load(clip(media, r#", "speed": 3.0"#, ""));
        assert!(c.source_out() <= c.source_len.unwrap());
        assert!(c.duration < Time::from_seconds(2.0));
    }

    #[test]
    fn media_usage_and_ids() {
        let mut project = sample_project();
        let used = project.media[0].id;
        assert!(project.is_media_used(used));
        let next = project.new_media_id();
        assert!(next.0 > used.0);
        assert!(!project.is_media_used(next));
    }
}
