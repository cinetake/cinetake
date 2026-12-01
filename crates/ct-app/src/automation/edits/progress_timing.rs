//! Checked affine progress clocks. Compute every candidate tick before writing.
use super::super::protocol::{MAX_PROGRESS_KEYS, valid_progress_duration};
use ct_model::{Animatable, Clip, ClipId, EditError, Time, Timeline};

pub(super) fn target(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<&mut Clip> {
    if id.0 == 0 {
        return Err(EditError::NotFound);
    }
    let mut matching = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
    });
    let (track, index) = matching.next().ok_or(EditError::NotFound)?;
    if matching.next().is_some() {
        return Err(EditError::UnsupportedGroup(
            "automation clip identity is ambiguous".into(),
        ));
    }
    let row = &mut timeline.tracks[track];
    if row.locked {
        return Err(EditError::Locked);
    }
    let clip = &mut row.clips[index];
    if !clip.source.has_video() || clip.duration <= Time::ZERO {
        return Err(EditError::UnsupportedGroup(
            "progress timing requires a picture with positive duration".into(),
        ));
    }
    Ok(clip)
}

pub(super) fn retime(
    channel: &mut Animatable<f32>,
    start: Time,
    duration: Time,
) -> ct_model::EditResult<bool> {
    if !valid_progress_duration(duration.ticks())
        || !(2..=MAX_PROGRESS_KEYS).contains(&channel.keyframes.len())
        || !channel.value.is_finite()
        || channel.keyframes.iter().any(|key| !key.value.is_finite())
        || channel
            .keyframes
            .windows(2)
            .any(|keys| keys[0].time >= keys[1].time)
    {
        return Err(EditError::InvalidTime);
    }
    let first = i128::from(channel.keyframes[0].time.ticks());
    let last = i128::from(
        channel
            .keyframes
            .last()
            .ok_or(EditError::InvalidTime)?
            .time
            .ticks(),
    );
    let span = last
        .checked_sub(first)
        .filter(|span| *span > 0)
        .ok_or(EditError::InvalidTime)?;
    let start = i128::from(start.ticks());
    let duration = i128::from(duration.ticks());
    let end = start.checked_add(duration).ok_or(EditError::InvalidTime)?;
    i64::try_from(end).map_err(|_| EditError::InvalidTime)?;
    let mut mapped = Vec::with_capacity(channel.keyframes.len());
    for key in &channel.keyframes {
        let offset = i128::from(key.time.ticks())
            .checked_sub(first)
            .ok_or(EditError::InvalidTime)?;
        let numerator = offset.checked_mul(duration).ok_or(EditError::InvalidTime)?;
        // Offsets are nonnegative. Adding floor(span/2) before integer division
        // rounds to nearest and rounds exact half-tick ties toward the endpoint.
        let rounded = numerator
            .checked_add(span / 2)
            .ok_or(EditError::InvalidTime)?
            / span;
        let tick = start.checked_add(rounded).ok_or(EditError::InvalidTime)?;
        mapped.push(Time(
            i64::try_from(tick).map_err(|_| EditError::InvalidTime)?,
        ));
    }
    if mapped.windows(2).any(|times| times[0] >= times[1]) {
        return Err(EditError::InvalidTime);
    }
    let changed = channel
        .keyframes
        .iter()
        .zip(&mapped)
        .any(|(key, time)| key.time != *time);
    if changed {
        for (key, time) in channel.keyframes.iter_mut().zip(mapped) {
            key.time = time;
        }
    }
    Ok(changed)
}

#[cfg(test)]
#[path = "progress_timing/tests.rs"]
mod tests;
