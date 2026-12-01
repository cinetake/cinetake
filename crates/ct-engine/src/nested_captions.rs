//! Subtitle timing through nested group clocks, also used to disable burn-in recursively.

use ct_model::{
    Clip, ClipSource, EditError, EditResult, Project, Speed, Time, Timeline, captions::Caption,
};

/// What [`root_range`] reads of an enclosing group clip. A copy, so that the
/// removal below can hold the nested timeline mutably.
#[derive(Clone, Copy)]
struct Clock {
    start: Time,
    end: Time,
    source_in: Time,
    speed: Speed,
}

impl Clock {
    fn of(clip: &Clip) -> Self {
        Self {
            start: clip.start,
            end: clip.end(),
            source_in: clip.source_in,
            speed: clip.speed,
        }
    }
}

pub(crate) fn all(project: &Project) -> Vec<Caption> {
    let mut cues = Vec::new();
    visit(project, |cue, (start, end)| {
        let mut cue = cue.clone();
        cue.start = start;
        cue.end = end;
        cues.push(cue);
    });
    cues.sort_by_key(|cue| (cue.start, cue.end));
    cues
}

/// Borrows each visible source cue while retaining the canonical root interval.
/// Callers decide what to copy; imported style/settings need not be materialized.
pub(crate) fn visit(project: &Project, mut emit: impl FnMut(&Caption, (Time, Time))) {
    collect(
        &project.timeline,
        &[],
        (Time(i64::MIN), Time(i64::MAX)),
        &mut emit,
    );
}

fn collect(
    timeline: &Timeline,
    parents: &[Clock],
    span: (Time, Time),
    emit: &mut impl FnMut(&Caption, (Time, Time)),
) {
    for cue in &timeline.captions.cues {
        if let Some((start, end)) = root_range((cue.start, cue.end), parents, span) {
            emit(cue, (start, end));
        }
    }
    for track in timeline.tracks.iter().filter(|track| !track.hidden) {
        for clip in &track.clips {
            if let ClipSource::Group(group) = &clip.source
                && let Some(span) = root_range((clip.start, clip.end()), parents, span)
            {
                let mut nested = parents.to_vec();
                nested.push(Clock::of(clip));
                collect(&group.timeline, &nested, span, emit);
            }
        }
    }
}

fn root_range(
    mut range: (Time, Time),
    parents: &[Clock],
    span: (Time, Time),
) -> Option<(Time, Time)> {
    for clip in parents.iter().rev() {
        if clip.speed.is_still() {
            return (range.0 <= clip.source_in && clip.source_in < range.1).then_some(span);
        }
        range = (
            clip.start + clip.speed.timeline_len(range.0 - clip.source_in)?,
            clip.start + clip.speed.timeline_len(range.1 - clip.source_in)?,
        );
        range.0 = range.0.max(clip.start);
        range.1 = range.1.min(clip.end);
        if range.0 >= range.1 {
            return None;
        }
    }
    range.0 = range.0.max(span.0);
    range.1 = range.1.min(span.1);
    (range.0 < range.1).then_some(range)
}

/// Whether any group timeline below this one, visible or not, carries cues.
pub(crate) fn has_nested(timeline: &Timeline) -> bool {
    timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .any(|clip| match &clip.source {
            ClipSource::Group(group) => {
                !group.timeline.captions.cues.is_empty() || has_nested(&group.timeline)
            }
            _ => false,
        })
}

pub(crate) fn clear(timeline: &mut Timeline) {
    timeline.captions = Default::default();
    for clip in timeline
        .tracks
        .iter_mut()
        .flat_map(|track| &mut track.clips)
    {
        if let ClipSource::Group(group) = &mut clip.source {
            clear(&mut group.timeline);
        }
    }
}

/// Removes from the group timelines below this one exactly the cues that [`visit`]
/// emits. Cues on hidden tracks and cues trimmed out of their group are not in the
/// output, so they stay. Removing a cue below a locked track fails with `Locked`.
pub(crate) fn remove_nested_output(timeline: &mut Timeline) -> EditResult<()> {
    remove_nested(timeline, &[], (Time(i64::MIN), Time(i64::MAX)), false)
}

fn remove_nested(
    timeline: &mut Timeline,
    parents: &[Clock],
    span: (Time, Time),
    locked: bool,
) -> EditResult<()> {
    for track in timeline.tracks.iter_mut().filter(|track| !track.hidden) {
        let locked = locked || track.locked;
        for clip in &mut track.clips {
            let clock = Clock::of(clip);
            if let ClipSource::Group(group) = &mut clip.source
                && let Some(span) = root_range((clock.start, clock.end), parents, span)
            {
                let mut nested = parents.to_vec();
                nested.push(clock);
                let cues = &mut group.timeline.captions.cues;
                let count = cues.len();
                cues.retain(|cue| root_range((cue.start, cue.end), &nested, span).is_none());
                if locked && cues.len() != count {
                    return Err(EditError::Locked);
                }
                remove_nested(&mut group.timeline, &nested, span, locked)?;
            }
        }
    }
    Ok(())
}
