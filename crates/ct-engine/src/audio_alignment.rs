//! Complete original-source preparation for reviewed audio alignment.
use ct_model::Time;
mod source;
pub use source::{PreparedAudio, read_audio};
pub const SAMPLE_RATE: u32 = 16_000;
pub const MAX_SOURCE_FRAMES: u64 = 9_600_000;
pub const MAX_REQUEST_FRAMES: u64 = 960_000;
pub const TICKS_PER_SAMPLE: i128 = 44_100;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cancelled")]
    Cancelled,
    #[error(transparent)]
    Media(#[from] ct_media::MediaError),
    #[error("the complete source exceeds 600 seconds")]
    FrameLimit,
    #[error("the selected source range exceeds 60 seconds")]
    RequestFrameLimit,
    #[error("alignment needs at least three seconds of real samples")]
    TooShort,
    #[error("cannot allocate bounded alignment storage")]
    Allocation,
    #[error("source contains no audio")]
    NoAudio,
    #[error("invalid source crop")]
    InvalidCrop,
    #[error("source crop contains no sample anchors")]
    EmptyCrop,
    #[error("decoded source coverage does not match")]
    CoverageMismatch,
    #[error("alignment needs mono or stereo source audio")]
    UnsupportedChannelLayout,
    #[error("source contains a nonfinite sample")]
    NonfiniteSample,
    #[error("source clock is not representable")]
    TimeOverflow,
}
pub(crate) fn frame_time(origin: Time, frame: u64) -> Result<Time, Error> {
    let ticks = i128::from(origin.ticks())
        .checked_add(
            i128::from(frame)
                .checked_mul(TICKS_PER_SAMPLE)
                .ok_or(Error::TimeOverflow)?,
        )
        .ok_or(Error::TimeOverflow)?;
    i64::try_from(ticks)
        .map(Time)
        .map_err(|_| Error::TimeOverflow)
}

pub(crate) fn check_cancelled(cancelled: &dyn Fn() -> bool) -> Result<(), Error> {
    if cancelled() {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests;
