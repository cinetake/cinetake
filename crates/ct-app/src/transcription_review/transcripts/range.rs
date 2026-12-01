//! Pure projection of a stored source-segment span onto one clip occurrence.
use std::ops::Range;

use ct_model::transcript::{SourceTranscript, TranscriptSegmentId};
use ct_model::{Clip, ClipSource, Time};

const PPM: i128 = 1_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Proposal {
    /// Selected source envelope after intersection with this occurrence's trim.
    pub source: Range<Time>,
    /// Half-open timeline interval whose floor-scaled clock is inside `source`.
    pub timeline: Range<Time>,
    pub clipped_to_trim: bool,
    /// Unknown intervals inside the retained envelope, never inferred silence.
    pub spans_gaps: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Error {
    InvalidRecord,
    MissingSegment,
    ReversedSelection,
    NonmonotonicSegments,
    UnsupportedClip,
    InvalidClock,
    EmptyRange,
    TimeOverflow,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidRecord => "invalid stored source transcript",
            Self::MissingSegment => "source segment no longer exists",
            Self::ReversedSelection => "source span endpoints are reversed",
            Self::NonmonotonicSegments => "source segments are not in chronological start order",
            Self::UnsupportedClip => {
                "clip is not an ordinary occurrence of the recorded audio stream"
            }
            Self::InvalidClock => "clip has an invalid source clock",
            Self::EmptyRange => "source span has no representable interval in this clip",
            Self::TimeOverflow => "source span exceeds the integer time range",
        })
    }
}
impl std::error::Error for Error {}

/// Select an inclusive stored-order span by immutable IDs. File verification,
/// root-timeline scope, selection and edit ownership remain the caller's authority.
/// Neither original text nor reviewed text influences this source-clock mapping.
pub(crate) fn propose(
    record: &SourceTranscript,
    first: TranscriptSegmentId,
    last: TranscriptSegmentId,
    clip: &Clip,
) -> Result<Proposal, Error> {
    record.validate().map_err(|_| Error::InvalidRecord)?;
    let index = |id| {
        record
            .segment_ids
            .iter()
            .position(|candidate| *candidate == id)
            .ok_or(Error::MissingSegment)
    };
    let first = index(first)?;
    let last = index(last)?;
    if first > last {
        return Err(Error::ReversedSelection);
    }
    if record
        .analysis
        .segments
        .windows(2)
        .any(|pair| pair[0].start_sample > pair[1].start_sample)
    {
        return Err(Error::NonmonotonicSegments);
    }
    if !matches!(
        clip.source,
        ClipSource::Media { media, audio_stream: Some(stream), .. }
            if media == record.media && stream == record.stream.index
    ) || clip.is_still()
    {
        return Err(Error::UnsupportedClip);
    }
    let speed = i128::from(clip.speed.ppm());
    let length = i128::from(clip.duration.ticks());
    if speed <= 0 || length <= 0 {
        return Err(Error::InvalidClock);
    }
    // Do not use the generic Time operators here: they can narrow or overflow.
    let start = i128::from(clip.start.ticks());
    checked_time(start.checked_add(length).ok_or(Error::TimeOverflow)?)?;
    let origin = i128::from(clip.source_in.ticks());
    let source_end = origin
        .checked_add(
            length
                .checked_mul(speed)
                .ok_or(Error::TimeOverflow)?
                .div_euclid(PPM),
        )
        .ok_or(Error::TimeOverflow)?;
    let trim = clip.source_in..checked_time(source_end)?;
    if clip.source_len.is_some_and(|limit| trim.end > limit) {
        return Err(Error::InvalidClock);
    }

    let ranges = record.analysis.segments[first..=last]
        .iter()
        .map(|segment| {
            record
                .analysis
                .timing
                .source_range(segment)
                .map_err(|_| Error::InvalidRecord)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let envelope = ranges[0].start..ranges.iter().map(|range| range.end).max().unwrap();
    let source = envelope.start.max(trim.start)..envelope.end.min(trim.end);
    if source.start >= source.end {
        return Err(Error::EmptyRange);
    }

    // ceil((s - source_in) * 10^6 / speed) is the first timeline offset
    // whose actual floor-scaled source clock reaches s. Both boundaries use
    // that inverse; no padding or minimum-duration repair is permitted.
    let inverse = |time: Time| -> Result<i128, Error> {
        let numerator = i128::from(time.ticks())
            .checked_sub(origin)
            .and_then(|delta| delta.checked_mul(PPM))
            .ok_or(Error::TimeOverflow)?;
        let offset = numerator
            .div_euclid(speed)
            .checked_add(i128::from(numerator.rem_euclid(speed) != 0))
            .ok_or(Error::TimeOverflow)?;
        if offset < 0 || offset > length {
            return Err(Error::InvalidClock);
        }
        Ok(offset)
    };
    let from = inverse(source.start)?;
    let end = inverse(source.end)?;
    if from >= end {
        return Err(Error::EmptyRange);
    }
    let timeline = checked_time(start.checked_add(from).ok_or(Error::TimeOverflow)?)?
        ..checked_time(start.checked_add(end).ok_or(Error::TimeOverflow)?)?;

    // Union coverage, not adjacent end comparisons: a long segment may cover
    // several nested overlapping segments. Only retained gaps matter after trim.
    let mut covered = source.start;
    let mut spans_gaps = false;
    for range in ranges {
        let from = range.start.max(source.start);
        let end = range.end.min(source.end);
        if from < end {
            spans_gaps |= from > covered;
            covered = covered.max(end);
        }
    }
    spans_gaps |= covered < source.end;
    Ok(Proposal {
        clipped_to_trim: source != envelope,
        source,
        timeline,
        spans_gaps,
    })
}

fn checked_time(ticks: i128) -> Result<Time, Error> {
    i64::try_from(ticks)
        .map(Time)
        .map_err(|_| Error::TimeOverflow)
}

#[cfg(test)]
mod tests;
