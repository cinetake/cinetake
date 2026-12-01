//! The ordinary behavior UI loop: only every stored progress key's easing.
use super::super::protocol::{Edit, EditResult, TransitionEasing};
use ct_model::{ClipId, EditError, Time, Timeline, animation::Easing};

pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    index: u64,
    easing: TransitionEasing,
) -> ct_model::EditResult<bool> {
    if id.0 == 0 {
        return Err(EditError::NotFound);
    }
    let mut matching = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
    });
    let (track, clip) = matching.next().ok_or(EditError::NotFound)?;
    if matching.next().is_some() {
        return Err(EditError::UnsupportedGroup(
            "automation clip identity is ambiguous".into(),
        ));
    }
    let row = &mut timeline.tracks[track];
    if row.locked {
        return Err(EditError::Locked);
    }
    let clip = &mut row.clips[clip];
    if !clip.source.has_video() || clip.duration <= Time::ZERO {
        return Err(EditError::UnsupportedGroup(
            "behavior easing requires a picture with positive duration".into(),
        ));
    }
    let index = usize::try_from(index).map_err(|_| EditError::NotFound)?;
    let behavior = clip
        .transform
        .behaviors
        .get_mut(index)
        .ok_or(EditError::NotFound)?;
    let easing = match easing {
        TransitionEasing::Linear => Easing::Linear,
        TransitionEasing::EaseIn => Easing::EaseIn,
        TransitionEasing::EaseOut => Easing::EaseOut,
        TransitionEasing::EaseInOut => Easing::EaseInOut,
        TransitionEasing::Hold => Easing::Hold,
    };
    let mut changed = false;
    // No timestamp/value read, sample, validation, remapping or new key. Empty
    // rows are true no-ops. A timed layout recipe is independent and stays exact.
    for key in &mut behavior.progress.keyframes {
        if key.easing != easing {
            key.easing = easing;
            changed = true;
        }
    }
    Ok(changed)
}
pub(super) fn apply(timeline: &mut Timeline, edit: &Edit) -> ct_model::EditResult<EditResult> {
    let Edit::SetClipBehaviorEasing {
        clip,
        index,
        easing,
    } = edit
    else {
        unreachable!("behavior easing edit")
    };
    set(timeline, ClipId(clip.0), index.0, *easing)?;
    Ok(EditResult::SetClipBehaviorEasing {
        clip: *clip,
        index: *index,
    })
}

#[cfg(test)]
#[path = "behavior_easing/tests.rs"]
mod tests;
