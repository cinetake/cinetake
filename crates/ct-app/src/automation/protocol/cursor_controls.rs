//! Raw saved cursor scalars only; no recorded path, data readiness or permission.
use super::ClipPoseValue;
use serde::{Deserialize, Deserializer, Serialize};
fn required<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<ClipPoseValue>, D::Error> {
    Option::<ClipPoseValue>::deserialize(deserializer)
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipCursorControls {
    pub hidden: bool,
    #[serde(deserialize_with = "required")]
    pub scale: Option<ClipPoseValue>,
    #[serde(deserialize_with = "required")]
    pub smoothing: Option<ClipPoseValue>,
}
impl ClipCursorControls {
    pub(in crate::automation) fn from_saved(
        cursor: &ct_model::cursor_effects::CursorEffects,
    ) -> Self {
        Self {
            hidden: cursor.hidden,
            scale: ClipPoseValue::from_saved(cursor.scale),
            smoothing: ClipPoseValue::from_saved(cursor.smoothing),
        }
    }
}
pub(in crate::automation) fn valid_cursor_scale(value: u64) -> bool {
    (250_000..=4_000_000).contains(&value)
}
pub(in crate::automation) fn valid_cursor_smoothing(value: u64) -> bool {
    value <= 1_000_000
}
