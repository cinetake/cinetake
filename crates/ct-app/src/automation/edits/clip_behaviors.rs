//! Append ordinary behavior presets or remove one exact stored row.
use super::super::protocol::{
    ClipBehaviorKind, ClipBehaviorPhase, Edit, EditResult, MAX_CLIP_BEHAVIORS, U64,
};
use ct_model::{Clip, ClipId, EditError, Time, Timeline, behavior::Behavior};

fn invalid() -> EditError {
    EditError::UnsupportedGroup(
        "behavior presets require a unique unlocked picture with positive duration".into(),
    )
}
fn target(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<&mut Clip> {
    if id.0 == 0 {
        return Err(EditError::NotFound);
    }
    let mut matching = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
    });
    let (track, index) = matching.next().ok_or(EditError::NotFound)?;
    if matching.next().is_some() {
        return Err(invalid());
    }
    let row = &mut timeline.tracks[track];
    if row.locked {
        return Err(EditError::Locked);
    }
    let clip = &mut row.clips[index];
    if !clip.source.has_video() || clip.duration <= Time::ZERO {
        return Err(invalid());
    }
    Ok(clip)
}
fn add(
    timeline: &mut Timeline,
    id: ClipId,
    kind: ClipBehaviorKind,
    phase: ClipBehaviorPhase,
) -> ct_model::EditResult<U64> {
    let clip = target(timeline, id)?;
    if clip.transform.behaviors.len() >= MAX_CLIP_BEHAVIORS {
        return Err(EditError::UnsupportedGroup(
            "at most32 behavior presets may be appended through automation".into(),
        ));
    }
    let index = U64(clip.transform.behaviors.len() as u64);
    clip.transform.behaviors.push(Behavior::new(
        kind.to_model(),
        phase.to_model(),
        clip.duration,
    ));
    Ok(index)
}
fn remove(timeline: &mut Timeline, id: ClipId, index: U64) -> ct_model::EditResult<()> {
    let clip = target(timeline, id)?;
    let index = usize::try_from(index.0).map_err(|_| EditError::NotFound)?;
    if index >= clip.transform.behaviors.len() {
        return Err(EditError::NotFound);
    }
    // No numeric/clock validation: exact removal can repair an invalid legacy row.
    clip.transform.behaviors.remove(index);
    Ok(())
}
pub(super) fn apply(timeline: &mut Timeline, edit: &Edit) -> ct_model::EditResult<EditResult> {
    Ok(match edit {
        Edit::AddClipBehavior {
            clip,
            behavior_kind,
            behavior_phase,
        } => EditResult::AddClipBehavior {
            clip: *clip,
            index: add(timeline, ClipId(clip.0), *behavior_kind, *behavior_phase)?,
        },
        Edit::RemoveClipBehavior { clip, index } => {
            remove(timeline, ClipId(clip.0), *index)?;
            EditResult::RemoveClipBehavior {
                clip: *clip,
                index: *index,
            }
        }
        _ => unreachable!("behavior preset edit"),
    })
}

fn same_behavior(a: &Behavior, b: &Behavior) -> bool {
    a.kind == b.kind
        && a.phase == b.phase
        && a.amount.to_bits() == b.amount.to_bits()
        && a.cycles.to_bits() == b.cycles.to_bits()
        && a.progress.value.to_bits() == b.progress.value.to_bits()
        && a.progress.keyframes.len() == b.progress.keyframes.len()
        && a.progress
            .keyframes
            .iter()
            .zip(&b.progress.keyframes)
            .all(|(a, b)| {
                a.time == b.time && a.value.to_bits() == b.value.to_bits() && a.easing == b.easing
            })
}
/// Complete bitwise behavior-vector equality after every pure-batch guard.
pub(super) fn same(before: &Timeline, after: &Timeline) -> bool {
    before.tracks.len() == after.tracks.len()
        && before.tracks.iter().zip(&after.tracks).all(|(a, b)| {
            a.id == b.id
                && a.clips.len() == b.clips.len()
                && a.clips.iter().zip(&b.clips).all(|(a, b)| {
                    a.id == b.id
                        && a.transform.behaviors.len() == b.transform.behaviors.len()
                        && a.transform
                            .behaviors
                            .iter()
                            .zip(&b.transform.behaviors)
                            .all(|(a, b)| same_behavior(a, b))
                })
        })
}

#[cfg(test)]
#[path = "clip_behaviors/tests.rs"]
mod tests;
