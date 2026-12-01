//! Persisted display duration for a signed waveform annotation.
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u16", into = "u16")]
pub enum WaveformDisplayWindow {
    QuarterSecond,
    HalfSecond,
    #[default]
    OneSecond,
}

impl WaveformDisplayWindow {
    pub const ALL: [Self; 3] = [Self::QuarterSecond, Self::HalfSecond, Self::OneSecond];

    pub const fn millis(self) -> u16 {
        match self {
            Self::QuarterSecond => 250,
            Self::HalfSecond => 500,
            Self::OneSecond => 1000,
        }
    }

    pub fn is_default(&self) -> bool {
        *self == Self::OneSecond
    }
}

impl From<WaveformDisplayWindow> for u16 {
    fn from(value: WaveformDisplayWindow) -> Self {
        value.millis()
    }
}

impl TryFrom<u16> for WaveformDisplayWindow {
    type Error = &'static str;

    fn try_from(value: u16) -> Result<Self, Self::Error> {
        match value {
            250 => Ok(Self::QuarterSecond),
            500 => Ok(Self::HalfSecond),
            1000 => Ok(Self::OneSecond),
            _ => Err("waveform display window must be 250, 500 or 1000 milliseconds"),
        }
    }
}
