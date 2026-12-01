//! Complete saved behavior rows through an independent bounded read page.
use super::{ClipBehaviorInfo, DocumentRef, U64};
use serde::{Deserialize, Deserializer, Serialize};

fn required_offset<'de, D: Deserializer<'de>>(d: D) -> Result<Option<U64>, D::Error> {
    Option::<U64>::deserialize(d)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipBehaviorsInspection {
    pub document: DocumentRef,
    pub clip: U64,
    pub total_count: U64,
    pub rows: Vec<ClipBehaviorInfo>,
    #[serde(deserialize_with = "required_offset")]
    pub next_offset: Option<U64>,
}
