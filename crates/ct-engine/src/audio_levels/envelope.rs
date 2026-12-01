//! Runtime-only signed audio summaries and explicit payload budgets.

use super::{
    LevelError, MAX_BUCKETS, MAX_ENVELOPE_BUCKETS, MAX_SPECTRUM_BUCKETS, StereoPeak, WINDOW_BUCKETS,
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum PayloadMode {
    #[default]
    Peaks,
    Waveform,
    Spectrum,
}

impl PayloadMode {
    /// Bytes of retained canonical payload per completed bucket (not total RSS).
    pub const fn bucket_bytes(self) -> usize {
        match self {
            Self::Peaks => std::mem::size_of::<StereoPeak>(),
            Self::Waveform => std::mem::size_of::<StereoEnvelope>(),
            Self::Spectrum => std::mem::size_of::<super::SpectrumBucket>(),
        }
    }

    pub const fn supports_waveform(self) -> bool {
        matches!(self, Self::Waveform | Self::Spectrum)
    }

    pub const fn max_buckets(self) -> usize {
        match self {
            Self::Peaks => MAX_BUCKETS,
            Self::Waveform => MAX_ENVELOPE_BUCKETS,
            Self::Spectrum => MAX_SPECTRUM_BUCKETS,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnalysisConfig {
    pub mode: PayloadMode,
    pub max_buckets: usize,
}

impl Default for AnalysisConfig {
    fn default() -> Self {
        Self {
            mode: PayloadMode::Peaks,
            max_buckets: MAX_BUCKETS,
        }
    }
}

impl AnalysisConfig {
    /// Validates the requested bucket count without allocating payload or mixers.
    pub fn validate(self) -> Result<(), LevelError> {
        if self.max_buckets > self.mode.max_buckets() {
            Err(LevelError::InvalidBudget)
        } else {
            Ok(())
        }
    }
}

/// Signed minima/maxima of one complete stereo bucket, before display mapping.
/// Canonical producers reject non-finite samples; no zero crossing is invented.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct StereoEnvelope {
    pub min: [f32; 2],
    pub max: [f32; 2],
}

impl StereoEnvelope {
    pub fn peak(self) -> StereoPeak {
        StereoPeak(std::array::from_fn(|channel| {
            self.min[channel].abs().max(self.max[channel].abs())
        }))
    }
}

/// Oldest to newest complete bucket, with leading silence before project origin.
pub type EnvelopeWindow = [StereoEnvelope; WINDOW_BUCKETS];
