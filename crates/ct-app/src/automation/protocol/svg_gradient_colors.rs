//! Raw saved SVG gradient stop bytes and narrowly addressed color edits.
use super::{DocumentRef, Edit, U64};
use serde::{Deserialize, Deserializer, Serialize};

fn required_nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    Option::<T>::deserialize(d)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SvgGradientStopInfo {
    pub stop_index: U64,
    pub original: [u8; 4],
    #[serde(deserialize_with = "required_nullable")]
    pub override_color: Option<[u8; 4]>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SvgGradientStopsInspection {
    pub document: DocumentRef,
    pub clip: U64,
    pub shape_index: U64,
    pub stroke: bool,
    pub total_count: U64,
    pub stops: Vec<SvgGradientStopInfo>,
    #[serde(deserialize_with = "required_nullable")]
    pub next_offset: Option<U64>,
}

pub(super) fn valid_edit(edit: &Edit) -> bool {
    match edit {
        Edit::SetSvgGradientStopColor { clip, color, .. } => clip.0 > 0 && color[3] == 255,
        Edit::ResetSvgGradientStopColor { clip, .. } => clip.0 > 0,
        _ => true,
    }
}
