//! Existing MotionPath::set_easing without replacing any path or progress data.
use super::super::protocol::{Edit, EditResult, TransitionEasing};
use ct_model::{ClipId, EditError, Time, Timeline, animation::Easing};

pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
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
    let (track, index) = matching.next().ok_or(EditError::NotFound)?;
    if matching.next().is_some() {
        return Err(EditError::UnsupportedGroup(
            "automation clip identity is ambiguous".into(),
        ));
    }
    let row = &mut timeline.tracks[track];
    if row.locked {
        return Err(EditError::Locked);
    }
    let clip = &mut row.clips[index];
    if !clip.source.has_video() || clip.duration <= Time::ZERO || clip.timed_layout.is_some() {
        return Err(EditError::UnsupportedGroup("path easing requires a positive-duration picture with timed layout explicitly detached".into()));
    }
    let path = clip
        .transform
        .motion_path
        .as_mut()
        .ok_or(EditError::NotFound)?;
    let easing = match easing {
        TransitionEasing::Linear => Easing::Linear,
        TransitionEasing::EaseIn => Easing::EaseIn,
        TransitionEasing::EaseOut => Easing::EaseOut,
        TransitionEasing::EaseInOut => Easing::EaseInOut,
        TransitionEasing::Hold => Easing::Hold,
    };
    // Only read existing easing. Empty or malformed legacy progress needs no
    // retiming admission, sampling, key generation, sorting or normalization.
    let changed = path
        .progress
        .keyframes
        .iter()
        .any(|key| key.easing != easing);
    if changed {
        path.set_easing(easing);
    }
    Ok(changed)
}
pub(super) fn apply(timeline: &mut Timeline, edit: &Edit) -> ct_model::EditResult<EditResult> {
    let Edit::SetClipMotionPathEasing { clip, easing } = edit else {
        unreachable!("path easing edit")
    };
    set(timeline, ClipId(clip.0), *easing)?;
    Ok(EditResult::SetClipMotionPathEasing { clip: *clip })
}

#[cfg(test)]
#[path = "path_easing/tests.rs"]
mod tests;
