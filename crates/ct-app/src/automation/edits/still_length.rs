//! Resize an existing still through the ordinary global time insertion/removal.
use ct_model::{ClipId, ClipSource, EditError, Project, Time};

fn unsupported() -> EditError {
    EditError::UnsupportedGroup(
        "automation still length requires a complete bounded ordinary still set".into(),
    )
}

pub(super) fn set(
    project: &mut Project,
    id: ClipId,
    length: Time,
) -> ct_model::EditResult<Vec<ClipId>> {
    use ct_model::timeline::MIN_CLIP_DURATION;
    if id.0 == 0 || length < MIN_CLIP_DURATION {
        return Err(EditError::InvalidTime);
    }
    let chosen = project.timeline.clip(id).ok_or(EditError::NotFound)?;
    if !chosen.is_still()
        || !matches!(
            chosen.source,
            ClipSource::Media {
                video_stream: Some(_),
                ..
            }
        )
    {
        return Err(unsupported());
    }
    let (start, old_length) = (chosen.start, chosen.duration);
    // The shared inventory protects subtraction/abs, normalization and source
    // clocks before the ordinary model runs. The budget conservatively covers
    // both growth and removal; it is not a new media-duration policy.
    super::frame_holds::admit(project, length.max(old_length), 1, None, None)?;
    let mut aligned = vec![id];
    for clip in project
        .timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
    {
        if clip.id != id
            && clip.is_still()
            && clip.duration == old_length
            && (i128::from(clip.start.ticks()) - i128::from(start.ticks())).abs()
                < i128::from(MIN_CLIP_DURATION.ticks())
        {
            if !matches!(
                clip.source,
                ClipSource::Media {
                    video_stream: Some(_),
                    ..
                }
            ) {
                return Err(unsupported());
            }
            aligned.push(clip.id);
        }
    }
    if length == old_length {
        return Ok(aligned);
    }
    let mut next = project.timeline.clone();
    next.set_still_length(id, length)?;
    for target in &aligned {
        let before = project.timeline.clip(*target).ok_or_else(unsupported)?;
        let after = next.clip(*target).ok_or_else(unsupported)?;
        if !after.is_still()
            || after.duration != length
            || after.source != before.source
            || after.source_in != before.source_in
            || after.source_len != before.source_len
            || after.speed != before.speed
        {
            return Err(unsupported());
        }
    }
    // Ordinary shrinking may remove static annotations/captions, but it must not
    // discard or replace moving media or detach its saved relationships.
    for before in project
        .timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
    {
        if matches!(before.source, ClipSource::Media { .. }) && !before.is_still() {
            let after = next.clip(before.id).ok_or_else(unsupported)?;
            if after.source != before.source
                || after.source_in != before.source_in
                || after.source_len != before.source_len
                || after.duration != before.duration
                || after.speed != before.speed
                || after.edit_link != before.edit_link
                || after.sync_group != before.sync_group
                || after.auto_sync_disabled != before.auto_sync_disabled
            {
                return Err(unsupported());
            }
        }
    }
    next.validate().map_err(|_| EditError::InvalidTime)?;
    project.timeline = next;
    Ok(aligned)
}

#[cfg(test)]
#[path = "still_length/tests.rs"]
mod tests;
