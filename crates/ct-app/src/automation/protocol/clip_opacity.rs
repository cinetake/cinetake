//! Bounded raw opacity state, never a sampled or admitted animation value.
use super::{TrackGain, TrackLinearGain};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipOpacity {
    Constant {
        value: ClipOpacityValue,
    },
    /// Authored keys exist; no curve-validity or center-value claim is made.
    Custom {},
    Invalid {},
}

impl ClipOpacity {
    pub(in crate::automation) fn from_saved_constant(value: f32) -> Self {
        // Reuse the existing exact bounded finite-f32 representation unchanged;
        // this has no gain/dB or valid-opacity-range interpretation.
        match TrackGain::from_saved(value) {
            TrackGain::Finite { linear_gain } => Self::Constant {
                value: ClipOpacityValue(linear_gain),
            },
            TrackGain::Invalid {} => Self::Invalid {},
        }
    }
}

/// Canonical finite f32 text, including raw -0 and finite out-of-range values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ClipOpacityValue(TrackLinearGain);

impl ClipOpacityValue {
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

#[cfg(test)]
#[path = "clip_opacity/tests.rs"]
mod tests;
