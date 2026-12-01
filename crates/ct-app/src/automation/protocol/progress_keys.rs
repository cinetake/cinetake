//! Literal keys of one explicitly addressed saved behavior/path progress channel.
use super::{ClipPoseValue, DocumentRef, I64, TransitionEasing, U64};
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipProgressTarget {
    Behavior { index: U64 },
    MotionPath {},
}

fn required_nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    Option::<T>::deserialize(d)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipProgressKeyInfo {
    /// Absolute index in the addressed progress channel's saved key vector.
    pub index: U64,
    pub time: I64,
    #[serde(deserialize_with = "required_nullable")]
    pub value: Option<ClipPoseValue>,
    pub easing: TransitionEasing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipProgressKeysInspection {
    pub document: DocumentRef,
    pub clip: U64,
    pub target: ClipProgressTarget,
    pub total_count: U64,
    #[serde(deserialize_with = "required_nullable")]
    pub base_value: Option<ClipPoseValue>,
    pub keys: Vec<ClipProgressKeyInfo>,
    #[serde(deserialize_with = "required_nullable")]
    pub next_offset: Option<U64>,
}
