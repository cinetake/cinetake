use super::*;
use crate::transcript::{
    FileFingerprint, TranscriptAnalysis, TranscriptProvenance, TranscriptSegmentData,
    TranscriptTiming, TranscriptTimingPrecision,
};
use crate::{AudioStreamInfo, Clip, ClipSource, Editor, MediaInfo, MediaItem, Project, Time};

fn record(number: u64) -> SourceTranscript {
    SourceTranscript::new(
        TranscriptId::from_bytes(u128::from(number).to_be_bytes()).unwrap(),
        MediaId(number),
        AudioStreamInfo {
            index: 3,
            sample_rate: 16_000,
            channels: 1,
            codec: "generated".into(),
            bit_rate: None,
            title: Some("Original source".into()),
        },
        TranscriptAnalysis {
            word_points: None,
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
                recognition_policy: "owned-v1".into(),
            },
            timing: TranscriptTiming {
                rate: 16_000,
                precision: TranscriptTimingPrecision::QuantizedConsistent,
                source_origin: Time(7),
                source_frames: 16_000,
                retained_start: 0,
                retained_end: 16_000,
                requested_start: Time(7),
                requested_end: Time(705_600_007),
            },
            segments: vec![TranscriptSegmentData {
                start_sample: 1,
                end_sample: 16_000,
                original_text: "  Original\r\nFür Б  ".into(),
                reviewed_text: "Independent correction".into(),
            }],
        },
        vec![TranscriptSegmentId::from_bytes((1000 + u128::from(number)).to_be_bytes()).unwrap()],
    )
    .unwrap()
}

#[test]
fn removal_returns_the_exact_record_at_max_revision_and_preserves_other_order() {
    let first = record(1);
    let mut selected = record(2);
    selected.edit_revision = u64::MAX;
    let last = record(3);
    let mut store = TranscriptStore(vec![first.clone(), selected.clone(), last.clone()]);
    let before = store.clone();
    assert_eq!(
        store.remove(&selected.id, u64::MAX - 1),
        Err(TranscriptError::StaleRevision)
    );
    assert_eq!(store, before);
    assert_eq!(
        store.remove(&record(4).id, 0),
        Err(TranscriptError::MissingRecord)
    );
    assert_eq!(store, before);
    assert_eq!(store.remove(&selected.id, u64::MAX).unwrap(), selected);
    assert_eq!(store.records(), &[first, last]);
    let after = store.clone();
    assert_eq!(
        store.remove(&selected.id, u64::MAX),
        Err(TranscriptError::MissingRecord)
    );
    assert_eq!(store, after);
}

#[test]
fn removal_validates_the_entire_store_before_mutating_any_record() {
    let selected = record(1);
    let mut invalid = record(2);
    invalid.analysis.timing.rate = 0;
    // Private construction represents invalid in-memory input, never relaxed loading.
    let mut store = TranscriptStore(vec![selected.clone(), invalid]);
    let before = store.clone();
    assert_eq!(
        store.remove(&selected.id, 0),
        Err(TranscriptError::InvalidTiming)
    );
    assert_eq!(store, before);
    let mut project = Project::default();
    project.transcripts = store;
    let before = project.clone();
    assert_eq!(
        project.remove_source_transcript(&selected.id, 0),
        Err(TranscriptError::InvalidTiming)
    );
    assert_eq!(project, before);
}

#[test]
fn successful_removal_retains_orphan_reservations_but_refusal_adds_none() {
    let first = record(1);
    let mut last = record(2);
    last.media = MediaId(u64::MAX);
    let mut project = Project::default();
    project.transcripts = TranscriptStore(vec![first.clone(), last.clone()]);
    let mut refused = project.clone();
    assert_eq!(
        refused.remove_source_transcript(&first.id, 1),
        Err(TranscriptError::StaleRevision)
    );
    // Clear only the store through its standalone API to expose whether the
    // failed Project operation secretly changed its runtime reservation ledger.
    refused.transcripts.remove(&first.id, 0).unwrap();
    refused.transcripts.remove(&last.id, 0).unwrap();
    assert_eq!(refused.new_media_id(), MediaId(1));

    project.remove_source_transcript(&first.id, 0).unwrap();
    assert_eq!(project.clone().new_media_id(), MediaId(2));
    project.remove_source_transcript(&last.id, 0).unwrap();
    assert!(project.transcripts.is_empty() && project.media.is_empty());
    assert_eq!(project.clone().new_media_id(), MediaId(2));
    let mut reservations = project.media_id_reservations();
    assert_eq!(reservations.allocate_from(u64::MAX), MediaId(2));
    let json = project.to_json(None).unwrap();
    assert!(!json.contains("reserved_media_ids"));
    assert!(!json.contains("transcripts"));
    // Opening saved content starts new runtime ownership; no issuance history
    // is invented or added to the project schema for a removed orphan.
    assert_eq!(
        Project::from_json(&json, None).unwrap().new_media_id(),
        MediaId(1)
    );
}

#[test]
fn one_removal_transaction_undo_redo_and_reopen_preserve_all_other_project_content() {
    let directory = tempfile::tempdir().unwrap();
    let source_path = directory.path().join("owned-source.bin");
    let source_bytes = b"owned fixture bytes; no decoder or audio device";
    std::fs::write(&source_path, source_bytes).unwrap();
    let selected = record(1);
    let other = record(2);
    let mut project = Project::default();
    project.settings.background = [17, 34, 51, 255];
    project.media.push(MediaItem {
        id: selected.media,
        path: source_path.clone(),
        name: "Owned source".into(),
        cursor: None,
        info: MediaInfo {
            duration: Time::from_millis(1000),
            container: "generated".into(),
            video: vec![],
            audio: vec![selected.stream.clone()],
            file_size: source_bytes.len() as u64,
            is_still_image: false,
        },
        provenance: None,
    });
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Media {
                    media: selected.media,
                    video_stream: None,
                    audio_stream: Some(3),
                },
                Time::ZERO,
                Some(Time::from_millis(1000)),
            ),
        )
        .unwrap();
    project
        .timeline
        .captions
        .add(Time::ZERO, Time::from_millis(1000), "Manual caption".into());
    project.timeline.add_marker(Time(1), "Owned marker");
    project.transcripts = TranscriptStore(vec![selected.clone(), other.clone()]);
    let before = project.clone();
    let mut expected = project.clone();
    expected.transcripts = TranscriptStore(vec![other]);
    let mut editor = Editor::new(project);
    assert_eq!(
        editor.apply("Remove saved transcript", |project| project
            .remove_source_transcript(&selected.id, 1)),
        Err(TranscriptError::StaleRevision)
    );
    assert!(!editor.can_undo());
    assert_eq!(editor.project(), &before);
    assert_eq!(
        editor
            .apply("Remove saved transcript", |project| project
                .remove_source_transcript(&selected.id, 0))
            .unwrap(),
        selected
    );
    assert_eq!(editor.project(), &expected);
    assert_eq!(editor.undo_label(), Some("Remove saved transcript"));
    assert_eq!(editor.project().required_version(), 25);
    let saved = directory.path().join("owned-project.ctproj");
    editor.project().save(&saved).unwrap();
    assert_eq!(Project::load(&saved).unwrap(), expected);
    assert_eq!(std::fs::read(&source_path).unwrap(), source_bytes);
    assert!(editor.undo());
    assert_eq!(editor.project(), &before);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.project(), &expected);
    assert!(!editor.can_redo());
    assert_eq!(std::fs::read(&source_path).unwrap(), source_bytes);
}

#[test]
fn removing_the_last_record_restores_the_preexisting_required_format() {
    for with_caption in [false, true] {
        let mut original = Project::default();
        if with_caption {
            original
                .timeline
                .captions
                .add(Time::ZERO, Time(1), "Manual".into());
        }
        let old_version = original.required_version();
        assert_eq!(old_version, if with_caption { 3 } else { 1 });
        let record = record(1);
        let mut project = original.clone();
        project.transcripts.upsert(record.clone(), false).unwrap();
        assert_eq!(project.required_version(), 25);
        let mut editor = Editor::new(project.clone());
        editor
            .apply("Remove last", |project| {
                project.remove_source_transcript(&record.id, 0)
            })
            .unwrap();
        assert_eq!(editor.project(), &original);
        assert_eq!(editor.project().required_version(), old_version);
        let json = editor.project().to_json(None).unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["version"], old_version);
        assert!(value.get("transcripts").is_none());
        assert_eq!(Project::from_json(&json, None).unwrap(), original);
        assert!(editor.undo());
        assert_eq!(editor.project(), &project);
        assert!(!editor.can_undo());
        assert!(editor.redo());
        assert_eq!(editor.project(), &original);
    }
}
