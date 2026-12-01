//! A composition's independent view, in normalized canvas coordinates.

use serde::{Deserialize, Serialize};

use crate::{Animatable, ClipSource, Lerp, Time, Timeline};

mod timing;

pub const MIN_EXTENT: f32 = 0.05;
pub const MAX_KEYS: usize = 65_536;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CameraView {
    pub center: [f32; 2],
    /// Uniform fraction of the canvas shown; its aspect ratio is unchanged.
    pub extent: f32,
}

impl Default for CameraView {
    fn default() -> Self {
        Self {
            center: [0.5; 2],
            extent: 1.0,
        }
    }
}

impl CameraView {
    /// Normalizes an explicit editor change. Persisted invalid values are rejected.
    pub fn clamped(self) -> Self {
        let extent = if self.extent.is_finite() {
            self.extent.clamp(MIN_EXTENT, 1.0)
        } else {
            1.0
        };
        let half = extent * 0.5;
        let center = self.center.map(|v| {
            if v.is_finite() {
                v.clamp(half, 1.0 - half)
            } else {
                0.5
            }
        });
        Self { center, extent }
    }

    pub fn is_identity(self) -> bool {
        self == Self::default()
    }

    pub fn validate(self) -> Result<(), CameraError> {
        let half = self.extent * 0.5;
        if !self.extent.is_finite()
            || !(MIN_EXTENT..=1.0).contains(&self.extent)
            || self
                .center
                .iter()
                .any(|v| !v.is_finite() || *v < half || *v > 1.0 - half)
        {
            return Err(CameraError::InvalidView);
        }
        Ok(())
    }
}

impl Lerp for CameraView {
    fn lerp(self, to: Self, t: f32) -> Self {
        let mix =
            |a: f32, b: f32| (f64::from(a) + (f64::from(b) - f64::from(a)) * f64::from(t)) as f32;
        Self {
            center: [
                mix(self.center[0], to.center[0]),
                mix(self.center[1], to.center[1]),
            ],
            extent: mix(self.extent, to.extent),
        }
        .clamped()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompositionCamera {
    pub view: Animatable<CameraView>,
}

impl Default for CompositionCamera {
    fn default() -> Self {
        Self {
            view: Animatable::constant(CameraView::default()),
        }
    }
}

impl CompositionCamera {
    pub fn at(&self, time: Time) -> CameraView {
        let keys = &self.view.keyframes;
        if keys.is_empty() {
            return self.view.value;
        }
        let next = keys.partition_point(|key| key.time <= time);
        if next == 0 {
            return keys[0].value;
        }
        if next == keys.len() {
            return keys[next - 1].value;
        }
        let (a, b) = (&keys[next - 1], &keys[next]);
        let progress = ((time - a.time).ticks() as f64 / (b.time - a.time).ticks() as f64) as f32;
        a.value.lerp(b.value, a.easing.apply(progress))
    }

    pub fn is_neutral(&self) -> bool {
        if self.view.is_animated() {
            self.view.keyframes.iter().all(|k| k.value.is_identity())
        } else {
            self.view.value.is_identity()
        }
    }

    pub fn validate(&self) -> Result<(), CameraError> {
        self.view.value.validate()?;
        if self.view.keyframes.len() > MAX_KEYS {
            return Err(CameraError::PrecisionLimit);
        }
        for key in &self.view.keyframes {
            key.value.validate()?;
            if key.time < Time::ZERO {
                return Err(CameraError::InvalidKeys);
            }
        }
        if self
            .view
            .keyframes
            .windows(2)
            .any(|p| p[0].time >= p[1].time)
        {
            return Err(CameraError::InvalidKeys);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CameraError {
    #[error("camera view must be finite, inside the canvas, with extent 0.05 to 1")]
    InvalidView,
    #[error("camera key times must be nonnegative, unique and increasing")]
    InvalidKeys,
    #[error("invalid composition camera time range")]
    InvalidTime,
    #[error("camera timing cannot preserve precision within the keyframe limit")]
    PrecisionLimit,
    #[error("following and exempt visual tracks cannot share one group wrapper")]
    MixedTracks,
    #[error("grouping would change which camera moves the captions")]
    CaptionOwnership,
    #[error("a composition camera needs its group boundary")]
    ActiveChild,
}

impl Timeline {
    pub fn uses_composition_camera(&self) -> bool {
        self.camera.is_some() || self.captions.camera_follow || self.tracks.iter().any(|track| {
            track.camera_exempt || track.clips.iter().any(|clip| {
                matches!(&clip.source, ClipSource::Group(group) if group.timeline.uses_composition_camera())
            })
        })
    }

    pub fn validate_cameras(&self) -> Result<(), CameraError> {
        if let Some(camera) = &self.camera {
            camera.validate()?;
        }
        for clip in self.tracks.iter().flat_map(|track| &track.clips) {
            if let ClipSource::Group(group) = &clip.source {
                group.timeline.validate_cameras()?;
            }
        }
        Ok(())
    }
}
