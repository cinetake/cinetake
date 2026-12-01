//! Completed audio payload and the terminal render-failure boundary.

use ct_model::Time;

#[cfg(test)]
use super::MAX_BUCKETS;
use super::{
    AnalysisConfig, BUCKET_FRAMES, EnvelopeWindow, FIRST_SPECTRUM_BUCKET, LevelError, PayloadMode,
    SAMPLE_RATE, SpectrumBucket, SpectrumSnapshot, StereoEnvelope, StereoPeak, WINDOW_BUCKETS,
};

mod buckets;
use buckets::Buckets;

pub(super) struct Cache {
    buckets: Buckets,
    mode: PayloadMode,
    limit: usize,
    terminal: Option<LevelError>,
}

impl Cache {
    #[cfg(test)]
    pub(super) fn new(limit: usize) -> Result<Self, LevelError> {
        Self::with_config(AnalysisConfig {
            mode: PayloadMode::Peaks,
            max_buckets: limit,
        })
    }

    pub(super) fn with_config(config: AnalysisConfig) -> Result<Self, LevelError> {
        config.validate()?;
        Ok(Self {
            buckets: Buckets::new(config.mode),
            mode: config.mode,
            limit: config.max_buckets,
            terminal: None,
        })
    }

    pub(super) fn cached(&self, at: Time) -> Option<StereoPeak> {
        let count = bucket_count(at);
        if count == 0 {
            return Some(StereoPeak::default());
        }
        usize::try_from(count - 1)
            .ok()
            .and_then(|index| self.buckets.peak(index))
    }

    pub(super) fn cached_envelope(&self, at: Time) -> Option<StereoEnvelope> {
        if !self.mode.supports_waveform() {
            return None;
        }
        let count = bucket_count(at);
        if count == 0 {
            return Some(StereoEnvelope::default());
        }
        usize::try_from(count - 1)
            .ok()
            .and_then(|index| self.buckets.envelope(index))
    }

    pub(super) fn cached_window(&self, at: Time) -> Option<EnvelopeWindow> {
        if !self.mode.supports_waveform() {
            return None;
        }
        let count = usize::try_from(bucket_count(at)).ok()?;
        if count > self.buckets.len() {
            return None;
        }
        let mut window = [StereoEnvelope::default(); WINDOW_BUCKETS];
        let start = count.saturating_sub(WINDOW_BUCKETS);
        let padding = WINDOW_BUCKETS - (count - start);
        for (destination, index) in window[padding..].iter_mut().zip(start..count) {
            *destination = self.buckets.envelope(index)?;
        }
        Some(window)
    }

    pub(super) fn evaluate_window(
        &mut self,
        at: Time,
        interrupted: &dyn Fn() -> bool,
        render: impl FnMut(Time, &mut [f32], &dyn Fn() -> bool) -> Result<(), LevelError>,
    ) -> Result<EnvelopeWindow, LevelError> {
        if !self.mode.supports_waveform() {
            return Err(LevelError::WaveformUnavailable);
        }
        self.evaluate(at, interrupted, render)?;
        Ok(self
            .cached_window(at)
            .expect("success commits the requested bucket"))
    }

    pub(super) fn cached_spectrum_bucket(&self, at: Time) -> Option<SpectrumBucket> {
        if self.mode != PayloadMode::Spectrum {
            return None;
        }
        let count = bucket_count(at);
        if count == 0 {
            return Some(SpectrumBucket::default());
        }
        usize::try_from(count - 1)
            .ok()
            .and_then(|index| self.buckets.spectrum(index))
    }

    pub(super) fn cached_spectrum(&self, at: Time) -> Option<SpectrumSnapshot> {
        if self.mode != PayloadMode::Spectrum {
            return None;
        }
        let window = self.cached_window(at)?;
        let count = usize::try_from(bucket_count(at)).ok()?;
        let bands = if count < FIRST_SPECTRUM_BUCKET {
            None
        } else {
            Some(self.buckets.spectrum(count - 1)?.bands)
        };
        Some(SpectrumSnapshot { window, bands })
    }

    pub(super) fn evaluate_spectrum(
        &mut self,
        at: Time,
        interrupted: &dyn Fn() -> bool,
        render: impl FnMut(Time, &mut [f32], &dyn Fn() -> bool) -> Result<(), LevelError>,
    ) -> Result<SpectrumSnapshot, LevelError> {
        if self.mode != PayloadMode::Spectrum {
            return Err(LevelError::SpectrumUnavailable);
        }
        self.evaluate(at, interrupted, render)?;
        Ok(self
            .cached_spectrum(at)
            .expect("success commits the requested spectrum bucket"))
    }

    pub(super) fn completed_buckets(&self) -> usize {
        self.buckets.len()
    }

    pub(super) fn is_interrupted(&self) -> bool {
        self.terminal == Some(LevelError::Interrupted)
    }

    pub(super) fn evaluate(
        &mut self,
        at: Time,
        interrupted: &dyn Fn() -> bool,
        mut render: impl FnMut(Time, &mut [f32], &dyn Fn() -> bool) -> Result<(), LevelError>,
    ) -> Result<StereoPeak, LevelError> {
        if let Some(error) = self.terminal {
            return Err(error);
        }
        let requested = bucket_count(at);
        if requested > self.limit as u64 {
            return Err(LevelError::CacheLimit {
                requested,
                limit: self.limit,
            });
        }
        // The hard cap makes the following index/sample-position casts bounded.
        let requested = requested as usize;
        if interrupted() {
            return self.fail(LevelError::Interrupted);
        }
        if let Some(peak) = self.cached(at) {
            return Ok(peak);
        }
        let mut output = [0.0; BUCKET_FRAMES * 2];
        while self.buckets.len() < requested {
            if interrupted() {
                return self.fail(LevelError::Interrupted);
            }
            self.reserve_bucket()?;
            let position =
                Time::from_samples((self.buckets.len() * BUCKET_FRAMES) as i64, SAMPLE_RATE);
            output.fill(0.0);
            if let Err(error) = render(position, &mut output, interrupted) {
                // The mixer may already have reset every voice/effect. Never resume
                // it at the completed cache's end or publish any partial new bucket.
                return self.fail(error);
            }
            if interrupted() {
                return self.fail(LevelError::Interrupted);
            }
            if let Err(error) = self.buckets.push(&output) {
                return self.fail(error);
            }
        }
        Ok(self
            .buckets
            .peak(requested - 1)
            .expect("completed requested bucket"))
    }

    fn reserve_bucket(&mut self) -> Result<(), LevelError> {
        self.buckets.reserve(self.limit)
    }

    fn fail(&mut self, error: LevelError) -> Result<StereoPeak, LevelError> {
        self.terminal = Some(error);
        Err(error)
    }
}

pub(super) fn bucket_count(at: Time) -> u64 {
    at.to_samples(SAMPLE_RATE).max(0) as u64 / BUCKET_FRAMES as u64
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod envelope_tests;

#[cfg(test)]
mod spectrum_tests;

#[cfg(test)]
mod source_errors;
