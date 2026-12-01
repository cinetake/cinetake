//! Root admission belongs to the actor; this changes exactly the saved scalar.
use ct_model::{EditError, Project};

pub(super) fn set(project: &mut Project, percent: u8) -> ct_model::EditResult<()> {
    if percent > 100 {
        return Err(EditError::InvalidTime);
    }
    // Recheck the current transaction copy, including its empty root tracks.
    if project.timeline.tracks.iter().any(|track| track.locked) {
        return Err(EditError::Locked);
    }
    if project.training.pass_percent != percent {
        project.training.pass_percent = percent;
    }
    Ok(())
}

#[cfg(test)]
#[path = "training_pass/tests.rs"]
mod tests;
