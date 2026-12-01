//! Recording-only Matroska checkpoint policy. Export constructors keep their defaults.

use std::path::Path;

use ct_model::Time;
use ffmpeg_next as ffmpeg;

use crate::{MediaError, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordingStreamProgress {
    /// Absolute container stream index (video and audio share the index space).
    pub index: usize,
    pub packets: u64,
    /// Latest complete packet end; absent for a header-only stream.
    pub end: Option<Time>,
}

impl RecordingStreamProgress {
    pub(crate) fn new(index: usize) -> Self {
        Self {
            index,
            packets: 0,
            end: None,
        }
    }

    pub(crate) fn packet(
        &mut self,
        packet: &ffmpeg::Packet,
        time_base: ffmpeg::Rational,
        fallback: Time,
    ) {
        self.packets += 1;
        if let Some(pts) = packet.pts().or(packet.dts()) {
            let duration = if packet.duration() > 0 {
                crate::timebase::ts_to_time(packet.duration(), time_base)
            } else {
                fallback
            };
            let end = (crate::timebase::ts_to_time(pts, time_base) + duration).max(Time::ZERO);
            self.end = Some(self.end.map_or(end, |old| old.max(end)));
        }
    }
}

/// Measured after mux/interleave/AVIO flush succeeds. This establishes process-crash
/// recoverability, not a promise that a machine's storage survives power loss.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordingProgress {
    pub media_bytes: u64,
    pub streams: Vec<RecordingStreamProgress>,
}

pub(crate) fn flush(output: &mut ffmpeg::format::context::Output, path: &Path) -> Result<u64> {
    // SAFETY: the writer exclusively owns this live output. FFmpeg documents null
    // packets as flushing the interleave queue and then the muxer's own buffers.
    // Neither call sends encoder EOF, so recording can continue afterwards.
    unsafe {
        let context = output.as_mut_ptr();
        for result in [
            ffmpeg::ffi::av_interleaved_write_frame(context, std::ptr::null_mut()),
            ffmpeg::ffi::av_write_frame(context, std::ptr::null_mut()),
        ] {
            if result < 0 {
                return Err(ffmpeg::Error::from(result).into());
            }
        }
        let io = (*context).pb;
        if io.is_null() {
            return Err(MediaError::Unsupported(
                "recording output has no file I/O".into(),
            ));
        }
        ffmpeg::ffi::avio_flush(io);
        if (*io).error < 0 {
            return Err(ffmpeg::Error::from((*io).error).into());
        }
    }
    Ok(std::fs::metadata(path)?.len())
}
