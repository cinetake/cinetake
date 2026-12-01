//! Remove the saved slot as recovery; never validate or reconstruct its payload.
use ct_model::{ClipId, EditError, Timeline, custom_color::CustomColorEffect};

pub(super) fn remove(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<()> {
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
    if !CustomColorEffect::supports(&clip.source) {
        return Err(EditError::UnsupportedGroup(
            "color effect removal requires a supported picture source".into(),
        ));
    }
    // Clearing a damaged slot intentionally needs no shader/package/value validation.
    clip.effects.custom_color = None;
    Ok(())
}

#[cfg(test)]
#[path = "clip_color_remove/tests.rs"]
mod tests;
