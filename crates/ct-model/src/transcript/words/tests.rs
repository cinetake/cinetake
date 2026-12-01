use super::*;
use crate::transcript::*;
use crate::{AudioStreamInfo, Editor, MediaId, Project};

fn record(number: u64, words: usize) -> SourceTranscript {
    let analysis = TranscriptAnalysis {
        fingerprint: FileFingerprint {
            bytes: 123,
            sha256: "a".repeat(64),
        },
        provenance: TranscriptProvenance {
            language: "de".into(),
            engine_revision: "b".repeat(40),
            helper_build: "c".repeat(64),
            model_sha256: "d".repeat(64),
            vad_sha256: "e".repeat(64),
            decoder_policy: "owned-v1".into(),
            recognition_policy: "owned-word-points-v1".into(),
        },
        timing: TranscriptTiming {
            rate: 16_000,
            precision: TranscriptTimingPrecision::QuantizedConsistent,
            source_origin: Time(-88_200),
            source_frames: 320_200,
            retained_start: 100,
            retained_end: 320_100,
            requested_start: Time(4_321_799),
            requested_end: Time(14_116_321_800),
        },
        segments: vec![TranscriptSegmentData {
            start_sample: 0,
            end_sample: 320_000,
            original_text: "grün ".repeat(words.max(1)).trim_end().to_owned(),
            reviewed_text: "Independently reviewed text".into(),
        }],
        word_points: (words > 0).then(|| TranscriptWordPoints {
            method: TranscriptWordPointMethod::DtwFirstLexicalTokenV1,
            anchors: (0..words)
                .map(|index| TranscriptWordPointData {
                    segment_index: 0,
                    byte_start: (index * 6) as u32,
                    byte_end: (index * 6 + 5) as u32,
                    island_start_sample: 1000,
                    island_end_sample: 5000,
                    native_point_cs: 3,
                    token_id: 100 + index as u32,
                })
                .collect(),
        }),
    };
    let id = TranscriptId::from_bytes(u128::from(number).to_be_bytes()).unwrap();
    let stream = AudioStreamInfo {
        index: 3,
        sample_rate: 48_000,
        channels: 2,
        codec: "generated".into(),
        bit_rate: None,
        title: Some("Original stream".into()),
    };
    let segment_ids =
        vec![TranscriptSegmentId::from_bytes((10_000 + u128::from(number)).to_be_bytes()).unwrap()];
    if words == 0 {
        SourceTranscript::new(id, MediaId(number), stream, analysis, segment_ids).unwrap()
    } else {
        SourceTranscript::new_with_word_ids(
            id,
            MediaId(number),
            stream,
            analysis,
            segment_ids,
            (0..words)
                .map(|index| {
                    TranscriptWordId::from_bytes(
                        (20_000 + u128::from(number) * 10_000 + index as u128).to_be_bytes(),
                    )
                    .unwrap()
                })
                .collect(),
        )
        .unwrap()
    }
}

#[test]
fn optional_points_preserve_legacy_serialization_and_only_used_words_require_twenty_six() {
    let legacy = record(1, 0);
    let mut project = Project::default();
    assert_eq!(project.required_version(), 1);
    project.transcripts.upsert(legacy.clone(), false).unwrap();
    assert_eq!(project.required_version(), 25);
    let json = project.to_json(None).unwrap();
    assert!(!json.contains("word_points") && !json.contains("word_ids"));
    assert_eq!(
        Project::from_json(&json, None)
            .unwrap()
            .to_json(None)
            .unwrap(),
        json
    );

    let words = record(2, 2);
    assert_eq!(
        SourceTranscript::new(
            words.id,
            words.media,
            words.stream.clone(),
            words.analysis.clone(),
            words.segment_ids.clone()
        ),
        Err(TranscriptError::InvalidWordPoint)
    );
    project.transcripts.upsert(words.clone(), false).unwrap();
    assert_eq!(project.required_version(), 26);
    let json = project.to_json(None).unwrap();
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(value["version"], 26);
    assert_eq!(Project::from_json(&json, None).unwrap(), project);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("owned-word-points.ctproj");
    project.save(&path).unwrap();
    let mut reopened = Project::load(&path).unwrap();
    assert_eq!(reopened, project);
    assert!(reopened.media.is_empty());
    assert_eq!(reopened.new_media_id(), MediaId(3));

    let mut invalid = value;
    invalid["transcripts"][1]["analysis"]["word_points"]["method"] = "UnknownMethod".into();
    assert!(Project::from_json(&invalid.to_string(), None).is_err());
}

#[test]
fn points_map_each_offset_once_and_reviewed_corrections_never_move_them() {
    let mut original = record(1, 2);
    let anchors = &mut original.analysis.word_points.as_mut().unwrap().anchors;
    anchors[1].island_start_sample = 10_000;
    anchors[1].island_end_sample = 12_000;
    anchors[1].native_point_cs = 1;
    // Token text association is authoritative; separately estimated segment
    // endpoints do not establish a new DTW point-in-segment invariant.
    original.analysis.segments[0].start_sample = 2000;
    original.analysis.segments[0].end_sample = 3000;
    original.validate().unwrap();
    let ids = original.word_ids.clone();
    assert_eq!(original.word_text(&ids[0]), Some("grün"));
    assert_eq!(original.word_text(&ids[1]), Some("grün"));
    assert_eq!(original.word_point(&ids[0]).unwrap(), Time(69_589_800));
    assert_eq!(original.word_point(&ids[1]).unwrap(), Time(452_377_800));
    let mut signed = original.clone();
    signed.analysis.timing.source_frames = 16_000;
    signed.analysis.timing.retained_start = 0;
    signed.analysis.timing.retained_end = 16_000;
    signed.analysis.timing.requested_start = Time(-88_200);
    signed.analysis.timing.requested_end = Time(705_511_800);
    let first = &mut signed.analysis.word_points.as_mut().unwrap().anchors[0];
    first.island_start_sample = 0;
    first.island_end_sample = 500;
    first.native_point_cs = 0;
    assert_eq!(signed.word_point(&ids[0]).unwrap(), Time(-88_200));
    let missing = TranscriptWordId::from_bytes([9; 16]).unwrap();
    assert!(original.word(&missing).is_none());
    assert!(original.word_text(&missing).is_none());
    assert_eq!(
        original.word_point(&missing),
        Err(TranscriptError::MissingWord)
    );
    let mut project = Project::default();
    project.transcripts.upsert(original.clone(), false).unwrap();
    let mut editor = Editor::new(project.clone());
    editor
        .apply("Correct reviewed text", |project| {
            project.transcripts.correct_text(
                &original.id,
                &original.segment_ids[0],
                0,
                "Completely different spelling".into(),
            )
        })
        .unwrap();
    let mut expected = original.clone();
    expected.analysis.segments[0].reviewed_text = "Completely different spelling".into();
    expected.edit_revision = 1;
    assert_eq!(
        editor.project().transcripts.get(&original.id),
        Some(&expected)
    );
    assert_eq!(expected.word_point(&ids[0]).unwrap(), Time(69_589_800));
    assert_eq!(expected.word_text(&ids[0]), Some("grün"));
    assert_eq!(
        Project::from_json(&editor.project().to_json(None).unwrap(), None).unwrap(),
        *editor.project()
    );
    assert!(editor.undo());
    assert_eq!(editor.project(), &project);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(
        editor.project().transcripts.get(&original.id),
        Some(&expected)
    );
}

#[test]
fn invalid_utf8_spans_order_support_and_unavailable_native_points_refuse() {
    let valid = record(1, 2);
    let mut split_utf8 = valid.clone();
    split_utf8.analysis.word_points.as_mut().unwrap().anchors[0].byte_end = 3;
    assert_eq!(
        split_utf8.validate(),
        Err(TranscriptError::InvalidWordPoint)
    );
    let mut whitespace = valid.clone();
    whitespace.analysis.word_points.as_mut().unwrap().anchors[0].byte_end = 6;
    assert_eq!(
        whitespace.validate(),
        Err(TranscriptError::InvalidWordPoint)
    );
    let mut overlap = valid.clone();
    overlap.analysis.word_points.as_mut().unwrap().anchors[1] =
        overlap.analysis.word_points.as_ref().unwrap().anchors[0].clone();
    assert_eq!(overlap.validate(), Err(TranscriptError::InvalidWordPoint));
    let mut backwards = valid.clone();
    backwards
        .analysis
        .word_points
        .as_mut()
        .unwrap()
        .anchors
        .swap(0, 1);
    assert_eq!(backwards.validate(), Err(TranscriptError::InvalidWordPoint));
    let mut wrong_segment = valid.clone();
    wrong_segment.analysis.word_points.as_mut().unwrap().anchors[0].segment_index = 1;
    assert_eq!(
        wrong_segment.validate(),
        Err(TranscriptError::InvalidWordPoint)
    );
    for point in [-1, 25, i64::MAX] {
        let mut invalid = valid.clone();
        invalid.analysis.word_points.as_mut().unwrap().anchors[0].native_point_cs = point;
        assert_eq!(
            invalid.word_point(&invalid.word_ids[0]),
            Err(TranscriptError::InvalidWordPoint)
        );
    }
    let mut outside = valid.clone();
    outside.analysis.word_points.as_mut().unwrap().anchors[0].island_end_sample = 320_001;
    assert_eq!(outside.validate(), Err(TranscriptError::InvalidWordPoint));
    let mut empty = valid.clone();
    empty.analysis.word_points.as_mut().unwrap().anchors.clear();
    empty.word_ids.clear();
    assert_eq!(empty.validate(), Err(TranscriptError::InvalidWordPoint));
    let mut missing_ids = valid.clone();
    missing_ids.word_ids.pop();
    assert_eq!(
        missing_ids.validate(),
        Err(TranscriptError::InvalidWordPoint)
    );
    let mut overflow = valid;
    overflow.analysis.timing.source_origin = Time::MAX;
    assert_eq!(overflow.validate(), Err(TranscriptError::TimeOverflow));
}

#[test]
fn word_ids_share_collision_authority_with_records_segments_and_replacements() {
    let first = record(1, 2);
    assert!(TranscriptWordId::parse("00000000000000000000000000000000").is_err());
    assert!(TranscriptWordId::parse("ABCDEF0123456789abcdef0123456789").is_err());
    assert_eq!(
        TranscriptWordId::parse(&first.word_ids[0].as_hex()).unwrap(),
        first.word_ids[0]
    );
    for collision in [
        first.id.as_hex(),
        first.segment_ids[0].as_hex(),
        first.word_ids[1].as_hex(),
    ] {
        let mut invalid = first.clone();
        invalid.word_ids[0] = TranscriptWordId::parse(&collision).unwrap();
        assert_eq!(invalid.validate(), Err(TranscriptError::Collision));
    }
    let mut store = TranscriptStore::default();
    store.upsert(first.clone(), false).unwrap();
    let before = store.clone();
    let mut other = record(2, 1);
    other.word_ids[0] = first.word_ids[0];
    assert_eq!(store.upsert(other, false), Err(TranscriptError::Collision));
    let mut other = record(2, 0);
    other.id = TranscriptId::parse(&first.word_ids[0].as_hex()).unwrap();
    assert_eq!(store.upsert(other, false), Err(TranscriptError::Collision));
    let mut replacement = record(3, 1);
    replacement.media = first.media;
    replacement.word_ids[0] = first.word_ids[0];
    assert_eq!(
        store.upsert(replacement, true),
        Err(TranscriptError::Collision)
    );
    assert_eq!(store, before);
    let mut project = Project::default();
    project.transcripts = store;
    let mut value = serde_json::to_value(&project).unwrap();
    value["transcripts"][0]["word_ids"][1] = value["transcripts"][0]["word_ids"][0].clone();
    assert!(Project::from_json(&value.to_string(), None).is_err());
}

#[test]
fn exact_request_and_project_word_budgets_include_replacement_without_double_counting() {
    let limit = record(1, MAX_WORD_POINTS_PER_REQUEST);
    assert_eq!(
        limit.analysis.timing.retained_frames().unwrap(),
        MAX_WORD_REQUEST_FRAMES
    );
    let mut too_long = limit.clone();
    too_long.analysis.timing.retained_end += 1;
    too_long.analysis.timing.requested_end = Time(14_116_365_900);
    assert_eq!(too_long.validate(), Err(TranscriptError::WordRequestLimit));
    let mut too_many = limit.clone();
    let anchor = too_many.analysis.word_points.as_ref().unwrap().anchors[0].clone();
    too_many
        .analysis
        .word_points
        .as_mut()
        .unwrap()
        .anchors
        .push(anchor);
    assert_eq!(
        too_many.analysis.validate(),
        Err(TranscriptError::WordPointLimit)
    );
    let mut store = TranscriptStore::default();
    for number in 1..=8 {
        store
            .upsert(record(number, MAX_WORD_POINTS_PER_REQUEST), false)
            .unwrap();
    }
    assert_eq!(
        store
            .records()
            .iter()
            .map(|r| r.word_ids.len())
            .sum::<usize>(),
        MAX_WORD_POINTS
    );
    let before = store.clone();
    assert_eq!(
        store.upsert(record(9, 1), false),
        Err(TranscriptError::WordPointLimit)
    );
    assert_eq!(store, before);
    let mut replacement = record(10, MAX_WORD_POINTS_PER_REQUEST);
    replacement.media = MediaId(1);
    store.upsert(replacement.clone(), true).unwrap();
    assert_eq!(store.for_source(MediaId(1), 3), Some(&replacement));
    assert_eq!(
        store
            .records()
            .iter()
            .map(|r| r.word_ids.len())
            .sum::<usize>(),
        MAX_WORD_POINTS
    );
}

#[test]
fn removal_and_undo_keep_exact_word_metadata_and_restore_the_previous_used_format() {
    let legacy = record(1, 0);
    let mut words = record(2, 1);
    words.media = MediaId(u64::MAX);
    let mut project = Project::default();
    project.transcripts.upsert(legacy.clone(), false).unwrap();
    project.transcripts.upsert(words.clone(), false).unwrap();
    let mut editor = Editor::new(project.clone());
    assert_eq!(
        editor
            .apply("Remove word transcript", |project| project
                .remove_source_transcript(&words.id, 0))
            .unwrap(),
        words
    );
    assert_eq!(editor.project().required_version(), 25);
    assert_eq!(editor.project().transcripts.records(), &[legacy]);
    assert_eq!(editor.project().clone().new_media_id(), MediaId(2));
    let removed = editor.project().clone();
    let json = removed.to_json(None).unwrap();
    assert!(!json.contains("word_points") && !json.contains("word_ids"));
    assert_eq!(Project::from_json(&json, None).unwrap(), removed);
    assert!(editor.undo());
    assert_eq!(editor.project(), &project);
    assert_eq!(editor.project().required_version(), 26);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.project(), &removed);
}
