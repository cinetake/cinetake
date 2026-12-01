//! Focused saved Timeline::end semantics, with checked evaluated clip sums only.
use crate::automation::protocol::{I64, TimelineEndInfo};
use ct_model::Timeline;

pub(in crate::automation) fn inspect(timeline: &Timeline) -> TimelineEndInfo {
    match timeline.checked_end() {
        Some(end) => TimelineEndInfo::Known {
            time: I64(end.ticks()),
        },
        None => TimelineEndInfo::Invalid {},
    }
}

#[cfg(test)]
#[path = "timeline_end/tests.rs"]
mod tests;
