//! Stored replacement metadata only; custom image paths are never returned.
use super::ClipPoseValue;
use ct_model::cursor_edit::{BuiltInCursor, CursorReplacement};
use serde::{Deserialize, Deserializer, Serialize, de};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CursorBuiltinShape {
    Arrow,
    Ring,
    Crosshair,
}
impl<'de> Deserialize<'de> for CursorBuiltinShape {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match String::deserialize(d)?.as_str() {
            "arrow" => Ok(Self::Arrow),
            "ring" => Ok(Self::Ring),
            "crosshair" => Ok(Self::Crosshair),
            value => Err(de::Error::unknown_variant(
                value,
                &["arrow", "ring", "crosshair"],
            )),
        }
    }
}
impl From<CursorBuiltinShape> for BuiltInCursor {
    fn from(value: CursorBuiltinShape) -> Self {
        match value {
            CursorBuiltinShape::Arrow => Self::Arrow,
            CursorBuiltinShape::Ring => Self::Ring,
            CursorBuiltinShape::Crosshair => Self::Crosshair,
        }
    }
}
impl From<BuiltInCursor> for CursorBuiltinShape {
    fn from(value: BuiltInCursor) -> Self {
        match value {
            BuiltInCursor::Arrow => Self::Arrow,
            BuiltInCursor::Ring => Self::Ring,
            BuiltInCursor::Crosshair => Self::Crosshair,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipCursorReplacement {
    None {},
    Builtin { shape: CursorBuiltinShape },
    Custom { hotspot: [Option<ClipPoseValue>; 2] },
}
impl ClipCursorReplacement {
    pub(in crate::automation) fn from_saved(value: Option<&CursorReplacement>) -> Self {
        match value {
            None => Self::None {},
            Some(CursorReplacement::BuiltIn(shape)) => Self::Builtin {
                shape: (*shape).into(),
            },
            Some(CursorReplacement::Custom { hotspot, .. }) => Self::Custom {
                hotspot: hotspot.map(ClipPoseValue::from_saved),
            },
        }
    }
}
