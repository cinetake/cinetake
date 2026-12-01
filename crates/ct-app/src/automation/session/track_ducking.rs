//! Constant-size projection of four saved scalars; no mixer/source access.
use super::{ClipPoseValue, TrackDuckingInfo};
use ct_model::audio::Ducking;

pub(super) fn inspect(saved: Option<&Ducking>) -> TrackDuckingInfo {
    let Some(saved) = saved else {
        return TrackDuckingInfo::None {};
    };
    match (
        ClipPoseValue::from_saved(saved.depth_db),
        ClipPoseValue::from_saved(saved.threshold_db),
        ClipPoseValue::from_saved(saved.attack_ms),
        ClipPoseValue::from_saved(saved.release_ms),
    ) {
        (Some(depth_db), Some(threshold_db), Some(attack_ms), Some(release_ms)) => {
            TrackDuckingInfo::Finite {
                depth_db,
                threshold_db,
                attack_ms,
                release_ms,
            }
        }
        _ => TrackDuckingInfo::Invalid {},
    }
}

#[cfg(test)]
#[path = "track_ducking/tests.rs"]
mod tests;
