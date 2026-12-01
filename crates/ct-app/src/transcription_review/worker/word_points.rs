//! Exact original-byte grouping; no linguistic segmentation, interpolation or ends.
use super::*;
use ct_model::transcript::{
    TranscriptWordPointData, TranscriptWordPointMethod, TranscriptWordPoints,
};

const MAX_WORDS: usize = 512;

fn word_spans(text: &str) -> Result<Vec<Range<usize>>, String> {
    let mut spans = Vec::new();
    let mut first = None;
    let mut end = 0;
    for (offset, ch) in text
        .char_indices()
        .chain(std::iter::once((text.len(), ' ')))
    {
        if ch.is_whitespace() {
            if let Some(start) = first.take() {
                if spans.len() == MAX_WORDS {
                    return Err("word anchor limit".into());
                }
                spans.push(start..end);
            }
        } else if ch.is_alphanumeric() {
            first.get_or_insert(offset);
            end = offset + ch.len_utf8();
        }
    }
    Ok(spans)
}

pub(super) fn reconstruct(
    segments: &[RawSegment],
    tokens: &[backend::RawTextToken],
    frames: u64,
    cancel: &AtomicBool,
) -> Result<Option<TranscriptWordPoints>, String> {
    if frames == 0 || frames > 320_000 || tokens.len() > 1024 {
        return Err("word input limit".into());
    }
    let mut cursor = 0;
    let mut anchors = Vec::new();
    for (segment_index, segment) in segments.iter().enumerate() {
        if cancel.load(Ordering::Acquire) {
            return Err("cancelled".into());
        }
        let first_token = cursor;
        let mut joined = Vec::new();
        let mut ranges = Vec::new();
        while let Some(token) = tokens
            .get(cursor)
            .filter(|t| t.segment_index == segment_index)
        {
            if cancel.load(Ordering::Acquire) {
                return Err("cancelled".into());
            }
            if token.island_end_sample > frames
                || token.island_start_sample >= token.island_end_sample
                || segment.start_sample < 0
                || (segment.start_sample as u64) < token.island_start_sample
                || segment.end_sample < 0
                || segment.end_sample as u64 > token.island_end_sample
            {
                return Err("word island/segment support mismatch".into());
            }
            if let Some(previous) = tokens
                .get(cursor.wrapping_sub(1))
                .filter(|_| cursor > first_token)
                && (previous.island_start_sample != token.island_start_sample
                    || previous.island_end_sample != token.island_end_sample)
            {
                return Err("word segment has multiple islands".into());
            }
            // Validate every active raw point, including tokens later unselected.
            if token.native_point_cs != -1 {
                let point =
                    i128::from(token.island_start_sample) + i128::from(token.native_point_cs) * 160;
                if token.native_point_cs < 0
                    || point < i128::from(token.island_start_sample)
                    || point >= i128::from(token.island_end_sample)
                {
                    return Err("word token point outside support".into());
                }
            }
            let start = joined.len();
            if token.bytes.len() > segment.text.len().saturating_sub(start) {
                return Err("word token reconstruction mismatch".into());
            }
            joined.extend_from_slice(&token.bytes);
            ranges.push(start..joined.len());
            cursor += 1;
        }
        if joined != segment.text.as_bytes() {
            return Err("word token reconstruction mismatch".into());
        }
        // The complete byte string equals admitted UTF-8. Individual fragments
        // deliberately need not be character boundaries or standalone UTF-8.
        let spans = word_spans(&segment.text)?;
        if spans.len() > MAX_WORDS - anchors.len() {
            return Err("word anchor limit".into());
        }
        for range in &ranges {
            if spans
                .iter()
                .filter(|span| range.start < span.end && span.start < range.end)
                .take(2)
                .count()
                > 1
            {
                return Err("one native token overlaps multiple words".into());
            }
        }
        for span in spans {
            if cancel.load(Ordering::Acquire) {
                return Err("cancelled".into());
            }
            let index = ranges
                .iter()
                .position(|range| range.start < span.end && span.start < range.end)
                .ok_or("word has no native lexical token")?;
            let token = &tokens[first_token + index];
            if token.native_point_cs < 0 {
                return Err("word lexical token point unavailable".into());
            }
            anchors.push(TranscriptWordPointData {
                segment_index,
                byte_start: u32::try_from(span.start).map_err(|_| "word byte overflow")?,
                byte_end: u32::try_from(span.end).map_err(|_| "word byte overflow")?,
                island_start_sample: token.island_start_sample,
                island_end_sample: token.island_end_sample,
                native_point_cs: token.native_point_cs,
                token_id: token.token_id,
            });
        }
    }
    if cursor != tokens.len() {
        return Err("word token segment order mismatch".into());
    }
    if cancel.load(Ordering::Acquire) {
        return Err("cancelled".into());
    }
    Ok((!anchors.is_empty()).then_some(TranscriptWordPoints {
        method: TranscriptWordPointMethod::DtwFirstLexicalTokenV1,
        anchors,
    }))
}

#[cfg(test)]
mod tests;
