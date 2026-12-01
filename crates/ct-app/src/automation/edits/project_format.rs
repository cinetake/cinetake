//! Explicit saved format only, using the same pure draft as Project Properties.
use super::super::protocol::project_format_draft;
use ct_model::{EditError, Project};
pub(super) fn set(
    project: &mut Project,
    canvas: [u32; 2],
    num: u32,
    den: u32,
) -> ct_model::EditResult<()> {
    if project.timeline.tracks.iter().any(|track| track.locked) {
        return Err(EditError::Locked);
    }
    project_format_draft(canvas, num, den).apply(project)
}
pub(super) fn same(a: &Project, b: &Project) -> bool {
    crate::project_format::FormatDraft::from_project(a)
        == crate::project_format::FormatDraft::from_project(b)
}
#[cfg(test)]
#[path = "project_format/tests.rs"]
mod tests;
