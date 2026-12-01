//! Existing root watermark state only; no path creation, replacement or file I/O.
use super::super::protocol::{Edit, EditResult};
use ct_model::{EditError, Project, project::Watermark};

pub(super) fn is_edit(edit: &Edit) -> bool {
    matches!(
        edit,
        Edit::SetWatermarkEnabled { .. }
            | Edit::SetWatermarkAnchor { .. }
            | Edit::ClearWatermark {}
    )
}
pub(super) fn apply(project: &mut Project, edit: &Edit) -> ct_model::EditResult<EditResult> {
    // Recheck transaction state, including empty root tracks and equal requests.
    if project.timeline.tracks.iter().any(|track| track.locked) {
        return Err(EditError::Locked);
    }
    Ok(match edit {
        Edit::SetWatermarkEnabled { enabled } => {
            project
                .settings
                .watermark
                .as_mut()
                .ok_or(EditError::NotFound)?
                .enabled = *enabled;
            EditResult::SetWatermarkEnabled {}
        }
        Edit::SetWatermarkAnchor { watermark_anchor } => {
            project
                .settings
                .watermark
                .as_mut()
                .ok_or(EditError::NotFound)?
                .anchor = (*watermark_anchor).into();
            EditResult::SetWatermarkAnchor {}
        }
        Edit::ClearWatermark {} => {
            project.settings.watermark = None;
            EditResult::ClearWatermark {}
        }
        _ => unreachable!("watermark state edit"),
    })
}
pub(super) fn same(a: Option<&Watermark>, b: Option<&Watermark>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.enabled == b.enabled
                && a.anchor == b.anchor
                && a.path.as_os_str() == b.path.as_os_str()
                && a.size.to_bits() == b.size.to_bits()
                && a.opacity.to_bits() == b.opacity.to_bits()
                && a.margin.to_bits() == b.margin.to_bits()
        }
        _ => false,
    }
}

#[cfg(test)]
#[path = "watermark_state/tests.rs"]
mod tests;
