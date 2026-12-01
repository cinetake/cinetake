//! Exact existing model operations on one safe four-edge crop channel.
use super::super::protocol::{
    CLIP_CROP_PPM_DENOMINATOR, Edit, EditResult, MAX_CROP_KEYS, TransitionEasing,
    valid_clip_crop_ppm,
};
use ct_model::{
    Animatable, ClipId, ClipSource, EditError, Time, Timeline, animation::crop::MIN_VISIBLE,
};

fn invalid() -> EditError {
    EditError::UnsupportedGroup(
        "crop keys require a unique unlocked non-annotation picture, detached layout and safe ordered curve".into(),
    )
}

// Equivalent to the private model crop admission, without editable() normalization.
fn valid_rect(value: [f32; 4]) -> bool {
    value
        .into_iter()
        .all(|v| v.is_finite() && (0.0..=0.95).contains(&v))
        && value[0] + value[2] <= 1.0 - MIN_VISIBLE + f32::EPSILON
        && value[1] + value[3] <= 1.0 - MIN_VISIBLE + f32::EPSILON
}

fn target(
    timeline: &mut Timeline,
    id: ClipId,
    time: Time,
) -> ct_model::EditResult<&mut Animatable<[f32; 4]>> {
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
        || matches!(clip.source, ClipSource::Annotation(_))
        || clip.timed_layout.is_some()
        || clip.duration <= Time::ZERO
        || time < Time::ZERO
        || time > clip.duration
    {
        return Err(invalid());
    }
    let channel = &mut clip.transform.crop;
    if !valid_rect(channel.value)
        || channel
            .keyframes
            .windows(2)
            .any(|keys| keys[0].time >= keys[1].time)
        || channel
            .keyframes
            .iter()
            .any(|key| key.time < Time::ZERO || key.time > clip.duration || !valid_rect(key.value))
    {
        return Err(invalid());
    }
    Ok(channel)
}

fn upsert(
    timeline: &mut Timeline,
    id: ClipId,
    time: Time,
    ppm: [u64; 4],
) -> ct_model::EditResult<bool> {
    if !valid_clip_crop_ppm(ppm) {
        return Err(EditError::InvalidTime);
    }
    let channel = target(timeline, id, time)?;
    let value = ppm.map(|edge| edge as f32 / CLIP_CROP_PPM_DENOMINATOR as f32);
    if let Some(key) = channel.keyframes.iter().find(|key| key.time == time) {
        // Retain saved zero signs and easing when the complete rectangle is equal.
        if key.value == value {
            return Ok(false);
        }
    } else if channel.keyframes.len() >= MAX_CROP_KEYS {
        return Err(invalid());
    }
    channel.set_at(time, value, true);
    Ok(true)
}

fn remove(timeline: &mut Timeline, id: ClipId, time: Time) -> ct_model::EditResult<bool> {
    let channel = target(timeline, id, time)?;
    if !channel.has_keyframe_at(time) {
        return Ok(false);
    }
    // The ordinary model helper promotes the final key's rectangle to the base.
    Ok(channel.remove_keyframe(time))
}

fn easing(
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
        TransitionEasing::Linear => ct_model::animation::Easing::Linear,
        TransitionEasing::EaseIn => ct_model::animation::Easing::EaseIn,
        TransitionEasing::EaseOut => ct_model::animation::Easing::EaseOut,
        TransitionEasing::EaseInOut => ct_model::animation::Easing::EaseInOut,
        TransitionEasing::Hold => ct_model::animation::Easing::Hold,
    };
    let changed = key.easing != easing;
    if changed {
        key.easing = easing;
    }
    Ok(changed)
}

pub(super) fn apply(timeline: &mut Timeline, edit: &Edit) -> ct_model::EditResult<EditResult> {
    Ok(match edit {
        Edit::UpsertClipCropKey {
            clip,
            time,
            left_ppm,
            top_ppm,
            right_ppm,
            bottom_ppm,
        } => {
            upsert(
                timeline,
                ClipId(clip.0),
                Time(time.0),
                [left_ppm.0, top_ppm.0, right_ppm.0, bottom_ppm.0],
            )?;
            EditResult::UpsertClipCropKey { clip: *clip }
        }
        Edit::RemoveClipCropKey { clip, time } => {
            remove(timeline, ClipId(clip.0), Time(time.0))?;
            EditResult::RemoveClipCropKey { clip: *clip }
        }
        Edit::SetClipCropKeyEasing {
            clip,
            time,
            easing: value,
        } => {
            easing(timeline, ClipId(clip.0), Time(time.0), *value)?;
            EditResult::SetClipCropKeyEasing { clip: *clip }
        }
        _ => unreachable!("crop-key operation"),
    })
}

pub(super) fn same(before: &Timeline, after: &Timeline) -> bool {
    before.tracks.len() == after.tracks.len()
        && before.tracks.iter().zip(&after.tracks).all(|(a, b)| {
            a.id == b.id
                && a.clips.len() == b.clips.len()
                && a.clips.iter().zip(&b.clips).all(|(a, b)| {
                    let a_keys = &a.transform.crop;
                    let b_keys = &b.transform.crop;
                    a.id == b.id
                        && a_keys.value.map(f32::to_bits) == b_keys.value.map(f32::to_bits)
                        && a_keys.keyframes.len() == b_keys.keyframes.len()
                        && a_keys
                            .keyframes
                            .iter()
                            .zip(&b_keys.keyframes)
                            .all(|(a, b)| {
                                a.time == b.time
                                    && a.value.map(f32::to_bits) == b.value.map(f32::to_bits)
                                    && a.easing == b.easing
                            })
                })
        })
}

#[cfg(test)]
#[path = "crop_keys/tests.rs"]
mod tests;
