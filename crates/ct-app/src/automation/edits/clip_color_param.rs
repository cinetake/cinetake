//! Existing parameter storage only; no effect import, code, enable or GPU work.
use super::super::protocol::{
    ClipPoseValue, clip_color_parameter_value, valid_clip_color_parameter_id,
};
use ct_model::{ClipId, EditError, Timeline, custom_color::CustomColorEffect};

pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    parameter: &str,
    value: &ClipPoseValue,
) -> ct_model::EditResult<()> {
    if !valid_clip_color_parameter_id(parameter) {
        return Err(EditError::InvalidTime);
    }
    let value = clip_color_parameter_value(value).ok_or(EditError::InvalidTime)?;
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
    // Unlike validate_for_source(), this is unconditional even when disabled.
    if !CustomColorEffect::supports(&clip.source) {
        return Err(EditError::UnsupportedGroup(
            "color parameter requires a supported picture source".into(),
        ));
    }
    let effect = clip.effects.custom_color.as_mut().ok_or_else(|| {
        EditError::UnsupportedGroup("color parameter requires an existing effect slot".into())
    })?;
    effect
        .validate()
        .map_err(|_| EditError::UnsupportedGroup("existing color effect is invalid".into()))?;
    let mut matching = effect
        .package
        .parameters
        .iter()
        .enumerate()
        .filter(|(_, declaration)| declaration.id == parameter);
    let (index, declaration) = matching.next().ok_or(EditError::NotFound)?;
    if matching.next().is_some() {
        return Err(EditError::UnsupportedGroup(
            "color parameter identity is ambiguous".into(),
        ));
    }
    if value < declaration.min || value > declaration.max {
        return Err(EditError::InvalidTime);
    }
    let current = effect.values.get_mut(index).ok_or(EditError::NotFound)?;
    // Equal -0/+0 must not rewrite existing saved bits or manufacture history.
    if *current != value {
        *current = value;
    }
    Ok(())
}

#[cfg(test)]
#[path = "clip_color_param/tests.rs"]
mod tests;
