//! Duplicate selected clips without replacing the user's clipboard.

use ct_model::{ClipId, EditError, EditResult, Project};

/// Place an independent copy after the selection's latest edge (with the other parts
/// of selected recordings, see [`ct_model::Timeline::edit_group_ids`]). Relative timing,
/// effects and nested content use the same semantics as ordinary clip paste.
/// Construct the candidate first so even a late placement failure is atomic.
pub fn duplicate(project: &mut Project, ids: &[ClipId]) -> EditResult<Vec<ClipId>> {
    let unique = project.timeline.edit_group_ids(ids);
    if unique.is_empty() {
        return Err(EditError::Nothing);
    }
    let mut at = ct_model::Time::ZERO;
    let mut base = usize::MAX;
    for &id in &unique {
        let location = project.timeline.find(id).ok_or(EditError::NotFound)?;
        let track = &project.timeline.tracks[location.track];
        if track.locked {
            return Err(EditError::Locked);
        }
        at = at.max(track.clips[location.index].end());
        base = base.min(location.track);
    }
    let mut content = project.timeline.copy_clips(&unique);
    // This local clipboard is used synchronously in clones of the same timeline;
    // it never enters the user's persistent clipboard or another document/scope.
    content.preserve_external_audio_sources = true;
    let mut candidate = project.clone();
    match candidate.timeline.paste(&content, at, base) {
        Ok(created)
            if content
                .clips
                .iter()
                .zip(&created)
                .all(|((offset, source), id)| {
                    candidate
                        .timeline
                        .clip(*id)
                        .is_some_and(|copy| copy.start == at + source.start)
                        && candidate
                            .timeline
                            .find(*id)
                            .is_some_and(|location| location.track == base + offset)
                })
                && project
                    .timeline
                    .tracks
                    .iter()
                    .flat_map(|track| &track.clips)
                    .all(|clip| candidate.timeline.clip(clip.id) == Some(clip)) =>
        {
            *project = candidate;
            return Ok(created);
        }
        Err(error) if error != EditError::Overlap => return Err(error),
        _ => {}
    }
    // Magnetic tracks cannot hold every relative offset. A fresh neutral block
    // preserves timing without moving existing content or changing its track mix.
    candidate = project.clone();
    let target = candidate.timeline.tracks.len();
    let highest = content
        .clips
        .iter()
        .map(|(offset, _)| *offset)
        .max()
        .unwrap();
    for offset in 0..=highest {
        let mut track = project.timeline.tracks[base + offset].clone();
        track.id = candidate
            .timeline
            .add_track(candidate.timeline.tracks.len());
        track.clips.clear();
        track.locked = false;
        track.magnetic = false;
        candidate.timeline.tracks[target + offset] = track;
    }
    let created = candidate.timeline.paste(&content, at, target)?;
    *project = candidate;
    Ok(created)
}
