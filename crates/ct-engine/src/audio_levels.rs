//! Canonical audio summaries, independent of playback devices and video fps.
//!
//! Each instance owns one immutable project snapshot and analysis source. Sources must stay
//! unchanged for its lifetime; replacing the snapshot or sources requires a new
//! instance. Its private loudness cache also belongs to recursive group
//! measurements; an explicitly fresh evaluator does not reuse earlier gains.
//!
//! Work is synchronous and belongs on a worker, not the UI. Native decoding and
//! synchronous loudness measurement retain the mixer's cancellation limitations.
//! Source errors retain its existing logged-silence behavior; this API reports
//! neither capture health nor successful decoding of every source.

use std::sync::Arc;

use ct_model::{Project, Time};

mod cache;
mod envelope;
pub mod scopes;
mod source;
mod spectrum;
mod visuals;
pub use envelope::{AnalysisConfig, EnvelopeWindow, PayloadMode, StereoEnvelope};
pub use source::AnalysisSource;
use source::SourceMixer;
pub(crate) use spectrum::{FIRST_SPECTRUM_BUCKET, SpectrumBucket};
pub use spectrum::{SpectrumBands, SpectrumSnapshot};
pub use visuals::{AudioFrame, VisualRequest, VisualSignals};
pub mod worker;
use cache::Cache;

pub const SAMPLE_RATE: u32 = 48_000;
pub const BUCKET_FRAMES: usize = 480;
/// Maximum requested capacity for cached audio payload, not total mixer/job memory.
pub const MAX_CACHE_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_BUCKETS: usize = MAX_CACHE_BYTES / std::mem::size_of::<StereoPeak>();
pub const MAX_ENVELOPE_BUCKETS: usize = MAX_CACHE_BYTES / std::mem::size_of::<StereoEnvelope>();
pub const MAX_SPECTRUM_BUCKETS: usize = MAX_CACHE_BYTES / std::mem::size_of::<SpectrumBucket>();
pub const WINDOW_BUCKETS: usize = 100;

/// Absolute linear peak of the left and right mixed channels, without dB mapping.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct StereoPeak(pub [f32; 2]);

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LevelError {
    #[error("audio level evaluation was interrupted; create a new evaluator to retry")]
    Interrupted,
    #[error("audio level cache budget exceeds the hard limit")]
    InvalidBudget,
    #[error("audio level request needs {requested} buckets, exceeding its limit {limit}")]
    CacheLimit { requested: u64, limit: usize },
    #[error("could not reserve audio level cache storage")]
    Allocation,
    #[error("audio level evaluation received a non-finite mixed sample")]
    NonFiniteSamples,
    #[error("audio waveform data is unavailable in peak-only mode")]
    WaveformUnavailable,
    #[error("audio spectrum data is unavailable in this payload mode")]
    SpectrumUnavailable,
    #[error(transparent)]
    Source(crate::mixer::TrackBusError),
}

/// Sequential, zero-origin mix history with reusable completed 10-ms audio buckets.
pub struct LevelEvaluator {
    cache: Cache,
    mixer: SourceMixer,
}

impl LevelEvaluator {
    /// A zero budget allows only times before the first complete bucket.
    pub fn new(project: Arc<Project>, max_buckets: usize) -> Result<Self, LevelError> {
        Self::with_config(
            project,
            AnalysisConfig {
                mode: PayloadMode::Peaks,
                max_buckets,
            },
        )
    }

    /// Selects the payload mode and validates its byte budget before mixer creation.
    pub fn with_config(project: Arc<Project>, config: AnalysisConfig) -> Result<Self, LevelError> {
        Self::with_source(project, AnalysisSource::Composition, config)
    }

    /// Observes one immutable source through the same zero-origin canonical cache.
    /// Track observations retain sidechains, but exclude master limiting and clicks.
    pub fn with_source(
        project: Arc<Project>,
        source: AnalysisSource,
        config: AnalysisConfig,
    ) -> Result<Self, LevelError> {
        let cache = Cache::with_config(config)?;
        let mixer = SourceMixer::new(project, source)?;
        Ok(Self { cache, mixer })
    }

    /// The latest complete bucket ending at or before `at`; before 10 ms is silence.
    /// Requests beyond the budget fail before decoding or allocating for the request.
    /// Render errors are terminal, including after a partially processed mixer block:
    /// only `cached*` reads remain available. Retry with a fresh evaluator from zero.
    pub fn evaluate(
        &mut self,
        at: Time,
        interrupted: impl Fn() -> bool,
    ) -> Result<StereoPeak, LevelError> {
        let mixer = &mut self.mixer;
        self.cache
            .evaluate(at, &interrupted, |position, output, stop| {
                mixer.render_interruptible(position, output, stop)
            })
    }

    /// Reads only completed buckets, including after terminal interruption.
    pub fn cached(&self, at: Time) -> Option<StereoPeak> {
        self.cache.cached(at)
    }

    /// Signed data exists in waveform-capable modes, even before the first bucket.
    pub fn cached_envelope(&self, at: Time) -> Option<StereoEnvelope> {
        self.cache.cached_envelope(at)
    }

    /// The latest complete one-second window, padded with leading known silence.
    /// A terminal evaluator still permits reads of wholly committed windows.
    pub fn cached_window(&self, at: Time) -> Option<EnvelopeWindow> {
        self.cache.cached_window(at)
    }

    /// Advances the same canonical mixer; no samples or future buckets are guessed.
    /// Peak-only mode returns WaveformUnavailable without work or state mutation.
    pub fn evaluate_window(
        &mut self,
        at: Time,
        interrupted: impl Fn() -> bool,
    ) -> Result<EnvelopeWindow, LevelError> {
        let mixer = &mut self.mixer;
        self.cache
            .evaluate_window(at, &interrupted, |position, output, stop| {
                mixer.render_interruptible(position, output, stop)
            })
    }

    /// A coherent signed history and latest spectrum, from completed buckets only.
    /// Known startup has `bands: None`; an uncomputed window returns outer `None`.
    pub fn cached_spectrum(&self, at: Time) -> Option<SpectrumSnapshot> {
        self.cache.cached_spectrum(at)
    }

    /// Advances the same canonical mixer and opt-in FFT. Other payload modes fail
    /// before mixing, including requests before the first complete bucket.
    pub fn evaluate_spectrum(
        &mut self,
        at: Time,
        interrupted: impl Fn() -> bool,
    ) -> Result<SpectrumSnapshot, LevelError> {
        let mixer = &mut self.mixer;
        self.cache
            .evaluate_spectrum(at, &interrupted, |position, output, stop| {
                mixer.render_interruptible(position, output, stop)
            })
    }

    /// Worker payload: startup buckets retain real envelopes with zero band codes.
    pub(crate) fn cached_spectrum_bucket(&self, at: Time) -> Option<SpectrumBucket> {
        self.cache.cached_spectrum_bucket(at)
    }

    pub fn completed_buckets(&self) -> usize {
        self.cache.completed_buckets()
    }

    pub fn is_interrupted(&self) -> bool {
        self.cache.is_interrupted()
    }
}

/// Copy one coherent engine window into the lower-level renderer representation.
/// No normalization or peak mirroring occurs here; ct-draw clips only for display.
pub fn render_window(window: &EnvelopeWindow) -> ct_draw::WaveformWindow {
    window.map(|bucket| ct_draw::WaveformBucket {
        min: bucket.min,
        max: bucket.max,
    })
}

/// Convert retained visual codes once; these are display heights, not amplitudes.
pub fn render_spectrum(bands: &SpectrumBands) -> ct_draw::SpectrumDisplay {
    bands.normalized()
}
