//! Streaming silence candidates from known-complete interleaved stereo PCM.
//!
//! The caller supplies all timing in frames and must establish source completeness.
//! Emitted candidates are provisional until its whole analysis job succeeds: missing
//! or failed decoding must never be substituted with silence and accepted as evidence.

use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SilenceSettings {
    /// Inclusive quiet threshold in dBFS, between -120 and 0.
    pub threshold_db: f32,
    /// Fixed windows start at frame zero, independently of push chunk boundaries.
    pub window_frames: u32,
    pub minimum_frames: u64,
    pub keep_start_frames: u64,
    pub keep_end_frames: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SilenceSpan {
    /// Complete quiet run, before inward padding; half-open frame coordinates.
    pub quiet: Range<u64>,
    /// Nonempty proposed cut after retaining both ends of the quiet run.
    pub cut: Range<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SilenceError {
    #[error("silence threshold must be finite and within -120..=0 dBFS")]
    InvalidThreshold,
    #[error("silence window must contain at least one frame")]
    InvalidWindow,
    #[error("minimum silence must contain at least one frame")]
    InvalidMinimum,
    #[error("stereo PCM must contain an even number of samples")]
    OddSampleCount,
    #[error("silence analysis requires finite PCM samples")]
    NonFiniteSample,
    #[error("silence analysis frame position overflow")]
    PositionOverflow,
    #[error("silence analysis has already finished")]
    Finished,
}

/// Constant-memory detector. No samples or completed spans are retained.
#[derive(Debug)]
pub struct SilenceDetector {
    settings: SilenceSettings,
    threshold: f32,
    position: u64,
    window_len: u32,
    window_peak: f32,
    quiet_start: Option<u64>,
    finished: bool,
}

impl SilenceDetector {
    pub fn new(settings: SilenceSettings) -> Result<Self, SilenceError> {
        if !settings.threshold_db.is_finite() || !(-120.0..=0.0).contains(&settings.threshold_db) {
            return Err(SilenceError::InvalidThreshold);
        }
        if settings.window_frames == 0 {
            return Err(SilenceError::InvalidWindow);
        }
        if settings.minimum_frames == 0 {
            return Err(SilenceError::InvalidMinimum);
        }
        Ok(Self {
            threshold: 10.0_f64.powf(f64::from(settings.threshold_db) / 20.0) as f32,
            settings,
            position: 0,
            window_len: 0,
            window_peak: 0.0,
            quiet_start: None,
            finished: false,
        })
    }

    pub fn position(&self) -> u64 {
        self.position
    }

    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// Rejects the entire chunk before any state change or emission if its shape,
    /// samples or final position are invalid. Already emitted earlier candidates
    /// still belong to the caller's provisional job; this is not a decode-health API.
    pub fn push(
        &mut self,
        samples: &[f32],
        mut emit: impl FnMut(SilenceSpan),
    ) -> Result<(), SilenceError> {
        if self.finished {
            return Err(SilenceError::Finished);
        }
        if !samples.len().is_multiple_of(2) {
            return Err(SilenceError::OddSampleCount);
        }
        if samples.iter().any(|sample| !sample.is_finite()) {
            return Err(SilenceError::NonFiniteSample);
        }
        let frames =
            u64::try_from(samples.len() / 2).map_err(|_| SilenceError::PositionOverflow)?;
        self.position
            .checked_add(frames)
            .ok_or(SilenceError::PositionOverflow)?;
        for frame in samples.as_chunks::<2>().0 {
            self.window_peak = self.window_peak.max(frame[0].abs()).max(frame[1].abs());
            self.window_len += 1;
            self.position += 1;
            if self.window_len == self.settings.window_frames {
                self.complete_window(&mut emit);
            }
        }
        Ok(())
    }

    /// Consumes the final partial window using its actual frame count. Repeated
    /// finish calls do nothing; further push calls, including empty ones, reject.
    /// Callback panics are not a transaction or retry boundary.
    pub fn finish(&mut self, mut emit: impl FnMut(SilenceSpan)) {
        if self.finished {
            return;
        }
        self.finished = true;
        if self.window_len != 0 {
            self.complete_window(&mut emit);
        }
        self.complete_run(self.position, &mut emit);
    }

    fn complete_window(&mut self, emit: &mut impl FnMut(SilenceSpan)) {
        let start = self.position - u64::from(self.window_len);
        let quiet = self.window_peak <= self.threshold;
        self.window_len = 0;
        self.window_peak = 0.0;
        if quiet {
            self.quiet_start.get_or_insert(start);
        } else {
            self.complete_run(start, emit);
        }
    }

    fn complete_run(&mut self, end: u64, emit: &mut impl FnMut(SilenceSpan)) {
        let Some(start) = self.quiet_start.take() else {
            return;
        };
        if end - start < self.settings.minimum_frames {
            return;
        }
        let cut = start
            .saturating_add(self.settings.keep_start_frames)
            .min(end)
            ..end.saturating_sub(self.settings.keep_end_frames).max(start);
        if cut.start < cut.end {
            emit(SilenceSpan {
                quiet: start..end,
                cut,
            });
        }
    }
}

#[cfg(test)]
mod tests;
