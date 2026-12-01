//! Bounded serialized-metadata work estimates, not RSS or wall-time guarantees.
use std::io::{self, Write};

use ct_model::{Project, Timeline};
use serde::Serialize;

const MAX_SNAPSHOT_BYTES: u64 = 8 * 1024 * 1024;
const MAX_WORK_BYTES: u64 = 128 * 1024 * 1024;
const ROOT_WEIGHT: u64 = 4;
const STEP_WEIGHT: u64 = 8;

#[derive(Clone, Copy, Debug)]
pub(in crate::silence_review) struct Charge {
    root: u64,
    local: u64,
}

impl Charge {
    /// Cheap initial eligibility. Actual growing timelines are charged at Apply.
    pub(in crate::silence_review) fn admit(self, count: usize) -> bool {
        count > 0
            && count <= super::MAX_MARKED
            && self
                .root
                .checked_mul(ROOT_WEIGHT)
                .and_then(|root| {
                    self.local
                        .checked_mul(STEP_WEIGHT)?
                        .checked_mul(count as u64)?
                        .checked_add(root)
                })
                .is_some_and(|total| total <= MAX_WORK_BYTES)
    }
}

/// Called only by explicit marking, once per immutable analysis identity. Direct
/// Serialize avoids Project::to_json's clone and never retains serialized output.
pub(in crate::silence_review) fn measure(root: &Project, local: &Timeline) -> Result<Charge, ()> {
    Ok(Charge {
        root: bytes(root, MAX_SNAPSHOT_BYTES)?,
        local: bytes(local, MAX_SNAPSHOT_BYTES)?,
    })
}

pub(in crate::silence_review) struct Budget {
    remaining: u64,
}

impl Budget {
    pub(in crate::silence_review) fn new(charge: Charge) -> Self {
        Self {
            remaining: charge
                .root
                .checked_mul(ROOT_WEIGHT)
                .and_then(|cost| MAX_WORK_BYTES.checked_sub(cost))
                .unwrap_or(0),
        }
    }

    /// Count the current transactional timeline BEFORE each delete. Group splits
    /// can duplicate children, so multiplying only the original size is unsound.
    /// The weights bound admitted serialized work; native heap sizes, serializer
    /// overhead and a single split's transient copies are not strict byte caps.
    pub(in crate::silence_review) fn charge(&mut self, timeline: &Timeline) -> Result<(), ()> {
        let limit = MAX_SNAPSHOT_BYTES.min(self.remaining / STEP_WEIGHT);
        let cost = bytes(timeline, limit)?.checked_mul(STEP_WEIGHT).ok_or(())?;
        let remaining = self.remaining.checked_sub(cost).ok_or(())?;
        self.remaining = remaining;
        Ok(())
    }
}

fn bytes(value: &impl Serialize, limit: u64) -> Result<u64, ()> {
    let mut sink = Counter { count: 0, limit };
    serde_json::to_writer(&mut sink, value).map_err(|_| ())?;
    Ok(sink.count)
}

struct Counter {
    count: u64,
    limit: u64,
}

impl Write for Counter {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let next = self
            .count
            .checked_add(data.len() as u64)
            .filter(|&count| count <= self.limit)
            .ok_or_else(|| io::Error::other("reviewed cut metadata budget exceeded"))?;
        self.count = next;
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests;
