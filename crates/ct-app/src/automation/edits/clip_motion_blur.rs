//! Existing transform motion-blur slot, with the model's narrower source policy.
use super::super::protocol::valid_clip_motion_blur;
use ct_model::{Clip, ClipId, EditError, Time, Timeline, effects::MotionBlur};

fn target(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<&mut Clip> {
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
    let track = &mut timeline.tracks[track];
    if track.locked {
        return Err(EditError::Locked);
    }
    let clip = &mut track.clips[index];
    if !MotionBlur::supports(&clip.source) {
        return Err(EditError::UnsupportedGroup(
            "motion blur requires a supported Media, Color or Group source".into(),
        ));
    }
    Ok(clip)
}

pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    exposure: i64,
    include_camera: bool,
    include_content: bool,
) -> ct_model::EditResult<()> {
    if !valid_clip_motion_blur(exposure) {
        return Err(EditError::InvalidTime);
    }
    let blur = MotionBlur {
        exposure: Time(exposure),
        include_camera,
        include_content,
    };
    blur.validate().map_err(|_| EditError::InvalidTime)?;
    let clip = target(timeline, id)?;
    if clip.effects.motion_blur != Some(blur) {
        clip.effects.motion_blur = Some(blur);
    }
    Ok(())
}
pub(super) fn clear(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<()> {
    // Recovery keeps the same source/identity/lock policy, but not old value validation.
    let _ = target(timeline, id)?.effects.motion_blur.take();
    Ok(())
}

#[cfg(test)]
#[path = "clip_motion_blur/tests.rs"]
mod tests;
