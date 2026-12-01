//! Literal per-corner pages, separate from the fixed six-channel key API.
use super::{ClipPoseValue, DocumentRef, I64, TransitionEasing, U64};
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipCornerKeyInfo {
    pub time: I64,
    pub value: [Option<ClipPoseValue>; 2],
    pub easing: TransitionEasing,
}
fn required_offset<'de, D: Deserializer<'de>>(d: D) -> Result<Option<U64>, D::Error> {
    Option::<U64>::deserialize(d)
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipCornerKeysInspection {
    pub document: DocumentRef,
    pub clip: U64,
    /// Stored point index: 0 top-left, 1 top-right, 2 bottom-right, 3 bottom-left.
    pub corner_index: U64,
    pub key_count: U64,
    pub base_value: [Option<ClipPoseValue>; 2],
    pub keys: Vec<ClipCornerKeyInfo>,
    #[serde(deserialize_with = "required_offset")]
    pub next_offset: Option<U64>,
}
#[cfg(test)]
#[path = "corner_keys_page/tests.rs"]
mod tests;
