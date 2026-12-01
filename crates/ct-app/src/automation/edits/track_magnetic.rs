//! Checked admission around the ordinary magnetic-track/recording/caption edit.
use std::collections::HashSet;

use ct_model::{ClipId, EditError, Time, Timeline, TrackId};

use super::super::protocol::MAX_EDIT_CLIPS;

fn unsupported() -> EditError {
    EditError::UnsupportedGroup(
        "automation magnetic packing could not preserve the admitted scope".into(),
    )
}

pub(super) fn set(
    timeline: &mut Timeline,
    id: TrackId,
    magnetic: bool,
) -> ct_model::EditResult<()> {
    if id.0 == 0 {
        return Err(EditError::NotFound);
    }
    let mut track_ids = HashSet::new();
    let mut clip_ids = HashSet::new();
    let mut chosen = None;
    for (index, track) in timeline.tracks.iter().enumerate() {
        if !track_ids.insert(track.id) {
            return Err(unsupported());
        }
        if track.id == id {
            chosen = Some(index);
        }
        for clip in &track.clips {
            if !clip_ids.insert(clip.id) {
                return Err(unsupported());
            }
        }
    }
    let index = chosen.ok_or(EditError::NotFound)?;
    if timeline.tracks[index].locked {
        return Err(EditError::Locked);
    }
    let seeds: Vec<ClipId> = timeline.tracks[index]
        .clips
        .iter()
        .map(|clip| clip.id)
        .collect();
    if seeds.len() > MAX_EDIT_CLIPS {
        return Err(unsupported());
    }
    // Discovery alone removes locks: saved-sync partners on locked tracks must
    // cause refusal, never silently leave their group when packing follows it.
    let mut discovery = timeline.clone();
    for track in &mut discovery.tracks {
        track.locked = false;
    }
    let affected: HashSet<ClipId> = discovery.edit_group_ids(&seeds).into_iter().collect();
    drop(discovery);
    if affected.len() > MAX_EDIT_CLIPS {
        return Err(unsupported());
    }
    for track in &timeline.tracks {
        if track.locked && track.clips.iter().any(|clip| affected.contains(&clip.id)) {
            return Err(EditError::Locked);
        }
    }
    // Equality is inert even if a legacy track has gaps or other metadata that
    // normal set_magnetic would normalize. Locks/identity admission still ran.
    if timeline.tracks[index].magnetic == magnetic {
        return Ok(());
    }

    let mut total = 0i128;
    let mut latest_start = 0i128;
    let mut longest = 0i128;
    for track in &timeline.tracks {
        for clip in &track.clips {
            if clip.start < Time::ZERO || clip.duration < ct_model::timeline::MIN_CLIP_DURATION {
                return Err(EditError::InvalidTime);
            }
            let start = i128::from(clip.start.ticks());
            let duration = i128::from(clip.duration.ticks());
            super::checked(start + duration)?;
            let span =
                super::checked((duration * i128::from(clip.speed.ppm())).div_euclid(1_000_000))?;
            super::checked(i128::from(clip.source_in.ticks()) + i128::from(span.ticks()))?;
            total += duration;
            // A follower may be placed on another existing track and normalized
            // there. The total duration bounds every possible packing sum.
            super::checked(total)?;
            latest_start = latest_start.max(start);
            longest = longest.max(duration);
        }
    }
    // Every normal follower leader is an old or packed start. Prove its end
    // before the model's ordinary end/overlap/normalization operations execute.
    super::checked(latest_start.max(total) + longest)?;
    timeline.validate().map_err(|_| EditError::InvalidTime)?;
    let mut next = timeline.clone();
    next.set_magnetic(index, magnetic)?;
    next.validate().map_err(|_| EditError::InvalidTime)?;

    if next.tracks.len() != timeline.tracks.len()
        || next.markers != timeline.markers
        || next.camera != timeline.camera
    {
        return Err(unsupported());
    }
    let mut seen = HashSet::new();
    for (at, (before, after)) in timeline.tracks.iter().zip(&next.tracks).enumerate() {
        let mut metadata = before.clone();
        metadata.clips = after.clips.clone();
        if at == index {
            metadata.magnetic = magnetic;
        }
        if metadata != *after {
            return Err(unsupported());
        }
        for clip in &after.clips {
            if !seen.insert(clip.id) {
                return Err(unsupported());
            }
            let (old_track, old) = timeline
                .tracks
                .iter()
                .enumerate()
                .find_map(|(track, row)| {
                    row.clips
                        .iter()
                        .find(|old| old.id == clip.id)
                        .map(|old| (track, old))
                })
                .ok_or_else(unsupported)?;
            if !affected.contains(&clip.id) {
                if old_track != at || old != clip {
                    return Err(unsupported());
                }
            } else {
                // Ordinary packing may move/fix paired transitions, but never
                // change duration/source/keys or silently unlink a saved group.
                let mut permitted = old.clone();
                permitted.start = clip.start;
                permitted.transitions = clip.transitions;
                if permitted != *clip {
                    return Err(unsupported());
                }
            }
        }
    }
    if seen != clip_ids {
        return Err(unsupported());
    }
    *timeline = next;
    Ok(())
}

#[cfg(test)]
#[path = "track_magnetic/tests.rs"]
mod tests;
