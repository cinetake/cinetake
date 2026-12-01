//! A clip can take its coverage from another track or an imported picture/video.

use crate::{MediaId, TrackId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatteSource {
    Track(TrackId),
    Media(MediaId),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatteMode {
    #[default]
    Alpha,
    AlphaInverted,
    Luma,
    LumaInverted,
}

impl MatteMode {
    pub const ALL: [Self; 4] = [
        Self::Alpha,
        Self::AlphaInverted,
        Self::Luma,
        Self::LumaInverted,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Alpha => "matte-alpha",
            Self::AlphaInverted => "matte-alpha-inverted",
            Self::Luma => "matte-luma",
            Self::LumaInverted => "matte-luma-inverted",
        }
    }
}

/// Track sources use their timeline placement (also when hidden). Media sources
/// fit the canvas and use the receiving clip's source clock, including its speed.
/// A missing source has zero coverage; inversion then gives full coverage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Matte {
    pub source: MatteSource,
    pub mode: MatteMode,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Project, VisualEffects};

    #[test]
    fn optional_matte_roundtrips_without_changing_old_effects() {
        assert_eq!(
            serde_json::to_string(&VisualEffects::default()).unwrap(),
            "{}"
        );
        for mode in MatteMode::ALL {
            for source in [
                MatteSource::Track(TrackId(8)),
                MatteSource::Media(MediaId(9)),
            ] {
                let fx = VisualEffects {
                    matte: Some(Matte { source, mode }),
                    ..Default::default()
                };
                let json = serde_json::to_string(&fx).unwrap();
                assert_eq!(serde_json::from_str::<VisualEffects>(&json).unwrap(), fx);
            }
        }
        assert_eq!(Project::default().required_version(), 1);
    }
}
