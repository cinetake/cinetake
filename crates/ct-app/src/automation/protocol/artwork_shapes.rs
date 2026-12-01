//! Bounded raw stored paint defaults, without geometry or animated sampling.
use super::{DocumentRef, U64};
use serde::{Deserialize, Deserializer, Serialize};

fn required_nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    Option::<T>::deserialize(d)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArtworkPaintInfo {
    pub original: [u8; 4],
    #[serde(deserialize_with = "required_nullable")]
    pub override_color: Option<[u8; 4]>,
    /// Literal presence of a saved gradient index; its target is not inspected.
    pub has_gradient: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArtworkShapeInfo {
    pub shape_index: U64,
    #[serde(deserialize_with = "required_nullable")]
    pub fill: Option<ArtworkPaintInfo>,
    #[serde(deserialize_with = "required_nullable")]
    pub stroke: Option<ArtworkPaintInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArtworkShapesInspection {
    pub document: DocumentRef,
    pub clip: U64,
    pub layer_count: U64,
    pub layer_index: U64,
    pub shape_count: U64,
    pub shapes: Vec<ArtworkShapeInfo>,
    #[serde(deserialize_with = "required_nullable")]
    pub next_offset: Option<U64>,
}
