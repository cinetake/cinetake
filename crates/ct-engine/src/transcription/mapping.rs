use std::ops::Range;

use ct_model::{Clip, Time};

use super::{
    DEFAULT_REQUEST_LIMIT, Error, MAX_SEGMENT_TEXT_BYTES, MAX_SEGMENTS, MAX_TEXT_BYTES,
    PreparedAudio, RawSegment, RequestLimit, frame_time,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipClock {
    pub start: Time,
    pub source_in: Time,
    pub duration: Time,
    pub speed_ppm: u32,
}

impl ClipClock {
    /// App controller separately checks Media/source/global stream and ownership.
    pub fn from_clip(clip: &Clip) -> Result<Self, Error> {
        let clock = Self {
            start: clip.start,
            source_in: clip.source_in,
            duration: clip.duration,
            speed_ppm: clip.speed.ppm(),
        };
        clock.source_range()?;
        Ok(clock)
    }

    pub fn source_range(self) -> Result<Range<Time>, Error> {
        if self.start < Time::ZERO
            || self.duration <= Time::ZERO
            || !(100_000..=10_000_000).contains(&self.speed_ppm)
        {
            return Err(Error::InvalidClipClock);
        }
        self.start
            .ticks()
            .checked_add(self.duration.ticks())
            .ok_or(Error::TimeOverflow)?;
        let span = i128::from(self.duration.ticks()) * i128::from(self.speed_ppm) / 1_000_000;
        let span = i64::try_from(span).map_err(|_| Error::TimeOverflow)?;
        let end = self
            .source_in
            .ticks()
            .checked_add(span)
            .ok_or(Error::TimeOverflow)?;
        if end <= self.source_in.ticks() {
            return Err(Error::InvalidClipClock);
        }
        Ok(self.source_in..Time(end))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cue {
    pub start: Time,
    pub end: Time,
    pub text: String,
}

/// All-or-none exact segment admission. Keep original order and legal overlaps;
/// do not apply word heuristics, silently skip bad rows or widen short intervals.
/// A subsequent model Add call must not silently impose its 1ms minimum.
pub fn admit_segments(
    segments: &[RawSegment],
    audio: &PreparedAudio,
    clock: ClipClock,
) -> Result<Vec<Cue>, Error> {
    admit_segments_with_limit(segments, audio, clock, DEFAULT_REQUEST_LIMIT)
}

/// Uses an explicit request budget without changing sample endpoints, source
/// crop identity, inverse-speed rounding or all-or-none segment admission.
pub fn admit_segments_with_limit(
    segments: &[RawSegment],
    audio: &PreparedAudio,
    clock: ClipClock,
    limit: RequestLimit,
) -> Result<Vec<Cue>, Error> {
    match limit {
        RequestLimit::Standard60 => audio.validate()?,
        RequestLimit::Extended600 | RequestLimit::Long7200 => audio.validate_with_limit(limit)?,
    }
    let used_source = clock.source_range()?;
    if audio.requested_crop != used_source {
        return Err(Error::CoverageMismatch);
    }
    if segments.len() > MAX_SEGMENTS {
        return Err(Error::SegmentLimit);
    }
    let mut total_text = 0_usize;
    // Admit every field before cloning even one caption payload.
    for (index, segment) in segments.iter().enumerate() {
        if segment.text.len() > MAX_SEGMENT_TEXT_BYTES {
            return Err(Error::TextLimit);
        }
        total_text = total_text
            .checked_add(segment.text.len())
            .ok_or(Error::TextLimit)?;
        if total_text > MAX_TEXT_BYTES {
            return Err(Error::TextLimit);
        }
        if segment.text.trim().is_empty()
            || segment.start_sample < 0
            || segment.end_sample <= segment.start_sample
            || u64::try_from(segment.end_sample).map_err(|_| Error::InvalidSegment(index))?
                > audio.frames
        {
            return Err(Error::InvalidSegment(index));
        }
        mapped_range(segment, audio, clock, &used_source, index)?;
    }
    let mut cues = Vec::new();
    cues.try_reserve_exact(segments.len())
        .map_err(|_| Error::Allocation)?;
    for (index, segment) in segments.iter().enumerate() {
        let range = mapped_range(segment, audio, clock, &used_source, index)?;
        let mut text = String::new();
        text.try_reserve_exact(segment.text.len())
            .map_err(|_| Error::Allocation)?;
        text.push_str(&segment.text);
        cues.push(Cue {
            start: range.start,
            end: range.end,
            text,
        });
    }
    Ok(cues)
}

fn mapped_range(
    segment: &RawSegment,
    audio: &PreparedAudio,
    clock: ClipClock,
    used_source: &Range<Time>,
    index: usize,
) -> Result<Range<Time>, Error> {
    let begin = u64::try_from(segment.start_sample).map_err(|_| Error::InvalidSegment(index))?;
    let end = u64::try_from(segment.end_sample).map_err(|_| Error::InvalidSegment(index))?;
    let start = frame_time(audio.origin, begin)?.max(used_source.start);
    let end = frame_time(audio.origin, end)?.min(used_source.end);
    if start >= end {
        return Err(Error::InvalidSegment(index));
    }
    let map = |time: Time| -> Result<Time, Error> {
        let relative = i128::from(time.ticks()) - i128::from(clock.source_in.ticks());
        let numerator = relative.checked_mul(1_000_000).ok_or(Error::TimeOverflow)?;
        let speed = i128::from(clock.speed_ppm);
        let offset = numerator.div_euclid(speed) + i128::from(numerator.rem_euclid(speed) != 0);
        let mapped = i128::from(clock.start.ticks())
            .checked_add(offset)
            .ok_or(Error::TimeOverflow)?;
        let own_end = i128::from(clock.start.ticks()) + i128::from(clock.duration.ticks());
        i64::try_from(mapped.min(own_end))
            .map(Time)
            .map_err(|_| Error::TimeOverflow)
    };
    let range = map(start)?..map(end)?;
    if range.start >= range.end {
        return Err(Error::InvalidSegment(index));
    }
    Ok(range)
}
