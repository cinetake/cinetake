use std::collections::HashSet;

use serde::{Deserialize, Deserializer, Serialize, de::Error};

use crate::MediaId;

use super::{
    MAX_ONE_TEXT_BYTES, MAX_RECORDS, MAX_SEGMENTS, MAX_TEXT_BYTES, MAX_WORD_POINTS,
    SourceTranscript, TranscriptError, TranscriptId, TranscriptSegmentId,
};

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(transparent)]
pub struct TranscriptStore(Vec<SourceTranscript>);

impl<'de> Deserialize<'de> for TranscriptStore {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let store = Self(Vec::deserialize(deserializer)?);
        store.validate().map_err(D::Error::custom)?;
        Ok(store)
    }
}

fn budgets<'a>(records: impl Iterator<Item = &'a SourceTranscript>) -> Result<(), TranscriptError> {
    let (mut segments, mut text, mut words) = (0_usize, 0_usize, 0_usize);
    for (index, record) in records.enumerate() {
        if index >= MAX_RECORDS {
            return Err(TranscriptError::RecordLimit);
        }
        segments = segments
            .checked_add(record.analysis.segments.len())
            .ok_or(TranscriptError::SegmentLimit)?;
        if segments > MAX_SEGMENTS {
            return Err(TranscriptError::SegmentLimit);
        }
        words = words
            .checked_add(
                record
                    .analysis
                    .word_points
                    .as_ref()
                    .map_or(0, |points| points.anchors.len()),
            )
            .ok_or(TranscriptError::WordPointLimit)?;
        if words > MAX_WORD_POINTS {
            return Err(TranscriptError::WordPointLimit);
        }
        for segment in &record.analysis.segments {
            text = text
                .checked_add(segment.original_text.len())
                .and_then(|sum| sum.checked_add(segment.reviewed_text.len()))
                .ok_or(TranscriptError::TextLimit)?;
            if text > MAX_TEXT_BYTES {
                return Err(TranscriptError::TextLimit);
            }
        }
    }
    Ok(())
}

impl TranscriptStore {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn records(&self) -> &[SourceTranscript] {
        &self.0
    }

    pub fn get(&self, id: &TranscriptId) -> Option<&SourceTranscript> {
        self.0.iter().find(|record| &record.id == id)
    }

    pub fn for_source(&self, media: MediaId, global_stream: usize) -> Option<&SourceTranscript> {
        self.0
            .iter()
            .find(|record| record.media == media && record.stream.index == global_stream)
    }

    /// Removes exactly one stored analysis after validating the complete store
    /// and the caller's expected revision. Removal does not advance a revision.
    /// Project owners should use `Project::remove_source_transcript` to retain
    /// runtime exclusions for an orphan media binding after this record is gone.
    pub fn remove(
        &mut self,
        id: &TranscriptId,
        expected_edit_revision: u64,
    ) -> Result<SourceTranscript, TranscriptError> {
        self.validate()?;
        let index = self
            .0
            .iter()
            .position(|record| &record.id == id)
            .ok_or(TranscriptError::MissingRecord)?;
        if self.0[index].edit_revision != expected_edit_revision {
            return Err(TranscriptError::StaleRevision);
        }
        Ok(self.0.remove(index))
    }

    pub fn validate(&self) -> Result<(), TranscriptError> {
        budgets(self.0.iter())?;
        let mut ids = HashSet::new();
        let mut bindings = HashSet::new();
        for record in &self.0 {
            record.validate()?;
            if !bindings.insert((record.media, record.stream.index))
                || !ids.insert(record.id.bytes())
            {
                return Err(TranscriptError::Collision);
            }
            for id in &record.segment_ids {
                if !ids.insert(id.bytes()) {
                    return Err(TranscriptError::Collision);
                }
            }
            for id in &record.word_ids {
                if !ids.insert(id.bytes()) {
                    return Err(TranscriptError::Collision);
                }
            }
        }
        Ok(())
    }

    /// Explicitly replaces this media/global-stream binding, never another one.
    /// Replacements need fresh IDs, including against the outgoing record.
    pub fn upsert(
        &mut self,
        record: SourceTranscript,
        allow_replace: bool,
    ) -> Result<(), TranscriptError> {
        self.validate()?;
        record.validate()?;
        let replacing = self
            .0
            .iter()
            .position(|old| old.media == record.media && old.stream.index == record.stream.index);
        if replacing.is_some() && !allow_replace {
            return Err(TranscriptError::ReplacementRequired);
        }
        let new_ids: HashSet<_> = std::iter::once(record.id.bytes())
            .chain(record.segment_ids.iter().map(|id| id.bytes()))
            .chain(record.word_ids.iter().map(|id| id.bytes()))
            .collect();
        for old in &self.0 {
            if new_ids.contains(&old.id.bytes())
                || old
                    .segment_ids
                    .iter()
                    .any(|id| new_ids.contains(&id.bytes()))
                || old.word_ids.iter().any(|id| new_ids.contains(&id.bytes()))
            {
                return Err(TranscriptError::Collision);
            }
        }
        budgets(
            self.0
                .iter()
                .enumerate()
                .filter(|(index, _)| Some(*index) != replacing)
                .map(|(_, existing)| existing)
                .chain(std::iter::once(&record)),
        )?;
        match replacing {
            Some(index) => self.0[index] = record,
            None => self.0.push(record),
        }
        Ok(())
    }

    /// Changes reviewed text only. Equality is a no-op; overflow/stale errors do
    /// not mutate anything. App ownership/source verification remains mandatory.
    pub fn correct_text(
        &mut self,
        record_id: &TranscriptId,
        segment_id: &TranscriptSegmentId,
        expected_edit_revision: u64,
        text: String,
    ) -> Result<bool, TranscriptError> {
        self.validate()?;
        if text.len() > MAX_ONE_TEXT_BYTES {
            return Err(TranscriptError::TextLimit);
        }
        let record_index = self
            .0
            .iter()
            .position(|record| &record.id == record_id)
            .ok_or(TranscriptError::MissingRecord)?;
        let record = &self.0[record_index];
        if record.edit_revision != expected_edit_revision {
            return Err(TranscriptError::StaleRevision);
        }
        let segment_index = record
            .segment_ids
            .iter()
            .position(|id| id == segment_id)
            .ok_or(TranscriptError::MissingSegment)?;
        let old = &record.analysis.segments[segment_index].reviewed_text;
        if old == &text {
            return Ok(false);
        }
        let revision = record
            .edit_revision
            .checked_add(1)
            .ok_or(TranscriptError::RevisionExhausted)?;
        let total: usize = self
            .0
            .iter()
            .flat_map(|record| &record.analysis.segments)
            .map(|segment| segment.original_text.len() + segment.reviewed_text.len())
            .sum();
        if total - old.len() + text.len() > MAX_TEXT_BYTES {
            return Err(TranscriptError::TextLimit);
        }
        let record = &mut self.0[record_index];
        record.analysis.segments[segment_index].reviewed_text = text;
        record.edit_revision = revision;
        Ok(true)
    }
}

#[cfg(test)]
mod removal_tests;
