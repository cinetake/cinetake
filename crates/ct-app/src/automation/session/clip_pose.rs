//! O(1) per-channel observation only; no keys, modifiers, source or time sampling.
use super::{ClipPose, ClipPosePosition, ClipPoseScalar, ClipPoseValue};
use ct_model::{Animatable, Clip};

fn scalar(channel: &Animatable<f32>) -> ClipPoseScalar {
    if !channel.keyframes.is_empty() {
        ClipPoseScalar::Custom {}
    } else {
        match ClipPoseValue::from_saved(channel.value) {
            Some(value) => ClipPoseScalar::Constant { value },
            None => ClipPoseScalar::Invalid {},
        }
    }
}

pub(super) fn inspect(clip: &Clip) -> ClipPose {
    let transform = &clip.transform;
    let position = if !transform.position.keyframes.is_empty() {
        ClipPosePosition::Custom {}
    } else {
        match transform.position.value.map(ClipPoseValue::from_saved) {
            [Some(x), Some(y)] => ClipPosePosition::Constant { value: [x, y] },
            _ => ClipPosePosition::Invalid {},
        }
    };
    ClipPose {
        position,
        scale: scalar(&transform.scale),
        rotation: scalar(&transform.rotation),
    }
}
