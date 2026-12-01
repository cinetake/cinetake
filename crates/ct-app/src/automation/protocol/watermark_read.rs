//! Raw root watermark metadata; resource paths and readiness are never exposed.
use super::{ClipPoseValue, WatermarkAnchor};
use serde::{Deserialize, Deserializer, Serialize};

fn required_scalar<'de, D: Deserializer<'de>>(d: D) -> Result<Option<ClipPoseValue>, D::Error> {
    Option::<ClipPoseValue>::deserialize(d)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WatermarkInfo {
    None {},
    Saved {
        enabled: bool,
        anchor: WatermarkAnchor,
        #[serde(deserialize_with = "required_scalar")]
        size: Option<ClipPoseValue>,
        #[serde(deserialize_with = "required_scalar")]
        opacity: Option<ClipPoseValue>,
        #[serde(deserialize_with = "required_scalar")]
        margin: Option<ClipPoseValue>,
        path_present: bool,
    },
}

impl WatermarkInfo {
    pub(in crate::automation) fn from_saved(saved: Option<&ct_model::project::Watermark>) -> Self {
        match saved {
            None => Self::None {},
            Some(saved) => Self::Saved {
                enabled: saved.enabled,
                anchor: saved.anchor.into(),
                size: ClipPoseValue::from_saved(saved.size),
                opacity: ClipPoseValue::from_saved(saved.opacity),
                margin: ClipPoseValue::from_saved(saved.margin),
                // Only saved string presence; no trim, path output or filesystem work.
                path_present: !saved.path.as_os_str().is_empty(),
            },
        }
    }
}

#[cfg(test)]
#[path = "watermark_read/tests.rs"]
mod tests;
