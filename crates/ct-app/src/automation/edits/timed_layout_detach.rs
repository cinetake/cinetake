//! Existing recovery operation: relinquish recipe ownership, never rebake channels.
use super::super::protocol::{Edit, EditResult};
use ct_model::{ClipId, EditError, Project, Timeline};

fn target(timeline: &Timeline, id: ClipId) -> ct_model::EditResult<()> {
    if id.0 == 0 {
        return Err(EditError::NotFound);
    }
    let mut matching = timeline.tracks.iter().flat_map(|track| {
        track
            .clips
            .iter()
            .filter(move |clip| clip.id == id)
            .map(move |_| track)
    });
    let track = matching.next().ok_or(EditError::NotFound)?;
    if matching.next().is_some() {
        return Err(EditError::InvalidTime);
    }
    if track.locked {
        return Err(EditError::Locked);
    }
    Ok(())
}
pub(super) fn apply(project: &mut Project, edit: &Edit) -> ct_model::EditResult<EditResult> {
    let Edit::DetachTimedLayout { screen, camera } = edit else {
        return Err(EditError::InvalidTime);
    };
    if screen == camera {
        return Err(EditError::InvalidTime);
    }
    // Qualify both before either slot is taken. No source/role/recipe validation:
    // core::detach deliberately supports stale, missing-source and absent slots.
    target(&project.timeline, ClipId(screen.0))?;
    target(&project.timeline, ClipId(camera.0))?;
    crate::timed_layout::detach(project, ClipId(screen.0), ClipId(camera.0)).map_err(|error| {
        match error {
            crate::timed_layout::Error::Locked => EditError::Locked,
            crate::timed_layout::Error::MissingVisual => EditError::NotFound,
            _ => EditError::InvalidTime,
        }
    })?;
    Ok(EditResult::DetachTimedLayout {
        screen: *screen,
        camera: *camera,
    })
}
/// This family only takes Option slots. Presence plus stored identities completely
/// determines a family no-op; comparing recipe floats would misread legacy NaN.
pub(super) fn same(before: &Timeline, after: &Timeline) -> bool {
    before.tracks.len() == after.tracks.len()
        && before.tracks.iter().zip(&after.tracks).all(|(a, b)| {
            a.id == b.id
                && a.clips.len() == b.clips.len()
                && a.clips.iter().zip(&b.clips).all(|(a, b)| {
                    a.id == b.id && a.timed_layout.is_some() == b.timed_layout.is_some()
                })
        })
}
#[cfg(test)]
#[path = "timed_layout_detach/tests.rs"]
mod tests;
