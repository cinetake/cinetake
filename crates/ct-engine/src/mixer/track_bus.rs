//! One immutable root track's pre-master bus, using the complete real mixer.
//!
//! This excludes generated click feedback and the final master limiter. It owns
//! independent history so callers cannot interleave master-output and bus clocks.
//! Output is canonical 48 kHz stereo; source rates still use the normal decoder.
//! Source errors retain OfflineMixer's logged-silence behavior, not source health.
use super::{AudioAnalysis, OfflineMixer, RenderControl, TrackId};
use ct_model::{Project, time::TICKS_PER_SECOND};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TrackBusError {
    #[error("track bus output requires the canonical 48000 Hz sample rate")]
    InvalidRate,
    #[error("track bus source is not in the root timeline")]
    MissingTrack,
    #[error("track bus output must contain complete stereo frames")]
    InvalidBuffer,
    #[error("track bus requests must be contiguous from frame zero")]
    NonContiguous,
    #[error("track bus sample position exceeds its time range")]
    PositionOverflow,
    #[error("could not reserve track bus scratch storage")]
    Allocation,
    #[error("track bus render was interrupted and reset to frame zero")]
    Interrupted,
}

/// Sequential observation of one root track after track gain and ducking.
///
/// Render from frame zero in contiguous blocks. Arbitrary late starts, seeks and
/// repeated blocks are rejected before mutation; reset restarts at zero. This
/// supplies history without claiming history-correct random access. Sources must
/// stay unchanged; source/project replacement requires a fresh instance.
pub struct TrackBusMixer {
    mixer: OfflineMixer,
    track: TrackId,
    next: u64,
    sum: Vec<f32>,
}

impl TrackBusMixer {
    /// Create a 48 kHz observer; reject other rates before allocating mixer state.
    pub fn new(project: Arc<Project>, rate: u32, track: TrackId) -> Result<Self, TrackBusError> {
        if rate != 48_000 {
            return Err(TrackBusError::InvalidRate);
        }
        if project.timeline.track_index(track).is_none() {
            return Err(TrackBusError::MissingTrack);
        }
        Ok(Self {
            mixer: OfflineMixer::new(project, rate).with_analysis(AudioAnalysis::new()),
            track,
            next: 0,
            sum: Vec::new(),
        })
    }

    pub fn position(&self) -> u64 {
        self.next
    }

    /// Forget all processing history; the next accepted request starts at zero.
    pub fn reset(&mut self) {
        self.mixer.reset();
        self.next = 0;
    }

    /// Writes complete stereo frames at an explicit pre-master timeline position.
    /// Invalid requests leave output/history unchanged and never poll cancellation.
    /// Interruption clears provisional output and resets history to frame zero.
    /// As in OfflineMixer, native decode and synchronous analysis calls can block.
    pub fn render_interruptible(
        &mut self,
        start_frame: u64,
        out: &mut [f32],
        interrupted: impl Fn() -> bool,
    ) -> Result<(), TrackBusError> {
        if !out.len().is_multiple_of(2) {
            return Err(TrackBusError::InvalidBuffer);
        }
        if start_frame != self.next {
            return Err(TrackBusError::NonContiguous);
        }
        let frames = u64::try_from(out.len() / 2).map_err(|_| TrackBusError::PositionOverflow)?;
        let end = start_frame
            .checked_add(frames)
            .ok_or(TrackBusError::PositionOverflow)?;
        if end > i64::MAX as u64
            || i128::from(end) * i128::from(TICKS_PER_SECOND)
                > i128::from(i64::MAX) * i128::from(self.mixer.rate)
        {
            return Err(TrackBusError::PositionOverflow);
        }
        if frames == 0 {
            return Ok(());
        }
        self.sum
            .try_reserve(out.len().saturating_sub(self.sum.len()))
            .map_err(|_| TrackBusError::Allocation)?;
        self.sum.resize(out.len(), 0.0);
        let control = RenderControl::new(&interrupted);
        self.mixer.mix_with_track_tap(
            start_frame as i64,
            &mut self.sum,
            &control,
            Some(TrackTap {
                target: self.track,
                output: &mut *out,
            }),
        );
        if control.poll() {
            out.fill(0.0);
            self.sum.fill(0.0);
            self.reset();
            return Err(TrackBusError::Interrupted);
        }
        self.next = end;
        Ok(())
    }
}

pub(super) struct TrackTap<'a> {
    pub(super) target: TrackId,
    pub(super) output: &'a mut [f32],
}

#[cfg(test)]
pub(in crate::mixer) mod tests;
