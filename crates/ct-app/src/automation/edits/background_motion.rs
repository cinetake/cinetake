//! Existing background speed, scale and direction only; no renderer or defaults.
use super::super::protocol::valid_background_motion;
use ct_model::{ClipId, ClipSource, EditError, Timeline};
fn locate(timeline: &Timeline, id: ClipId) -> ct_model::EditResult<(usize, usize)> {
    if id.0 == 0 {
        return Err(EditError::InvalidTime);
    }
    let mut matching = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
    });
    let at = matching.next().ok_or(EditError::NotFound)?;
    if matching.next().is_some() {
        return Err(EditError::UnsupportedGroup(
            "background clip identity is ambiguous".into(),
        ));
    }
    if timeline.tracks[at.0].locked {
        return Err(EditError::Locked);
    }
    Ok(at)
}
pub(super) fn values(timeline: &Timeline, id: ClipId) -> ct_model::EditResult<[f32; 3]> {
    let (track, index) = locate(timeline, id)?;
    match &timeline.tracks[track].clips[index].source {
        ClipSource::Background(background) => {
            Ok([background.speed, background.scale, background.angle])
        }
        _ => Err(EditError::UnsupportedGroup(
            "motion editing requires an existing procedural background".into(),
        )),
    }
}
pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    speed_ppm: u64,
    scale_ppm: u64,
    angle_millidegrees: u64,
) -> ct_model::EditResult<()> {
    if !valid_background_motion(speed_ppm, scale_ppm, angle_millidegrees) {
        return Err(EditError::InvalidTime);
    }
    let (track, index) = locate(timeline, id)?;
    let ClipSource::Background(background) = &mut timeline.tracks[track].clips[index].source else {
        return Err(EditError::UnsupportedGroup(
            "motion editing requires an existing procedural background".into(),
        ));
    };
    let values = [
        speed_ppm as f32 / 1_000_000.0,
        scale_ppm as f32 / 1_000_000.0,
        angle_millidegrees as f32 / 1000.0,
    ];
    if [background.speed, background.scale, background.angle] != values {
        [background.speed, background.scale, background.angle] = values;
    }
    Ok(())
}
#[cfg(test)]
#[path = "background_motion/tests.rs"]
mod tests;
