use super::*;

pub(crate) fn example() -> RecordingSpec {
    RecordingSpec {
        package_id: "pkg_owned_recording".into(),
        created_at: "2026-11-11T12:34:56.123+01:00".into(),
        generator_name: "Owned test writer".into(),
        generator_version: "1".into(),
        language: Some("en-US".into()),
        title: Some("Literal <b>title</b> & \"quoted\"".into()),
        range_duration: 2_822_400_000,
        media: RecordingMetadata {
            width: 160,
            height: 90,
            duration: 2_822_400_000,
            frame_rate: FrameRate { num: 30, den: 1 },
            audio_streams: vec![AudioStream {
                sample_rate: 48000,
                channels: 2,
                language: Some("en-US".into()),
            }],
        },
        chapters: vec![Chapter {
            id: "chp_1".into(),
            start: 352_800_000,
            title: "Setup · Einrichtung".into(),
        }],
        rights: Rights::default(),
        provenance: Provenance::default(),
        disclosure: Disclosure::default(),
    }
}
fn file() -> FileIdentity {
    FileIdentity {
        bytes: 123,
        sha256: [0xab; 32],
    }
}

#[test]
fn recording_profile_keeps_literal_text_exact_chapters_and_partial_final_frame() {
    let mut spec = example();
    spec.media.duration += 23_520_000;
    let json = spec.to_json(file(), None).unwrap();
    let v: serde_json::Value = serde_json::from_slice(&json).unwrap();
    assert_eq!(v["version"], "1.0");
    assert_eq!(v["kind"], "recording");
    assert_eq!(v["media"].as_array().unwrap().len(), 1);
    assert_eq!(v["media"][0]["duration"], spec.media.duration);
    assert_eq!(
        v["media"][0]["provenance"],
        serde_json::json!({"status":"unknown","reasons":[]})
    );
    assert_eq!(v["recording"]["title"], spec.title.unwrap());
    assert_eq!(
        v["recording"]["chapters"],
        serde_json::json!([{"id":"chp_1","start":352_800_000u64,"title":"Setup · Einrichtung"}])
    );
    assert!(v["recording"].get("transcript").is_none());
    assert!(v.get("rangeDuration").is_none());
    assert_eq!(v["files"][0]["sha256"], "ab".repeat(32));
    assert_eq!(v["files"][0]["path"], MEDIA_PATH);
    assert_eq!(
        v["disclosure"],
        serde_json::json!({"deepfake":"unreviewed","platformFlags":{"youtubeGenAi":"unreviewed"}})
    );
}

#[test]
fn point_ranges_excluded_end_and_unsafe_output_metadata_refuse() {
    let original = example();
    let mut bad = original.clone();
    bad.range_duration = 0;
    assert!(bad.validate().is_err());
    bad = original.clone();
    bad.media.duration += 23_520_000;
    bad.chapters[0].start = bad.range_duration;
    assert!(
        bad.validate().is_err(),
        "excluded range end remains outside despite a partial output frame"
    );
    bad = original.clone();
    bad.chapters.push(bad.chapters[0].clone());
    assert!(bad.validate().is_err());
    bad = original.clone();
    bad.media.duration = MAX_DURATION + 1;
    assert!(bad.validate().is_err());
    bad = original.clone();
    bad.media.width = 8192;
    bad.media.height = 8192;
    assert!(bad.validate().is_err());
    bad = original.clone();
    bad.media.frame_rate = FrameRate { num: 60, den: 2 };
    assert!(bad.validate().is_err());
    bad.media.frame_rate = FrameRate { num: 121, den: 1 };
    assert!(bad.validate().is_err());
    bad.media.frame_rate = FrameRate {
        num: 120000,
        den: 1001,
    };
    assert!(bad.validate().is_ok());
    bad.media.audio_streams[0].channels = 3;
    assert!(bad.validate().is_err());
    assert!(
        original
            .to_json(
                FileIdentity {
                    bytes: MAX_SAFE + 1,
                    ..file()
                },
                None
            )
            .is_err()
    );
}

#[test]
fn reviewed_declarations_and_synthetic_segments_are_preserved_not_inferred() {
    let mut spec = example();
    spec.provenance = Provenance {
        status: ProvenanceStatus::Synthetic,
        reasons: vec!["ai-voice".into(), "vendor-plate".into()],
        asserted_by: Some(Assertion {
            kind: AssertionKind::User,
            name: "Literal author <x>".into(),
        }),
        segments: Some(vec![
            Segment {
                stream: SegmentStream::Video(VideoStream::Video),
                start: 100,
                duration: 100,
                reasons: vec!["vendor-plate".into()],
            },
            Segment {
                stream: SegmentStream::Audio(0),
                start: 0,
                duration: 200,
                reasons: vec!["ai-voice".into()],
            },
        ]),
        segments_complete: Some(true),
    };
    let json = spec.to_json(file(), None).unwrap();
    let value: serde_json::Value = serde_json::from_slice(&json).unwrap();
    assert_eq!(
        value["media"][0]["provenance"],
        serde_json::to_value(&spec.provenance).unwrap()
    );
    assert_eq!(value["disclosure"]["deepfake"], "unreviewed");
    spec.provenance.segments.as_mut().unwrap()[1].start = u64::MAX;
    assert!(spec.validate().is_err());
    spec.provenance = Provenance {
        status: ProvenanceStatus::DeclaredNonSynthetic,
        asserted_by: Some(Assertion {
            kind: AssertionKind::Generator,
            name: "Writer".into(),
        }),
        ..Default::default()
    };
    assert!(spec.validate().is_err());
    spec.provenance.asserted_by.as_mut().unwrap().kind = AssertionKind::User;
    assert!(spec.validate().is_ok());
    spec.disclosure.deepfake = ReviewState::No;
    assert!(spec.validate().is_err());
    spec.disclosure.reviewed_by = Some(Reviewer {
        name: "Author".into(),
        reviewed_at: "2026-11-11T12:00:00Z".into(),
    });
    assert!(spec.validate().is_ok());
}

#[test]
fn metadata_calendar_language_and_declared_license_contracts() {
    let mut spec = example();
    for invalid in [
        "2026-02-29T00:00:00Z",
        "2024-02-30T00:00:00Z",
        "2026-11-11T24:00:00Z",
        "2026-11-11T12:00:00",
        "2026-11-11T12:00:00+24:00",
        "2026-11-11T12:00:00.1234567890Z",
    ] {
        spec.created_at = invalid.into();
        assert!(spec.validate().is_err(), "{invalid}");
    }
    spec.created_at = "2024-02-29T12:00:00.123456789-03:30".into();
    assert!(spec.validate().is_ok());
    spec.language = Some("../en".into());
    assert!(spec.validate().is_err());
    spec.language = None;
    spec.title = Some("🙂".repeat(513));
    assert!(spec.validate().is_err());
    spec.title = None;
    spec.rights.license_attached = true;
    assert!(spec.to_json(file(), None).is_err());
    let v: serde_json::Value =
        serde_json::from_slice(&spec.to_json(file(), Some(file())).unwrap()).unwrap();
    assert_eq!(v["media"][0]["rights"]["licensePath"], LICENSE_PATH);
    assert_eq!(v["files"].as_array().unwrap().len(), 2);
    let dto = serde_json::to_vec(&spec.media).unwrap();
    assert_eq!(
        serde_json::from_slice::<RecordingMetadata>(&dto).unwrap(),
        spec.media
    );
}
