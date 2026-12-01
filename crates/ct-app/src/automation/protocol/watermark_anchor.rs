//! Shared exact five-position watermark anchor strings for state writes/readback.
use ct_model::project::Anchor;
use serde::{Deserialize, Deserializer, Serialize, de};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WatermarkAnchor {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Center,
}
impl<'de> Deserialize<'de> for WatermarkAnchor {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match String::deserialize(d)?.as_str() {
            "top_left" => Ok(Self::TopLeft),
            "top_right" => Ok(Self::TopRight),
            "bottom_left" => Ok(Self::BottomLeft),
            "bottom_right" => Ok(Self::BottomRight),
            "center" => Ok(Self::Center),
            value => Err(de::Error::unknown_variant(
                value,
                &[
                    "top_left",
                    "top_right",
                    "bottom_left",
                    "bottom_right",
                    "center",
                ],
            )),
        }
    }
}
impl From<Anchor> for WatermarkAnchor {
    fn from(value: Anchor) -> Self {
        match value {
            Anchor::TopLeft => Self::TopLeft,
            Anchor::TopRight => Self::TopRight,
            Anchor::BottomLeft => Self::BottomLeft,
            Anchor::BottomRight => Self::BottomRight,
            Anchor::Center => Self::Center,
        }
    }
}
impl From<WatermarkAnchor> for Anchor {
    fn from(value: WatermarkAnchor) -> Self {
        match value {
            WatermarkAnchor::TopLeft => Self::TopLeft,
            WatermarkAnchor::TopRight => Self::TopRight,
            WatermarkAnchor::BottomLeft => Self::BottomLeft,
            WatermarkAnchor::BottomRight => Self::BottomRight,
            WatermarkAnchor::Center => Self::Center,
        }
    }
}
