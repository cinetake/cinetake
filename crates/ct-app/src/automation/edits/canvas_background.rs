//! Root-focus policy belongs to the actor; recheck every transaction root track.
use ct_model::{EditError, Project};
pub(super) fn set(project: &mut Project, rgba: [u8; 4]) -> ct_model::EditResult<()> {
    if project.timeline.tracks.iter().any(|track| track.locked) {
        return Err(EditError::Locked);
    }
    project.settings.background = rgba;
    Ok(())
}
#[cfg(test)]
#[path = "canvas_background/tests.rs"]
mod tests;
