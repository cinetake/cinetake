//! Fresh identities within one caption lane, including valid imported u64 IDs.

use std::collections::HashSet;

use super::{Caption, CaptionId};

/// Reserve input and newly assigned IDs for the entire edit. Removed input cues
/// stay reserved, so a retained selection cannot alias an unrelated new portion.
pub(crate) struct CaptionIds {
    occupied: HashSet<u64>,
    next: u64,
}

impl CaptionIds {
    pub(crate) fn new(cues: &[Caption]) -> Self {
        let occupied: HashSet<_> = cues.iter().map(|cue| cue.id.0).collect();
        Self::from_occupied(occupied)
    }

    pub(crate) fn with_reserved(cues: &[Caption], reserved: &HashSet<CaptionId>) -> Self {
        let occupied = cues
            .iter()
            .map(|cue| cue.id.0)
            .chain(reserved.iter().map(|id| id.0))
            .collect();
        Self::from_occupied(occupied)
    }

    fn from_occupied(occupied: HashSet<u64>) -> Self {
        let next = occupied
            .iter()
            .copied()
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .unwrap_or(1);
        Self { occupied, next }
    }

    pub(crate) fn fresh(&mut self) -> CaptionId {
        // A materialized caption vector cannot occupy all nonzero u64 values.
        // Keep the usual max+1 order until its end, then find a reserved-set hole.
        loop {
            let id = self.next;
            self.next = id.checked_add(1).unwrap_or(1);
            if self.occupied.insert(id) {
                return CaptionId(id);
            }
        }
    }
}
