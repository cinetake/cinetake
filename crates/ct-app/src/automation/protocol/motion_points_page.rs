//! Indexed literal saved motion geometry, separate from progress and its summary.
use super::{ClipPoseValue, DocumentRef, U64};
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipMotionPointInfo {
    pub index: U64,
    /// Exact saved x/y pair; each nonfinite component is independently null.
    pub point: [Option<ClipPoseValue>; 2],
}

fn required_offset<'de, D: Deserializer<'de>>(d: D) -> Result<Option<U64>, D::Error> {
    Option::<U64>::deserialize(d)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipMotionPointsInspection {
    pub document: DocumentRef,
    pub clip: U64,
    pub total_count: U64,
    pub points: Vec<ClipMotionPointInfo>,
    #[serde(deserialize_with = "required_offset")]
    pub next_offset: Option<U64>,
}

#[cfg(test)]
#[path = "motion_points_page/tests.rs"]
mod tests;
