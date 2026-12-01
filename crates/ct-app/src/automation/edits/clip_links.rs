//! Ordinary explicit edit links with bounded closure and no collateral publication.
use super::super::protocol::{MAX_EDIT_CLIPS, U64};
use ct_model::{Clip, ClipId, EditError, EditLinkId, Timeline};
use std::collections::HashSet;

fn unsupported() -> EditError {
    EditError::UnsupportedGroup(
        "automation linking requires a bounded unambiguous unlocked ordinary closure".into(),
    )
}
fn unique(timeline: &Timeline, id: ClipId) -> ct_model::EditResult<&Clip> {
    if id.0 == 0 {
        return Err(EditError::NotFound);
    }
    let mut matching = timeline
        .tracks
        .iter()
        .flat_map(|track| track.clips.iter().map(move |clip| (track, clip)))
        .filter(|(_, clip)| clip.id == id);
    let (track, clip) = matching.next().ok_or(EditError::NotFound)?;
    if matching.next().is_some() {
        return Err(unsupported());
    }
    if track.locked {
        return Err(EditError::Locked);
    }
    if clip.sync_group.is_some() {
        return Err(unsupported());
    }
    Ok(clip)
}
fn closure(
    timeline: &Timeline,
    requested: &[U64],
    minimum: usize,
) -> ct_model::EditResult<Vec<ClipId>> {
    if !(minimum..=MAX_EDIT_CLIPS).contains(&requested.len()) {
        return Err(unsupported());
    }
    let mut seen = HashSet::new();
    let mut ids = Vec::with_capacity(requested.len());
    let mut links = HashSet::new();
    for requested in requested {
        let id = ClipId(requested.0);
        if !seen.insert(id) {
            return Err(unsupported());
        }
        if let Some(link) = unique(timeline, id)?.edit_link {
            links.insert(link);
        }
        ids.push(id);
    }
    // Bound before building a model expansion Vec; only explicit links participate.
    for clip in timeline.tracks.iter().flat_map(|track| &track.clips) {
        if clip.edit_link.is_some_and(|link| links.contains(&link)) && seen.insert(clip.id) {
            if ids.len() == MAX_EDIT_CLIPS {
                return Err(unsupported());
            }
            ids.push(clip.id);
        }
    }
    for id in &ids {
        unique(timeline, *id)?;
    }
    Ok(ids)
}
fn response(ids: &[ClipId]) -> Vec<U64> {
    ids.iter().map(|id| U64(id.0)).collect()
}

pub(super) fn link(
    timeline: &mut Timeline,
    requested: &[U64],
) -> ct_model::EditResult<(U64, Vec<U64>)> {
    let ids = closure(timeline, requested, 2)?;
    if let Some(link) = unique(timeline, ids[0])?.edit_link
        && ids.iter().all(|id| {
            timeline
                .clip(*id)
                .is_some_and(|clip| clip.edit_link == Some(link))
        })
    {
        // The ordinary model returns before resetting auto_sync_disabled here.
        return Ok((U64(link.0), response(&ids)));
    }
    let mut candidate = timeline.clone();
    let allocated = candidate.link_clips(&ids)?;
    // Both public model entry points reserve one identity through the same
    // allocator. This expected clone verifies the saved cursor, never invents IDs.
    let mut expected = timeline.clone();
    let expected_link = EditLinkId(expected.new_link_id().0);
    let affected: HashSet<_> = ids.iter().copied().collect();
    for clip in expected
        .tracks
        .iter_mut()
        .flat_map(|track| &mut track.clips)
    {
        if affected.contains(&clip.id) {
            clip.edit_link = Some(expected_link);
            clip.auto_sync_disabled = false;
        }
    }
    if allocated != expected_link || candidate != expected {
        return Err(unsupported());
    }
    *timeline = candidate;
    Ok((U64(allocated.0), response(&ids)))
}
pub(super) fn unlink(timeline: &mut Timeline, requested: &[U64]) -> ct_model::EditResult<Vec<U64>> {
    let ids = closure(timeline, requested, 1)?;
    if ids.iter().all(|id| {
        timeline
            .clip(*id)
            .is_some_and(|clip| clip.edit_link.is_none() && clip.auto_sync_disabled)
    }) {
        // Do not settle unrelated saved sync groups on a true unchanged request.
        return Ok(response(&ids));
    }
    let mut candidate = timeline.clone();
    candidate.unlink_clips(&ids)?;
    let mut expected = timeline.clone();
    let affected: HashSet<_> = ids.iter().copied().collect();
    for clip in expected
        .tracks
        .iter_mut()
        .flat_map(|track| &mut track.clips)
    {
        if affected.contains(&clip.id) {
            clip.edit_link = None;
            clip.auto_sync_disabled = true;
        }
    }
    // Includes every unrelated clip/track/caption/camera/marker and saved cursor.
    // In particular, normal model sync settling must not rewrite another owner.
    if candidate != expected {
        return Err(unsupported());
    }
    *timeline = candidate;
    Ok(response(&ids))
}

#[cfg(test)]
#[path = "clip_links/tests.rs"]
mod tests;
