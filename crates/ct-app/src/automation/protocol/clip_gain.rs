//! Raw static clip volume, with no sampled/effective loudness interpretation.
use super::TrackLinearGain;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipAudioGain {
    Constant {
        linear_gain: TrackLinearGain,
    },
    /// Keys are present; their contents and validity are deliberately unobserved.
    Custom {},
    Invalid {},
}
