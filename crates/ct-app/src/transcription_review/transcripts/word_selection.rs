//! Contiguous original-word selection, independent of estimated source moments.
use ct_model::transcript::{SourceTranscript, TranscriptSegmentId, TranscriptWordId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Selection {
    pub first: TranscriptWordId,
    pub last: TranscriptWordId,
    pub words: Vec<TranscriptWordId>,
    pub spans: Vec<SelectedText>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SelectedText {
    pub segment: TranscriptSegmentId,
    /// Exact original UTF-8 between the selected lexical byte boundaries.
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Error {
    InvalidRecord,
    MissingWord,
    Reversed,
}

/// Selects inclusive word identities in their validated original text order.
/// Interior punctuation/spacing survives; outer punctuation and segments without
/// selected word anchors are not invented. No source/timeline range is derived.
pub(crate) fn resolve(
    record: &SourceTranscript,
    first: TranscriptWordId,
    last: TranscriptWordId,
) -> Result<Selection, Error> {
    // Includes unique IDs, anchor order, UTF-8 spans and existing word budgets.
    record.validate().map_err(|_| Error::InvalidRecord)?;
    let position = |id| {
        record
            .word_ids
            .iter()
            .position(|candidate| *candidate == id)
            .ok_or(Error::MissingWord)
    };
    let start = position(first)?;
    let end = position(last)?;
    if start > end {
        return Err(Error::Reversed);
    }
    let points = record
        .analysis
        .word_points
        .as_ref()
        .ok_or(Error::MissingWord)?;
    let selected = &points.anchors[start..=end];
    let mut spans = Vec::new();
    for group in selected.chunk_by(|a, b| a.segment_index == b.segment_index) {
        let first = group.first().ok_or(Error::InvalidRecord)?;
        let last = group.last().ok_or(Error::InvalidRecord)?;
        let segment = record
            .segment_ids
            .get(first.segment_index)
            .ok_or(Error::InvalidRecord)?;
        let text = record
            .analysis
            .segments
            .get(first.segment_index)
            .and_then(|segment| {
                segment
                    .original_text
                    .get(first.byte_start as usize..last.byte_end as usize)
            })
            .ok_or(Error::InvalidRecord)?;
        spans.push(SelectedText {
            segment: *segment,
            text: text.to_owned(),
        });
    }
    Ok(Selection {
        first,
        last,
        words: record.word_ids[start..=end].to_vec(),
        spans,
    })
}

#[cfg(test)]
pub(super) mod tests;
