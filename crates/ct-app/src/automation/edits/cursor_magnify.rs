//! Existing optional magnifier only; source qualification stays in cursor_controls.
use super::super::protocol::valid_cursor_magnify;
use super::cursor_controls;
use ct_model::{ClipId, EditError, Project, cursor_effects::CursorMagnify};
pub(super) fn set(
    project: &mut Project,
    id: ClipId,
    radius: u64,
    zoom: u64,
) -> ct_model::EditResult<bool> {
    if !valid_cursor_magnify(radius, zoom) {
        return Err(EditError::InvalidTime);
    }
    let cursor = cursor_controls::target(project, id)?;
    let value = Some(CursorMagnify {
        radius: radius as f32 / 1000.0,
        zoom: zoom as f32 / 1_000_000.0,
    });
    let changed = cursor.magnify != value;
    if changed {
        cursor.magnify = value;
    }
    Ok(changed)
}
pub(super) fn clear(project: &mut Project, id: ClipId) -> ct_model::EditResult<bool> {
    Ok(cursor_controls::target(project, id)?
        .magnify
        .take()
        .is_some())
}
pub(super) fn same_slot(before: &Project, after: &Project) -> bool {
    before.timeline.tracks.len() == after.timeline.tracks.len()
        && before
            .timeline
            .tracks
            .iter()
            .zip(&after.timeline.tracks)
            .all(|(a, b)| {
                a.id == b.id
                    && a.clips.len() == b.clips.len()
                    && a.clips.iter().zip(&b.clips).all(|(a, b)| {
                        a.id == b.id
                            && a.cursor
                                .magnify
                                .map(|v| (v.radius.to_bits(), v.zoom.to_bits()))
                                == b.cursor
                                    .magnify
                                    .map(|v| (v.radius.to_bits(), v.zoom.to_bits()))
                    })
            })
}
#[cfg(test)]
#[path = "cursor_magnify/tests.rs"]
mod tests;
