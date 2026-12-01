//! Bounded saved cursor decorations, independent from cursor-file availability.
use super::ClipPoseValue;
use serde::{Deserialize, Deserializer, Serialize};
fn required<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    Option::<T>::deserialize(deserializer)
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipCursorHighlight {
    pub color: [u8; 4],
    #[serde(deserialize_with = "required")]
    pub radius: Option<ClipPoseValue>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipCursorSpotlight {
    #[serde(deserialize_with = "required")]
    pub radius: Option<ClipPoseValue>,
    #[serde(deserialize_with = "required")]
    pub dim: Option<ClipPoseValue>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipCursorDecorations {
    #[serde(deserialize_with = "required")]
    pub highlight: Option<ClipCursorHighlight>,
    #[serde(deserialize_with = "required")]
    pub spotlight: Option<ClipCursorSpotlight>,
}
impl ClipCursorDecorations {
    pub(in crate::automation) fn from_saved(
        cursor: &ct_model::cursor_effects::CursorEffects,
    ) -> Self {
        Self {
            highlight: cursor.highlight.map(|value| ClipCursorHighlight {
                color: value.color,
                radius: ClipPoseValue::from_saved(value.radius),
            }),
            spotlight: cursor.spotlight.map(|value| ClipCursorSpotlight {
                radius: ClipPoseValue::from_saved(value.radius),
                dim: ClipPoseValue::from_saved(value.dim),
            }),
        }
    }
}
pub(in crate::automation) fn valid_cursor_highlight(radius: u64) -> bool {
    (8_000..=200_000).contains(&radius)
}
pub(in crate::automation) fn valid_cursor_spotlight(radius: u64, dim: u64) -> bool {
    (20_000..=600_000).contains(&radius) && dim <= 1_000_000
}
