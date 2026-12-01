//! Same-document private copy/paste with an exact existing-track destination.
use super::super::protocol::{MAX_EDIT_CLIPS, U64};
use ct_model::annotation::AnnotationKind;
use ct_model::{Clip, ClipId, ClipSource, EditError, Project, Time, TrackId};
use std::collections::HashSet;

fn unsupported() -> EditError {
    EditError::UnsupportedGroup(
        "duplicate-at requires bounded ordinary sources and exact existing free destination rows"
            .into(),
    )
}

pub(super) fn supported_source(clip: &Clip) -> bool {
    match &clip.source {
        ClipSource::Media { .. } | ClipSource::Color(_) => true,
        ClipSource::Annotation(annotation) => {
            matches!(
                annotation.kind,
                AnnotationKind::Shape(_) | AnnotationKind::Line { .. }
            ) && annotation.sketch.is_none()
        }
        _ => false,
    }
}

pub(super) fn capacity(clip: &Clip, source_in: Time, duration: Time) -> ct_model::EditResult<()> {
    if let Some(length) = clip.source_len {
        let available = i128::from(length.ticks()) - i128::from(source_in.ticks());
        let span =
            (i128::from(duration.ticks()) * i128::from(clip.speed.ppm())).div_euclid(1_000_000);
        if available < 0
            || span > available
            || (clip.speed.is_still() && length > Time::ZERO && available == 0)
        {
            return Err(EditError::SourceTooShort);
        }
    }
    Ok(())
}

pub(super) fn duplicate(
    project: &mut Project,
    requested: &[U64],
    at: Time,
    track: TrackId,
) -> ct_model::EditResult<Vec<ClipId>> {
    if requested.is_empty()
        || requested.len() > MAX_EDIT_CLIPS
        || track.0 == 0
        || at < Time::ZERO
        || requested
            .iter()
            .enumerate()
            .any(|(i, id)| id.0 == 0 || requested[..i].contains(id))
    {
        return Err(EditError::InvalidTime);
    }
    super::frame_holds::admit(
        project,
        ct_model::timeline::MIN_CLIP_DURATION,
        0,
        Some(at),
        None,
    )?;
    let timeline = &project.timeline;
    let base = timeline
        .tracks
        .iter()
        .position(|row| row.id == track)
        .ok_or(EditError::NotFound)?;
    let requested: Vec<_> = requested.iter().map(|id| ClipId(id.0)).collect();
    for id in &requested {
        timeline.find(*id).ok_or(EditError::NotFound)?;
    }
    let mut discovery = timeline.clone();
    for row in &mut discovery.tracks {
        row.locked = false;
    }
    let ids = discovery.edit_group_ids(&requested);
    drop(discovery);
    if ids.is_empty() || ids.len() > MAX_EDIT_CLIPS {
        return Err(unsupported());
    }
    let members: HashSet<_> = ids.iter().copied().collect();
    let mut first = Time::MAX;
    let mut low = usize::MAX;
    for id in &ids {
        let location = timeline.find(*id).ok_or(EditError::NotFound)?;
        let row = &timeline.tracks[location.track];
        if row.locked {
            return Err(EditError::Locked);
        }
        let clip = &row.clips[location.index];
        if !supported_source(clip) {
            return Err(unsupported());
        }
        capacity(clip, clip.source_in, clip.duration)?;
        first = first.min(clip.start);
        low = low.min(location.track);
    }
    // Model copy order is timeline order, never caller order. Check translations
    // and free destinations before copy_clips subtracts/paste adds Time values.
    let originals: Vec<_> = timeline
        .tracks
        .iter()
        .enumerate()
        .flat_map(|(index, row)| row.clips.iter().map(move |clip| (index, clip)))
        .filter(|(_, clip)| members.contains(&clip.id))
        .collect();
    let mut destinations = Vec::with_capacity(originals.len());
    for (source_track, clip) in &originals {
        let target = base
            .checked_add(source_track.checked_sub(low).ok_or_else(unsupported)?)
            .ok_or_else(unsupported)?;
        let row = timeline.tracks.get(target).ok_or_else(unsupported)?;
        if row.locked {
            return Err(EditError::Locked);
        }
        if row.magnetic {
            return Err(unsupported());
        }
        let start = super::checked(
            i128::from(at.ticks()) + i128::from(clip.start.ticks()) - i128::from(first.ticks()),
        )?;
        let end = super::checked(i128::from(start.ticks()) + i128::from(clip.duration.ticks()))?;
        if !row.is_free(start, end, &[]) {
            return Err(EditError::Overlap);
        }
        destinations.push((target, start));
    }
    let mut content = timeline.copy_clips(&requested);
    if content.clips.len() != originals.len() {
        return Err(unsupported());
    }
    // This private content was copied synchronously from this same timeline,
    // exactly the existing UI duplicate route's local source-remapping authority.
    content.preserve_external_audio_sources = true;
    let mut candidate = timeline.clone();
    let created = candidate.paste(&content, at, base)?;
    let created_set: HashSet<_> = created.iter().copied().collect();
    if created.len() != originals.len()
        || created_set.len() != created.len()
        || created
            .iter()
            .any(|id| id.0 == 0 || timeline.find(*id).is_some())
        || candidate.tracks.len() != timeline.tracks.len()
        || candidate.markers != timeline.markers
        || candidate.captions != timeline.captions
        || candidate.camera != timeline.camera
    {
        return Err(unsupported());
    }
    for (before, after) in timeline.tracks.iter().zip(&candidate.tracks) {
        let mut retained = after.clone();
        retained
            .clips
            .retain(|clip| !created_set.contains(&clip.id));
        if &retained != before {
            return Err(unsupported());
        }
    }
    for (((_, source), id), (track, start)) in originals.iter().zip(&created).zip(destinations) {
        let location = candidate.find(*id).ok_or(EditError::NotFound)?;
        let copy = &candidate.tracks[location.track].clips[location.index];
        if location.track != track
            || copy.start != start
            || copy.duration != source.duration
            || copy.source != source.source
            || copy.source_in != source.source_in
            || copy.source_len != source.source_len
            || copy.speed != source.speed
        {
            return Err(unsupported());
        }
    }
    candidate.validate().map_err(|_| EditError::InvalidTime)?;
    project.timeline = candidate;
    Ok(created)
}

#[cfg(test)]
#[path = "duplicate_at/tests.rs"]
mod tests;
