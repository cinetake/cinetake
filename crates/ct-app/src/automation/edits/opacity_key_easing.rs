//! Changes only the outgoing easing of one admitted existing opacity key.
use super::super::protocol::TransitionEasing;
use super::opacity_keys;
use ct_model::{ClipId, EditError, Time, Timeline, animation::Easing};
pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    time: Time,
    easing: TransitionEasing,
) -> ct_model::EditResult<bool> {
    let channel = opacity_keys::target(timeline, id, time)?;
    let key = channel
        .keyframes
        .iter_mut()
        .find(|key| key.time == time)
        .ok_or(EditError::NotFound)?;
    let easing = match easing {
        TransitionEasing::Linear => Easing::Linear,
        TransitionEasing::EaseIn => Easing::EaseIn,
        TransitionEasing::EaseOut => Easing::EaseOut,
        TransitionEasing::EaseInOut => Easing::EaseInOut,
        TransitionEasing::Hold => Easing::Hold,
    };
    let changed = key.easing != easing;
    if changed {
        key.easing = easing;
    }
    Ok(changed)
}
#[cfg(test)]
#[path = "opacity_key_easing/tests.rs"]
mod tests;
