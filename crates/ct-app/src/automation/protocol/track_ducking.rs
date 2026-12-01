//! Exact saved ducking metadata, without DSP or parameter-admission inference.
use super::ClipPoseValue;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum TrackDuckingInfo {
    None {},
    Finite {
        depth_db: ClipPoseValue,
        threshold_db: ClipPoseValue,
        attack_ms: ClipPoseValue,
        release_ms: ClipPoseValue,
    },
    Invalid {},
}
