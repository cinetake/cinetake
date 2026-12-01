use super::*;
use ct_model::transcript::*;
use ct_model::{AudioStreamInfo, MediaId, Time};

pub(crate) fn record() -> SourceTranscript {
    let originals = ["Rot, Grün;\t blau!", "Weiter — déjà vu."];
    let lexical = [
        (0, "Rot"),
        (0, "Grün"),
        (0, "blau"),
        (1, "Weiter"),
        (1, "déjà"),
        (1, "vu"),
    ];
    let anchors = lexical
        .iter()
        .enumerate()
        .map(|(index, &(segment_index, word))| {
            let start = originals[segment_index].find(word).unwrap();
            TranscriptWordPointData {
                segment_index,
                byte_start: start as u32,
                byte_end: (start + word.len()) as u32,
                island_start_sample: 0,
                island_end_sample: 32_000,
                // Equal estimated moments remain legal: text order, not time,
                // defines contiguous selection.
                native_point_cs: 50,
                token_id: 100 + index as u32,
            }
        })
        .collect();
    SourceTranscript::new_with_word_ids(
        TranscriptId::from_bytes([1; 16]).unwrap(),
        MediaId(1),
        AudioStreamInfo {
            index: 2,
            sample_rate: 16_000,
            channels: 1,
            codec: "generated".into(),
            bit_rate: None,
            title: None,
        },
        TranscriptAnalysis {
            fingerprint: FileFingerprint {
                bytes: 64_044,
                sha256: "a".repeat(64),
            },
            provenance: TranscriptProvenance {
                language: "de".into(),
                engine_revision: "b".repeat(40),
                helper_build: "c".repeat(64),
                model_sha256: "d".repeat(64),
                vad_sha256: "e".repeat(64),
                decoder_policy: "generated-v1".into(),
                recognition_policy: "generated-word-points-v1".into(),
            },
            timing: TranscriptTiming {
                rate: 16_000,
                precision: TranscriptTimingPrecision::Exact,
                source_origin: Time::ZERO,
                source_frames: 32_000,
                retained_start: 0,
                retained_end: 32_000,
                requested_start: Time::ZERO,
                requested_end: Time::from_millis(2_000),
            },
            segments: originals
                .iter()
                .enumerate()
                .map(|(index, text)| TranscriptSegmentData {
                    start_sample: index as u64 * 16_000,
                    end_sample: (index as u64 + 1) * 16_000,
                    original_text: (*text).into(),
                    reviewed_text: "Independent corrected wording".into(),
                })
                .collect(),
            word_points: Some(TranscriptWordPoints {
                method: TranscriptWordPointMethod::DtwFirstLexicalTokenV1,
                anchors,
            }),
        },
        vec![
            TranscriptSegmentId::from_bytes([2; 16]).unwrap(),
            TranscriptSegmentId::from_bytes([3; 16]).unwrap(),
        ],
        (4..10)
            .map(|number| TranscriptWordId::from_bytes([number; 16]).unwrap())
            .collect(),
    )
    .unwrap()
}

#[test]
fn contiguous_selection_preserves_original_utf8_and_interior_text_across_segments() {
    let record = record();
    let before = record.clone();
    let selection = resolve(&record, record.word_ids[1], record.word_ids[4]).unwrap();
    assert_eq!(selection.first, record.word_ids[1]);
    assert_eq!(selection.last, record.word_ids[4]);
    assert_eq!(selection.words, record.word_ids[1..=4]);
    assert_eq!(
        selection.spans,
        vec![
            SelectedText {
                segment: record.segment_ids[0],
                text: "Grün;\t blau".into()
            },
            SelectedText {
                segment: record.segment_ids[1],
                text: "Weiter — déjà".into()
            },
        ]
    );
    assert_eq!(record, before);
}

#[test]
fn one_word_is_valid_and_reviewed_corrections_never_replace_original_spelling() {
    let mut record = record();
    let id = record.word_ids[4];
    let expected = resolve(&record, id, id).unwrap();
    assert_eq!(expected.words, vec![id]);
    assert_eq!(
        expected.spans,
        vec![SelectedText {
            segment: record.segment_ids[1],
            text: "déjà".into(),
        }]
    );
    record.analysis.segments[1].reviewed_text = "Completely different correction".into();
    record.edit_revision += 1;
    let before = record.clone();
    assert_eq!(resolve(&record, id, id).unwrap(), expected);
    assert_eq!(record, before);
}

#[test]
fn unknown_reversed_and_invalid_utf8_authority_are_refused_without_mutation() {
    let mut record = record();
    let first = record.word_ids[0];
    let last = *record.word_ids.last().unwrap();
    let missing = TranscriptWordId::from_bytes([99; 16]).unwrap();
    let before = record.clone();
    assert_eq!(resolve(&record, missing, last), Err(Error::MissingWord));
    assert_eq!(resolve(&record, first, missing), Err(Error::MissingWord));
    assert_eq!(resolve(&record, last, first), Err(Error::Reversed));
    assert_eq!(record, before);
    // The final byte of 'ü' is not an independent UTF-8 boundary.
    record.analysis.word_points.as_mut().unwrap().anchors[1].byte_end = 8;
    let invalid = record.clone();
    assert_eq!(resolve(&record, first, last), Err(Error::InvalidRecord));
    assert_eq!(record, invalid);
}
