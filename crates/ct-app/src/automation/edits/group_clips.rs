//! Bounded admission around the existing group/ungroup model transactions.
use ct_model::{Clip, ClipId, ClipSource, EditError, Time, Timeline};
use std::collections::HashSet;

use super::super::protocol::{MAX_EDIT_CLIPS, U64};

fn unsupported() -> EditError {
    EditError::UnsupportedGroup(
        "automation grouping requires bounded ordinary leaves and a neutral full group".into(),
    )
}

fn clocks(timeline: &Timeline) -> ct_model::EditResult<()> {
    let mut tracks = HashSet::new();
    for track in &timeline.tracks {
        if !tracks.insert(track.id) {
            return Err(unsupported());
        }
        for clip in &track.clips {
            if clip.start < Time::ZERO
                || clip.source_in < Time::ZERO
                || clip.duration < ct_model::timeline::MIN_CLIP_DURATION
            {
                return Err(EditError::InvalidTime);
            }
            super::checked(i128::from(clip.start.ticks()) + i128::from(clip.duration.ticks()))?;
            let span = super::checked(
                (i128::from(clip.duration.ticks()) * i128::from(clip.speed.ppm()))
                    .div_euclid(1_000_000),
            )?;
            super::checked(i128::from(clip.source_in.ticks()) + i128::from(span.ticks()))?;
        }
    }
    // The first profile admits static captions, including normal split/move of
    // their text/style. No authored fade/reveal keys are rebased or clamped.
    if timeline.captions.cues.iter().any(|cue| {
        cue.start < Time::ZERO
            || i128::from(cue.end.ticks()) - i128::from(cue.start.ticks())
                < i128::from(Time::from_millis(1).ticks())
            || cue
                .visual_curves()
                .any(|curve| !curve.opacity.keyframes.is_empty())
    }) {
        return Err(unsupported());
    }
    Ok(())
}

fn leaf(clip: &Clip) -> ct_model::EditResult<()> {
    if !matches!(clip.source, ClipSource::Media { .. } | ClipSource::Color(_)) {
        return Err(unsupported());
    }
    if matches!(clip.source, ClipSource::Media { .. })
        && !clip.is_still()
        && let Some(len) = clip.source_len
    {
        let available = i128::from(len.ticks()) - i128::from(clip.source_in.ticks());
        if available < 0 {
            return Err(EditError::SourceTooShort);
        }
        // Exact ceil-like capacity narrowed by the model's max_duration path.
        super::checked(((available + 1) * 1_000_000 - 1) / i128::from(clip.speed.ppm()))?;
    }
    Ok(())
}

pub(super) fn group(timeline: &mut Timeline, requested: &[U64]) -> ct_model::EditResult<ClipId> {
    if requested.is_empty()
        || requested.len() > MAX_EDIT_CLIPS
        || requested
            .iter()
            .enumerate()
            .any(|(at, id)| requested[..at].contains(id))
        || timeline.tracks.len() > MAX_EDIT_CLIPS
        || timeline
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .any(|clip| matches!(clip.source, ClipSource::Group(_)))
    {
        return Err(unsupported());
    }
    clocks(timeline)?;
    timeline.validate().map_err(|_| EditError::InvalidTime)?;
    let ids: Vec<_> = requested.iter().map(|id| ClipId(id.0)).collect();
    for id in &ids {
        let at = timeline.find(*id).ok_or(EditError::NotFound)?;
        if timeline.tracks[at.track].locked {
            return Err(EditError::Locked);
        }
        leaf(&timeline.tracks[at.track].clips[at.index])?;
    }
    let mut discovery = timeline.clone();
    for track in &mut discovery.tracks {
        track.locked = false;
    }
    let closure = discovery.edit_group_ids(&ids);
    let selected: HashSet<_> = ids.iter().copied().collect();
    // No implicit expansion: every saved edit/sync partner must be explicit.
    if closure.len() > MAX_EDIT_CLIPS || closure.iter().any(|id| !selected.contains(id)) {
        return Err(unsupported());
    }
    let mut candidate = timeline.clone();
    let id = candidate.group_clips(&ids)?;
    candidate.validate().map_err(|_| EditError::InvalidTime)?;
    *timeline = candidate;
    Ok(id)
}

pub(super) fn ungroup(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<Vec<ClipId>> {
    // Grouping at the64-track boundary adds one wrapper track. Its unchanged
    // result must remain eligible for this inverse operation.
    if timeline.tracks.len() > MAX_EDIT_CLIPS + 1 {
        return Err(unsupported());
    }
    clocks(timeline)?;
    let mut found = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
    });
    let (track, index) = found.next().ok_or(EditError::NotFound)?;
    if found.next().is_some() {
        return Err(unsupported());
    }
    let parent = &timeline.tracks[track];
    if parent.locked {
        return Err(EditError::Locked);
    }
    let wrapper = &parent.clips[index];
    let ClipSource::Group(group) = &wrapper.source else {
        return Err(unsupported());
    };
    if parent.hidden
        || parent.muted
        || parent.magnetic
        || parent.volume != 1.0
        || parent.ducking.is_some()
        || !wrapper.speed.is_normal()
        || wrapper.source_in != Time::ZERO
        || !wrapper.markers.is_empty()
        || wrapper.timed_layout.is_some()
        || group.timeline.tracks.is_empty()
        || group.timeline.tracks.len() > MAX_EDIT_CLIPS
        || timeline
            .tracks
            .iter()
            .flat_map(|row| &row.clips)
            .any(|clip| clip.id != id && matches!(clip.source, ClipSource::Group(_)))
    {
        return Err(unsupported());
    }
    clocks(&group.timeline)?;
    let mut count = 0;
    for row in &group.timeline.tracks {
        if row.locked {
            return Err(EditError::Locked);
        }
        if !row.volume.is_finite() {
            return Err(unsupported());
        }
        for clip in &row.clips {
            leaf(clip)?;
            count += 1;
            if count > MAX_EDIT_CLIPS {
                return Err(unsupported());
            }
            super::checked(i128::from(wrapper.start.ticks()) + i128::from(clip.end().ticks()))?;
        }
    }
    group
        .timeline
        .validate()
        .map_err(|_| EditError::InvalidTime)?;
    let end = group.timeline.end();
    if count == 0 || wrapper.duration != end || wrapper.source_len != Some(end) {
        return Err(unsupported());
    }
    for cue in &group.timeline.captions.cues {
        for time in [cue.start, cue.end] {
            super::checked(i128::from(wrapper.start.ticks()) + i128::from(time.ticks()))?;
        }
    }
    for marker in &group.timeline.markers {
        super::checked(i128::from(wrapper.start.ticks()) + i128::from(marker.time.ticks()))?;
    }
    timeline.validate().map_err(|_| EditError::InvalidTime)?;
    timeline
        .tracks
        .len()
        .checked_add(group.timeline.tracks.len())
        .ok_or_else(unsupported)?;
    let mut candidate = timeline.clone();
    // The model owns neutral-composite/camera/matte/boundary checks and exact
    // occupied+pending identity remapping. No flattening implementation here.
    let created = candidate.ungroup_clip(id)?;
    if created.len() != count {
        return Err(unsupported());
    }
    candidate.validate().map_err(|_| EditError::InvalidTime)?;
    *timeline = candidate;
    Ok(created)
}

#[cfg(test)]
#[path = "group_clips/tests.rs"]
mod tests;
