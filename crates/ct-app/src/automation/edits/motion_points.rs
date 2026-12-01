//! Indexed path geometry edits; custom progress is never evaluated or replaced.
use super::super::protocol::{
    Edit, EditResult, MAX_CLIP_POSITION_MILLIPIXELS, MAX_MOTION_PATH_POINTS,
};
use ct_model::{ClipId, EditError, Timeline, motion::MotionPath};
fn invalid() -> EditError {
    EditError::UnsupportedGroup(
        "motion points require one unlocked picture without timed-layout ownership".into(),
    )
}
fn target(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<&mut MotionPath> {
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
    clip.transform
        .motion_path
        .as_mut()
        .ok_or(EditError::NotFound)
}
fn position(x: i64, y: i64) -> ct_model::EditResult<[f32; 2]> {
    if [x, y]
        .into_iter()
        .any(|v| !(-MAX_CLIP_POSITION_MILLIPIXELS..=MAX_CLIP_POSITION_MILLIPIXELS).contains(&v))
    {
        return Err(EditError::InvalidTime);
    }
    Ok([x as f32 / 1000.0, y as f32 / 1000.0])
}
pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    index: u64,
    x: i64,
    y: i64,
) -> ct_model::EditResult<()> {
    let value = position(x, y)?;
    let path = target(timeline, id)?;
    let at = usize::try_from(index)
        .ok()
        .and_then(|i| path.points.get_mut(i))
        .ok_or(EditError::NotFound)?;
    // Equal axes retain saved bits, even if the other axis changes.
    for (at, value) in at.iter_mut().zip(value) {
        if *at != value {
            *at = value;
        }
    }
    Ok(())
}
pub(super) fn insert(
    timeline: &mut Timeline,
    id: ClipId,
    index: u64,
    x: i64,
    y: i64,
) -> ct_model::EditResult<()> {
    let value = position(x, y)?;
    let path = target(timeline, id)?;
    let index = usize::try_from(index).map_err(|_| EditError::NotFound)?;
    if index > path.points.len() {
        return Err(EditError::NotFound);
    }
    if path.points.len() >= MAX_MOTION_PATH_POINTS {
        return Err(invalid());
    }
    path.points.insert(index, value);
    Ok(())
}
pub(super) fn remove(timeline: &mut Timeline, id: ClipId, index: u64) -> ct_model::EditResult<()> {
    let path = target(timeline, id)?;
    let index = usize::try_from(index).map_err(|_| EditError::NotFound)?;
    if index >= path.points.len() {
        return Err(EditError::NotFound);
    }
    path.points.remove(index);
    Ok(())
}
pub(super) fn apply(timeline: &mut Timeline, edit: &Edit) -> ct_model::EditResult<EditResult> {
    Ok(match edit {
        Edit::SetClipMotionPoint {
            clip,
            index,
            x_millipixels,
            y_millipixels,
        } => {
            set(
                timeline,
                ClipId(clip.0),
                index.0,
                x_millipixels.0,
                y_millipixels.0,
            )?;
            EditResult::SetClipMotionPoint {
                clip: *clip,
                index: *index,
            }
        }
        Edit::InsertClipMotionPoint {
            clip,
            index,
            x_millipixels,
            y_millipixels,
        } => {
            insert(
                timeline,
                ClipId(clip.0),
                index.0,
                x_millipixels.0,
                y_millipixels.0,
            )?;
            EditResult::InsertClipMotionPoint {
                clip: *clip,
                index: *index,
            }
        }
        Edit::RemoveClipMotionPoint { clip, index } => {
            remove(timeline, ClipId(clip.0), index.0)?;
            EditResult::RemoveClipMotionPoint {
                clip: *clip,
                index: *index,
            }
        }
        _ => unreachable!(),
    })
}
#[cfg(test)]
#[path = "motion_points/tests.rs"]
mod tests;
