//! Reuse scene SourceMap semantics after checking its integer intermediates.

use ct_model::{Clip, ClipId, ClipSource, Project, Time, Timeline, timeline::MAX_GROUP_DEPTH};

use super::ScopeError;
use crate::composition::SourceMap;

pub(super) fn owner<'a>(
    project: &'a Project,
    path: &[ClipId],
) -> Result<(&'a Timeline, Vec<&'a Clip>), ScopeError> {
    if path.len() > MAX_GROUP_DEPTH {
        return Err(ScopeError::NestingLimit);
    }
    let mut timeline = &project.timeline;
    let mut parents = Vec::with_capacity(path.len());
    for id in path {
        let clip = timeline.clip(*id).ok_or(ScopeError::MissingClip(*id))?;
        let ClipSource::Group(group) = &clip.source else {
            return Err(ScopeError::NotGroup(*id));
        };
        parents.push(clip);
        timeline = &group.timeline;
    }
    Ok((timeline, parents))
}

pub(super) fn map(project: &Project, clip: &Clip) -> Result<SourceMap, ScopeError> {
    let invalid = || ScopeError::InvalidClock(clip.id);
    if clip.start < Time::ZERO
        || clip.duration <= Time::ZERO
        || clip.source_in < Time::ZERO
        || clip.source_len.is_some_and(|length| length < Time::ZERO)
    {
        return Err(invalid());
    }
    clip.start
        .ticks()
        .checked_add(clip.duration.ticks())
        .ok_or_else(invalid)?;
    let length = scaled(clip.duration.ticks(), clip.speed.ppm()).ok_or_else(invalid)?;
    clip.source_in
        .ticks()
        .checked_add(length)
        .ok_or_else(invalid)?;
    // None uses SourceMap's existing checked source_out fallback, including stills.
    // These checks make source_out and the max-1 clamp safe in the established map.
    Ok(SourceMap::of(project, clip))
}

pub(super) fn at(project: &Project, clip: &Clip, time: Time) -> Result<Time, ScopeError> {
    let map = map(project, clip)?;
    let delta = time
        .ticks()
        .checked_sub(map.start.ticks())
        .ok_or(ScopeError::ClockOverflow)?;
    let length = scaled(delta, map.speed.ppm()).ok_or(ScopeError::ClockOverflow)?;
    map.source_in
        .ticks()
        .checked_add(length)
        .ok_or(ScopeError::ClockOverflow)?;
    // Apply each parent's own floor/clamp, including freeze and transition handles.
    Ok(map.at(time))
}

fn scaled(ticks: i64, ppm: u32) -> Option<i64> {
    i64::try_from((i128::from(ticks) * i128::from(ppm)).div_euclid(1_000_000)).ok()
}
