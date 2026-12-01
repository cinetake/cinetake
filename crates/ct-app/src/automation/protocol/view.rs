//! Read-only raw focused-timeline UI state; not source/player/preview clocks.
use super::I64;
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InspectionView {
    pub playhead: I64,
    // No default: missing is malformed, while present null is explicit no range.
    #[serde(deserialize_with = "required_range")]
    pub range: Option<InspectionRange>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InspectionRange {
    pub start: I64,
    pub end: I64,
}

fn required_range<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<InspectionRange>, D::Error> {
    Option::<InspectionRange>::deserialize(deserializer)
}

#[cfg(test)]
#[path = "view/tests.rs"]
mod tests;
