//! Raw containing-clip matte slot; referenced identities are never followed.
use super::{ClipMatteMode, U64};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipMatteInfo {
    None {},
    Track { track: U64, mode: ClipMatteMode },
    Media { media: U64, mode: ClipMatteMode },
}

impl ClipMatteInfo {
    pub(in crate::automation) fn from_saved(saved: Option<ct_model::matte::Matte>) -> Self {
        use ct_model::matte::{Matte, MatteSource};
        match saved {
            None => Self::None {},
            Some(Matte {
                source: MatteSource::Track(track),
                mode,
            }) => Self::Track {
                track: U64(track.0),
                mode: mode.into(),
            },
            Some(Matte {
                source: MatteSource::Media(media),
                mode,
            }) => Self::Media {
                media: U64(media.0),
                mode: mode.into(),
            },
        }
    }
}

#[cfg(test)]
#[path = "clip_matte/tests.rs"]
mod tests;
