//! Existing model key operations, with safe saved-clock and identity admission.
use super::super::protocol::{CLIP_GAIN_PPM_DENOMINATOR, MAX_CLIP_GAIN_PPM, MAX_GAIN_KEYS};
use ct_model::{Animatable, ClipId, EditError, Time, Timeline};
fn invalid() -> EditError {
    EditError::UnsupportedGroup(
        "gain keys require a unique unlocked audio clip and a safe ordered curve".into(),
    )
}
pub(in crate::automation) fn target(
    timeline: &mut Timeline,
    id: ClipId,
    time: Time,
) -> ct_model::EditResult<&mut Animatable<f32>> {
    if id.0 == 0 {
        return Err(EditError::NotFound);
    }
    let mut matches = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
    });
    let at = matches.next().ok_or(EditError::NotFound)?;
    if matches.next().is_some() {
        return Err(invalid());
    }
    let row = &mut timeline.tracks[at.0];
    if row.locked {
        return Err(EditError::Locked);
    }
    let clip = &mut row.clips[at.1];
    if !clip.source.has_audio()
        || clip.duration <= Time::ZERO
        || time < Time::ZERO
        || time > clip.duration
    {
        return Err(invalid());
    }
    let channel = &mut clip.audio.volume;
    if !channel.value.is_finite()
        || channel
            .keyframes
            .windows(2)
            .any(|keys| keys[0].time >= keys[1].time)
        || channel
            .keyframes
            .iter()
            .any(|key| key.time < Time::ZERO || key.time > clip.duration || !key.value.is_finite())
    {
        return Err(invalid());
    }
    Ok(channel)
}
pub(super) fn upsert(
    timeline: &mut Timeline,
    id: ClipId,
    time: Time,
    ppm: u64,
) -> ct_model::EditResult<bool> {
    if ppm > MAX_CLIP_GAIN_PPM {
        return Err(EditError::InvalidTime);
    }
    let channel = target(timeline, id, time)?;
    let value = ppm as f32 / CLIP_GAIN_PPM_DENOMINATOR as f32;
    if let Some(key) = channel.keyframes.iter().find(|key| key.time == time) {
        // Equality retains the exact old value, including negative zero and easing.
        if key.value == value {
            return Ok(false);
        }
    } else if channel.keyframes.len() >= MAX_GAIN_KEYS {
        return Err(invalid());
    }
    // Existing value edits preserve its easing; new keys use ordinary EaseInOut.
    channel.set_at(time, value, true);
    Ok(true)
}
pub(super) fn remove(
    timeline: &mut Timeline,
    id: ClipId,
    time: Time,
) -> ct_model::EditResult<bool> {
    let channel = target(timeline, id, time)?;
    if !channel.has_keyframe_at(time) {
        return Ok(false);
    }
    // At an admitted exact key, all model differences remain within 0..duration.
    // Removing the final key promotes its animated value to the constant, as UI.
    Ok(channel.remove_keyframe(time))
}
pub(super) fn same(before: &Timeline, after: &Timeline) -> bool {
    before.tracks.len() == after.tracks.len()
        && before.tracks.iter().zip(&after.tracks).all(|(a, b)| {
            a.id == b.id
                && a.clips.len() == b.clips.len()
                && a.clips.iter().zip(&b.clips).all(|(a, b)| {
                    let a_keys = &a.audio.volume;
                    let b_keys = &b.audio.volume;
                    a.id == b.id
                        && a_keys.value.to_bits() == b_keys.value.to_bits()
                        && a_keys.keyframes.len() == b_keys.keyframes.len()
                        && a_keys
                            .keyframes
                            .iter()
                            .zip(&b_keys.keyframes)
                            .all(|(a, b)| {
                                a.time == b.time
                                    && a.value.to_bits() == b.value.to_bits()
                                    && a.easing == b.easing
                            })
                })
        })
}
pub(super) fn easing(
    timeline: &mut Timeline,
    id: ClipId,
    time: Time,
    easing: super::super::protocol::TransitionEasing,
) -> ct_model::EditResult<bool> {
    use super::super::protocol::TransitionEasing;
    use ct_model::animation::Easing;
    let channel = target(timeline, id, time)?;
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
pub(super) fn apply(
    timeline: &mut Timeline,
    edit: &super::super::protocol::Edit,
) -> ct_model::EditResult<super::super::protocol::EditResult> {
    use super::super::protocol::{Edit, EditResult};
    Ok(match edit {
        Edit::UpsertClipGainKey {
            clip,
            time,
            gain_ppm,
        } => {
            upsert(timeline, ClipId(clip.0), Time(time.0), gain_ppm.0)?;
            EditResult::UpsertClipGainKey { clip: *clip }
        }
        Edit::RemoveClipGainKey { clip, time } => {
            remove(timeline, ClipId(clip.0), Time(time.0))?;
            EditResult::RemoveClipGainKey { clip: *clip }
        }
        Edit::SetClipGainKeyEasing {
            clip,
            time,
            easing: value,
        } => {
            easing(timeline, ClipId(clip.0), Time(time.0), *value)?;
            EditResult::SetClipGainKeyEasing { clip: *clip }
        }
        _ => unreachable!(),
    })
}
#[cfg(test)]
#[path = "gain_keys/tests.rs"]
mod tests;
