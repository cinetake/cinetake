//! Runtime MediaId exclusions, independent of timeline structural identities.
use std::collections::BTreeSet;

use super::MediaId;

/// An owner's issued or observed identities, including unpublished handles.
/// Clone preserves the branch; deserialization starts new runtime ownership.
/// This metadata is not saved content and does not affect Project equality.
/// Storage and merge cost grow with observed/issued IDs; there is no byte bound.
#[derive(Debug, Clone, Default)]
pub struct MediaIdReservations(BTreeSet<u64>);

impl PartialEq for MediaIdReservations {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl MediaIdReservations {
    pub fn contains(&self, id: MediaId) -> bool {
        self.0.contains(&id.0)
    }

    pub fn reserve(&mut self, id: MediaId) {
        self.0.insert(id.0);
    }

    pub fn extend(&mut self, other: &Self) {
        self.0.extend(&other.0);
    }

    pub fn maximum(&self) -> u64 {
        self.0.last().copied().unwrap_or(0)
    }

    fn available_from(&self, start: u64) -> Option<u64> {
        let mut candidate = start.max(1);
        for &occupied in self.0.range(candidate..) {
            if occupied != candidate {
                break;
            }
            candidate = candidate.checked_add(1)?;
        }
        Some(candidate)
    }

    /// Prefer the requested increasing sequence, then a checked positive hole.
    /// Reserve before returning, including when the last u64 is the fresh ID.
    pub fn allocate_from(&mut self, start: u64) -> MediaId {
        let id = self
            .available_from(start)
            .or_else(|| self.available_from(1))
            .expect("all positive media identifiers are reserved");
        self.reserve(MediaId(id));
        MediaId(id)
    }
}
