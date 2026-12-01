//! Opt-in rejection of damage FFmpeg actually reports, not proof of completeness.

use crate::{MediaError, Result};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum AudioDecodePolicy {
    #[default]
    Tolerant,
    RejectObservedDamage,
    /// Require reported timestamps consistent with a counted native clock and
    /// exactly contiguous converted output. This also rejects observed damage.
    RequireContinuousTiming,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AudioDecodeFailure {
    #[error("invalid data reported by audio demuxing")]
    DemuxInvalidData,
    #[error("selected audio packet is marked corrupt")]
    CorruptPacket,
    #[error("invalid data reported while submitting an audio packet")]
    SendInvalidData,
    #[error("decoded audio frame is marked corrupt")]
    CorruptFrame,
    #[error("decoded audio frame reports error flags {flags}")]
    FrameDecodeErrors { flags: i32 },
    #[error("audio decoder has already failed; open a new instance")]
    PreviousFailure,
    #[error(transparent)]
    Timing(super::AudioTimingError),
}

impl AudioDecodePolicy {
    pub(super) fn damage(self, reason: AudioDecodeFailure) -> Result<()> {
        if self != Self::Tolerant {
            Err(MediaError::AudioIntegrity(reason))
        } else {
            Ok(())
        }
    }
}

pub(super) struct Integrity {
    pub(super) policy: AudioDecodePolicy,
    failure: Option<AudioDecodeFailure>,
}

impl Integrity {
    pub(super) fn new(policy: AudioDecodePolicy) -> Self {
        Self {
            policy,
            failure: None,
        }
    }

    pub(super) fn check(&self) -> Result<()> {
        self.failure
            .map_or(Ok(()), |reason| Err(MediaError::AudioIntegrity(reason)))
    }

    /// Preserve the original first error. Later calls cannot turn that failure
    /// into samples or clean EOF; cancellation alone never poisons an instance.
    pub(super) fn complete<T>(&mut self, result: Result<T>) -> Result<T> {
        if self.policy != AudioDecodePolicy::Tolerant
            && self.failure.is_none()
            && let Err(error) = &result
            && !matches!(error, MediaError::Cancelled)
        {
            self.failure = Some(match error {
                MediaError::AudioIntegrity(reason) => *reason,
                _ => AudioDecodeFailure::PreviousFailure,
            });
        }
        result
    }

    pub(super) fn frame(&self, frame: &ffmpeg_next::frame::Audio) -> Result<()> {
        if frame.is_corrupt() {
            self.policy.damage(AudioDecodeFailure::CorruptFrame)?;
        }
        // SAFETY: this borrowed frame owns a live AVFrame. Reading its scalar
        // flags does not mutate it. The wrapper truncates unknown bits, whereas
        // this policy rejects any observed decode error, including future bits.
        let flags = unsafe { (*frame.as_ptr()).decode_error_flags };
        if flags != 0 {
            self.policy
                .damage(AudioDecodeFailure::FrameDecodeErrors { flags })?;
        }
        Ok(())
    }
}
