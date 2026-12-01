//! Exact, conservative admission around the ordinary linked trim operation.
use ct_model::timeline::{MAX_GROUP_DEPTH, MIN_CLIP_DURATION};
use ct_model::{ClipId, ClipSource, EditError, Time, Timeline};
use std::collections::HashSet;

use super::super::protocol::{ClipTrimEdge, MAX_EDIT_CLIPS};

fn unsupported() -> EditError {
    EditError::UnsupportedGroup(
        "automation trim requires aligned normal-speed media and nonmagnetic tracks".into(),
    )
}

fn unique(timeline: &Timeline, id: ClipId) -> ct_model::EditResult<(usize, usize)> {
    let mut found = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
    });
    let at = found.next().ok_or(EditError::NotFound)?;
    if found.next().is_some() {
        return Err(EditError::InvalidTime);
    }
    Ok(at)
}

// Check clocks before invoking ordinary validation, caption following or end().
// No retiming occurs here; these are only representability/admission checks.
fn clocks(timeline: &Timeline, depth: usize) -> ct_model::EditResult<()> {
    if depth > MAX_GROUP_DEPTH {
        return Err(unsupported());
    }
    for cue in &timeline.captions.cues {
        if cue.start < Time::ZERO
            || i128::from(cue.end.ticks()) - i128::from(cue.start.ticks())
                < i128::from(Time::from_millis(1).ticks())
        {
            return Err(EditError::InvalidTime);
        }
    }
    for clip in timeline.tracks.iter().flat_map(|track| &track.clips) {
        if clip.start < Time::ZERO
            || clip.duration < MIN_CLIP_DURATION
            || clip.source_in < Time::ZERO
        {
            return Err(EditError::InvalidTime);
        }
        super::checked(i128::from(clip.start.ticks()) + i128::from(clip.duration.ticks()))?;
        let span = super::checked(
            (i128::from(clip.duration.ticks()) * i128::from(clip.speed.ppm()))
                .div_euclid(1_000_000),
        )?;
        super::checked(i128::from(clip.source_in.ticks()) + i128::from(span.ticks()))?;
        if let ClipSource::Group(group) = &clip.source {
            clocks(&group.timeline, depth + 1)?;
        }
    }
    Ok(())
}

pub(super) fn trim(
    timeline: &mut Timeline,
    id: ClipId,
    edge: ClipTrimEdge,
    time: Time,
) -> ct_model::EditResult<Time> {
    if time < Time::ZERO {
        return Err(EditError::InvalidTime);
    }
    clocks(timeline, 0)?;
    let (track, index) = unique(timeline, id)?;
    if timeline.tracks[track].locked {
        return Err(EditError::Locked);
    }
    let chosen = &timeline.tracks[track].clips[index];
    let start = chosen.start;
    let end = chosen.end();
    let old_edge = match edge {
        ClipTrimEdge::Start => start,
        ClipTrimEdge::End => end,
    };
    // Discovery must see saved-sync members even on locked tracks. The unlocked
    // copy is never edited or published; admission checks the original members.
    let mut discovery = timeline.clone();
    for track in &mut discovery.tracks {
        track.locked = false;
    }
    let ids = discovery.edit_group_ids(&[id]);
    drop(discovery);
    if ids.is_empty() || ids.len() > MAX_EDIT_CLIPS {
        return Err(unsupported());
    }
    let mut seen = HashSet::with_capacity(ids.len());
    for member in &ids {
        if !seen.insert(*member) {
            return Err(EditError::InvalidTime);
        }
        let (track, index) = unique(timeline, *member)?;
        let track = &timeline.tracks[track];
        if track.locked {
            return Err(EditError::Locked);
        }
        let clip = &track.clips[index];
        if !matches!(clip.source, ClipSource::Media { .. })
            || !clip.speed.is_normal()
            || clip.start != start
            || clip.end() != end
        {
            return Err(unsupported());
        }
        let len = clip.source_len.ok_or_else(unsupported)?;
        let room = super::checked(i128::from(len.ticks()) - i128::from(clip.source_in.ticks()))?;
        if len < Time::ZERO || room < clip.duration {
            return Err(EditError::SourceTooShort);
        }
        // Both ordinary trim variants inspect the full remaining source end,
        // including when the requested operation only shortens the clip.
        super::checked(i128::from(clip.start.ticks()) + i128::from(room.ticks()))?;
        let (new_start, new_end) = match edge {
            ClipTrimEdge::Start => (time, end),
            ClipTrimEdge::End => (start, time),
        };
        let duration = super::checked(i128::from(new_end.ticks()) - i128::from(new_start.ticks()))?;
        let delta = super::checked(i128::from(new_start.ticks()) - i128::from(start.ticks()))?;
        let source_in =
            super::checked(i128::from(clip.source_in.ticks()) + i128::from(delta.ticks()))?;
        let source_out =
            super::checked(i128::from(source_in.ticks()) + i128::from(duration.ticks()))?;
        if duration < MIN_CLIP_DURATION || source_in < Time::ZERO || source_out > len {
            return Err(EditError::SourceTooShort);
        }
        if matches!(edge, ClipTrimEdge::Start) {
            super::check_rebase(clip, delta)?;
        }
    }
    timeline.validate().map_err(|_| EditError::InvalidTime)?;
    if time == old_edge {
        return Ok(time);
    }
    if timeline.tracks.iter().any(|track| track.magnetic)
        || timeline
            .captions
            .cues
            .iter()
            .any(ct_model::captions::Caption::has_visual_animation)
    {
        return Err(unsupported());
    }
    let mut next = timeline.clone();
    let actual = match edge {
        ClipTrimEdge::Start => next.trim_start(id, time)?,
        ClipTrimEdge::End => next.trim_end(id, time)?,
    };
    if actual != time
        || ids.iter().any(|member| {
            next.clip(*member).is_none_or(|clip| match edge {
                ClipTrimEdge::Start => clip.start != time,
                ClipTrimEdge::End => clip.end() != time,
            })
        })
    {
        return Err(EditError::SourceTooShort);
    }
    clocks(&next, 0)?;
    next.validate().map_err(|_| EditError::InvalidTime)?;
    if next.tracks.len() != timeline.tracks.len() {
        return Err(EditError::InvalidTime);
    }
    if timeline
        .tracks
        .iter()
        .zip(&next.tracks)
        .any(|(old, new)| old.locked && old != new)
    {
        return Err(EditError::Locked);
    }
    *timeline = next;
    Ok(actual)
}

#[cfg(test)]
#[path = "clip_trim/tests.rs"]
mod tests;
