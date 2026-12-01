//! Exact admission around the existing same-track paired-transition operation.
use ct_model::{Clip, ClipId, Edge, EditError, Time, Timeline, transition::Transition};

use super::super::protocol::{ClipTrimEdge, valid_clip_transition_duration};

fn edge(value: ClipTrimEdge) -> Edge {
    match value {
        ClipTrimEdge::Start => Edge::Start,
        ClipTrimEdge::End => Edge::End,
    }
}
fn opposite(value: Edge) -> Edge {
    match value {
        Edge::Start => Edge::End,
        Edge::End => Edge::Start,
    }
}
fn at(clip: &Clip, edge: Edge) -> Option<Transition> {
    match edge {
        Edge::Start => clip.transitions.start,
        Edge::End => clip.transitions.end,
    }
}
fn expect(clip: &mut Clip, edge: Edge, value: Option<Transition>) {
    match edge {
        Edge::Start => clip.transitions.start = value,
        Edge::End => clip.transitions.end = value,
    }
}

fn apply(
    timeline: &mut Timeline,
    id: ClipId,
    edge: Edge,
    value: Option<Transition>,
) -> ct_model::EditResult<()> {
    // can_pair reads ends before the model can return a failure. Qualify owning
    // and source intermediates without evaluating or normalizing any old effect.
    for clip in timeline.tracks.iter().flat_map(|track| &track.clips) {
        if clip.start < Time::ZERO
            || clip.duration < ct_model::timeline::MIN_CLIP_DURATION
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
    }
    let mut found = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
    });
    let (track_index, index) = found.next().ok_or(EditError::NotFound)?;
    if found.next().is_some() {
        return Err(EditError::InvalidTime);
    }
    let track = &timeline.tracks[track_index];
    if track.locked {
        return Err(EditError::Locked);
    }
    let chosen = &track.clips[index];
    if !chosen.source.has_video() {
        return Err(EditError::UnsupportedGroup(
            "clip transitions require a visual clip".into(),
        ));
    }
    // Match only the model's actual contiguous visual pair; no edit/sync closure.
    let pair = match edge {
        Edge::Start => index
            .checked_sub(1)
            .filter(|&i| track.clips[i].end() == chosen.start && track.clips[i].source.has_video()),
        Edge::End => index.checked_add(1).filter(|&i| {
            track
                .clips
                .get(i)
                .is_some_and(|next| chosen.end() == next.start && next.source.has_video())
        }),
    };
    if let Some(requested) = value {
        for (clip, other) in
            std::iter::once((chosen, opposite(edge))).chain(pair.map(|i| (&track.clips[i], edge)))
        {
            let other_duration = at(clip, other).map_or(Time::ZERO, |old| old.duration);
            if other_duration < Time::ZERO || other_duration > clip.duration {
                return Err(EditError::InvalidTime);
            }
            let room = super::checked(
                i128::from(clip.duration.ticks()) - i128::from(other_duration.ticks()),
            )?;
            if requested.duration > room {
                return Err(EditError::InvalidTime);
            }
        }
    }
    if at(chosen, edge) == value
        && pair.is_none_or(|i| at(&track.clips[i], opposite(edge)) == value)
    {
        return Ok(());
    }
    // This expected copy is a read-only delta witness, never the published edit.
    let mut expected = timeline.clone();
    expect(&mut expected.tracks[track_index].clips[index], edge, value);
    if let Some(i) = pair {
        expect(
            &mut expected.tracks[track_index].clips[i],
            opposite(edge),
            value,
        );
    }
    let mut candidate = timeline.clone();
    candidate.set_transition(id, edge, value)?;
    if candidate != expected {
        return Err(EditError::UnsupportedGroup(
            "the model could not retain the exact transition and isolated paired delta".into(),
        ));
    }
    *timeline = candidate;
    Ok(())
}

pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    chosen_edge: ClipTrimEdge,
    value: Transition,
) -> ct_model::EditResult<()> {
    if !valid_clip_transition_duration(value.duration.ticks())
        || value.duration < ct_model::timeline::MIN_CLIP_DURATION
    {
        return Err(EditError::InvalidTime);
    }
    apply(timeline, id, edge(chosen_edge), Some(value))
}

pub(super) fn clear(
    timeline: &mut Timeline,
    id: ClipId,
    chosen_edge: ClipTrimEdge,
) -> ct_model::EditResult<()> {
    // None does not evaluate the old chosen/paired duration in the model; a bad
    // old slot can be recovered when owning/source/pair arithmetic is safe.
    apply(timeline, id, edge(chosen_edge), None)
}

#[cfg(test)]
#[path = "clip_transitions/tests.rs"]
mod tests;
