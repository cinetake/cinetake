//! Bounded admission around the ordinary UI duplication transaction.
use ct_model::{ClipId, ClipSource, EditError, Project, Time};
use std::collections::HashSet;

use super::super::protocol::{MAX_EDIT_CLIPS, U64};

fn unsupported() -> EditError {
    EditError::UnsupportedGroup(
        "automation duplicate requires bounded ordinary Media/Color clips and local placement"
            .into(),
    )
}

pub(super) fn duplicate(
    project: &mut Project,
    requested: &[U64],
) -> ct_model::EditResult<Vec<ClipId>> {
    if requested.is_empty()
        || requested.len() > MAX_EDIT_CLIPS
        || requested
            .iter()
            .enumerate()
            .any(|(index, id)| requested[..index].contains(id))
    {
        return Err(EditError::InvalidTime);
    }
    let timeline = &project.timeline;
    // The model validates every owning/source clock with wide intermediates.
    timeline.validate().map_err(|_| EditError::InvalidTime)?;
    if timeline
        .tracks
        .iter()
        .map(|track| track.id)
        .collect::<HashSet<_>>()
        .len()
        != timeline.tracks.len()
        || timeline
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .any(|clip| matches!(clip.source, ClipSource::Group(_)))
    {
        return Err(unsupported());
    }
    let requested: Vec<_> = requested.iter().map(|id| ClipId(id.0)).collect();
    for id in &requested {
        timeline.find(*id).ok_or(EditError::NotFound)?;
    }
    // Only discovery clears locks: the actual saved members must all be unlocked.
    let mut discovery = timeline.clone();
    for track in &mut discovery.tracks {
        track.locked = false;
    }
    let ids = discovery.edit_group_ids(&requested);
    drop(discovery);
    if ids.is_empty() || ids.len() > MAX_EDIT_CLIPS {
        return Err(unsupported());
    }
    let members: HashSet<_> = ids.iter().copied().collect();
    let mut first = Time::MAX;
    let mut at = Time::ZERO;
    let mut low = usize::MAX;
    let mut high = 0;
    for id in &ids {
        let location = timeline.find(*id).ok_or(EditError::NotFound)?;
        let track = &timeline.tracks[location.track];
        if track.locked {
            return Err(EditError::Locked);
        }
        let clip = &track.clips[location.index];
        match clip.source {
            ClipSource::Color(_) => {}
            ClipSource::Media { .. } if !clip.speed.is_still() => {
                let len = clip.source_len.ok_or_else(unsupported)?;
                let available = i128::from(len.ticks()) - i128::from(clip.source_in.ticks());
                if available < 0 {
                    return Err(EditError::SourceTooShort);
                }
                // paste's existing max_duration helper narrows this capacity.
                super::checked(((available + 1) * 1_000_000 - 1) / i128::from(clip.speed.ppm()))?;
            }
            _ => return Err(unsupported()),
        }
        first = first.min(clip.start);
        at = at.max(clip.end());
        low = low.min(location.track);
        high = high.max(location.track);
    }
    let width = high
        .checked_sub(low)
        .and_then(|n| n.checked_add(1))
        .ok_or_else(unsupported)?;
    if width > MAX_EDIT_CLIPS {
        return Err(unsupported());
    }
    let max_tracks = timeline
        .tracks
        .len()
        .checked_add(MAX_EDIT_CLIPS)
        .ok_or_else(unsupported)?;
    let span = i128::from(at.ticks()) - i128::from(first.ticks());
    // Covers copy offsets, the new interval and temporary magnetic packing before
    // the shared route either preserves originals or retries on neutral tracks.
    let total: i128 = timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .map(|clip| i128::from(clip.duration.ticks()))
        .sum();
    let envelope = super::checked(i128::from(timeline.end().ticks()) + total + 2 * span)?;
    for clip in timeline.tracks.iter().flat_map(|track| &track.clips) {
        super::check_rebase(clip, envelope)?;
        super::check_rebase(clip, Time(-envelope.ticks()))?;
    }
    for cue in &timeline.captions.cues {
        for time in [cue.start, cue.end] {
            super::checked(i128::from(time.ticks()) + i128::from(envelope.ticks()))?;
            super::checked(i128::from(time.ticks()) - i128::from(envelope.ticks()))?;
        }
        for curve in cue.visual_curves() {
            for key in &curve.opacity.keyframes {
                super::checked(i128::from(key.time.ticks()) + i128::from(envelope.ticks()))?;
                super::checked(i128::from(key.time.ticks()) - i128::from(envelope.ticks()))?;
            }
        }
    }
    let originals: Vec<_> = timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .filter(|clip| members.contains(&clip.id))
        .collect();
    let mut candidate = project.clone();
    // The allocator is the model's reservation-aware, bounded-gap allocator;
    // never infer a fresh ID from the largest saved ID or replace user clipboard.
    let created = crate::duplication::duplicate(&mut candidate, &ids)?;
    let created_set: HashSet<_> = created.iter().copied().collect();
    let next = &candidate.timeline;
    if created.len() != ids.len()
        || created_set.len() != created.len()
        || next.tracks.len() < timeline.tracks.len()
        || next.tracks.len() > max_tracks
        || next.markers != timeline.markers
        || next.captions != timeline.captions
        || next.camera != timeline.camera
    {
        return Err(unsupported());
    }
    for (before, after) in timeline.tracks.iter().zip(&next.tracks) {
        let mut retained = after.clone();
        retained
            .clips
            .retain(|clip| !created_set.contains(&clip.id));
        if &retained != before {
            return Err(unsupported());
        }
    }
    if next
        .tracks
        .iter()
        .skip(timeline.tracks.len())
        .flat_map(|track| &track.clips)
        .any(|clip| !created_set.contains(&clip.id))
    {
        return Err(unsupported());
    }
    for (source, id) in originals.iter().zip(&created) {
        if timeline.find(*id).is_some() {
            return Err(EditError::InvalidTime);
        }
        let copy = next.clip(*id).ok_or(EditError::NotFound)?;
        let expected = super::checked(
            i128::from(at.ticks()) + i128::from(source.start.ticks()) - i128::from(first.ticks()),
        )?;
        if copy.start != expected
            || copy.duration != source.duration
            || copy.source != source.source
        {
            return Err(unsupported());
        }
    }
    next.validate().map_err(|_| EditError::InvalidTime)?;
    *project = candidate;
    Ok(created)
}

#[cfg(test)]
#[path = "duplicate_clips/tests.rs"]
mod tests;
