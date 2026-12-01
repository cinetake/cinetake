//! Replace only saved visual click feedback through the unchanged cursor target guard.
use super::super::protocol::{ClipCursorClickStyle, valid_cursor_click_radius};
use ct_model::{ClipId, EditError, Project, cursor_effects::ClickRings};

pub(super) fn set(
    project: &mut Project,
    id: ClipId,
    style: ClipCursorClickStyle,
    left: [u8; 4],
    right: [u8; 4],
    radius: u64,
) -> ct_model::EditResult<bool> {
    if !valid_cursor_click_radius(radius) {
        return Err(EditError::InvalidTime);
    }
    let cursor = super::cursor_controls::target(project, id)?;
    let mut value = cursor.clicks.unwrap_or_default();
    // Duration is not an input. Retain the exact existing value, including -0;
    // absent feedback uses the existing model default (0.45 seconds).
    if !value.duration.is_finite() || !(0.0..=10.0).contains(&value.duration) {
        return Err(EditError::UnsupportedGroup("visual click feedback requires a finite saved duration in0..=10 seconds; Clear can remove malformed feedback".into()));
    }
    value.style = style.to_model();
    value.left = left;
    value.right = right;
    value.radius = radius as f32 / 1000.0;
    let changed = cursor.clicks != Some(value);
    if changed {
        cursor.clicks = Some(value);
    }
    Ok(changed)
}
pub(super) fn clear(project: &mut Project, id: ClipId) -> ct_model::EditResult<bool> {
    Ok(super::cursor_controls::target(project, id)?
        .clicks
        .take()
        .is_some())
}
fn same_slot(a: Option<ClickRings>, b: Option<ClickRings>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.style == b.style
                && a.left == b.left
                && a.right == b.right
                && a.radius.to_bits() == b.radius.to_bits()
                && a.duration.to_bits() == b.duration.to_bits()
        }
        _ => false,
    }
}
pub(super) fn same_feedback(before: &Project, after: &Project) -> bool {
    before.timeline.tracks.len() == after.timeline.tracks.len()
        && before
            .timeline
            .tracks
            .iter()
            .zip(&after.timeline.tracks)
            .all(|(a, b)| {
                a.id == b.id
                    && a.clips.len() == b.clips.len()
                    && a.clips
                        .iter()
                        .zip(&b.clips)
                        .all(|(a, b)| a.id == b.id && same_slot(a.cursor.clicks, b.cursor.clicks))
            })
}
#[cfg(test)]
#[path = "cursor_click_feedback/tests.rs"]
mod tests;
