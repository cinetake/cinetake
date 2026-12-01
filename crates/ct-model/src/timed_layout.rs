//! Saved editing recipes for timed layouts. Rendering uses the ordinary clip keys.
//!
//! A recipe observes its own clip, never a partner ID. Stale observations are legal
//! saved data: generic edits may change the clip without regenerating its layout.

use serde::{Deserialize, Serialize};

use crate::effects::{Mask, RoundedCorners};
use crate::{Animatable, Clip, ClipSource, Easing, MediaId, Speed, Time};

pub const MAX_SEGMENTS: usize = 128;
pub const MAX_CHANNEL_KEYS: usize = MAX_SEGMENTS * 2 + 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    Screen,
    Camera,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Preset {
    PictureInPicture,
    SideBySide,
    TopBottom,
    ScreenOnly,
    CameraOnly,
}

impl Preset {
    pub const ALL: [Self; 5] = [
        Self::PictureInPicture,
        Self::SideBySide,
        Self::TopBottom,
        Self::ScreenOnly,
        Self::CameraOnly,
    ];
}

/// A fitted inner viewport; this does not change the project canvas.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Aspect {
    #[default]
    Canvas,
    Landscape,
    Portrait,
    Square,
}

impl Aspect {
    pub const ALL: [Self; 4] = [Self::Canvas, Self::Landscape, Self::Portrait, Self::Square];
}

/// Constant for the sequence: masks/corners are not animated model fields.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CameraShape {
    #[default]
    Preserve,
    Rectangle,
    Rounded,
    Circle,
}

impl CameraShape {
    pub const ALL: [Self; 4] = [Self::Preserve, Self::Rectangle, Self::Rounded, Self::Circle];
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Options {
    pub padding: f32,
    pub aspect: Aspect,
    /// Additional position in canvas-width/height units.
    pub screen_offset: [f32; 2],
    pub camera_offset: [f32; 2],
    pub screen_crop: [f32; 4],
    pub camera_crop: [f32; 4],
    pub camera_shape: CameraShape,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            padding: 0.025,
            aspect: Aspect::Canvas,
            screen_offset: [0.0; 2],
            camera_offset: [0.0; 2],
            screen_crop: [0.0; 4],
            camera_crop: [0.0; 4],
            camera_shape: CameraShape::Preserve,
        }
    }
}

impl Options {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !self.padding.is_finite() || !(0.0..=0.2).contains(&self.padding) {
            return Err("invalid timed layout padding");
        }
        if [self.screen_offset, self.camera_offset]
            .into_iter()
            .flatten()
            .any(|v| !v.is_finite() || !(-2.0..=2.0).contains(&v))
        {
            return Err("invalid timed layout position offset");
        }
        for crop in [self.screen_crop, self.camera_crop] {
            crate::animation::crop::validate(&Animatable::constant(crop))?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Segment {
    /// Offset from the sequence beginning, not a media/source timestamp.
    pub start: Time,
    pub preset: Preset,
    /// Requested incoming duration. Baking caps it before the next boundary/end;
    /// preserving the request makes moving a boundary reversible in the editor.
    pub transition: Time,
    pub easing: Easing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sequence {
    pub duration: Time,
    pub segments: Vec<Segment>,
    pub options: Options,
}

impl Sequence {
    pub fn validate(&self) -> Result<(), &'static str> {
        self.options.validate()?;
        if self.duration <= Time::ZERO
            || self.segments.is_empty()
            || self.segments.len() > MAX_SEGMENTS
        {
            return Err("invalid timed layout sequence bounds");
        }
        if self.segments[0].start != Time::ZERO || self.segments[0].transition != Time::ZERO {
            return Err("the first layout segment must start at zero without a transition");
        }
        for (index, segment) in self.segments.iter().enumerate() {
            let end = self
                .segments
                .get(index + 1)
                .map_or(self.duration, |s| s.start);
            if segment.start < Time::ZERO
                || segment.start >= end
                || end > self.duration
                || segment.transition < Time::ZERO
            {
                return Err("invalid timed layout boundary or transition");
            }
        }
        Ok(())
    }
}

/// The channels this editor may replace. Detach removes only the recipe, not these.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Channels {
    pub position: Animatable<[f32; 2]>,
    pub scale: Animatable<f32>,
    pub opacity: Animatable<f32>,
    pub crop: Animatable<[f32; 4]>,
    pub mask: Option<Mask>,
    pub corners: Option<RoundedCorners>,
}

impl Channels {
    pub fn capture(clip: &Clip) -> Self {
        Self {
            position: clip.transform.position.clone(),
            scale: clip.transform.scale.clone(),
            opacity: clip.transform.opacity.clone(),
            crop: clip.transform.crop.clone(),
            mask: clip.effects.mask,
            corners: clip.effects.corners,
        }
    }

    pub fn write_to(&self, clip: &mut Clip) {
        clip.transform.position = self.position.clone();
        clip.transform.scale = self.scale.clone();
        clip.transform.opacity = self.opacity.clone();
        clip.transform.crop = self.crop.clone();
        clip.effects.mask = self.mask;
        clip.effects.corners = self.corners;
    }

    fn validate(&self, duration: Time) -> Result<(), &'static str> {
        validate_channel(&self.position, duration, |v| {
            v.iter().all(|n| n.is_finite())
        })?;
        validate_channel(&self.scale, duration, |v| v.is_finite())?;
        validate_channel(&self.opacity, duration, |v| v.is_finite())?;
        validate_channel(&self.crop, duration, |v| v.iter().all(|n| n.is_finite()))?;
        crate::animation::crop::validate(&self.crop)?;
        if let Some(mask) = self.mask
            && (!mask.rect.iter().all(|v| v.is_finite())
                || !mask.radius.is_finite()
                || mask.radius < 0.0
                || !mask.feather.is_finite()
                || mask.feather < 0.0)
        {
            return Err("invalid timed layout mask");
        }
        if let Some(corners) = self.corners
            && (!corners.radius.is_finite() || corners.radius < 0.0)
        {
            return Err("invalid timed layout corners");
        }
        Ok(())
    }
}

fn validate_channel<T>(
    channel: &Animatable<T>,
    duration: Time,
    finite: impl Fn(&T) -> bool,
) -> Result<(), &'static str> {
    if channel.keyframes.len() > MAX_CHANNEL_KEYS
        || !finite(&channel.value)
        || channel
            .keyframes
            .iter()
            .any(|key| !finite(&key.value) || key.time < Time::ZERO || key.time > duration)
        || channel
            .keyframes
            .windows(2)
            .any(|keys| keys[0].time >= keys[1].time)
    {
        return Err("invalid timed layout owned channel");
    }
    Ok(())
}

/// A comparison observation, not an additional resource reference or ID authority.
/// A media-ID remap can make it stale; it must never reserve or adopt that old ID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub media: MediaId,
    pub video_stream: Option<usize>,
    pub audio_stream: Option<usize>,
}

impl Source {
    pub fn capture(clip: &Clip) -> Option<Self> {
        match clip.source {
            ClipSource::Media {
                media,
                video_stream,
                audio_stream,
            } => Some(Self {
                media,
                video_stream,
                audio_stream,
            }),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Guard {
    pub source: Source,
    pub source_in: Time,
    pub source_len: Option<Time>,
    pub duration: Time,
    pub speed: Speed,
    pub canvas: [u32; 2],
    pub natural_size: [u32; 2],
    pub rotation: Animatable<f32>,
}

impl Guard {
    pub fn capture(clip: &Clip, canvas: [u32; 2], natural_size: [u32; 2]) -> Option<Self> {
        if !motion_free(clip) {
            return None;
        }
        Some(Self {
            source: Source::capture(clip)?,
            source_in: clip.source_in,
            source_len: clip.source_len,
            duration: clip.duration,
            speed: clip.speed,
            canvas,
            natural_size,
            rotation: clip.transform.rotation.clone(),
        })
    }

    pub fn matches(&self, clip: &Clip, canvas: [u32; 2], natural_size: [u32; 2]) -> bool {
        Self::capture(clip, canvas, natural_size).is_some_and(|current| *self == current)
    }

    fn validate(&self) -> Result<(), &'static str> {
        if self.duration <= Time::ZERO
            || self.source.video_stream.is_none()
            || self.canvas.contains(&0)
            || self.natural_size.contains(&0)
        {
            return Err("invalid timed layout source guard");
        }
        validate_channel(&self.rotation, self.duration, |v| v.is_finite())
    }
}

fn motion_free(clip: &Clip) -> bool {
    clip.transform.zoom_rest.is_none()
        && clip.transform.behaviors.is_empty()
        && clip.transform.motion_path.is_none()
        && clip.transform.corner_pin.is_none()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recipe {
    pub role: Role,
    pub sequence: Sequence,
    pub local_start: Time,
    pub baseline: Channels,
    pub expected: Channels,
    pub guard: Guard,
}

impl Recipe {
    /// Validates saved shape only. Deliberately does not compare the current clip:
    /// trimming, splitting, retiming or manual edits may leave a stale recipe.
    pub fn validate(&self) -> Result<(), &'static str> {
        self.sequence.validate()?;
        self.guard.validate()?;
        if self.local_start < Time::ZERO
            || i128::from(self.local_start.ticks()) + i128::from(self.sequence.duration.ticks())
                > i128::from(self.guard.duration.ticks())
        {
            return Err("invalid timed layout local range");
        }
        self.baseline.validate(self.guard.duration)?;
        self.expected.validate(self.guard.duration)
    }

    pub fn matches(&self, clip: &Clip, canvas: [u32; 2], natural_size: [u32; 2]) -> bool {
        self.validate().is_ok()
            && self.guard.matches(clip, canvas, natural_size)
            && self.expected == Channels::capture(clip)
    }
}

impl Clip {
    pub(crate) fn validate_timed_layout(&self) -> Result<(), &'static str> {
        if let Some(recipe) = &self.timed_layout {
            recipe.validate()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
