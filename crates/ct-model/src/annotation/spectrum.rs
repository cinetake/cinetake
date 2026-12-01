//! Persisted spectrum geometry, independent of runtime analysis payloads.
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub enum SpectrumBandCount {
    Eight,
    Sixteen,
    #[default]
    ThirtyTwo,
}

impl SpectrumBandCount {
    pub const ALL: [Self; 3] = [Self::Eight, Self::Sixteen, Self::ThirtyTwo];

    pub fn count(self) -> usize {
        match self {
            Self::Eight => 8,
            Self::Sixteen => 16,
            Self::ThirtyTwo => 32,
        }
    }

    pub fn is_default(&self) -> bool {
        *self == Self::ThirtyTwo
    }
}

impl From<SpectrumBandCount> for u8 {
    fn from(value: SpectrumBandCount) -> Self {
        value.count() as Self
    }
}

impl TryFrom<u8> for SpectrumBandCount {
    type Error = &'static str;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            8 => Ok(Self::Eight),
            16 => Ok(Self::Sixteen),
            32 => Ok(Self::ThirtyTwo),
            _ => Err("spectrum band count must be 8, 16 or 32"),
        }
    }
}

/// How a spectrum annotation draws the shared runtime analysis. Every style reads the
/// same canonical 32 bands, display band count and audio source; only the geometry
/// inside the annotation box differs.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpectrumStyle {
    /// Two frequency-ordered lanes of vertical bars, left channel above right.
    #[default]
    Bars,
    /// Bars around a centered circle that fits the box: the left channel on the
    /// left half, the right channel mirrored on the right half, low frequencies at
    /// the top and high frequencies at the bottom. The orientation is fixed.
    Radial {
        #[serde(default)]
        inner_radius: SpectrumInnerRadius,
    },
    /// A smooth line through the band levels of each stereo lane, optionally with
    /// the area below it filled.
    Line {
        #[serde(default)]
        fill: bool,
    },
}

impl SpectrumStyle {
    /// Radial bars with the default ring.
    pub const RADIAL: Self = Self::Radial {
        inner_radius: SpectrumInnerRadius::Half,
    };
    /// A filled line.
    pub const LINE: Self = Self::Line { fill: true };
    /// One entry per style, with that style's default options.
    pub const CHOICES: [Self; 3] = [Self::Bars, Self::RADIAL, Self::LINE];

    pub fn is_default(&self) -> bool {
        *self == Self::Bars
    }

    /// Whether both values are the same style, whatever their options.
    pub fn same_style(self, other: Self) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }

    /// Stable lower-case name of the style (without its options).
    pub fn id(self) -> &'static str {
        match self {
            Self::Bars => "bars",
            Self::Radial { .. } => "radial",
            Self::Line { .. } => "line",
        }
    }
}

/// Hollow center of a radial spectrum as a share of the circle's radius.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub enum SpectrumInnerRadius {
    /// Bars start at the center.
    Zero,
    Quarter,
    #[default]
    Half,
    ThreeQuarters,
}

impl SpectrumInnerRadius {
    pub const ALL: [Self; 4] = [Self::Zero, Self::Quarter, Self::Half, Self::ThreeQuarters];

    pub const fn percent(self) -> u8 {
        match self {
            Self::Zero => 0,
            Self::Quarter => 25,
            Self::Half => 50,
            Self::ThreeQuarters => 75,
        }
    }

    /// Inner radius divided by the outer radius.
    pub fn fraction(self) -> f32 {
        f32::from(self.percent()) / 100.0
    }
}

impl From<SpectrumInnerRadius> for u8 {
    fn from(value: SpectrumInnerRadius) -> Self {
        value.percent()
    }
}

impl TryFrom<u8> for SpectrumInnerRadius {
    type Error = &'static str;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Zero),
            25 => Ok(Self::Quarter),
            50 => Ok(Self::Half),
            75 => Ok(Self::ThreeQuarters),
            _ => Err("spectrum inner radius must be 0, 25, 50 or 75 percent"),
        }
    }
}
