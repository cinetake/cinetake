//! Raw saved visual click feedback; no sound, cursor-data or render admission.
use super::ClipPoseValue;
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipCursorClickStyle {
    Rings,
    Target,
}
impl<'de> Deserialize<'de> for ClipCursorClickStyle {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match String::deserialize(deserializer)?.as_str() {
            "rings" => Ok(Self::Rings),
            "target" => Ok(Self::Target),
            _ => Err(serde::de::Error::custom(
                "click_style must be rings or target",
            )),
        }
    }
}
impl ClipCursorClickStyle {
    pub(in crate::automation) fn to_model(self) -> ct_model::cursor_effects::ClickStyle {
        match self {
            Self::Rings => ct_model::cursor_effects::ClickStyle::Rings,
            Self::Target => ct_model::cursor_effects::ClickStyle::Target,
        }
    }
    fn from_model(style: ct_model::cursor_effects::ClickStyle) -> Self {
        match style {
            ct_model::cursor_effects::ClickStyle::Rings => Self::Rings,
            ct_model::cursor_effects::ClickStyle::Target => Self::Target,
        }
    }
}
fn required<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<ClipPoseValue>, D::Error> {
    Option::<ClipPoseValue>::deserialize(deserializer)
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipCursorClickFeedback {
    None {},
    Saved {
        style: ClipCursorClickStyle,
        left_color: [u8; 4],
        right_color: [u8; 4],
        #[serde(deserialize_with = "required")]
        radius: Option<ClipPoseValue>,
        #[serde(deserialize_with = "required")]
        duration: Option<ClipPoseValue>,
    },
}
impl ClipCursorClickFeedback {
    pub(in crate::automation) fn from_saved(
        cursor: &ct_model::cursor_effects::CursorEffects,
    ) -> Self {
        match cursor.clicks {
            None => Self::None {},
            Some(value) => Self::Saved {
                style: ClipCursorClickStyle::from_model(value.style),
                left_color: value.left,
                right_color: value.right,
                radius: ClipPoseValue::from_saved(value.radius),
                duration: ClipPoseValue::from_saved(value.duration),
            },
        }
    }
}
pub(in crate::automation) fn valid_cursor_click_radius(radius: u64) -> bool {
    (10_000..=150_000).contains(&radius)
}
