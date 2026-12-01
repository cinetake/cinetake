//! Existing per-track ripple deletion with complete saved partner closure and no I/O.
use super::super::protocol::{MAX_EDIT_CLIPS, U64};
use ct_model::{ClipId, EditError, Project, Time};
use std::collections::HashSet;
fn unsupported() -> EditError {
    EditError::UnsupportedGroup(
        "ripple delete requires a bounded complete root clip closure and representable shifts"
            .into(),
    )
}
fn checked(value: i128) -> ct_model::EditResult<i64> {
    i64::try_from(value).map_err(|_| EditError::InvalidTime)
}
pub(super) fn remove(
    project: &mut Project,
    requested: &[U64],
) -> ct_model::EditResult<Vec<ClipId>> {
    let mut seen = HashSet::new();
    if !(1..=MAX_EDIT_CLIPS).contains(&requested.len())
        || requested.iter().any(|id| id.0 == 0 || !seen.insert(id.0))
    {
        return Err(unsupported());
    }
    super::frame_holds::admit(
        project,
        ct_model::timeline::MIN_CLIP_DURATION,
        0,
        None,
        None,
    )?;
    let ids: Vec<_> = requested.iter().map(|id| ClipId(id.0)).collect();
    for id in &ids {
        project.timeline.find(*id).ok_or(EditError::NotFound)?;
    }
    // All nonempty locked tracks were refused, so normal saved-sync expansion
    // cannot silently omit a locked partner. Root inventory already proves IDs unique.
    let expanded = project.timeline.edit_group_ids(&ids);
    if expanded.is_empty() || expanded.len() > MAX_EDIT_CLIPS {
        return Err(unsupported());
    }
    let members: HashSet<_> = expanded.iter().copied().collect();
    if members.len() != expanded.len() {
        return Err(unsupported());
    }
    let mut total = 0i128;
    for track in &project.timeline.tracks {
        let mut width = 0i128;
        let mut packed = 0i128;
        for clip in &track.clips {
            if members.contains(&clip.id) {
                width += i128::from(clip.duration.ticks());
                total += i128::from(clip.duration.ticks());
                checked(width)?;
                checked(total)?;
            } else {
                let start = checked(i128::from(clip.start.ticks()) - width)?;
                if start < 0 {
                    return Err(EditError::InvalidTime);
                }
                checked(
                    i128::from(clip.start.ticks()) + i128::from(clip.duration.ticks()) - width,
                )?;
                packed += i128::from(clip.duration.ticks());
                checked(packed)?;
            }
        }
    }
    // The shared signed-clock margin also bounds all negative ripple offsets,
    // caption mapping and normal recording follower work. No duration policy.
    super::frame_holds::admit(
        project,
        Time(checked(total)?.max(ct_model::timeline::MIN_CLIP_DURATION.ticks())),
        1,
        None,
        None,
    )?;
    let mut candidate = project.timeline.clone();
    let removed = candidate.ripple_delete_clips(&ids)?;
    let actual: Vec<_> = removed.iter().map(|clip| clip.id).collect();
    let actual_set: HashSet<_> = actual.iter().copied().collect();
    if actual_set != members || actual_set.len() != actual.len() {
        return Err(unsupported());
    }
    let original: HashSet<_> = project
        .timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .map(|clip| clip.id)
        .collect();
    let expected: HashSet<_> = original.difference(&actual_set).copied().collect();
    let remaining: HashSet<_> = candidate
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .map(|clip| clip.id)
        .collect();
    if expected != remaining {
        return Err(unsupported());
    }
    for old in project
        .timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .filter(|clip| !actual_set.contains(&clip.id))
    {
        let new = candidate.clip(old.id).ok_or_else(unsupported)?;
        if new.source != old.source
            || new.source_in != old.source_in
            || new.source_len != old.source_len
            || new.duration != old.duration
            || new.speed != old.speed
        {
            return Err(unsupported());
        }
    }
    let mut checked_project = project.clone();
    checked_project.timeline = candidate;
    super::frame_holds::admit(
        &checked_project,
        ct_model::timeline::MIN_CLIP_DURATION,
        0,
        None,
        None,
    )?;
    project.timeline = checked_project.timeline;
    Ok(actual)
}
#[cfg(test)]
#[path = "ripple_delete/tests.rs"]
mod tests;
