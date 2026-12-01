//! Whole named slots through the unchanged saved-primary-cursor target guard.
use super::super::protocol::{Edit, EditResult, valid_cursor_highlight, valid_cursor_spotlight};
use ct_model::{
    ClipId, EditError, Project,
    cursor_effects::{CursorEffects, CursorHighlight, CursorSpotlight},
};
fn highlight(
    project: &mut Project,
    id: ClipId,
    color: [u8; 4],
    radius: u64,
) -> ct_model::EditResult<bool> {
    if !valid_cursor_highlight(radius) {
        return Err(EditError::InvalidTime);
    }
    let saved = super::cursor_controls::target(project, id)?;
    let value = CursorHighlight {
        color,
        radius: radius as f32 / 1000.0,
    };
    let changed = saved.highlight != Some(value);
    if changed {
        saved.highlight = Some(value);
    }
    Ok(changed)
}
fn spotlight(
    project: &mut Project,
    id: ClipId,
    radius: u64,
    dim: u64,
) -> ct_model::EditResult<bool> {
    if !valid_cursor_spotlight(radius, dim) {
        return Err(EditError::InvalidTime);
    }
    let saved = super::cursor_controls::target(project, id)?;
    let value = CursorSpotlight {
        radius: radius as f32 / 1000.0,
        dim: dim as f32 / 1_000_000.0,
    };
    let changed = saved.spotlight != Some(value);
    if changed {
        saved.spotlight = Some(value);
    }
    Ok(changed)
}
fn clear(project: &mut Project, id: ClipId, highlight: bool) -> ct_model::EditResult<bool> {
    let saved = super::cursor_controls::target(project, id)?;
    Ok(if highlight {
        saved.highlight.take().is_some()
    } else {
        saved.spotlight.take().is_some()
    })
}
pub(super) fn apply(project: &mut Project, edit: &Edit) -> ct_model::EditResult<EditResult> {
    Ok(match edit {
        Edit::SetClipCursorHighlight {
            clip,
            color,
            cursor_radius_millipixels,
        } => {
            highlight(project, ClipId(clip.0), *color, cursor_radius_millipixels.0)?;
            EditResult::SetClipCursorHighlight { clip: *clip }
        }
        Edit::ClearClipCursorHighlight { clip } => {
            clear(project, ClipId(clip.0), true)?;
            EditResult::ClearClipCursorHighlight { clip: *clip }
        }
        Edit::SetClipCursorSpotlight {
            clip,
            cursor_radius_millipixels,
            dim_ppm,
        } => {
            spotlight(
                project,
                ClipId(clip.0),
                cursor_radius_millipixels.0,
                dim_ppm.0,
            )?;
            EditResult::SetClipCursorSpotlight { clip: *clip }
        }
        Edit::ClearClipCursorSpotlight { clip } => {
            clear(project, ClipId(clip.0), false)?;
            EditResult::ClearClipCursorSpotlight { clip: *clip }
        }
        _ => unreachable!("decoration dispatcher receives only its own operations"),
    })
}
type DecorationBits = (Option<([u8; 4], u32)>, Option<(u32, u32)>);
fn bits(cursor: &CursorEffects) -> DecorationBits {
    (
        cursor
            .highlight
            .map(|value| (value.color, value.radius.to_bits())),
        cursor
            .spotlight
            .map(|value| (value.radius.to_bits(), value.dim.to_bits())),
    )
}
pub(super) fn same_decorations(before: &Project, after: &Project) -> bool {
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
                        .all(|(a, b)| a.id == b.id && bits(&a.cursor) == bits(&b.cursor))
            })
}
#[cfg(test)]
#[path = "cursor_decorations/tests.rs"]
mod tests;
