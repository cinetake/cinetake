//! Raw finite pitch metadata, without source eligibility or musical-range inference.
use super::ClipPoseValue;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipAudioPitch {
    Finite { semitones: ClipPoseValue },
    Invalid {},
}
