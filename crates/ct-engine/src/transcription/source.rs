use std::{ops::Range, path::Path};

use ct_media::{AudioChunk, AudioDecodePolicy, AudioDecoder, AudioTimingEvidence, MediaError};
use ct_model::Time;

use super::{
    DEFAULT_REQUEST_LIMIT, Error, RequestLimit, SAMPLE_RATE, TICKS_PER_SAMPLE, check_cancelled,
    frame_time,
};

#[derive(Debug)]
pub struct PreparedAudio {
    pub pcm16: Vec<i16>,
    /// Source-clock anchor of the first retained sample, not container start.
    pub origin: Time,
    /// Number of uploaded cropped frames, not the complete-source count.
    pub frames: u64,
    /// Complete EOF/drain evidence, including any removed prefix/suffix.
    pub source_timing: AudioTimingEvidence,
    pub source_frames: Range<u64>,
    pub requested_crop: Range<Time>,
}

/// Reads the explicit GLOBAL stream from its beginning, never a filtered ordinal,
/// proxy or mixed timeline. The complete-source frame cap is applied before crop.
/// App admission of video/multistream sources needs a separate audible-clock
/// witness. This low-level function does not authorize that application domain.
pub fn read_audio(
    path: &Path,
    stream: usize,
    crop: Range<Time>,
    cancelled: &dyn Fn() -> bool,
) -> Result<PreparedAudio, Error> {
    read_audio_with_limit(path, stream, crop, DEFAULT_REQUEST_LIMIT, cancelled)
}

/// Reads the same complete original stream under an explicit retained-request
/// budget. Prefix/suffix validation, drain and stable EOF remain mandatory.
pub fn read_audio_with_limit(
    path: &Path,
    stream: usize,
    crop: Range<Time>,
    limit: RequestLimit,
    cancelled: &dyn Fn() -> bool,
) -> Result<PreparedAudio, Error> {
    if crop.start >= crop.end {
        return Err(Error::InvalidCrop);
    }
    check_cancelled(cancelled)?;
    let mut decoder = AudioDecoder::open_with_policy(
        path,
        Some(stream),
        SAMPLE_RATE,
        1,
        AudioDecodePolicy::RequireContinuousTiming,
    )
    .map_err(media_error)?;
    check_cancelled(cancelled)?;
    match limit {
        RequestLimit::Standard60 => read_complete(&mut decoder, crop, cancelled),
        RequestLimit::Extended600 | RequestLimit::Long7200 => {
            read_complete_with_limit(&mut decoder, crop, limit, cancelled)
        }
    }
}

fn media_error(error: MediaError) -> Error {
    match error {
        MediaError::Cancelled => Error::Cancelled,
        error => Error::Media(error),
    }
}

/// Test seam around the real decoder, not an alternative source policy.
pub(crate) trait Reader {
    fn next(&mut self, cancelled: &dyn Fn() -> bool) -> Result<Option<AudioChunk>, Error>;
    fn evidence(&self) -> Option<AudioTimingEvidence>;
}

impl Reader for AudioDecoder {
    fn next(&mut self, cancelled: &dyn Fn() -> bool) -> Result<Option<AudioChunk>, Error> {
        self.next_chunk_interruptible(cancelled)
            .map_err(media_error)
    }
    fn evidence(&self) -> Option<AudioTimingEvidence> {
        self.timing_evidence()
    }
}

pub(crate) fn read_complete(
    reader: &mut dyn Reader,
    crop: Range<Time>,
    cancelled: &dyn Fn() -> bool,
) -> Result<PreparedAudio, Error> {
    read_complete_with_limit(reader, crop, DEFAULT_REQUEST_LIMIT, cancelled)
}

pub(crate) fn read_complete_with_limit(
    reader: &mut dyn Reader,
    crop: Range<Time>,
    limit: RequestLimit,
    cancelled: &dyn Fn() -> bool,
) -> Result<PreparedAudio, Error> {
    if crop.start >= crop.end {
        return Err(Error::InvalidCrop);
    }
    let mut pcm16 = Vec::new();
    let mut origin = None;
    let mut total_frames = 0_u64;
    let mut wanted = 0..0;
    loop {
        check_cancelled(cancelled)?;
        let chunk = reader.next(cancelled)?;
        check_cancelled(cancelled)?;
        let Some(chunk) = chunk else { break };
        if chunk.samples.is_empty() {
            return Err(Error::CoverageMismatch);
        }
        let anchor = match origin {
            Some(anchor) => anchor,
            None => {
                origin = Some(chunk.pts);
                wanted = anchor_index(chunk.pts, crop.start)?..anchor_index(chunk.pts, crop.end)?;
                chunk.pts
            }
        };
        if chunk.pts != frame_time(anchor, total_frames)? {
            return Err(Error::CoverageMismatch);
        }
        let count = total_frames
            .checked_add(chunk.samples.len() as u64)
            .ok_or(limit.source_exceeded())?;
        if count > limit.source_frames() {
            return Err(limit.source_exceeded());
        }
        let retain_start = wanted.start.max(total_frames);
        let retain_end = wanted.end.min(count);
        if retain_start < retain_end {
            let retain = retain_end - retain_start;
            if (pcm16.len() as u64)
                .checked_add(retain)
                .is_none_or(|frames| frames > limit.frames())
            {
                return Err(limit.exceeded());
            }
            pcm16
                .try_reserve(usize::try_from(retain).map_err(|_| Error::Allocation)?)
                .map_err(|_| Error::Allocation)?;
        }
        // Discarding storage does not discard source validation or cancellation.
        for (index, sample) in chunk.samples.into_iter().enumerate() {
            if index % 4_096 == 0 {
                check_cancelled(cancelled)?;
            }
            let sample = quantize(sample)?;
            let frame = total_frames + index as u64;
            if (retain_start..retain_end).contains(&frame) {
                pcm16.push(sample);
            }
        }
        total_frames = count;
    }
    // A filled request is still a prefix until all drain output and stable EOF.
    check_cancelled(cancelled)?;
    if reader.next(cancelled)?.is_some() {
        return Err(Error::CoverageMismatch);
    }
    check_cancelled(cancelled)?;
    if total_frames == 0 {
        return Err(Error::NoAudio);
    }
    let timing = reader.evidence().ok_or(Error::CoverageMismatch)?;
    if origin != Some(timing.origin)
        || timing.output_frames != total_frames
        || frame_time(timing.origin, timing.output_frames)? != timing.end
    {
        return Err(Error::CoverageMismatch);
    }
    if !timing.mono_stereo_only {
        return Err(Error::UnsupportedChannelLayout);
    }
    let selected = crop_frames_with_limit(&timing, &crop, limit)?;
    if pcm16.len() as u64 != selected.end - selected.start {
        return Err(Error::CoverageMismatch);
    }
    let cropped_origin = frame_time(timing.origin, selected.start)?;
    check_cancelled(cancelled)?;
    let audio = PreparedAudio {
        frames: pcm16.len() as u64,
        pcm16,
        origin: cropped_origin,
        source_timing: timing,
        source_frames: selected,
        requested_crop: crop,
    };
    audio.validate_with_limit(limit)?;
    Ok(audio)
}

/// First nonnegative source-sample index whose anchor is at or after time.
fn anchor_index(origin: Time, time: Time) -> Result<u64, Error> {
    let delta = i128::from(time.ticks()) - i128::from(origin.ticks());
    let ceil =
        delta.div_euclid(TICKS_PER_SAMPLE) + i128::from(delta.rem_euclid(TICKS_PER_SAMPLE) != 0);
    u64::try_from(ceil.max(0)).map_err(|_| Error::TimeOverflow)
}

/// Sample anchor membership in the half-open source interval: ceil BOTH ends.
/// The final retained sample cell may extend past crop.end; its anchor may not.
#[cfg(test)]
pub(crate) fn crop_frames(
    timing: &AudioTimingEvidence,
    crop: &Range<Time>,
) -> Result<Range<u64>, Error> {
    crop_frames_with_limit(timing, crop, DEFAULT_REQUEST_LIMIT)
}

/// The same membership under the complete-source budget of `limit`.
pub(crate) fn crop_frames_with_limit(
    timing: &AudioTimingEvidence,
    crop: &Range<Time>,
    limit: RequestLimit,
) -> Result<Range<u64>, Error> {
    if crop.start >= crop.end {
        return Err(Error::InvalidCrop);
    }
    if timing.output_frames == 0
        || timing.output_frames > limit.source_frames()
        || timing.end != frame_time(timing.origin, timing.output_frames)?
    {
        return Err(Error::CoverageMismatch);
    }
    let start = crop.start.max(timing.origin);
    let end = crop.end.min(timing.end);
    if start >= end {
        return Err(Error::EmptyCrop);
    }
    let index = |time: Time| -> Result<u64, Error> {
        let delta = i128::from(time.ticks()) - i128::from(timing.origin.ticks());
        let ceil = delta.div_euclid(TICKS_PER_SAMPLE)
            + i128::from(delta.rem_euclid(TICKS_PER_SAMPLE) != 0);
        u64::try_from(ceil).map_err(|_| Error::TimeOverflow)
    };
    let selected = index(start)?..index(end)?;
    if selected.end > timing.output_frames {
        return Err(Error::CoverageMismatch);
    }
    if selected.start >= selected.end {
        return Err(Error::EmptyCrop);
    }
    Ok(selected)
}

pub(crate) fn quantize(sample: f32) -> Result<i16, Error> {
    if !sample.is_finite() {
        return Err(Error::NonfiniteSample);
    }
    Ok((f64::from(sample) * 32_768.0)
        .round()
        .clamp(-32_768.0, 32_767.0) as i16)
}

impl PreparedAudio {
    pub(crate) fn validate(&self) -> Result<(), Error> {
        self.validate_with_limit(DEFAULT_REQUEST_LIMIT)
    }

    /// Rechecks the explicit request budget and complete preparation identity.
    /// Callers cannot bypass admission by constructing public fields themselves.
    pub fn validate_with_limit(&self, limit: RequestLimit) -> Result<(), Error> {
        if self.frames > limit.frames() || self.pcm16.len() as u64 > limit.frames() {
            return Err(limit.exceeded());
        }
        if !self.source_timing.mono_stereo_only {
            return Err(Error::UnsupportedChannelLayout);
        }
        let expected = crop_frames_with_limit(&self.source_timing, &self.requested_crop, limit)?;
        if self.source_frames != expected
            || self.frames == 0
            || self.frames != expected.end - expected.start
            || self.frames != self.pcm16.len() as u64
            || self.origin != frame_time(self.source_timing.origin, expected.start)?
        {
            return Err(Error::CoverageMismatch);
        }
        Ok(())
    }
}
