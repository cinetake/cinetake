//! Literal preparation evidence; no native recognition is substituted or run.
use super::*;
use ct_media::{AudioTimingEvidence, AudioTimingPrecision};

fn input(directory: &Path, profile: backend::ModelProfile) -> (Request, PreparedAudio) {
    let path = directory.join("owned-source");
    std::fs::write(&path, b"literal preparation fixture, no native inference").unwrap();
    let request = Request {
        runtime: RuntimeConfig::installed_profile(profile, path.clone(), path.clone()).unwrap(),
        path,
        stream: 2,
        language: Language::German,
        crop: Time(4_321_801)..Time(66_061_801),
        clock: ClipClock {
            start: Time(7_056_000),
            source_in: Time(4_321_801),
            duration: Time(30_870_000),
            speed_ppm: 2_000_000,
        },
        limit: profile.request_limit(),
    };
    let audio = PreparedAudio {
        pcm16: vec![0; 1400],
        origin: Time(4_365_900),
        frames: 1400,
        source_timing: AudioTimingEvidence {
            origin: Time(-88_200),
            end: Time(70_471_800),
            output_frames: 1600,
            precision: AudioTimingPrecision::QuantizedConsistent,
            mono_stereo_only: true,
        },
        source_frames: 101..1501,
        requested_crop: request.crop.clone(),
    };
    (request, audio)
}

fn segments() -> Vec<RawSegment> {
    vec![
        RawSegment {
            start_sample: 0,
            end_sample: 800,
            text: "  Für 25–30 Jahre. ".into(),
        },
        RawSegment {
            start_sample: 400,
            end_sample: 1400,
            text: "Overlapping original text".into(),
        },
    ]
}

#[test]
fn analysis_preserves_raw_order_text_negative_source_origin_and_ceil_crop_evidence() {
    let directory = tempfile::tempdir().unwrap();
    let (request, audio) = input(directory.path(), backend::ModelProfile::SmallQ8);
    let cancel = AtomicBool::new(false);
    let source = SourcePin::open(&request.path, &cancel).unwrap();
    let raw = segments();
    let report = admitted_report(&request, &source, &audio, &raw, &cancel).unwrap();
    assert_eq!(report.cues.len(), 2);
    assert_eq!(report.cues[0].start, Time(7_078_050));
    assert_eq!(report.cues[0].end, Time(24_718_050));
    assert_eq!(report.cues[1].start, Time(15_898_050));
    assert_eq!(report.cues[1].end, Time(37_926_000));
    let analysis = report.analysis.unwrap();
    assert_eq!(analysis.fingerprint, *source.fingerprint());
    assert_eq!(
        analysis.timing.precision,
        TranscriptTimingPrecision::QuantizedConsistent
    );
    assert_eq!(analysis.timing.source_origin, Time(-88_200));
    assert_eq!(analysis.timing.source_frames, 1600);
    assert_eq!(analysis.timing.retained_start, 101);
    assert_eq!(analysis.timing.retained_end, 1501);
    assert_eq!(analysis.timing.requested_start, Time(4_321_801));
    assert_eq!(analysis.timing.requested_end, Time(66_061_801));
    assert_eq!(analysis.segments.len(), raw.len());
    for (index, saved) in analysis.segments.iter().enumerate() {
        assert_eq!(saved.start_sample, raw[index].start_sample as u64);
        assert_eq!(saved.end_sample, raw[index].end_sample as u64);
        assert_eq!(saved.original_text, raw[index].text);
        assert_eq!(saved.reviewed_text, raw[index].text);
        assert_eq!(report.cues[index].text, raw[index].text);
    }
    assert_eq!(
        analysis.timing.source_range(&analysis.segments[0]).unwrap(),
        Time(4_365_900)..Time(39_645_900)
    );
    assert_eq!(
        analysis.timing.source_range(&analysis.segments[1]).unwrap(),
        Time(22_005_900)..Time(66_061_801),
        "final sample cell is intersected with the requested crop only when deriving source range"
    );
    assert_eq!(analysis.provenance.language, "de");
    assert_eq!(
        analysis.provenance.helper_build,
        request.runtime.profile().build_id()
    );
    assert_eq!(analysis.provenance.model_sha256, backend::MODEL_SHA);
    assert_eq!(analysis.provenance.vad_sha256, backend::VAD_SHA);
    assert!(!analysis.provenance.decoder_policy.contains(':'));
    assert!(!analysis.provenance.recognition_policy.contains(':'));
}

#[test]
fn report_is_all_or_none_and_provenance_distinguishes_profiles_without_model_paths() {
    let directory = tempfile::tempdir().unwrap();
    let (request, mut audio) = input(directory.path(), backend::ModelProfile::LargeV3TurboQ8);
    audio.source_timing.precision = AudioTimingPrecision::Exact;
    let cancel = AtomicBool::new(false);
    let source = SourcePin::open(&request.path, &cancel).unwrap();
    let raw = segments();
    let report = admitted_report(&request, &source, &audio, &raw, &cancel).unwrap();
    let analysis = report.analysis.unwrap();
    assert_eq!(analysis.timing.precision, TranscriptTimingPrecision::Exact);
    assert_eq!(
        analysis.provenance.model_sha256,
        request.runtime.profile().model_sha()
    );
    assert_eq!(
        analysis.provenance.helper_build,
        request.runtime.profile().build_id()
    );
    assert_eq!(
        analysis.provenance.recognition_policy,
        "large-v3-turbo-q8-vad-islands-context8000-support-cpu4-v1"
    );
    let empty = admitted_report(&request, &source, &audio, &[], &cancel).unwrap();
    assert!(empty.cues.is_empty());
    assert!(empty.analysis.unwrap().segments.is_empty());
    let mut invalid = raw.clone();
    invalid[1].end_sample = 1401;
    assert!(admitted_report(&request, &source, &audio, &invalid, &cancel).is_err());
    let mut wrong_timing = audio;
    wrong_timing.source_timing.output_frames = 1601;
    assert!(admitted_report(&request, &source, &wrong_timing, &raw, &cancel).is_err());
    cancel.store(true, Ordering::Release);
    assert_eq!(
        admitted_report(&request, &source, &wrong_timing, &[], &cancel).unwrap_err(),
        "cancelled"
    );
}

#[test]
fn word_analysis_keeps_request_relative_points_before_trim_and_speed_mapping() {
    let directory = tempfile::tempdir().unwrap();
    let (request, audio) = input(directory.path(), backend::ModelProfile::TurboWordPoints);
    let cancel = AtomicBool::new(false);
    let source = SourcePin::open(&request.path, &cancel).unwrap();
    let segments = vec![RawSegment {
        start_sample: 0,
        end_sample: 1400,
        text: "red blue".into(),
    }];
    let tokens = vec![
        backend::RawTextToken {
            segment_index: 0,
            island_start_sample: 0,
            island_end_sample: 1400,
            token_id: 10,
            native_point_cs: 1,
            bytes: b"red".to_vec(),
        },
        backend::RawTextToken {
            segment_index: 0,
            island_start_sample: 0,
            island_end_sample: 1400,
            token_id: 20,
            native_point_cs: 5,
            bytes: b" blue".to_vec(),
        },
    ];
    let report =
        admitted_report_with_tokens(&request, &source, &audio, &segments, Some(&tokens), &cancel)
            .unwrap();
    assert_eq!(report.cues[0].text, "red blue");
    assert_eq!(report.cues[0].start, Time(7_078_050));
    let analysis = report.analysis.unwrap();
    assert_eq!(analysis.timing.source_origin, Time(-88_200));
    assert_eq!(analysis.timing.retained_start, 101);
    let words = analysis.word_points.as_ref().unwrap();
    assert_eq!(words.anchors.len(), 2);
    assert_eq!(
        (words.anchors[0].native_point_cs, words.anchors[0].token_id),
        (1, 10)
    );
    assert_eq!(
        (words.anchors[1].byte_start, words.anchors[1].byte_end),
        (4, 8)
    );
    use ct_model::transcript::{
        SourceTranscript, TranscriptId, TranscriptSegmentId, TranscriptWordId,
    };
    let word_ids = vec![
        TranscriptWordId::from_bytes(3_u128.to_be_bytes()).unwrap(),
        TranscriptWordId::from_bytes(4_u128.to_be_bytes()).unwrap(),
    ];
    let record = SourceTranscript::new_with_word_ids(
        TranscriptId::from_bytes(1_u128.to_be_bytes()).unwrap(),
        ct_model::MediaId(1),
        ct_model::AudioStreamInfo {
            index: 2,
            sample_rate: 48000,
            channels: 1,
            codec: "owned".into(),
            bit_rate: None,
            title: None,
        },
        analysis,
        vec![TranscriptSegmentId::from_bytes(2_u128.to_be_bytes()).unwrap()],
        word_ids.clone(),
    )
    .unwrap();
    assert_eq!(
        record.word_point(&word_ids[0]).unwrap(),
        Time(11_421_900),
        "literal source point remains distinct from the 2x timeline cue clock"
    );
    let mut ambiguous = tokens.clone();
    ambiguous[0].bytes = b"red blue".to_vec();
    ambiguous.pop();
    assert!(
        admitted_report_with_tokens(
            &request,
            &source,
            &audio,
            &segments,
            Some(&ambiguous),
            &cancel
        )
        .is_err()
    );
    assert!(
        admitted_report(&request, &source, &audio, &segments, &cancel).is_err(),
        "word profile cannot lose raw token evidence"
    );
    cancel.store(true, Ordering::Release);
    assert_eq!(
        admitted_report_with_tokens(&request, &source, &audio, &segments, Some(&tokens), &cancel)
            .unwrap_err(),
        "cancelled"
    );
}
