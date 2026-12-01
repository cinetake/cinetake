//! Explicit replacement/removal of the ordinary saved canvas motion path only.
use super::super::protocol::{
    Edit, EditResult, MotionPathPoint, TransitionEasing, valid_motion_path_points,
};
use ct_model::{Clip, ClipId, EditError, Timeline, animation::Easing, motion::MotionPath};

fn invalid() -> EditError {
    EditError::UnsupportedGroup(
        "motion paths require one unlocked picture without timed-layout ownership".into(),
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
    let track = &mut timeline.tracks[track];
    if track.locked {
        return Err(EditError::Locked);
    }
    let clip = &mut track.clips[index];
    if !clip.source.has_video() || clip.timed_layout.is_some() {
        return Err(invalid());
    }
    Ok(clip)
}
pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    points: &[MotionPathPoint],
    easing: TransitionEasing,
) -> ct_model::EditResult<()> {
    if !valid_motion_path_points(points) {
        return Err(EditError::InvalidTime);
    }
    let clip = target(timeline, id)?;
    if clip.duration <= ct_model::Time::ZERO
        || clip
            .start
            .ticks()
            .checked_add(clip.duration.ticks())
            .is_none()
    {
        return Err(EditError::InvalidTime);
    }
    let points = points
        .iter()
        .map(|p| {
            [
                p.x_millipixels.0 as f32 / 1000.0,
                p.y_millipixels.0 as f32 / 1000.0,
            ]
        })
        .collect();
    let mut path = MotionPath::new(points, clip.duration);
    path.set_easing(match easing {
        TransitionEasing::Linear => Easing::Linear,
        TransitionEasing::EaseIn => Easing::EaseIn,
        TransitionEasing::EaseOut => Easing::EaseOut,
        TransitionEasing::EaseInOut => Easing::EaseInOut,
        TransitionEasing::Hold => Easing::Hold,
    });
    // Explicit replacement owns the complete path, including old custom progress.
    if !same_path(clip.transform.motion_path.as_ref(), Some(&path)) {
        clip.transform.motion_path = Some(path);
    }
    Ok(())
}
pub(super) fn clear(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<()> {
    // Clearing never evaluates malformed saved points/progress/clocks.
    target(timeline, id)?.transform.motion_path = None;
    Ok(())
}
fn same_path(a: Option<&MotionPath>, b: Option<&MotionPath>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.points.len() == b.points.len()
                && a.points
                    .iter()
                    .zip(&b.points)
                    .all(|(a, b)| a.iter().zip(b).all(|(a, b)| a.to_bits() == b.to_bits()))
                && a.progress.value.to_bits() == b.progress.value.to_bits()
                && a.progress.keyframes.len() == b.progress.keyframes.len()
                && a.progress
                    .keyframes
                    .iter()
                    .zip(&b.progress.keyframes)
                    .all(|(a, b)| {
                        a.time == b.time
                            && a.value.to_bits() == b.value.to_bits()
                            && a.easing == b.easing
                    })
        }
        _ => false,
    }
}
pub(super) fn same(a: &Timeline, b: &Timeline) -> bool {
    a.tracks.len() == b.tracks.len()
        && a.tracks.iter().zip(&b.tracks).all(|(a, b)| {
            a.id == b.id
                && a.clips.len() == b.clips.len()
                && a.clips.iter().zip(&b.clips).all(|(a, b)| {
                    a.id == b.id
                        && same_path(
                            a.transform.motion_path.as_ref(),
                            b.transform.motion_path.as_ref(),
                        )
                })
        })
}
pub(super) fn apply(timeline: &mut Timeline, edit: &Edit) -> ct_model::EditResult<EditResult> {
    Ok(match edit {
        Edit::SetClipMotionPath {
            clip,
            points,
            easing,
        } => {
            set(timeline, ClipId(clip.0), points, *easing)?;
            EditResult::SetClipMotionPath { clip: *clip }
        }
        Edit::ClearClipMotionPath { clip } => {
            clear(timeline, ClipId(clip.0))?;
            EditResult::ClearClipMotionPath { clip: *clip }
        }
        _ => unreachable!(),
    })
}
#[cfg(test)]
#[path = "clip_motion_path/tests.rs"]
mod tests;
