//! Exact private range copy/paste; the model alone performs boundary cutting.
use ct_model::timeline::MIN_CLIP_DURATION;
use ct_model::{ClipId, EditError, Project, Time, TrackId};
use std::collections::HashSet;

fn unsupported() -> EditError {
    EditError::UnsupportedGroup(
        "range copy requires bounded supported clips and exact existing free destination rows"
            .into(),
    )
}

pub(super) fn copy(
    project: &mut Project,
    start: Time,
    end: Time,
    at: Time,
    track: TrackId,
) -> ct_model::EditResult<Vec<ClipId>> {
    if start < Time::ZERO || end <= start || at < Time::ZERO || track.0 == 0 {
        return Err(EditError::InvalidTime);
    }
    super::frame_holds::admit(project, MIN_CLIP_DURATION, 0, Some(at), None)?;
    let timeline = &project.timeline;
    if end > timeline.end() {
        return Err(EditError::InvalidTime);
    }
    let base = timeline
        .tracks
        .iter()
        .position(|row| row.id == track)
        .ok_or(EditError::NotFound)?;
    // The private command preserves its existing row layout from the lowest occupied row.
    let lowest = timeline
        .tracks
        .iter()
        .position(|row| !row.clips.is_empty())
        .ok_or(EditError::Nothing)?;
    let mut expected = Vec::new();
    for (index, row) in timeline.tracks.iter().enumerate() {
        for clip in &row.clips {
            let from = clip.start.max(start);
            let to = clip.end().min(end);
            if from >= to {
                continue;
            }
            let duration = super::checked(i128::from(to.ticks()) - i128::from(from.ticks()))?;
            if duration < MIN_CLIP_DURATION {
                return Err(EditError::InvalidTime);
            }
            if !super::duplicate_at::supported_source(clip) {
                return Err(unsupported());
            }
            let cut = super::checked(i128::from(from.ticks()) - i128::from(clip.start.ticks()))?;
            super::check_rebase(clip, cut)?;
            let source_delta = super::checked(
                (i128::from(cut.ticks()) * i128::from(clip.speed.ppm())).div_euclid(1_000_000),
            )?;
            let source_in = super::checked(
                i128::from(clip.source_in.ticks()) + i128::from(source_delta.ticks()),
            )?;
            super::duplicate_at::capacity(clip, source_in, duration)?;
            let span = super::checked(
                (i128::from(duration.ticks()) * i128::from(clip.speed.ppm())).div_euclid(1_000_000),
            )?;
            super::checked(i128::from(source_in.ticks()) + i128::from(span.ticks()))?;
            let offset = index.checked_sub(lowest).ok_or_else(unsupported)?;
            let target = base.checked_add(offset).ok_or_else(unsupported)?;
            let destination = timeline.tracks.get(target).ok_or_else(unsupported)?;
            if destination.locked {
                return Err(EditError::Locked);
            }
            if destination.magnetic {
                return Err(unsupported());
            }
            let relative = super::checked(i128::from(from.ticks()) - i128::from(start.ticks()))?;
            let translated = super::checked(i128::from(at.ticks()) + i128::from(relative.ticks()))?;
            let translated_end =
                super::checked(i128::from(translated.ticks()) + i128::from(duration.ticks()))?;
            if !destination.is_free(translated, translated_end, &[]) {
                return Err(EditError::Overlap);
            }
            expected.push((
                clip.id, offset, target, relative, translated, duration, source_in,
            ));
        }
    }
    if expected.is_empty() {
        return Err(EditError::Nothing);
    }
    let mut content = timeline.copy_range(start, end);
    content.captions.clear(); // This command copies clips only.
    let leading_rows = expected[0].1;
    if content.clips.len() != expected.len() {
        return Err(unsupported());
    }
    for ((offset, part), (id, wanted, _, relative, _, duration, source_in)) in
        content.clips.iter().zip(&expected)
    {
        if part.id != *id
            || offset + leading_rows != *wanted
            || part.start != *relative
            || part.duration != *duration
            || part.source_in != *source_in
        {
            return Err(unsupported());
        }
    }
    content.preserve_external_audio_sources = true;
    let mut candidate = timeline.clone();
    let created = candidate.paste(&content, at, base + leading_rows)?;
    let fresh: HashSet<_> = created.iter().copied().collect();
    if created.len() != expected.len()
        || fresh.len() != created.len()
        || created
            .iter()
            .any(|id| id.0 == 0 || timeline.find(*id).is_some())
        || candidate.tracks.len() != timeline.tracks.len()
        || candidate.captions != timeline.captions
        || candidate.markers != timeline.markers
        || candidate.camera != timeline.camera
    {
        return Err(unsupported());
    }
    for (before, after) in timeline.tracks.iter().zip(&candidate.tracks) {
        let mut retained = after.clone();
        retained.clips.retain(|clip| !fresh.contains(&clip.id));
        if &retained != before {
            return Err(unsupported());
        }
    }
    for ((id, (_, part)), (_, _, target, _, translated, duration, source_in)) in
        created.iter().zip(&content.clips).zip(&expected)
    {
        let location = candidate.find(*id).ok_or(EditError::NotFound)?;
        let copy = &candidate.tracks[location.track].clips[location.index];
        if location.track != *target
            || copy.start != *translated
            || copy.duration != *duration
            || copy.source_in != *source_in
            || copy.source_len != part.source_len
            || copy.source != part.source
            || copy.speed != part.speed
        {
            return Err(unsupported());
        }
    }
    candidate.validate().map_err(|_| EditError::InvalidTime)?;
    project.timeline = candidate;
    Ok(created)
}

#[cfg(test)]
#[path = "copy_range_at/tests.rs"]
mod tests;
