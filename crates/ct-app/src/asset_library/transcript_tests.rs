//! Private source metadata must not cross reusable-asset boundaries.
use super::*;
use ct_model::transcript::*;
use ct_model::{AudioStreamInfo, Clip, ClipId, ClipSource, MediaId, Time};

pub(crate) fn project(number: u64) -> (Project, ClipId) {
    let mut project = Project::default();
    let clip = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Color([255; 4]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let record = SourceTranscript::new(
        TranscriptId::from_bytes(u128::from(number).to_be_bytes()).unwrap(),
        MediaId(number),
        AudioStreamInfo {
            index: 0,
            sample_rate: 16_000,
            channels: 1,
            codec: "pcm_s16le".into(),
            bit_rate: None,
            title: Some("Private source".into()),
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
                decoder_policy: "owned-v1".into(),
                recognition_policy: "owned-v1".into(),
            },
            timing: TranscriptTiming {
                rate: 16_000,
                precision: TranscriptTimingPrecision::Exact,
                source_origin: Time::ZERO,
                source_frames: 16_000,
                retained_start: 0,
                retained_end: 16_000,
                requested_start: Time::ZERO,
                requested_end: Time::from_millis(1000),
            },
            segments: vec![TranscriptSegmentData {
                start_sample: 0,
                end_sample: 16_000,
                original_text: "Private original\nFür Б".into(),
                reviewed_text: "Private correction".into(),
            }],
        },
        vec![TranscriptSegmentId::from_bytes((1000 + u128::from(number)).to_be_bytes()).unwrap()],
    )
    .unwrap();
    project.transcripts.upsert(record, false).unwrap();
    (project, clip)
}

#[test]
fn captures_and_direct_saves_exclude_only_private_transcripts() {
    let (source, clip) = project(1);
    let before = source.clone();
    let source_json = source.to_json(None).unwrap();
    let mut public = source.clone();
    public.transcripts = Default::default();
    let directory = tempfile::tempdir().unwrap();
    let library = AssetLibrary::new(directory.path().to_owned());
    for kind in [
        AssetKind::Composition,
        AssetKind::Effects,
        AssetKind::Template,
    ] {
        let captured = selection::capture(&source, &[clip], kind).unwrap();
        assert_eq!(
            captured,
            selection::capture(&public, &[clip], kind).unwrap()
        );
        assert!(captured.transcripts.is_empty());

        // Intentionally bypass capture: this is the public persistence boundary.
        let entry = library
            .save_cancellable(&format!("{kind:?}"), kind, &source, &AtomicBool::new(false))
            .unwrap();
        let loaded = library.load(&entry.id).unwrap();
        assert_eq!(loaded, public);
        let stored =
            fs::read_to_string(library.directory(&entry.id).unwrap().join(project_file())).unwrap();
        assert!(!stored.contains("transcripts"));
        assert!(!stored.contains("Private original"));
    }
    assert_eq!(source, before);
    assert_eq!(source.to_json(None).unwrap(), source_json);
    // The ordinary project serialization route deliberately retains the metadata.
    assert_eq!(Project::from_json(&source_json, None).unwrap(), source);
}

#[test]
fn insert_and_effects_preserve_recipient_and_legacy_asset_transcripts() {
    let (legacy, _) = project(1);
    let legacy_before = legacy.clone();
    let (mut recipient, clip) = project(2);
    let private_before = recipient.transcripts.clone();
    selection::insert(
        &mut recipient,
        &legacy,
        "Owned asset",
        0,
        Time::from_millis(1000),
    )
    .unwrap();
    assert_eq!(recipient.transcripts, private_before);
    selection::apply_effects(&mut recipient, &legacy, &[clip]).unwrap();
    assert_eq!(recipient.transcripts, private_before);
    assert_eq!(legacy, legacy_before);
}

pub(crate) fn word_project(number: u64) -> (Project, ClipId) {
    let (mut project, clip) = project(number);
    let previous = project.transcripts.records()[0].clone();
    let mut analysis = previous.analysis;
    analysis.word_points = Some(TranscriptWordPoints {
        method: TranscriptWordPointMethod::DtwFirstLexicalTokenV1,
        anchors: vec![TranscriptWordPointData {
            segment_index: 0,
            byte_start: 0,
            byte_end: 7,
            island_start_sample: 0,
            island_end_sample: 16_000,
            native_point_cs: 1,
            token_id: 42,
        }],
    });
    let record = SourceTranscript::new_with_word_ids(
        previous.id,
        previous.media,
        previous.stream,
        analysis,
        previous.segment_ids,
        vec![TranscriptWordId::from_bytes((10_000 + u128::from(number)).to_be_bytes()).unwrap()],
    )
    .unwrap();
    project.transcripts = Default::default();
    project.transcripts.upsert(record, false).unwrap();
    (project, clip)
}

#[test]
fn word_metadata_is_private_to_format_twenty_six_projects_not_reusable_assets() {
    let (source, clip) = word_project(3);
    let before = source.clone();
    let directory = tempfile::tempdir().unwrap();
    let original_path = directory.path().join("owned-original.ctproj");
    source.save(&original_path).unwrap();
    let original_bytes = fs::read(&original_path).unwrap();
    assert_eq!(source.required_version(), 26);
    assert_eq!(Project::load(&original_path).unwrap(), source);
    let normal: serde_json::Value = serde_json::from_slice(&original_bytes).unwrap();
    assert_eq!(normal["version"], 26);
    assert!(normal["transcripts"][0]["analysis"]["word_points"].is_object());
    assert_eq!(
        normal["transcripts"][0]["word_ids"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    let mut public = source.clone();
    public.transcripts = Default::default();
    let library = AssetLibrary::new(directory.path().join("library"));
    for kind in [
        AssetKind::Composition,
        AssetKind::Effects,
        AssetKind::Template,
    ] {
        let captured = selection::capture(&source, &[clip], kind).unwrap();
        assert_eq!(
            captured,
            selection::capture(&public, &[clip], kind).unwrap()
        );
        assert!(captured.transcripts.is_empty());
        assert_eq!(captured.required_version(), public.required_version());
        // Call the public save boundary directly with the unsanitized source.
        let entry = library
            .save_cancellable(
                &format!("Word privacy {kind:?}"),
                kind,
                &source,
                &AtomicBool::new(false),
            )
            .unwrap();
        assert_eq!(library.load(&entry.id).unwrap(), public);
        let stored =
            fs::read_to_string(library.directory(&entry.id).unwrap().join(project_file())).unwrap();
        let value: serde_json::Value = serde_json::from_str(&stored).unwrap();
        assert_eq!(value["version"], public.required_version());
        assert!(value.get("transcripts").is_none());
        assert!(!stored.contains("word_ids") && !stored.contains("word_points"));
        assert!(!stored.contains("Private original") && !stored.contains("Private correction"));
    }
    assert_eq!(source, before);
    assert_eq!(fs::read(&original_path).unwrap(), original_bytes);
    assert_eq!(
        Project::load(&original_path).unwrap().transcripts,
        source.transcripts
    );
}

#[test]
fn composition_and_effects_assets_drop_quiz_questions() {
    use ct_model::training::{Question, QuestionKind};
    let (mut source, clip) = project(7);
    source.transcripts = Default::default();
    let plain = source.clone();
    source.training.questions.push(Question {
        id: 1,
        time: Time::ZERO,
        prompt: "Private quiz?".into(),
        choices: vec!["a".into(), "b".into(), "c".into()],
        correct: 0,
        correct_feedback: String::new(),
        incorrect_feedback: String::new(),
        kind: QuestionKind::MultipleAnswers,
        correct_choices: vec![0, 2],
        weight: 3,
    });
    assert_eq!(source.required_version(), 49);
    for kind in [AssetKind::Composition, AssetKind::Effects] {
        let captured = selection::capture(&source, &[clip], kind).unwrap();
        assert_eq!(captured, selection::capture(&plain, &[clip], kind).unwrap());
        assert_eq!(captured.required_version(), plain.required_version());
        assert!(!captured.to_json(None).unwrap().contains("Private quiz?"));
    }
    // A template is the whole project, its training included.
    let template = selection::capture(&source, &[clip], AssetKind::Template).unwrap();
    assert_eq!(template.training, source.training);
}
