use std::ops::Range;

use crate::Time;

use super::{
    MAX_SOURCE_FRAMES, SAMPLE_RATE, TICKS_PER_SAMPLE, TranscriptError, TranscriptSegmentData,
    TranscriptTiming,
};

fn frame_time(origin: Time, frame: u64) -> Result<Time, TranscriptError> {
    let ticks = i128::from(frame)
        .checked_mul(TICKS_PER_SAMPLE)
        .and_then(|delta| i128::from(origin.ticks()).checked_add(delta))
        .ok_or(TranscriptError::TimeOverflow)?;
    i64::try_from(ticks)
        .map(Time)
        .map_err(|_| TranscriptError::TimeOverflow)
}

fn anchor_index(origin: Time, time: Time) -> Result<u64, TranscriptError> {
    let delta = i128::from(time.ticks()) - i128::from(origin.ticks());
    let ceil =
        delta.div_euclid(TICKS_PER_SAMPLE) + i128::from(delta.rem_euclid(TICKS_PER_SAMPLE) != 0);
    u64::try_from(ceil).map_err(|_| TranscriptError::InvalidTiming)
}

impl TranscriptTiming {
    pub fn validate(&self) -> Result<(), TranscriptError> {
        if self.rate != SAMPLE_RATE
            || self.source_frames == 0
            || self.source_frames > MAX_SOURCE_FRAMES
            || self.requested_start >= self.requested_end
            || self.retained_start >= self.retained_end
            || self.retained_end > self.source_frames
        {
            return Err(TranscriptError::InvalidTiming);
        }
        let start = self.requested_start.max(self.source_origin);
        let end = self
            .requested_end
            .min(frame_time(self.source_origin, self.source_frames)?);
        if start >= end
            || self.retained_start != anchor_index(self.source_origin, start)?
            || self.retained_end != anchor_index(self.source_origin, end)?
        {
            return Err(TranscriptError::InvalidTiming);
        }
        Ok(())
    }

    pub fn retained_frames(&self) -> Result<u64, TranscriptError> {
        self.validate()?;
        Ok(self.retained_end - self.retained_start)
    }

    pub fn retained_origin(&self) -> Result<Time, TranscriptError> {
        self.validate()?;
        frame_time(self.source_origin, self.retained_start)
    }

    /// Analyzed request/source intersection; gaps between segments remain unknown.
    pub fn coverage(&self) -> Result<Range<Time>, TranscriptError> {
        self.validate()?;
        Ok(self.requested_start.max(self.source_origin)
            ..self
                .requested_end
                .min(frame_time(self.source_origin, self.source_frames)?))
    }

    /// Exact source interval, including the final cell's requested-end clipping.
    /// No timeline inverse, word boundary, padding or minimum-duration repair.
    pub fn source_range(
        &self,
        segment: &TranscriptSegmentData,
    ) -> Result<Range<Time>, TranscriptError> {
        let frames = self.retained_frames()?;
        if segment.start_sample >= segment.end_sample || segment.end_sample > frames {
            return Err(TranscriptError::InvalidSegment);
        }
        let origin = frame_time(self.source_origin, self.retained_start)?;
        let start = frame_time(origin, segment.start_sample)?.max(self.requested_start);
        let end = frame_time(origin, segment.end_sample)?.min(self.requested_end);
        if start >= end {
            return Err(TranscriptError::InvalidSegment);
        }
        Ok(start..end)
    }
}
