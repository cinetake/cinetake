//! Project-local source segments and optional estimated word points, not cut intervals.
use serde::{Deserialize, Serialize};

use crate::{AudioStreamInfo, MediaId, Time};

mod ids;
mod store;
mod timing;
mod words;
pub use ids::{TranscriptId, TranscriptSegmentId, TranscriptWordId};
pub use store::TranscriptStore;
pub use words::{TranscriptWordPointData, TranscriptWordPointMethod, TranscriptWordPoints};

pub const SAMPLE_RATE: u32 = 16_000;
pub const MAX_SOURCE_FRAMES: u64 = 9_600_000;
pub const TICKS_PER_SAMPLE: i128 = 44_100;
pub const MAX_RECORDS: usize = 64;
pub const MAX_SEGMENTS: usize = 4_096;
pub const MAX_TEXT_BYTES: usize = 4 * 1_024 * 1_024;
pub const MAX_ONE_TEXT_BYTES: usize = 65_536;
pub const MAX_WORD_POINTS_PER_REQUEST: usize = 512;
pub const MAX_WORD_POINTS: usize = 4_096;
pub const MAX_WORD_REQUEST_FRAMES: u64 = 320_000;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TranscriptError {
    #[error("transcript IDs must be nonzero 32-character lowercase hexadecimal strings")]
    InvalidId,
    #[error("duplicate transcript or segment identity")]
    Collision,
    #[error("invalid original-file fingerprint")]
    InvalidFingerprint,
    #[error("invalid transcript recognition provenance")]
    InvalidProvenance,
    #[error("invalid saved global audio stream")]
    InvalidStream,
    #[error("invalid transcript source clock or retained crop")]
    InvalidTiming,
    #[error("transcript time is outside the supported integer clock")]
    TimeOverflow,
    #[error("invalid transcript segment")]
    InvalidSegment,
    #[error("transcript text exceeds the storage budget")]
    TextLimit,
    #[error("too many source transcript records")]
    RecordLimit,
    #[error("too many transcript segments")]
    SegmentLimit,
    #[error("replacing this source transcript requires explicit confirmation")]
    ReplacementRequired,
    #[error("source transcript no longer exists")]
    MissingRecord,
    #[error("transcript segment no longer exists")]
    MissingSegment,
    #[error("invalid estimated word point or original text span")]
    InvalidWordPoint,
    #[error("too many estimated word points")]
    WordPointLimit,
    #[error("word points require a retained request of at most twenty seconds")]
    WordRequestLimit,
    #[error("transcript word no longer exists")]
    MissingWord,
    #[error("source transcript revision changed")]
    StaleRevision,
    #[error("source transcript edit revision is exhausted")]
    RevisionExhausted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileFingerprint {
    pub sha256: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TranscriptProvenance {
    pub language: String,
    pub engine_revision: String,
    pub helper_build: String,
    pub model_sha256: String,
    pub vad_sha256: String,
    pub decoder_policy: String,
    pub recognition_policy: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TranscriptTiming {
    pub rate: u32,
    pub precision: TranscriptTimingPrecision,
    pub source_origin: Time,
    pub source_frames: u64,
    pub retained_start: u64,
    pub retained_end: u64,
    pub requested_start: Time,
    pub requested_end: Time,
}

/// Preserve the decoder's actual evidence; quantized consistent PTS are not exact PTS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TranscriptTimingPrecision {
    Exact,
    QuantizedConsistent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TranscriptSegmentData {
    /// Half-open sample positions in the retained upload, not source/timeline ticks.
    pub start_sample: u64,
    pub end_sample: u64,
    pub original_text: String,
    pub reviewed_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TranscriptAnalysis {
    pub fingerprint: FileFingerprint,
    pub provenance: TranscriptProvenance,
    pub timing: TranscriptTiming,
    pub segments: Vec<TranscriptSegmentData>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word_points: Option<TranscriptWordPoints>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceTranscript {
    pub id: TranscriptId,
    pub media: MediaId,
    pub stream: AudioStreamInfo,
    pub analysis: TranscriptAnalysis,
    pub segment_ids: Vec<TranscriptSegmentId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub word_ids: Vec<TranscriptWordId>,
    pub edit_revision: u64,
}

pub(super) fn lower_hex(text: &str, length: usize) -> bool {
    text.len() == length
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn policy(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 128
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
}

impl TranscriptAnalysis {
    pub fn validate(&self) -> Result<(), TranscriptError> {
        if self.fingerprint.bytes == 0 || !lower_hex(&self.fingerprint.sha256, 64) {
            return Err(TranscriptError::InvalidFingerprint);
        }
        let provenance = &self.provenance;
        if !matches!(provenance.language.as_str(), "de" | "en")
            || !lower_hex(&provenance.engine_revision, 40)
            || !lower_hex(&provenance.helper_build, 64)
            || !lower_hex(&provenance.model_sha256, 64)
            || !lower_hex(&provenance.vad_sha256, 64)
            || !policy(&provenance.decoder_policy)
            || !policy(&provenance.recognition_policy)
        {
            return Err(TranscriptError::InvalidProvenance);
        }
        self.timing.validate()?;
        if self.segments.len() > MAX_SEGMENTS {
            return Err(TranscriptError::SegmentLimit);
        }
        let mut text_bytes = 0_usize;
        for segment in &self.segments {
            for text in [&segment.original_text, &segment.reviewed_text] {
                if text.len() > MAX_ONE_TEXT_BYTES {
                    return Err(TranscriptError::TextLimit);
                }
                text_bytes = text_bytes
                    .checked_add(text.len())
                    .ok_or(TranscriptError::TextLimit)?;
            }
            if text_bytes > MAX_TEXT_BYTES {
                return Err(TranscriptError::TextLimit);
            }
            if segment.original_text.trim().is_empty() {
                return Err(TranscriptError::InvalidSegment);
            }
            self.timing.source_range(segment)?;
        }
        self.validate_word_points()
    }
}

impl SourceTranscript {
    pub fn new(
        id: TranscriptId,
        media: MediaId,
        stream: AudioStreamInfo,
        analysis: TranscriptAnalysis,
        segment_ids: Vec<TranscriptSegmentId>,
    ) -> Result<Self, TranscriptError> {
        Self::new_with_word_ids(id, media, stream, analysis, segment_ids, Vec::new())
    }

    /// Word identities are supplied by the caller, like record/segment identities.
    /// No IDs or positions are synthesized when optional point metadata is absent.
    pub fn new_with_word_ids(
        id: TranscriptId,
        media: MediaId,
        stream: AudioStreamInfo,
        analysis: TranscriptAnalysis,
        segment_ids: Vec<TranscriptSegmentId>,
        word_ids: Vec<TranscriptWordId>,
    ) -> Result<Self, TranscriptError> {
        let record = Self {
            id,
            media,
            stream,
            analysis,
            segment_ids,
            word_ids,
            edit_revision: 0,
        };
        record.validate()?;
        Ok(record)
    }

    pub fn validate(&self) -> Result<(), TranscriptError> {
        if self.stream.index > i32::MAX as usize
            || self.stream.sample_rate == 0
            || !matches!(self.stream.channels, 1 | 2)
            || self.stream.codec.is_empty()
            || self.stream.codec.len() > 256
            || self
                .stream
                .title
                .as_ref()
                .is_some_and(|title| title.len() > MAX_ONE_TEXT_BYTES)
        {
            return Err(TranscriptError::InvalidStream);
        }
        self.analysis.validate()?;
        if self.segment_ids.len() != self.analysis.segments.len() {
            return Err(TranscriptError::InvalidSegment);
        }
        if self.word_ids.len()
            != self
                .analysis
                .word_points
                .as_ref()
                .map_or(0, |points| points.anchors.len())
        {
            return Err(TranscriptError::InvalidWordPoint);
        }
        let mut ids = std::collections::HashSet::new();
        ids.insert(self.id.bytes());
        for id in &self.segment_ids {
            if !ids.insert(id.bytes()) {
                return Err(TranscriptError::Collision);
            }
        }
        for id in &self.word_ids {
            if !ids.insert(id.bytes()) {
                return Err(TranscriptError::Collision);
            }
        }
        Ok(())
    }

    pub fn segment(&self, id: &TranscriptSegmentId) -> Option<&TranscriptSegmentData> {
        self.segment_ids
            .iter()
            .position(|candidate| candidate == id)
            .and_then(|index| self.analysis.segments.get(index))
    }

    pub fn source_range(
        &self,
        id: &TranscriptSegmentId,
    ) -> Result<std::ops::Range<Time>, TranscriptError> {
        self.analysis
            .timing
            .source_range(self.segment(id).ok_or(TranscriptError::MissingSegment)?)
    }
}

impl crate::Project {
    /// Removes only the selected source analysis. Preserve already observed
    /// media identities, including this record's unresolved binding, for the
    /// current project lifetime. No historical issuance data is serialized.
    pub fn remove_source_transcript(
        &mut self,
        id: &TranscriptId,
        expected_edit_revision: u64,
    ) -> Result<SourceTranscript, TranscriptError> {
        let reservations = self.media_id_reservations();
        let removed = self.transcripts.remove(id, expected_edit_revision)?;
        self.reserve_media_ids(&reservations);
        Ok(removed)
    }
}

#[cfg(test)]
mod tests;
