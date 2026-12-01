//! Bounded, provisional silence suggestions for one stable decoded source.
//!
//! Source bytes must remain stable for a request. The application must associate
//! worker tickets with its media-entry generation and document/scope, replacing
//! or cancelling them after an explicit source refresh. This module has no file
//! identity cache. Timing evidence covers delivered PCM, not original-file
//! completeness. No timeline changes or implicit silence padding occur here.

use std::ops::Range;
use std::path::PathBuf;

use ct_audio::silence::{SilenceError, SilenceSettings};
use ct_media::{AudioTimingEvidence, MediaError};
use ct_model::Time;

pub mod composition;
mod read;
pub mod worker;

pub const SAMPLE_RATE: u32 = 48_000;
pub const MAX_FRAMES: u64 = SAMPLE_RATE as u64 * 24 * 60 * 60;
pub const MAX_CANDIDATES: usize = 65_536;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub path: PathBuf,
    /// Container stream index, not an index in the audio-only stream list.
    pub stream_index: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub max_frames: u64,
    pub max_candidates: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub source: Source,
    pub settings: SilenceSettings,
    pub limits: Limits,
}

impl Request {
    /// Validation performs no filesystem or native work.
    pub fn validate(&self) -> Result<(), AnalysisError> {
        if self.limits.max_frames == 0
            || self.limits.max_frames > MAX_FRAMES
            || self.limits.max_candidates > MAX_CANDIDATES
        {
            return Err(AnalysisError::InvalidLimits);
        }
        ct_audio::silence::SilenceDetector::new(self.settings)?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub quiet: Range<Time>,
    pub cut: Range<Time>,
}

#[derive(Debug)]
pub struct Report {
    pub source: Source,
    pub timing: AudioTimingEvidence,
    pub candidates: Vec<Candidate>,
}

#[derive(Debug, thiserror::Error)]
pub enum AnalysisError {
    #[error("invalid silence analysis limits")]
    InvalidLimits,
    #[error("silence analysis exceeded its decoded frame budget")]
    FrameLimit,
    #[error("silence analysis exceeded its candidate budget")]
    CandidateLimit,
    #[error("could not allocate silence analysis candidates")]
    Allocation,
    #[error("silence analysis was cancelled")]
    Cancelled,
    #[error("source has no decoded audio frames")]
    NoAudio,
    #[error("decoded audio coverage does not match analyzed frames")]
    CoverageMismatch,
    #[error("silence analysis requires native mono or stereo channel layouts")]
    UnsupportedChannelLayout,
    #[error("silence candidate source time is out of range")]
    TimeOverflow,
    #[error(transparent)]
    Media(#[from] MediaError),
    #[error(transparent)]
    Detector(#[from] SilenceError),
}

/// Analyze from the first actual decoded sample to EOF. Results are all-or-none.
/// Cancellation is cooperative between native calls; opening a source or an
/// individual FFmpeg call may block and cannot be preempted by this callback.
pub fn analyze(request: &Request, interrupted: &dyn Fn() -> bool) -> Result<Report, AnalysisError> {
    read::analyze(request, interrupted)
}

#[cfg(test)]
mod tests;
