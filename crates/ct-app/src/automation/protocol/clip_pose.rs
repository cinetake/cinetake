//! Exact saved per-channel pose, with no rendering or curve-validity inference.
use super::{TrackGain, TrackLinearGain};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipPose {
    /// Saved offset from canvas center in canvas pixels, not a world position.
    pub position: ClipPosePosition,
    /// Saved uniform scale factor relative to fitted size.
    pub scale: ClipPoseScalar,
    /// Saved clockwise degrees, without angle normalization.
    pub rotation: ClipPoseScalar,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipPosePosition {
    Constant {
        value: [ClipPoseValue; 2],
    },
    /// Keys exist; no assertion about curve validity, rendering or a time sample.
    Custom {},
    Invalid {},
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipPoseScalar {
    Constant {
        value: ClipPoseValue,
    },
    /// Keys exist; no assertion about curve validity, rendering or a time sample.
    Custom {},
    Invalid {},
}

/// Canonical finite f32 text, including raw -0/out-of-range values, bounded64bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ClipPoseValue(TrackLinearGain);

impl ClipPoseValue {
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    pub(in crate::automation) fn from_saved(value: f32) -> Option<Self> {
        // Reuse the unchanged finite-f32 storage/parser without gain/dB meaning.
        match TrackGain::from_saved(value) {
            TrackGain::Finite { linear_gain } => Some(Self(linear_gain)),
            TrackGain::Invalid {} => None,
        }
    }
}

#[cfg(test)]
#[path = "clip_pose/tests.rs"]
mod tests;
