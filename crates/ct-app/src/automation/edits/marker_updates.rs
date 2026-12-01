//! Focused manual marker updates, with retired identities scoped to this batch.
use super::*;
use std::collections::HashSet;

pub(super) struct Lifetime {
    reserved: HashSet<MarkerId>,
    live: HashSet<MarkerId>,
}
impl Lifetime {
    pub(super) fn new(timeline: &Timeline) -> Self {
        let live: HashSet<_> = timeline.markers.iter().map(|marker| marker.id).collect();
        Self {
            reserved: live.clone(),
            live,
        }
    }
    pub(super) fn observe(&mut self, timeline: &Timeline) -> ct_model::EditResult<()> {
        let next: HashSet<_> = timeline.markers.iter().map(|marker| marker.id).collect();
        if next
            .difference(&self.live)
            .any(|id| self.reserved.contains(id))
        {
            return Err(EditError::UnsupportedGroup(
                "marker-update batch would reuse a removed marker identity".into(),
            ));
        }
        self.reserved.extend(next.iter().copied());
        self.live = next;
        Ok(())
    }
}

pub(super) fn update(
    timeline: &mut Timeline,
    id: MarkerId,
    time: super::super::protocol::I64,
    label: &str,
) -> ct_model::EditResult<()> {
    if time.0 < 0 {
        return Err(EditError::InvalidTime);
    }
    let marker = timeline
        .markers
        .iter()
        .find(|marker| marker.id == id)
        .ok_or(EditError::NotFound)?;
    if marker.time == Time(time.0) && marker.label == label {
        return Ok(());
    }
    // Reuse the manual timeline-marker UI's setters, but refuse before its clamp.
    timeline.move_marker(id, Time(time.0))?;
    timeline.rename_marker(id, label)
}
