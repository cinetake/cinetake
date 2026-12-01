//! Selected-stream reads with explicit cancellation, EOF and terminal errors.

use ffmpeg_next::{Error, Packet};

use super::{AudioDecodeFailure, AudioDecodePolicy};
use crate::error::{MediaError, Result};

pub(super) fn selected(
    stream: usize,
    policy: AudioDecodePolicy,
    interrupted: &mut impl FnMut() -> bool,
    mut read: impl FnMut() -> std::result::Result<Packet, Error>,
) -> Result<Option<Packet>> {
    loop {
        // Poll before reading. Never consume an unsubmitted selected packet when
        // cancelling; callers transfer a returned packet before polling again.
        if interrupted() {
            return Err(MediaError::Cancelled);
        }
        match read() {
            Ok(packet) if packet.stream() == stream => {
                if packet.is_corrupt() {
                    policy.damage(AudioDecodeFailure::CorruptPacket)?;
                }
                return Ok(Some(packet));
            }
            Ok(_) => {}
            Err(Error::InvalidData) => policy.damage(AudioDecodeFailure::DemuxInvalidData)?,
            Err(Error::Eof) => return Ok(None),
            // PacketIter hides these errors as EOF. A sticky I/O error must be
            // reported once instead of draining the codec as a successful end.
            Err(error) => return Err(error.into()),
        }
    }
}

#[cfg(test)]
mod tests;
