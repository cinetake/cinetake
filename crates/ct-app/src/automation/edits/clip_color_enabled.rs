//! The existing effect flag only; no shader import, compilation or GPU work.
use ct_model::{ClipId, EditError, Timeline, custom_color::CustomColorEffect};

pub(super) fn set(timeline: &mut Timeline, id: ClipId, enabled: bool) -> ct_model::EditResult<()> {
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
    // Disabled slots still require a supported source and a valid whole effect.
    if !CustomColorEffect::supports(&clip.source) {
        return Err(EditError::UnsupportedGroup(
            "color enable requires a supported picture source".into(),
        ));
    }
    let effect = clip.effects.custom_color.as_mut().ok_or_else(|| {
        EditError::UnsupportedGroup("color enable requires an existing effect slot".into())
    })?;
    effect
        .validate()
        .map_err(|_| EditError::UnsupportedGroup("existing color effect is invalid".into()))?;
    if effect.enabled != enabled {
        effect.enabled = enabled;
    }
    Ok(())
}

#[cfg(test)]
#[path = "clip_color_enabled/tests.rs"]
mod tests;
