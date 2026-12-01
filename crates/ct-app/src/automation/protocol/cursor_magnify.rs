//! Raw optional cursor magnifier; no cursor-data or render admission.
use super::ClipPoseValue;
use serde::{Deserialize, Deserializer, Serialize};
pub(in crate::automation) fn valid_cursor_magnify(radius: u64, zoom: u64) -> bool {
    (20_000..=400_000).contains(&radius) && (1_200_000..=6_000_000).contains(&zoom)
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipCursorMagnify {
    None {},
    Saved {
        #[serde(deserialize_with = "required_scalar")]
        radius: Option<ClipPoseValue>,
        #[serde(deserialize_with = "required_scalar")]
        zoom: Option<ClipPoseValue>,
    },
}
fn required_scalar<'de, D: Deserializer<'de>>(d: D) -> Result<Option<ClipPoseValue>, D::Error> {
    Option::<ClipPoseValue>::deserialize(d)
}
impl ClipCursorMagnify {
    pub(in crate::automation) fn from_saved(
        cursor: &ct_model::cursor_effects::CursorEffects,
    ) -> Self {
        match cursor.magnify {
            None => Self::None {},
            Some(saved) => Self::Saved {
                radius: ClipPoseValue::from_saved(saved.radius),
                zoom: ClipPoseValue::from_saved(saved.zoom),
            },
        }
    }
}
#[cfg(test)]
#[path = "cursor_magnify/tests.rs"]
mod tests;
