//! Existing display-height metadata only; never clamp an external request.
use ct_model::{EditError, Timeline, Track, TrackId};

pub(super) fn set(
    timeline: &mut Timeline,
    id: TrackId,
    height: Option<u16>,
) -> ct_model::EditResult<()> {
    if id.0 == 0 {
        return Err(EditError::NotFound);
    }
    if height.is_some_and(|value| !(Track::DEFAULT_HEIGHT..=Track::MAX_HEIGHT).contains(&value)) {
        return Err(EditError::InvalidTime);
    }
    let mut matching = timeline
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, row)| row.id == id);
    let index = matching.next().ok_or(EditError::NotFound)?.0;
    if matching.next().is_some() {
        return Err(EditError::UnsupportedGroup(
            "automation track identity is ambiguous".into(),
        ));
    }
    let saved = &mut timeline.tracks[index];
    if saved.locked {
        return Err(EditError::Locked);
    }
    match height {
        Some(value) => saved.set_display_height(value),
        None => saved.height = None,
    }
    Ok(())
}

#[cfg(test)]
#[path = "track_height/tests.rs"]
mod tests;
