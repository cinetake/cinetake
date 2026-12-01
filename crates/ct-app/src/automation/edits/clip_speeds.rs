//! Conservative ordinary-Media speed admission; the UI/model own all retiming.
use ct_model::{ClipId, ClipSource, EditError, FrameRate, Speed, Timeline};
use std::collections::HashSet;

use super::super::protocol::MAX_EDIT_CLIPS;

fn unique(timeline: &Timeline, id: ClipId) -> ct_model::EditResult<(usize, usize)> {
    let mut matching = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
    });
    let at = matching.next().ok_or(EditError::NotFound)?;
    if matching.next().is_some() {
        return Err(EditError::InvalidTime);
    }
    Ok(at)
}

pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    ppm: u64,
    rate: FrameRate,
) -> ct_model::EditResult<Vec<ClipId>> {
    if !(100_000..=10_000_000).contains(&ppm) {
        return Err(EditError::SpeedOutOfRange);
    }
    let (track, _) = unique(timeline, id)?;
    if timeline.tracks[track].locked {
        return Err(EditError::Locked);
    }
    // Discovery alone ignores locks, so a saved-sync member that the ordinary
    // convenience helper filters can never silently detach. This copy is never
    // published: all actual admission and edits use the original locked tracks.
    let mut discovery = timeline.clone();
    for track in &mut discovery.tracks {
        track.locked = false;
    }
    let ids = crate::ui::speed::with_partners(&discovery, &[id]);
    drop(discovery);
    if ids.is_empty() || ids.len() > MAX_EDIT_CLIPS {
        return Err(EditError::UnsupportedGroup(
            "automation speed exceeds 64 linked clips".into(),
        ));
    }
    let mut seen = HashSet::with_capacity(ids.len());
    let mut unchanged = true;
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
        if !matches!(clip.source, ClipSource::Media { .. }) || !clip.can_change_speed() {
            return Err(EditError::UnsupportedGroup(
                "automation speed requires ordinary timed media for every partner".into(),
            ));
        }
        unchanged &= u64::from(clip.speed.ppm()) == ppm;
    }
    timeline.validate().map_err(|_| EditError::InvalidTime)?;
    if unchanged {
        return Ok(ids);
    }
    let speed = Speed::from_ppm(ppm as u32);
    // The read-only model proof sits beside its existing
    // duration/grid/key mapping; no app-level duration or retiming implementation.
    timeline.check_media_speed_representable(&ids, speed, Some(rate))?;
    let mut next = timeline.clone();
    next.set_speed(&ids, speed, Some(rate))?;
    // The model can retain a recording that cannot fit; this explicit all-member
    // command must refuse rather than report a partially applied desired speed.
    if ids
        .iter()
        .any(|id| next.clip(*id).is_none_or(|clip| clip.speed != speed))
    {
        return Err(EditError::SourceTooShort);
    }
    next.validate().map_err(|_| EditError::InvalidTime)?;
    if next.tracks.len() != timeline.tracks.len() {
        return Err(EditError::InvalidTime);
    }
    if timeline
        .tracks
        .iter()
        .zip(&next.tracks)
        .any(|(before, after)| before.locked && before != after)
    {
        return Err(EditError::Locked);
    }
    *timeline = next;
    // These are speed targets, not the full touched diff: normal magnetic/ripple
    // followers and caption/key retiming remain exactly the shared model's rules.
    Ok(ids)
}

#[cfg(test)]
#[path = "clip_speeds/tests.rs"]
mod tests;
