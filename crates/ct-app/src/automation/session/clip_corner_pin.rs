//! Four raw base pairs and O(1) saved endpoints, never sampled corner curves.
use super::{ClipCornerPin, ClipCornerPinCorner, ClipPoseValue, I64, U64};
use ct_model::Clip;

pub(super) fn inspect(clip: &Clip) -> ClipCornerPin {
    let Some(pin) = &clip.transform.corner_pin else {
        return ClipCornerPin::None {};
    };
    let corners = std::array::from_fn(|index| {
        let point = &pin.points[index];
        ClipCornerPinCorner {
            base_value: point.value.map(ClipPoseValue::from_saved),
            key_count: U64(point.keyframes.len() as u64),
            first_key_time: point.keyframes.first().map(|key| I64(key.time.ticks())),
            last_key_time: point.keyframes.last().map(|key| I64(key.time.ticks())),
        }
    });
    if pin.points.iter().any(|point| !point.keyframes.is_empty()) {
        ClipCornerPin::Custom { corners }
    } else {
        ClipCornerPin::Constant { corners }
    }
}

#[cfg(test)]
#[path = "clip_corner_pin/tests.rs"]
mod tests;
