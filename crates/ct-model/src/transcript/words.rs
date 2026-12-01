//! Estimated lexical moments in the original source clock, never word intervals.
use serde::{Deserialize, Serialize};

use crate::Time;

use super::{
    MAX_WORD_POINTS_PER_REQUEST, MAX_WORD_REQUEST_FRAMES, SourceTranscript, TICKS_PER_SAMPLE,
    TranscriptAnalysis, TranscriptError, TranscriptSegmentData, TranscriptWordId,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TranscriptWordPointMethod {
    DtwFirstLexicalTokenV1,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TranscriptWordPointData {
    pub segment_index: usize,
    /// Half-open UTF-8 byte span in immutable original_text, not reviewed_text.
    pub byte_start: u32,
    pub byte_end: u32,
    /// Half-open sample support in the retained request, before source-origin mapping.
    pub island_start_sample: u64,
    pub island_end_sample: u64,
    /// Native centisecond moment relative to this island. No word end is implied.
    pub native_point_cs: i64,
    pub token_id: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TranscriptWordPoints {
    pub method: TranscriptWordPointMethod,
    pub anchors: Vec<TranscriptWordPointData>,
}

impl TranscriptWordPointData {
    fn text<'a>(&self, segments: &'a [TranscriptSegmentData]) -> Result<&'a str, TranscriptError> {
        let text = segments
            .get(self.segment_index)
            .and_then(|segment| {
                segment
                    .original_text
                    .get(self.byte_start as usize..self.byte_end as usize)
            })
            .ok_or(TranscriptError::InvalidWordPoint)?;
        if !text.chars().next().is_some_and(char::is_alphanumeric)
            || !text.chars().next_back().is_some_and(char::is_alphanumeric)
            || text.chars().any(char::is_whitespace)
        {
            return Err(TranscriptError::InvalidWordPoint);
        }
        Ok(text)
    }
}

impl TranscriptAnalysis {
    pub(super) fn validate_word_points(&self) -> Result<(), TranscriptError> {
        let Some(points) = &self.word_points else {
            return Ok(());
        };
        if points.anchors.is_empty() {
            return Err(TranscriptError::InvalidWordPoint);
        }
        if points.anchors.len() > MAX_WORD_POINTS_PER_REQUEST {
            return Err(TranscriptError::WordPointLimit);
        }
        if self.timing.retained_frames()? > MAX_WORD_REQUEST_FRAMES {
            return Err(TranscriptError::WordRequestLimit);
        }
        let mut previous: Option<&TranscriptWordPointData> = None;
        for anchor in &points.anchors {
            anchor.text(&self.segments)?;
            if previous.is_some_and(|previous| {
                anchor.segment_index < previous.segment_index
                    || (anchor.segment_index == previous.segment_index
                        && anchor.byte_start < previous.byte_end)
            }) {
                return Err(TranscriptError::InvalidWordPoint);
            }
            self.checked_word_point(anchor)?;
            previous = Some(anchor);
        }
        Ok(())
    }

    fn checked_word_point(
        &self,
        anchor: &TranscriptWordPointData,
    ) -> Result<Time, TranscriptError> {
        let frames = self.timing.retained_frames()?;
        if anchor.native_point_cs < 0
            || anchor.island_start_sample >= anchor.island_end_sample
            || anchor.island_end_sample > frames
        {
            return Err(TranscriptError::InvalidWordPoint);
        }
        // At the canonical 16 kHz clock a centisecond is exactly 160 samples.
        // Map the native island-local point once, then the retained crop once.
        let sample = i128::from(anchor.native_point_cs)
            .checked_mul(160)
            .and_then(|offset| offset.checked_add(i128::from(anchor.island_start_sample)))
            .ok_or(TranscriptError::TimeOverflow)?;
        if sample < i128::from(anchor.island_start_sample)
            || sample >= i128::from(anchor.island_end_sample)
            || sample >= i128::from(frames)
        {
            return Err(TranscriptError::InvalidWordPoint);
        }
        let ticks = sample
            .checked_add(i128::from(self.timing.retained_start))
            .and_then(|frame| frame.checked_mul(TICKS_PER_SAMPLE))
            .and_then(|delta| delta.checked_add(i128::from(self.timing.source_origin.ticks())))
            .ok_or(TranscriptError::TimeOverflow)?;
        let point = Time(i64::try_from(ticks).map_err(|_| TranscriptError::TimeOverflow)?);
        let coverage = self.timing.coverage()?;
        if !coverage.contains(&point) {
            return Err(TranscriptError::InvalidWordPoint);
        }
        // Native token/segment text association does not assert that a DTW moment
        // belongs to the segment's separately estimated start/end interval.
        Ok(point)
    }
}

impl SourceTranscript {
    pub fn word(&self, id: &TranscriptWordId) -> Option<&TranscriptWordPointData> {
        let index = self.word_ids.iter().position(|candidate| candidate == id)?;
        self.analysis.word_points.as_ref()?.anchors.get(index)
    }

    /// Original spelling only. Reviewed corrections never retokenize/move anchors.
    pub fn word_text(&self, id: &TranscriptWordId) -> Option<&str> {
        self.word(id)?.text(&self.analysis.segments).ok()
    }

    pub fn word_point(&self, id: &TranscriptWordId) -> Result<Time, TranscriptError> {
        self.validate()?;
        let word = self.word(id).ok_or(TranscriptError::MissingWord)?;
        self.analysis.checked_word_point(word)
    }
}

#[cfg(test)]
mod tests;
