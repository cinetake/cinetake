//! Synchronous preparation of an acquired WASAPI capture packet.

use std::{mem::size_of, slice};
use windows::Win32::Media::Audio::AUDCLNT_BUFFERFLAGS_SILENT;

use crate::{
    host::equilibrium::fill_equilibrium, Data, Error, ErrorKind, InputCallbackInfo, SampleFormat,
};

#[repr(C, align(8))]
#[derive(Clone, Copy)]
struct SilenceWord([u8; 8]);

pub(super) struct InputPackets {
    format: SampleFormat,
    bytes_per_frame: usize,
    max_bytes: usize,
    i24: Box<[i32]>,
    silence: Box<[SilenceWord]>,
}

impl InputPackets {
    pub(super) fn new(
        format: SampleFormat,
        max_frames: u32,
        bytes_per_frame: u16,
    ) -> Result<Self, Error> {
        if !matches!(
            format,
            SampleFormat::U8
                | SampleFormat::I16
                | SampleFormat::I24
                | SampleFormat::I32
                | SampleFormat::I64
                | SampleFormat::F32
                | SampleFormat::F64
        ) {
            return Err(invalid_packet());
        }
        let bytes_per_frame = usize::from(bytes_per_frame);
        if bytes_per_frame == 0 || bytes_per_frame % format.sample_size() != 0 || max_frames == 0 {
            return Err(invalid_packet());
        }
        let max_bytes = (max_frames as usize)
            .checked_mul(bytes_per_frame)
            .filter(|&size| size <= isize::MAX as usize)
            .ok_or_else(invalid_packet)?;
        let samples = if format == SampleFormat::I24 {
            max_bytes / size_of::<i32>()
        } else {
            0
        };
        let words = silence_words(max_bytes)?;
        let mut silence = vec![SilenceWord([0; 8]); words].into_boxed_slice();
        // The owned words have eight-byte alignment and initialized bytes. Only
        // expose the format-aligned prefix; the rounded capacity is never read.
        let bytes =
            unsafe { slice::from_raw_parts_mut(silence.as_mut_ptr().cast::<u8>(), max_bytes) };
        fill_equilibrium(bytes, format);
        Ok(Self {
            format,
            bytes_per_frame,
            max_bytes,
            i24: vec![0; samples].into_boxed_slice(),
            silence,
        })
    }

    /// The callback borrows the data only for this call; no scratch pointer escapes.
    ///
    /// # Safety
    /// For non-silent, nonempty packets accepted by the size, null and alignment
    /// checks, `buffer` must contain the requested readable native samples and
    /// remain valid until the callback returns. Rejected pointers are not read.
    /// A SILENT packet's
    /// pointer is ignored and may be null; its payload is never read.
    pub(super) unsafe fn dispatch(
        &mut self,
        buffer: *mut u8,
        frames: u32,
        flags: u32,
        info: &InputCallbackInfo,
        callback: &mut dyn FnMut(&Data, &InputCallbackInfo),
    ) -> Result<(), Error> {
        let bytes = (frames as usize)
            .checked_mul(self.bytes_per_frame)
            .filter(|&size| size <= self.max_bytes)
            .ok_or_else(invalid_packet)?;
        if frames == 0 {
            return Ok(());
        }
        if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
            // WASAPI may expose stale bytes (or no payload) for SILENT. Retain
            // every frame and its timestamp, using the format's equilibrium.
            let data = unsafe {
                Data::from_parts(
                    self.silence.as_mut_ptr().cast(),
                    bytes / self.format.sample_size(),
                    self.format,
                )
            };
            callback(&data, info);
            return Ok(());
        }
        if buffer.is_null() || (buffer as usize) % self.format.sample_size() != 0 {
            return Err(invalid_packet());
        }
        let data = if self.format == SampleFormat::I24 {
            // WASAPI stores signed i24 in the upper bits of an i32 container.
            let source =
                unsafe { slice::from_raw_parts(buffer.cast::<i32>(), bytes / size_of::<i32>()) };
            let dst = &mut self.i24[..source.len()];
            dst.copy_from_slice(source);
            for sample in dst.iter_mut() {
                *sample >>= 8;
            }
            dst.as_mut_ptr().cast()
        } else {
            buffer.cast()
        };
        let data =
            unsafe { Data::from_parts(data, bytes / self.format.sample_size(), self.format) };
        callback(&data, info);
        Ok(())
    }
}

fn invalid_packet() -> Error {
    Error::with_message(
        ErrorKind::BackendError,
        "Invalid WASAPI capture packet size, format or alignment",
    )
}

fn silence_words(bytes: usize) -> Result<usize, Error> {
    let words = bytes.div_ceil(size_of::<SilenceWord>());
    // Rounding must also fit the allocation limit, particularly on 32-bit hosts.
    words
        .checked_mul(size_of::<SilenceWord>())
        .filter(|&size| size <= isize::MAX as usize)
        .map(|_| words)
        .ok_or_else(invalid_packet)
}

/// Release every acquired packet even when preparation fails. A zero-frame
/// GetBuffer result owns no data, and must not inspect its unspecified outputs.
pub(super) fn with_packet(
    frames: u32,
    process: impl FnOnce() -> Result<(), Error>,
    release: impl FnOnce(u32) -> Result<(), Error>,
) -> Result<(), Error> {
    if frames == 0 {
        return Ok(());
    }
    let result = process();
    let released = release(frames);
    result.and(released)
}

#[cfg(test)]
mod tests;
