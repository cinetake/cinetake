use std::{ops::Range, path::Path};

use ct_media::{AudioChunk, AudioDecodePolicy, AudioDecoder, AudioTimingEvidence, MediaError};
use ct_model::Time;

use super::{
    Error, MAX_REQUEST_FRAMES, MAX_SOURCE_FRAMES, SAMPLE_RATE, TICKS_PER_SAMPLE, check_cancelled,
    frame_time,
};

#[derive(Debug)]
pub struct PreparedAudio {
    pub samples: Vec<f32>,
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
/// proxy or mixed timeline. Every discarded sample is checked through stable EOF.
/// The decoder supplies its existing mono projection; this does not assert a
/// particular stereo matrix. Original f32 samples are retained without quantizing.
pub fn read_audio(
    path: &Path,
    stream: usize,
    crop: Range<Time>,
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
    read_complete(&mut decoder, crop, cancelled)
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
    if crop.start >= crop.end {
        return Err(Error::InvalidCrop);
    }
    let mut samples = Vec::new();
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
            .ok_or(Error::FrameLimit)?;
        if count > MAX_SOURCE_FRAMES {
            return Err(Error::FrameLimit);
        }
        let retain_start = wanted.start.max(total_frames);
        let retain_end = wanted.end.min(count);
        if retain_start < retain_end {
            let retain = retain_end - retain_start;
            if (samples.len() as u64)
                .checked_add(retain)
                .is_none_or(|frames| frames > MAX_REQUEST_FRAMES)
            {
                return Err(Error::RequestFrameLimit);
            }
            samples
                .try_reserve(usize::try_from(retain).map_err(|_| Error::Allocation)?)
                .map_err(|_| Error::Allocation)?;
        }
        // Discarding storage does not discard source validation or cancellation.
        for (index, sample) in chunk.samples.into_iter().enumerate() {
            if index % 4_096 == 0 {
                check_cancelled(cancelled)?;
            }
            validate_sample(sample)?;
            let frame = total_frames + index as u64;
            if (retain_start..retain_end).contains(&frame) {
                samples.push(sample);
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
    let selected = crop_frames(&timing, &crop)?;
    if samples.len() as u64 != selected.end - selected.start {
        return Err(Error::CoverageMismatch);
    }
    let cropped_origin = frame_time(timing.origin, selected.start)?;
    check_cancelled(cancelled)?;
    let audio = PreparedAudio {
        frames: samples.len() as u64,
        samples,
        origin: cropped_origin,
        source_timing: timing,
        source_frames: selected,
        requested_crop: crop,
    };
    audio.validate()?;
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
pub(crate) fn crop_frames(
    timing: &AudioTimingEvidence,
    crop: &Range<Time>,
) -> Result<Range<u64>, Error> {
    if crop.start >= crop.end {
        return Err(Error::InvalidCrop);
    }
    if timing.output_frames == 0
        || timing.output_frames > MAX_SOURCE_FRAMES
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

fn validate_sample(sample: f32) -> Result<(), Error> {
    if sample.is_finite() {
        Ok(())
    } else {
        Err(Error::NonfiniteSample)
    }
}

impl PreparedAudio {
    pub fn validate(&self) -> Result<(), Error> {
        if self.frames > MAX_REQUEST_FRAMES || self.samples.len() as u64 > MAX_REQUEST_FRAMES {
            return Err(Error::RequestFrameLimit);
        }
        if !self.source_timing.mono_stereo_only {
            return Err(Error::UnsupportedChannelLayout);
        }
        if self.frames < 48_000 {
            return Err(Error::TooShort);
        }
        for &sample in &self.samples {
            validate_sample(sample)?;
        }
        let expected = crop_frames(&self.source_timing, &self.requested_crop)?;
        if self.source_frames != expected
            || self.frames == 0
            || self.frames != expected.end - expected.start
            || self.frames != self.samples.len() as u64
            || self.origin != frame_time(self.source_timing.origin, expected.start)?
        {
            return Err(Error::CoverageMismatch);
        }
        Ok(())
    }
}
