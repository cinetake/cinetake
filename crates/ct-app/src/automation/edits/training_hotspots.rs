//! Explicit root navigation-hotspot IDs, normalized integer rectangle input and atomic publication.
use super::super::protocol::{TrainingHotspotInput, U64, valid_training_hotspot_input};
use ct_model::{
    EditError, Project, Time,
    training::{Hotspot, Training},
};
use std::collections::HashSet;

fn unlocked(project: &Project) -> ct_model::EditResult<()> {
    if project.timeline.tracks.iter().any(|track| track.locked) {
        return Err(EditError::Locked);
    }
    Ok(())
}
fn unambiguous(training: &Training) -> ct_model::EditResult<()> {
    let mut ids = HashSet::new();
    for id in training
        .questions
        .iter()
        .map(|q| q.id)
        .chain(training.hotspots.iter().map(|h| h.id))
    {
        if id == 0 || !ids.insert(id) {
            return Err(EditError::UnsupportedGroup(
                "training identities must be positive and globally unambiguous".into(),
            ));
        }
    }
    Ok(())
}
pub(super) fn upsert(
    project: &mut Project,
    input: &TrainingHotspotInput,
) -> ct_model::EditResult<()> {
    unlocked(project)?;
    // The shared validator checks typed calls too, BEFORE integer-to-float conversion:
    // positive ID/nonnegative clocks/label bytes+NUL and checked PPM sums/domain.
    if !valid_training_hotspot_input(input) {
        return Err(EditError::InvalidTime);
    }
    unambiguous(&project.training)?;
    if project
        .training
        .questions
        .iter()
        .any(|q| q.id == input.id.0)
    {
        return Err(EditError::UnsupportedGroup(
            "hotspot ID is already used by a question".into(),
        ));
    }
    let hotspot = Hotspot {
        id: input.id.0,
        label: input.label.clone(),
        start: Time(input.start.0),
        end: Time(input.end.0),
        target: Time(input.target.0),
        rect: input.rect_ppm.map(|value| value.0 as f64 / 1_000_000.0),
    };
    let mut candidate = project.training.clone();
    if let Some(index) = candidate.hotspots.iter().position(|h| h.id == input.id.0) {
        candidate.hotspots[index] = hotspot;
    } else {
        candidate.hotspots.push(hotspot);
    }
    // Existing saved-shape admission remains authoritative after deterministic f64 conversion.
    // Never clamp/tolerate a float boundary or enforce current export content length here.
    candidate.validate().map_err(EditError::UnsupportedGroup)?;
    if candidate != project.training {
        project.training = candidate;
    }
    Ok(())
}
pub(super) fn remove(project: &mut Project, id: U64) -> ct_model::EditResult<()> {
    unlocked(project)?;
    if id.0 == 0 {
        return Err(EditError::InvalidTime);
    }
    unambiguous(&project.training)?;
    let index = project
        .training
        .hotspots
        .iter()
        .position(|h| h.id == id.0)
        .ok_or(EditError::NotFound)?;
    let mut candidate = project.training.clone();
    candidate.hotspots.remove(index);
    candidate.validate().map_err(EditError::UnsupportedGroup)?;
    if candidate != project.training {
        project.training = candidate;
    }
    Ok(())
}

#[cfg(test)]
#[path = "training_hotspots/tests.rs"]
mod tests;
