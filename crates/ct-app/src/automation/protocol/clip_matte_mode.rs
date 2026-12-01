//! Shared strict saved coverage modes, without changing renderer semantics.
use ct_model::matte::MatteMode;
use serde::{Deserialize, Deserializer, Serialize, de};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipMatteMode {
    Alpha,
    AlphaInverted,
    Luma,
    LumaInverted,
}
impl<'de> Deserialize<'de> for ClipMatteMode {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match String::deserialize(d)?.as_str() {
            "alpha" => Ok(Self::Alpha),
            "alpha_inverted" => Ok(Self::AlphaInverted),
            "luma" => Ok(Self::Luma),
            "luma_inverted" => Ok(Self::LumaInverted),
            value => Err(de::Error::unknown_variant(
                value,
                &["alpha", "alpha_inverted", "luma", "luma_inverted"],
            )),
        }
    }
}
impl From<MatteMode> for ClipMatteMode {
    fn from(value: MatteMode) -> Self {
        match value {
            MatteMode::Alpha => Self::Alpha,
            MatteMode::AlphaInverted => Self::AlphaInverted,
            MatteMode::Luma => Self::Luma,
            MatteMode::LumaInverted => Self::LumaInverted,
        }
    }
}
impl From<ClipMatteMode> for MatteMode {
    fn from(value: ClipMatteMode) -> Self {
        match value {
            ClipMatteMode::Alpha => Self::Alpha,
            ClipMatteMode::AlphaInverted => Self::AlphaInverted,
            ClipMatteMode::Luma => Self::Luma,
            ClipMatteMode::LumaInverted => Self::LumaInverted,
        }
    }
}
