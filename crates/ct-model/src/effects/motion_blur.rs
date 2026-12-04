//! Explicit transform exposure, independent of project/export frame rate.
use crate::{Clip, ClipSource, Time};
use serde::{Deserialize, Serialize};

/// Position/scale/rotation exposure; the clip picture and other properties remain
/// at center time. This does not estimate motion inside source video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MotionBlur {
    /// Duration in the clip's owning composition clock, not its media source clock.
    /// Intentional clip speed changes retain this duration. Removing a retimed or
    /// clipped owner boundary cannot always preserve discrete sample semantics.
    pub exposure: Time,
    /// Explicitly include the owning composition camera transform, where applicable.
    /// This remains transform sampling, not motion estimation inside source video.
    #[serde(default, skip_serializing_if = "is_false")]
    pub include_camera: bool,
    /// Explicitly re-evaluate the clip's complete own picture at every exposure
    /// sample: opacity, crop, corner pin, simple transitions, cursor, annotation
    /// and Lottie animation and the motion of a group's children. Decoded video
    /// pictures remain the center-time picture; no motion inside source video is
    /// estimated.
    #[serde(default, skip_serializing_if = "is_false")]
    pub include_content: bool,
}

impl Default for MotionBlur {
    fn default() -> Self {
        Self {
            exposure: Time::from_millis(20),
            include_camera: false,
            include_content: false,
        }
    }
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl MotionBlur {
    /// Product admission policy, not a rendering latency or memory guarantee.
    pub const MAX_EXPOSURE: Time = Time::from_millis(1000);
    pub const SAMPLES: usize = 9;

    pub fn supports(source: &ClipSource) -> bool {
        matches!(
            source,
            ClipSource::Media {
                video_stream: Some(_),
                ..
            } | ClipSource::Color(_)
                | ClipSource::Group(_)
        )
    }

    pub fn validate(self) -> Result<(), &'static str> {
        if !(Time::ZERO..=Self::MAX_EXPOSURE).contains(&self.exposure) {
            return Err("invalid transform motion blur exposure");
        }
        Ok(())
    }

    /// Nine equal-weight midpoint samples on the already-resolved owning timeline.
    /// Fractional offsets round toward the center. Clamp to this same clip's active
    /// half-open span, retaining duplicates and their weights at edges. No FPS or
    /// media SourceMap participates. Invalid spans/settings and inactive centers
    /// return None; callers preserve their existing outside-span transition path.
    pub fn sample_times(
        self,
        center: Time,
        start: Time,
        duration: Time,
    ) -> Option<[Time; Self::SAMPLES]> {
        self.validate().ok()?;
        let end = start.ticks().checked_add(duration.ticks())?;
        if start < Time::ZERO || duration <= Time::ZERO || center < start || center.ticks() >= end {
            return None;
        }
        let low = i128::from(start.ticks());
        let high = i128::from(end) - 1;
        Some(std::array::from_fn(|index| {
            let offset =
                (index as i128 - 4) * i128::from(self.exposure.ticks()) / Self::SAMPLES as i128;
            Time((i128::from(center.ticks()) + offset).clamp(low, high) as i64)
        }))
    }
}

impl Clip {
    pub(crate) fn validate_motion_blur(&self) -> Result<(), &'static str> {
        if let Some(blur) = self.effects.motion_blur {
            if !MotionBlur::supports(&self.source) {
                return Err("transform motion blur is unsupported for this clip source");
            }
            blur.validate()?;
        }
        Ok(())
    }
}
