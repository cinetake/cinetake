//! Bounded raw color parameter observations, without package/render admission.
use super::{ClipPoseValue, U64};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipColorEffectInfo {
    None {},
    Parameters {
        enabled: bool,
        declared_count: U64,
        value_count: U64,
        items: Vec<ClipColorParameterInfo>,
        items_truncated: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipColorParameterInfo {
    pub index: U64,
    pub id: ClipEffectText,
    pub label: ClipEffectText,
    pub range: ClipEffectRange,
    pub value: ClipEffectValue,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipEffectText {
    pub text: String,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipEffectRange {
    Finite {
        min: ClipPoseValue,
        default: ClipPoseValue,
        max: ClipPoseValue,
    },
    Invalid {},
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipEffectValue {
    Finite { value: ClipPoseValue },
    Missing {},
    Invalid {},
}
