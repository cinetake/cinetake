//! Exact saved position-channel edits, with no layout ownership override.
use super::super::protocol::{MAX_CLIP_POSITION_MILLIPIXELS, MAX_POSITION_KEYS, TransitionEasing};
use ct_model::{Animatable, ClipId, EditError, Time, Timeline, animation::Easing};

fn invalid() -> EditError {
    EditError::UnsupportedGroup(
        "position keys require a unique unlocked picture, detached layout and safe ordered curve"
            .into(),
    )
}

fn target(
    timeline: &mut Timeline,
    id: ClipId,
    time: Time,
) -> ct_model::EditResult<&mut Animatable<[f32; 2]>> {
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
    if !clip.source.has_video()
        || clip.timed_layout.is_some()
        || clip.duration <= Time::ZERO
        || time < Time::ZERO
        || time > clip.duration
    {
        return Err(invalid());
    }
    let channel = &mut clip.transform.position;
    if !channel.value.into_iter().all(f32::is_finite)
        || channel
            .keyframes
            .windows(2)
            .any(|keys| keys[0].time >= keys[1].time)
        || channel.keyframes.iter().any(|key| {
            key.time < Time::ZERO
                || key.time > clip.duration
                || !key.value.into_iter().all(f32::is_finite)
        })
    {
        return Err(invalid());
    }
    Ok(channel)
}

pub(super) fn upsert(
    timeline: &mut Timeline,
    id: ClipId,
    time: Time,
    x: i64,
    y: i64,
) -> ct_model::EditResult<bool> {
    if [x, y].into_iter().any(|value| {
        !(-MAX_CLIP_POSITION_MILLIPIXELS..=MAX_CLIP_POSITION_MILLIPIXELS).contains(&value)
    }) {
        return Err(EditError::InvalidTime);
    }
    let channel = target(timeline, id, time)?;
    let value = [x as f32 / 1000.0, y as f32 / 1000.0];
    if let Some(key) = channel.keyframes.iter().find(|key| key.time == time) {
        // Admitted numeric equality preserves both stored zero signs and easing.
        if key.value == value {
            return Ok(false);
        }
    } else if channel.keyframes.len() >= MAX_POSITION_KEYS {
        return Err(invalid());
    }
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
    // Ordinary UI/model removal promotes the final animated pair to the base.
    Ok(channel.remove_keyframe(time))
}

pub(super) fn set_easing(
    timeline: &mut Timeline,
    id: ClipId,
    time: Time,
    easing: TransitionEasing,
) -> ct_model::EditResult<bool> {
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

pub(super) fn same(before: &Timeline, after: &Timeline) -> bool {
    fn pair(a: [f32; 2], b: [f32; 2]) -> bool {
        a.map(f32::to_bits) == b.map(f32::to_bits)
    }
    before.tracks.len() == after.tracks.len()
        && before.tracks.iter().zip(&after.tracks).all(|(a, b)| {
            a.id == b.id
                && a.clips.len() == b.clips.len()
                && a.clips.iter().zip(&b.clips).all(|(a, b)| {
                    let a_keys = &a.transform.position;
                    let b_keys = &b.transform.position;
                    a.id == b.id
                        && pair(a_keys.value, b_keys.value)
                        && a_keys.keyframes.len() == b_keys.keyframes.len()
                        && a_keys
                            .keyframes
                            .iter()
                            .zip(&b_keys.keyframes)
                            .all(|(a, b)| {
                                a.time == b.time && pair(a.value, b.value) && a.easing == b.easing
                            })
                })
        })
}

#[cfg(test)]
#[path = "position_keys/tests.rs"]
mod tests;
