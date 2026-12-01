//! Admission for ordinary Delete Range/Stitch; the model owns all cutting/ripple rules.
use ct_model::timeline::MIN_CLIP_DURATION;
use ct_model::{ClipId, EditError, Project, Time};
use std::collections::HashSet;

pub(super) struct Delta {
    pub removed: Vec<ClipId>,
    pub created: Vec<ClipId>,
}
fn outside_fragment(start: Time, end: Time, a: Time, b: Time) -> bool {
    (a < start && start < b && start - a < MIN_CLIP_DURATION)
        || (a < end && end < b && b - end < MIN_CLIP_DURATION)
}
pub(super) fn delete(
    project: &mut Project,
    start: Time,
    end: Time,
    ripple: bool,
) -> ct_model::EditResult<Delta> {
    if start < Time::ZERO || end <= start {
        return Err(EditError::InvalidTime);
    }
    let width = Time(
        i64::try_from(i128::from(end.ticks()) - i128::from(start.ticks()))
            .map_err(|_| EditError::InvalidTime)?,
    );
    // A short requested range is allowed if all retained fragments are representable.
    // Reuse the conservative clock/key/source envelope without a new time policy.
    super::frame_holds::admit(project, width.max(MIN_CLIP_DURATION), 1, Some(end), None)?;
    let timeline = &project.timeline;
    if end > timeline.end() {
        return Err(EditError::InvalidTime);
    }
    for clip in timeline.tracks.iter().flat_map(|track| &track.clips) {
        if outside_fragment(start, end, clip.start, clip.end()) {
            return Err(EditError::InvalidTime);
        }
    }
    for cue in &timeline.captions.cues {
        if outside_fragment(start, end, cue.start, cue.end) {
            return Err(EditError::InvalidTime);
        }
    }
    let originals: Vec<_> = timeline
        .tracks
        .iter()
        .flat_map(|t| &t.clips)
        .map(|c| c.id)
        .collect();
    let before: HashSet<_> = originals.iter().copied().collect();
    let mut candidate = timeline.clone();
    match candidate.delete_range(start, end, None, ripple) {
        Ok(()) => {}
        Err(EditError::Nothing) if candidate == *timeline => {
            return Ok(Delta {
                removed: Vec::new(),
                created: Vec::new(),
            });
        }
        Err(error) => return Err(error),
    }
    candidate.validate().map_err(|_| EditError::InvalidTime)?;
    let survivors: Vec<_> = candidate
        .tracks
        .iter()
        .flat_map(|t| &t.clips)
        .map(|c| c.id)
        .collect();
    let after: HashSet<_> = survivors.iter().copied().collect();
    let removed = originals
        .into_iter()
        .filter(|id| !after.contains(id))
        .collect();
    let created: Vec<_> = survivors
        .into_iter()
        .filter(|id| !before.contains(id))
        .collect();
    if created.iter().any(|id| id.0 == 0) {
        return Err(EditError::InvalidTime);
    }
    project.timeline = candidate;
    Ok(Delta { removed, created })
}

#[cfg(test)]
#[path = "delete_range/tests.rs"]
mod tests;
