//! Allocation authority follows the timeline's runtime branch, including IDs
//! returned to callers before their objects are inserted. It is not project data.

use super::*;

/// Sorted, disjoint inclusive intervals. Normal sequential edits extend one
/// interval; imported gaps can create more. This is not a fixed memory bound.
#[derive(Debug, Clone, Default)]
pub(super) struct Reservations(Vec<(u64, u64)>);

// Equality compares saved document content, not pending runtime handles. Clone
// deliberately retains this authority; load starts a new allocation lineage.
impl PartialEq for Reservations {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Reservations {
    pub(super) fn maximum(&self) -> u64 {
        self.0.last().map_or(0, |&(_, end)| end)
    }

    pub(super) fn reserve(&mut self, id: u64) {
        self.reserve_range(id, id);
    }

    fn reserve_range(&mut self, start: u64, end: u64) {
        let i = self
            .0
            .partition_point(|&(_, b)| b.saturating_add(1) < start);
        let mut range = (start, end);
        let mut j = i;
        while j < self.0.len() && self.0[j].0 <= range.1.saturating_add(1) {
            range.0 = range.0.min(self.0[j].0);
            range.1 = range.1.max(self.0[j].1);
            j += 1;
        }
        self.0.splice(i..j, [range]);
    }

    fn extend(&mut self, other: &Self) {
        for &(start, end) in &other.0 {
            self.reserve_range(start, end);
        }
    }

    fn at_or_after(&self, start: u64) -> Option<u64> {
        let mut candidate = start.max(1);
        let i = self.0.partition_point(|&(_, end)| end < candidate);
        for &(start, end) in &self.0[i..] {
            if start > candidate {
                return Some(candidate);
            }
            candidate = end.checked_add(1)?;
        }
        Some(candidate)
    }

    fn after(&self, cursor: u64) -> u64 {
        cursor
            .checked_add(1)
            .and_then(|start| self.at_or_after(start))
            .or_else(|| self.at_or_after(1))
            // A resident document and its issued handles cannot contain every
            // positive u64. Never silently return zero or a reserved identity.
            .expect("all positive timeline identifiers are reserved")
    }
}

pub(super) struct Allocator {
    pub cursor: u64,
    pub issued: Reservations,
    blocked: Reservations,
}

impl Allocator {
    pub fn new(cursor: u64, issued: Reservations) -> Self {
        let mut blocked = issued.clone();
        // A reserve-only successful edit must change the serialized cursor too,
        // so Editor::apply cannot discard authoritative pending reservations.
        blocked.reserve(cursor);
        Self {
            cursor,
            issued,
            blocked,
        }
    }

    pub fn include(&mut self, timeline: &Timeline, recursive: bool) {
        self.blocked.extend(&timeline.issued_ids);
        for track in &timeline.tracks {
            self.blocked.reserve(track.id.0);
            for clip in &track.clips {
                self.include_clip(clip, recursive);
            }
        }
        for marker in &timeline.markers {
            self.blocked.reserve(marker.id.0);
        }
    }

    fn include_clip(&mut self, clip: &Clip, recursive: bool) {
        self.blocked.reserve(clip.id.0);
        if let Some(crate::matte::MatteSource::Track(id)) = clip.effects.matte.map(|m| m.source) {
            self.blocked.reserve(id.0);
        }
        for id in [
            clip.link.map(|id| id.0),
            clip.sync_group.map(|id| id.0),
            clip.edit_link.map(|id| id.0),
        ]
        .into_iter()
        .flatten()
        {
            self.blocked.reserve(id);
        }
        if recursive && let ClipSource::Group(group) = &clip.source {
            self.include(&group.timeline, true);
        }
    }

    pub fn fresh(&mut self) -> u64 {
        let id = self.blocked.after(self.cursor);
        self.blocked.reserve(id);
        self.issued.reserve(id);
        self.cursor = id;
        id
    }

    pub fn local(&mut self, local: &mut Reservations) -> u64 {
        let id = self.fresh();
        local.reserve(id);
        id
    }
}

impl Timeline {
    pub(super) fn allocate_id(&mut self) -> u64 {
        self.allocate_id_avoiding(None)
    }

    pub(super) fn allocate_id_avoiding(&mut self, incoming: Option<&Clip>) -> u64 {
        self.ensure_next_id();
        let mut allocator = Allocator::new(self.next_id, self.issued_ids.clone());
        allocator.include(self, false);
        // Caller-supplied relationship values exist before the new clip is
        // published. Block them for this allocation without adopting ownership
        // of rejected input. Explicit nonzero clip IDs keep their existing path.
        if let Some(clip) = incoming {
            allocator.include_clip(clip, false);
        }
        let id = allocator.fresh();
        self.next_id = id;
        self.issued_ids = allocator.issued;
        id
    }
}

pub(super) fn clip_marker_id(markers: &[ClipMarker]) -> MarkerId {
    let mut occupied = Reservations::default();
    let mut cursor = 0;
    for marker in markers {
        occupied.reserve(marker.id.0);
        cursor = cursor.max(marker.id.0);
    }
    MarkerId(occupied.after(cursor))
}

#[cfg(test)]
mod tests;
