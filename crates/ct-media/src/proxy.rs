//! Indexed preview video. Source time is independent of the private storage clock.
//!
//! This module owns neither a cache association nor publication of a bundle. The
//! caller must preserve original identity and stable source/bundle bytes. Observed
//! decode/timing checks do not prove original-file completeness.

use ct_model::Time;

mod decoder;
mod generate;
mod index;
mod profile;
pub use profile::Profile;

pub use decoder::ProxyDecoder;
pub use generate::{
    Span, generate, generate_derived, generate_derived_span, generate_with_profile,
};
pub use index::ProxyIndex;

pub const MAX_INDEX_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_FRAMES: usize = (MAX_INDEX_BYTES - index::HEADER_BYTES) / 8;
pub const MAX_SIZE: [u32; 2] = [1280, 720];
pub(crate) const STORAGE_STEP: Time = Time::from_millis(10);

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_output_bytes: u64,
    pub max_frames: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub frames: usize,
    pub output_bytes: u64,
    pub source_time: Time,
}

#[derive(Debug, thiserror::Error)]
pub enum ProxyError {
    #[error(transparent)]
    Media(#[from] crate::MediaError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("cancelled")]
    Cancelled,
    #[error("unsupported preview proxy: {0}")]
    Unsupported(&'static str),
    #[error("invalid preview proxy index: {0}")]
    Index(&'static str),
    #[error("preview proxy frame limit reached")]
    FrameLimit,
    #[error("preview proxy exceeds the output byte limit")]
    ByteLimit,
    #[error("preview proxy allocation failed")]
    Allocation,
    #[error("preview proxy decoder already failed")]
    DecoderFailed,
}

pub type Result<T> = std::result::Result<T, ProxyError>;

fn check_cancel(cancel: &dyn Fn() -> bool) -> Result<()> {
    if cancel() {
        Err(ProxyError::Cancelled)
    } else {
        Ok(())
    }
}

fn storage_time(ordinal: usize) -> Time {
    // The immutable index is capped to fewer than 2^22 frames.
    Time(STORAGE_STEP.0 * ordinal as i64)
}
