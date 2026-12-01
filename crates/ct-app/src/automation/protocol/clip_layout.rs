//! Raw containing-clip recipe metadata, never a source/effective-layout report.
use super::{I64, U64};
use serde::{Deserialize, Deserializer, Serialize, de};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipLayoutInfo {
    None {},
    Recipe {
        role: LayoutRole,
        local_start: I64,
        duration: I64,
        segment_count: U64,
    },
}

/// Strict lowercase strings, without map-style unit-enum coercion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LayoutRole {
    Screen,
    Camera,
}

impl<'de> Deserialize<'de> for LayoutRole {
    fn deserialize<D: Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        match String::deserialize(de)?.as_str() {
            "screen" => Ok(Self::Screen),
            "camera" => Ok(Self::Camera),
            role => Err(de::Error::unknown_variant(role, &["screen", "camera"])),
        }
    }
}
