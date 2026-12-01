//! Only the missing raw selection metadata; existing clip IDs are not duplicated.
use super::U64;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelectionInfo {
    /// Total raw UI clip-list length, including duplicates or dangling IDs.
    pub clip_count: U64,
    pub caption: SelectionCaption,
}

/// Required nullable raw selected caption ID. Zero is distinct from null.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SelectionCaption {
    None,
    Id(U64),
}
