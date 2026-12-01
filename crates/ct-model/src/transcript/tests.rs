use super::*;
use crate::{Editor, Project};

fn record(number: u64, segments: usize) -> SourceTranscript {
    SourceTranscript::new(
        TranscriptId::from_bytes(u128::from(number).to_be_bytes()).unwrap(),
        MediaId(number),
        AudioStreamInfo {
            index: 2,
            sample_rate: 48_000,
            channels: 2,
            codec: "pcm_s16le".into(),
            bit_rate: None,
            title: Some("Original microphone Б".into()),
        },
        TranscriptAnalysis {
            word_points: None,
            fingerprint: FileFingerprint {
                sha256: "a".repeat(64),
                bytes: 1_234,
            },
            provenance: TranscriptProvenance {
                language: "de".into(),
                engine_revision: "b".repeat(40),
                helper_build: "c".repeat(64),
                model_sha256: "d".repeat(64),
                vad_sha256: "e".repeat(64),
                decoder_policy: "continuous-source-v1".into(),
                recognition_policy: "bounded-source-v1".into(),
            },
            timing: TranscriptTiming {
                rate: 16_000,
                precision: TranscriptTimingPrecision::Exact,
                source_origin: Time(88_200_000),
                source_frames: 100,
                retained_start: 20,
                retained_end: 36,
                requested_start: Time(89_037_901),
                requested_end: Time(89_743_501),
            },
            segments: (0..segments)
                .map(|_| TranscriptSegmentData {
                    start_sample: 0,
                    end_sample: 16,
                    original_text: "  Original\r\ntext <&> Б  ".into(),
                    reviewed_text: "Reviewed\nFür Б".into(),
                })
                .collect(),
        },
        (0..segments)
            .map(|index| {
                TranscriptSegmentId::from_bytes(
                    (100_000 + u128::from(number) * 10_000 + index as u128).to_be_bytes(),
                )
                .unwrap()
            })
            .collect(),
    )
    .unwrap()
}

#[test]
fn cut_cleanup_and_paste_restore_the_original_transcript_even_after_reimport() {
    use crate::{Clip, ClipSource, MediaInfo, MediaItem};
    let mut p = Project::default();
    let transcript = record(1, 1);
    let id = transcript.media;
    let item = MediaItem {
        id,
        path: "interview.wav".into(),
        name: "Interview".into(),
        info: MediaInfo {
            duration: Time::from_seconds(5.0),
            container: "wav".into(),
            video: vec![],
            audio: vec![transcript.stream.clone()],
            file_size: 1234,
            is_still_image: false,
        },
        cursor: None,
        provenance: None,
    };
    let clip = Clip::new(
        Time::ZERO,
        item.info.duration,
        ClipSource::Media {
            media: id,
            video_stream: None,
            audio_stream: Some(2),
        },
        Time::ZERO,
        Some(item.info.duration),
    );
    let clip = p.timeline.insert_clip(0, clip).unwrap();
    p.media.push(item.clone());
    p.transcripts.upsert(transcript.clone(), false).unwrap();
    let mut content = p.timeline.copy_clips(&[clip]);
    content.retain_media(&p).unwrap();
    p.timeline.tracks[0].clips.clear();
    p.retain_media_items(|_| false);
    let alias = p.new_media_id();
    p.media.push(MediaItem { id: alias, ..item });
    let pasted = content.clone().paste_into(&mut p, Time::ZERO, 0).unwrap();
    assert_eq!(
        p.timeline.clip(pasted[0]).unwrap().source.media_id(),
        Some(id)
    );
    assert_eq!(p.media(id).unwrap().path, p.media(alias).unwrap().path);
    assert_eq!(p.transcripts.for_source(id, 2), Some(&transcript));
    let reopened = Project::from_json(&p.to_json(None).unwrap(), None).unwrap();
    assert_eq!(reopened.transcripts.for_source(id, 2), Some(&transcript));

    let mut unrelated = Project::default();
    unrelated.transcripts.upsert(transcript, false).unwrap();
    let pasted = content.paste_into(&mut unrelated, Time::ZERO, 0).unwrap();
    assert_ne!(
        unrelated
            .timeline
            .clip(pasted[0])
            .unwrap()
            .source
            .media_id(),
        Some(id)
    );
    assert!(unrelated.media(id).is_none());
}

#[test]
fn empty_projects_omit_transcripts_and_used_records_require_only_format_twenty_five() {
    let mut project = Project::default();
    let old = project.to_json(None).unwrap();
    assert!(!old.contains("transcripts"));
    assert_eq!(project.required_version(), 1);
    assert_eq!(
        Project::from_json(&old, None)
            .unwrap()
            .to_json(None)
            .unwrap(),
        old
    );
    project.transcripts.upsert(record(1, 2), false).unwrap();
    assert_eq!(project.required_version(), 25);
    let json = project.to_json(None).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&json).unwrap()["version"],
        25
    );
    let reopened = Project::from_json(&json, None).unwrap();
    assert_eq!(reopened, project);
    assert_eq!(reopened.to_json(None).unwrap(), json);
    assert_eq!(
        reopened.transcripts.records()[0].analysis.segments[0].original_text,
        "  Original\r\ntext <&> Б  "
    );
    let mut quantized = record(2, 1);
    quantized.analysis.timing.precision = TranscriptTimingPrecision::QuantizedConsistent;
    project
        .transcripts
        .upsert(quantized.clone(), false)
        .unwrap();
    let loaded = Project::from_json(&project.to_json(None).unwrap(), None).unwrap();
    assert_eq!(loaded.transcripts.get(&quantized.id), Some(&quantized));
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("owned-transcript.ctproj");
    project.save(&file).unwrap();
    assert_eq!(Project::load(&file).unwrap(), project);
}

#[test]
fn ids_are_exact_nonzero_lowercase_and_collisions_never_replace_silently() {
    let id = TranscriptId::parse("0123456789abcdef0123456789abcdef").unwrap();
    assert_eq!(id.as_hex(), "0123456789abcdef0123456789abcdef");
    assert_eq!(
        serde_json::from_str::<TranscriptId>(&serde_json::to_string(&id).unwrap()).unwrap(),
        id
    );
    for invalid in [
        "00000000000000000000000000000000",
        "0123456789ABCDEF0123456789abcdef",
        "1",
        " xyz ",
    ] {
        assert!(TranscriptId::parse(invalid).is_err());
        assert!(serde_json::from_value::<TranscriptSegmentId>(invalid.into()).is_err());
    }
    let first = record(1, 2);
    let mut store = TranscriptStore::default();
    store.upsert(first.clone(), false).unwrap();
    let before = store.clone();
    assert_eq!(
        store.upsert(first.clone(), false),
        Err(TranscriptError::ReplacementRequired)
    );
    assert_eq!(
        store.upsert(first.clone(), true),
        Err(TranscriptError::Collision)
    );
    let mut other = record(2, 1);
    other.segment_ids[0] = first.segment_ids[0];
    assert_eq!(store.upsert(other, false), Err(TranscriptError::Collision));
    let mut other = record(2, 1);
    other.id = TranscriptId::parse(&first.segment_ids[0].as_hex()).unwrap();
    assert_eq!(store.upsert(other, false), Err(TranscriptError::Collision));
    assert_eq!(store, before);
}

#[test]
fn replacement_requires_confirmation_and_fresh_ids_even_for_smaller_coverage() {
    let first = record(1, 1);
    let mut replacement = record(2, 1);
    replacement.media = first.media;
    replacement.analysis.timing.retained_end = 28;
    replacement.analysis.timing.requested_end = Time(89_434_800);
    replacement.analysis.segments[0].end_sample = 8;
    let mut store = TranscriptStore::default();
    store.upsert(first.clone(), false).unwrap();
    assert_eq!(
        store.upsert(replacement.clone(), false),
        Err(TranscriptError::ReplacementRequired)
    );
    assert_eq!(store.get(&first.id), Some(&first));
    store.upsert(replacement.clone(), true).unwrap();
    assert_eq!(store.records(), std::slice::from_ref(&replacement));
    assert!(store.get(&first.id).is_none());
    assert_eq!(store.for_source(first.media, 2), Some(&replacement));
    assert!(store.for_source(first.media, 0).is_none());
}

#[test]
fn correction_preserves_source_raw_text_ids_and_one_history_step() {
    let original = record(1, 2);
    let id = original.id;
    let segment = original.segment_ids[0];
    let mut project = Project::default();
    project.transcripts.upsert(original.clone(), false).unwrap();
    let mut editor = Editor::new(project.clone());
    assert!(
        !editor
            .apply("same", |project| project.transcripts.correct_text(
                &id,
                &segment,
                0,
                original.analysis.segments[0].reviewed_text.clone()
            ))
            .unwrap()
    );
    assert!(!editor.can_undo());
    assert!(
        editor
            .apply("correct", |project| project.transcripts.correct_text(
                &id,
                &segment,
                0,
                String::new()
            ))
            .unwrap()
    );
    let corrected = editor.project().clone();
    let mut expected = original.clone();
    expected.analysis.segments[0].reviewed_text.clear();
    expected.edit_revision = 1;
    assert_eq!(corrected.transcripts.get(&id), Some(&expected));
    assert_eq!(editor.project().timeline, project.timeline);
    assert_eq!(editor.project().media, project.media);
    assert_eq!(
        editor.apply("stale", |project| project.transcripts.correct_text(
            &id,
            &segment,
            0,
            "wrong owner revision".into()
        )),
        Err(TranscriptError::StaleRevision)
    );
    assert_eq!(editor.project(), &corrected);
    editor.undo();
    assert_eq!(editor.project(), &project);
    assert!(!editor.can_undo());
    editor.redo();
    assert_eq!(editor.project(), &corrected);
    assert_eq!(
        Project::from_json(&corrected.to_json(None).unwrap(), None).unwrap(),
        corrected
    );
}

#[test]
fn revision_exhaustion_and_invalid_edits_leave_the_complete_store_unchanged() {
    let mut original = record(1, 1);
    original.edit_revision = u64::MAX;
    let mut store = TranscriptStore::default();
    store.upsert(original.clone(), false).unwrap();
    let before = store.clone();
    assert_eq!(
        store.correct_text(
            &original.id,
            &original.segment_ids[0],
            u64::MAX,
            "changed".into()
        ),
        Err(TranscriptError::RevisionExhausted)
    );
    assert_eq!(
        store.correct_text(
            &original.id,
            &original.segment_ids[0],
            u64::MAX,
            "x".repeat(MAX_ONE_TEXT_BYTES + 1)
        ),
        Err(TranscriptError::TextLimit)
    );
    assert!(
        !store
            .correct_text(
                &original.id,
                &original.segment_ids[0],
                u64::MAX,
                original.analysis.segments[0].reviewed_text.clone()
            )
            .unwrap()
    );
    assert_eq!(store, before);
}

#[test]
fn literal_nonzero_clock_ceil_ceil_overlap_and_final_cell_semantics_are_preserved() {
    let mut analysis = record(1, 2).analysis;
    analysis.segments[1].start_sample = 1;
    analysis.segments[1].end_sample = 3;
    analysis.validate().unwrap();
    assert_eq!(analysis.timing.retained_frames().unwrap(), 16);
    assert_eq!(analysis.timing.retained_origin().unwrap(), Time(89_082_000));
    assert_eq!(
        analysis.timing.coverage().unwrap(),
        Time(89_037_901)..Time(89_743_501)
    );
    assert_eq!(
        analysis.timing.source_range(&analysis.segments[0]).unwrap(),
        Time(89_082_000)..Time(89_743_501)
    );
    assert_eq!(
        analysis.timing.source_range(&analysis.segments[1]).unwrap(),
        Time(89_126_100)..Time(89_214_300)
    );
    analysis.segments.swap(0, 1);
    analysis.validate().unwrap(); // Original order and legal overlap need no sorting.
    analysis.segments.clear();
    analysis.validate().unwrap(); // Complete analyzed coverage with no recognized speech.
}

#[test]
fn clock_rate_coverage_overflow_and_forged_sample_intervals_refuse() {
    let original = record(1, 1).analysis;
    let changes: [fn(&mut TranscriptAnalysis); 8] = [
        |value: &mut TranscriptAnalysis| value.timing.rate = 48_000,
        |value: &mut TranscriptAnalysis| value.timing.source_frames = 9_600_001,
        |value: &mut TranscriptAnalysis| value.timing.retained_start = 19,
        |value: &mut TranscriptAnalysis| value.timing.retained_end = 35,
        |value: &mut TranscriptAnalysis| value.timing.requested_end = value.timing.requested_start,
        |value: &mut TranscriptAnalysis| value.segments[0].end_sample = 17,
        |value: &mut TranscriptAnalysis| value.segments[0].start_sample = 16,
        |value: &mut TranscriptAnalysis| value.segments[0].original_text = " \n".into(),
    ];
    for change in changes {
        let mut value = original.clone();
        change(&mut value);
        assert!(value.validate().is_err());
    }
    let mut timing = original.timing;
    timing.source_origin = Time(i64::MAX - 44_100);
    assert_eq!(timing.validate(), Err(TranscriptError::TimeOverflow));
    timing.source_origin = Time(-44_100);
    timing.source_frames = 3;
    timing.retained_start = 1;
    timing.retained_end = 3;
    timing.requested_start = Time::ZERO;
    timing.requested_end = Time(44_101);
    assert_eq!(timing.coverage().unwrap(), Time::ZERO..Time(44_101));
    timing.source_origin = Time::ZERO;
    timing.source_frames = 9_600_000;
    timing.retained_start = 0;
    timing.retained_end = 9_600_000;
    timing.requested_end = Time(423_360_000_000);
    assert_eq!(timing.retained_frames().unwrap(), 9_600_000);
}

#[test]
fn aggregate_record_segment_and_original_plus_reviewed_text_budgets_are_exact() {
    let mut records = TranscriptStore::default();
    for number in 1..=64 {
        records.upsert(record(number, 0), false).unwrap();
    }
    let before = records.clone();
    assert_eq!(
        records.upsert(record(65, 0), false),
        Err(TranscriptError::RecordLimit)
    );
    assert_eq!(records, before);
    let mut segments = TranscriptStore::default();
    segments.upsert(record(1, MAX_SEGMENTS), false).unwrap();
    assert_eq!(
        segments.upsert(record(2, 1), false),
        Err(TranscriptError::SegmentLimit)
    );
    let mut full = record(1, 32);
    for segment in &mut full.analysis.segments {
        segment.original_text = "x".repeat(MAX_ONE_TEXT_BYTES);
        segment.reviewed_text = "Б".repeat(MAX_ONE_TEXT_BYTES / 2);
    }
    let mut text = TranscriptStore::default();
    text.upsert(full, false).unwrap();
    let before = text.clone();
    assert_eq!(
        text.upsert(record(2, 1), false),
        Err(TranscriptError::TextLimit)
    );
    assert_eq!(text, before);
    let id = text.records()[0].id;
    let segment_id = text.records()[0].segment_ids[0];
    text.correct_text(&id, &segment_id, 0, String::new())
        .unwrap();
    let mut added = record(2, 1);
    added.analysis.segments[0].original_text = "x".repeat(MAX_ONE_TEXT_BYTES);
    added.analysis.segments[0].reviewed_text.clear();
    let added_id = added.id;
    let added_segment = added.segment_ids[0];
    text.upsert(added, false).unwrap();
    let before = text.clone();
    assert_eq!(
        text.correct_text(&added_id, &added_segment, 0, "x".into()),
        Err(TranscriptError::TextLimit)
    );
    assert_eq!(text, before);
}

#[test]
fn malformed_persisted_records_refuse_but_unavailable_sources_remain_readable() {
    let mut project = Project::default();
    project.transcripts.upsert(record(1, 1), false).unwrap();
    assert!(
        project.media.is_empty(),
        "no filesystem/media availability is a load predicate"
    );
    let json = project.to_json(None).unwrap();
    assert_eq!(
        Project::from_json(&json, None).unwrap().transcripts,
        project.transcripts
    );
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    for (field, invalid) in [
        ("sha256", serde_json::Value::String("bad hash".into())),
        ("bytes", serde_json::Value::from(0)),
    ] {
        let mut changed = value.clone();
        changed["transcripts"][0]["analysis"]["fingerprint"][field] = invalid;
        assert!(Project::from_json(&changed.to_string(), None).is_err());
    }
    let mut duplicate = value.clone();
    let record = duplicate["transcripts"][0].clone();
    duplicate["transcripts"]
        .as_array_mut()
        .unwrap()
        .push(record);
    assert!(Project::from_json(&duplicate.to_string(), None).is_err());
    let mut changed = value;
    changed["transcripts"][0]["analysis"]["segments"][0]["start_sample"] = (-1).into();
    assert!(Project::from_json(&changed.to_string(), None).is_err());
}

#[test]
fn missing_media_bindings_are_reserved_even_at_the_allocator_wrap_boundary() {
    let mut project = Project::default();
    project.transcripts.upsert(record(1, 0), false).unwrap();
    let mut last = record(2, 0);
    last.media = MediaId(u64::MAX);
    project.transcripts.upsert(last, false).unwrap();
    let mut reopened = Project::from_json(&project.to_json(None).unwrap(), None).unwrap();
    assert!(reopened.media.is_empty());
    assert_eq!(reopened.new_media_id(), MediaId(2));
    assert_eq!(reopened.transcripts, project.transcripts);
    assert_eq!(reopened.new_media_id(), MediaId(3));
}
