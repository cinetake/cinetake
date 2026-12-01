//! Exact key edits on one chosen point of an already-existing corner pin.
use super::super::protocol::{
    Edit, EditResult, MAX_CLIP_CORNER_PIN_PPM, MAX_CORNER_KEYS, MIN_CLIP_CORNER_PIN_PPM,
    TransitionEasing,
};
use ct_model::{Animatable, ClipId, EditError, Time, Timeline, animation::Easing};

fn invalid() -> EditError {
    EditError::UnsupportedGroup(
        "corner keys require a unique unlocked picture, existing pin, detached layout and safe chosen curve".into(),
    )
}
fn target(
    timeline: &mut Timeline,
    id: ClipId,
    corner: u64,
    time: Time,
) -> ct_model::EditResult<&mut Animatable<[f32; 2]>> {
    if id.0 == 0 {
        return Err(EditError::NotFound);
    }
    if corner > 3 {
        return Err(EditError::InvalidTime);
    }
    let mut matches = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
    });
    let (track, index) = matches.next().ok_or(EditError::NotFound)?;
    if matches.next().is_some() {
        return Err(invalid());
    }
    let row = &mut timeline.tracks[track];
    if row.locked {
        return Err(EditError::Locked);
    }
    let clip = &mut row.clips[index];
    if !clip.source.has_video()
        || clip.timed_layout.is_some()
        || clip.duration <= Time::ZERO
        || time < Time::ZERO
        || time > clip.duration
    {
        return Err(invalid());
    }
    let pin = clip
        .transform
        .corner_pin
        .as_mut()
        .ok_or(EditError::NotFound)?;
    let channel = &mut pin.points[corner as usize];
    // Only the chosen channel is admitted. Other points are preserved literally;
    // their old finite domain or quad shape is not a permission/render promise.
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
fn upsert(
    timeline: &mut Timeline,
    id: ClipId,
    corner: u64,
    time: Time,
    x: i64,
    y: i64,
) -> ct_model::EditResult<bool> {
    if [x, y]
        .into_iter()
        .any(|value| !(MIN_CLIP_CORNER_PIN_PPM..=MAX_CLIP_CORNER_PIN_PPM).contains(&value))
    {
        return Err(EditError::InvalidTime);
    }
    let channel = target(timeline, id, corner, time)?;
    let value = [x as f32 / 1_000_000.0, y as f32 / 1_000_000.0];
    if let Some(key) = channel.keyframes.iter().find(|key| key.time == time) {
        // Numeric equality retains both zero signs and the existing easing.
        if key.value == value {
            return Ok(false);
        }
    } else if channel.keyframes.len() >= MAX_CORNER_KEYS {
        return Err(invalid());
    }
    channel.set_at(time, value, true);
    Ok(true)
}
fn remove(
    timeline: &mut Timeline,
    id: ClipId,
    corner: u64,
    time: Time,
) -> ct_model::EditResult<bool> {
    let channel = target(timeline, id, corner, time)?;
    if !channel.has_keyframe_at(time) {
        return Ok(false);
    }
    // Ordinary final-key promotion changes only this point, never removes the pin.
    Ok(channel.remove_keyframe(time))
}
fn set_easing(
    timeline: &mut Timeline,
    id: ClipId,
    corner: u64,
    time: Time,
    easing: TransitionEasing,
) -> ct_model::EditResult<bool> {
    let channel = target(timeline, id, corner, time)?;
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
pub(super) fn apply(timeline: &mut Timeline, edit: &Edit) -> ct_model::EditResult<EditResult> {
    Ok(match edit {
        Edit::UpsertClipCornerKey {
            clip,
            corner_index,
            time,
            x_ppm,
            y_ppm,
        } => {
            upsert(
                timeline,
                ClipId(clip.0),
                corner_index.0,
                Time(time.0),
                x_ppm.0,
                y_ppm.0,
            )?;
            EditResult::UpsertClipCornerKey { clip: *clip }
        }
        Edit::RemoveClipCornerKey {
            clip,
            corner_index,
            time,
        } => {
            remove(timeline, ClipId(clip.0), corner_index.0, Time(time.0))?;
            EditResult::RemoveClipCornerKey { clip: *clip }
        }
        Edit::SetClipCornerKeyEasing {
            clip,
            corner_index,
            time,
            easing,
        } => {
            set_easing(
                timeline,
                ClipId(clip.0),
                corner_index.0,
                Time(time.0),
                *easing,
            )?;
            EditResult::SetClipCornerKeyEasing { clip: *clip }
        }
        _ => unreachable!("corner-key operation"),
    })
}
pub(super) fn same(before: &Timeline, after: &Timeline) -> bool {
    // The established slot guard compares all four bases, key values/times and
    // easings bitwise, including unrelated legacy NaN in the other pin points.
    super::clip_corner_pin::same(before, after)
}

#[cfg(test)]
#[path = "corner_keys/tests.rs"]
mod tests;
