//! Existing generic drawn device style; no hardware or resource access.
use super::super::protocol::ClipDeviceKind;
use ct_model::{
    Clip, ClipId, EditError, Timeline,
    effects::{DeviceFrame, DeviceKind},
};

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
    if !ct_engine::layer_style::has_visual_effects(&clip.source) {
        return Err(EditError::UnsupportedGroup(
            "device frame requires a supported visual-effect style path".into(),
        ));
    }
    Ok(clip)
}

fn to_model(kind: ClipDeviceKind) -> DeviceKind {
    match kind {
        ClipDeviceKind::Laptop => DeviceKind::Laptop,
        ClipDeviceKind::Monitor => DeviceKind::Monitor,
        ClipDeviceKind::Phone => DeviceKind::Phone,
        ClipDeviceKind::Tablet => DeviceKind::Tablet,
        ClipDeviceKind::Browser => DeviceKind::Browser,
    }
}

pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    kind: ClipDeviceKind,
    light: bool,
) -> ct_model::EditResult<()> {
    let clip = target(timeline, id)?;
    let frame = DeviceFrame {
        kind: to_model(kind),
        light,
    };
    if clip.effects.device_frame != Some(frame) {
        clip.effects.device_frame = Some(frame);
    }
    Ok(())
}
pub(super) fn clear(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<()> {
    let _ = target(timeline, id)?.effects.device_frame.take();
    Ok(())
}

#[cfg(test)]
#[path = "clip_device_frame/tests.rs"]
mod tests;
