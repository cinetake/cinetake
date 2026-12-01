//! Bounded raw saved path/progress observation, without sampling or validation.
use super::{
    ClipMotionPathInfo, ClipMotionPathKey, ClipMotionPathProgress, ClipPoseValue, I64,
    MAX_MOTION_PATH_KEYS, MAX_MOTION_PATH_POINTS, U64,
};
pub(super) fn inspect(clip: &ct_model::Clip) -> ClipMotionPathInfo {
    let Some(path) = &clip.transform.motion_path else {
        return ClipMotionPathInfo::None {};
    };
    ClipMotionPathInfo::Saved {
        point_count: U64(path.points.len() as u64),
        points: path
            .points
            .iter()
            .take(MAX_MOTION_PATH_POINTS)
            .map(|point| point.map(ClipPoseValue::from_saved))
            .collect(),
        points_truncated: path.points.len() > MAX_MOTION_PATH_POINTS,
        progress: ClipMotionPathProgress {
            value: ClipPoseValue::from_saved(path.progress.value),
            key_count: U64(path.progress.keyframes.len() as u64),
            keys: path
                .progress
                .keyframes
                .iter()
                .take(MAX_MOTION_PATH_KEYS)
                .map(|key| ClipMotionPathKey {
                    time: I64(key.time.ticks()),
                    value: ClipPoseValue::from_saved(key.value),
                    easing: key.easing.into(),
                })
                .collect(),
            keys_truncated: path.progress.keyframes.len() > MAX_MOTION_PATH_KEYS,
        },
    }
}
#[cfg(test)]
#[path = "clip_motion_path/tests.rs"]
mod tests;
