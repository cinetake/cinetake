//! Independent existing shadow/glow slots; no other effect or source writes.
use super::super::protocol::{valid_clip_glow, valid_clip_shadow};
use ct_model::{
    Clip, ClipId, EditError, Timeline,
    effects::{DropShadow, Glow},
};

#[derive(Clone, Copy)]
pub(super) struct ShadowParameters {
    pub(super) color: [u8; 4],
    pub(super) offset_x_millipixels: i64,
    pub(super) offset_y_millipixels: i64,
    pub(super) blur_millipixels: u64,
}
#[derive(Clone, Copy)]
pub(super) struct GlowParameters {
    pub(super) color: [u8; 4],
    pub(super) radius_millipixels: u64,
    pub(super) intensity_ppm: u64,
}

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
            "shadow/glow requires a supported visual-effect style path".into(),
        ));
    }
    Ok(clip)
}

pub(super) fn set_shadow(
    timeline: &mut Timeline,
    id: ClipId,
    value: ShadowParameters,
) -> ct_model::EditResult<()> {
    if !valid_clip_shadow(
        value.offset_x_millipixels,
        value.offset_y_millipixels,
        value.blur_millipixels,
    ) {
        return Err(EditError::InvalidTime);
    }
    let clip = target(timeline, id)?;
    let shadow = DropShadow {
        color: value.color,
        offset: [
            value.offset_x_millipixels as f32 / 1000.0,
            value.offset_y_millipixels as f32 / 1000.0,
        ],
        blur: value.blur_millipixels as f32 / 1000.0,
    };
    if clip.effects.shadow != Some(shadow) {
        clip.effects.shadow = Some(shadow);
    }
    Ok(())
}
pub(super) fn clear_shadow(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<()> {
    let _ = target(timeline, id)?.effects.shadow.take();
    Ok(())
}
pub(super) fn set_glow(
    timeline: &mut Timeline,
    id: ClipId,
    value: GlowParameters,
) -> ct_model::EditResult<()> {
    if !valid_clip_glow(value.radius_millipixels, value.intensity_ppm) {
        return Err(EditError::InvalidTime);
    }
    let clip = target(timeline, id)?;
    let glow = Glow {
        color: value.color,
        radius: value.radius_millipixels as f32 / 1000.0,
        intensity: value.intensity_ppm as f32 / 1_000_000.0,
    };
    if clip.effects.glow != Some(glow) {
        clip.effects.glow = Some(glow);
    }
    Ok(())
}
pub(super) fn clear_glow(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<()> {
    let _ = target(timeline, id)?.effects.glow.take();
    Ok(())
}

#[cfg(test)]
#[path = "clip_shadow_glow/tests.rs"]
mod tests;
