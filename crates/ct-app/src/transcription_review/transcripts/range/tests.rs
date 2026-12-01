use super::*;
use ct_model::transcript::*;
use ct_model::{AudioStreamInfo, MediaId, Speed};

fn record(spans: &[(u64, u64)]) -> SourceTranscript {
    SourceTranscript::new(
        TranscriptId::from_bytes([1; 16]).unwrap(),
        MediaId(7),
        AudioStreamInfo {
            index: 3,
            sample_rate: 16_000,
            channels: 1,
            codec: "generated".into(),
            bit_rate: None,
            title: None,
        },
        TranscriptAnalysis {
            word_points: None,
            fingerprint: FileFingerprint {
                bytes: 1,
                sha256: "a".repeat(64),
            },
            provenance: TranscriptProvenance {
                language: "en".into(),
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
                source_origin: Time(7),
                source_frames: 1000,
                retained_start: 0,
                retained_end: 1000,
                requested_start: Time(7),
                requested_end: Time(44_100_007),
            },
            segments: spans
                .iter()
                .map(|&(start_sample, end_sample)| TranscriptSegmentData {
                    start_sample,
                    end_sample,
                    original_text: "Original source segment".into(),
                    reviewed_text: "Independent correction".into(),
                })
                .collect(),
        },
        (0..spans.len())
            .map(|index| {
                TranscriptSegmentId::from_bytes((100 + index as u128).to_be_bytes()).unwrap()
            })
            .collect(),
    )
    .unwrap()
}

fn clip() -> Clip {
    Clip::new(
        Time(101),
        Time(1_000_000),
        ClipSource::Media {
            media: MediaId(7),
            video_stream: None,
            audio_stream: Some(3),
        },
        Time::ZERO,
        Some(Time(44_100_007)),
    )
}

#[test]
fn stored_id_span_preserves_nested_overlap_and_reports_only_actual_gaps() {
    let record = record(&[(1, 10), (2, 3), (4, 5), (11, 15)]);
    let clip = clip();
    let before = (record.clone(), clip.clone());
    let ids = &record.segment_ids;
    assert_eq!(
        propose(&record, ids[0], ids[2], &clip).unwrap(),
        Proposal {
            source: Time(44_107)..Time(441_007),
            timeline: Time(44_208)..Time(441_108),
            clipped_to_trim: false,
            spans_gaps: false,
        }
    );
    assert_eq!(
        propose(&record, ids[0], ids[3], &clip).unwrap(),
        Proposal {
            source: Time(44_107)..Time(661_507),
            timeline: Time(44_208)..Time(661_608),
            clipped_to_trim: false,
            spans_gaps: true,
        }
    );
    assert_eq!((record, clip), before);
}

#[test]
fn trim_clipping_excludes_removed_gaps_but_does_not_infer_silence() {
    let record = record(&[(1, 3), (10, 15)]);
    let ids = &record.segment_ids;
    let mut clip = clip();
    clip.source_in = Time(88_207);
    clip.duration = Time(44_100);
    assert_eq!(
        propose(&record, ids[0], ids[1], &clip).unwrap(),
        Proposal {
            source: Time(88_207)..Time(132_307),
            timeline: Time(101)..Time(44_201),
            clipped_to_trim: true,
            spans_gaps: false,
        }
    );
    // An explicitly selected envelope can retain only unknown gap material.
    clip.source_in = Time(176_407);
    let gap = propose(&record, ids[0], ids[1], &clip).unwrap();
    assert_eq!(gap.source, Time(176_407)..Time(220_507));
    assert!(gap.spans_gaps && gap.clipped_to_trim);
    clip.source_in = Time(700_000);
    assert_eq!(
        propose(&record, ids[0], ids[1], &clip),
        Err(Error::EmptyRange)
    );
}

#[test]
fn both_boundaries_use_the_ceil_inverse_of_the_actual_floor_clock() {
    let record = record(&[(1, 2)]);
    let id = record.segment_ids[0];
    let mut clip = clip();
    clip.source_in = Time(2);
    clip.speed = Speed::from_ppm(1_500_000);
    let proposal = propose(&record, id, id, &clip).unwrap();
    assert_eq!(proposal.source, Time(44_107)..Time(88_207));
    assert_eq!(proposal.timeline, Time(29_505)..Time(58_905));
    assert_eq!(clip.source_time(Time(29_504)), Time(44_106));
    assert_eq!(clip.source_time(Time(29_505)), Time(44_108));
    assert_eq!(clip.source_time(Time(58_904)), Time(88_206));
    assert_eq!(clip.source_time(Time(58_905)), Time(88_208));
    assert!(!proposal.clipped_to_trim && !proposal.spans_gaps);

    clip.speed = Speed::from_ppm(500_000);
    let slow = propose(&record, id, id, &clip).unwrap();
    assert_eq!(slow.timeline, Time(88_311)..Time(176_511));
    assert_eq!(clip.source_time(Time(88_310)), Time(44_106));
    assert_eq!(clip.source_time(Time(88_311)), Time(44_107));
    assert_eq!(clip.source_time(Time(176_510)), Time(88_206));
    assert_eq!(clip.source_time(Time(176_511)), Time(88_207));
}

#[test]
fn signed_source_origin_and_final_requested_cell_keep_their_literal_bounds() {
    let mut record = record(&[(0, 2)]);
    record.analysis.timing = TranscriptTiming {
        rate: 16_000,
        precision: TranscriptTimingPrecision::QuantizedConsistent,
        source_origin: Time(-88_200),
        source_frames: 10,
        retained_start: 1,
        retained_end: 3,
        requested_start: Time(-44_101),
        requested_end: Time(1),
    };
    record.validate().unwrap();
    let id = record.segment_ids[0];
    assert_eq!(record.source_range(&id).unwrap(), Time(-44_100)..Time(1));
    assert_eq!(
        propose(&record, id, id, &clip()).unwrap(),
        Proposal {
            source: Time::ZERO..Time(1),
            timeline: Time(101)..Time(102),
            clipped_to_trim: true,
            spans_gaps: false,
        }
    );
}

#[test]
fn a_nonempty_source_cell_with_no_timeline_tick_is_refused_without_widening() {
    let mut record = record(&[(0, 1)]);
    record.analysis.timing.retained_end = 1;
    record.analysis.timing.requested_end = Time(8);
    record.validate().unwrap();
    let id = record.segment_ids[0];
    assert_eq!(record.source_range(&id).unwrap(), Time(7)..Time(8));
    let mut clip = clip();
    clip.source_in = Time(6);
    clip.speed = Speed::from_ppm(2_000_000);
    assert_eq!(propose(&record, id, id, &clip), Err(Error::EmptyRange));
    clip.speed = Speed::NORMAL;
    assert_eq!(
        propose(&record, id, id, &clip).unwrap().timeline,
        Time(102)..Time(103)
    );
}

#[test]
fn invalid_ids_order_binding_clocks_and_overflow_cannot_propose_another_occurrence() {
    let mut record = record(&[(1, 2), (3, 4)]);
    let ids = record.segment_ids.clone();
    let mut clip = clip();
    let missing = TranscriptSegmentId::from_bytes([9; 16]).unwrap();
    assert_eq!(
        propose(&record, missing, ids[1], &clip),
        Err(Error::MissingSegment)
    );
    assert_eq!(
        propose(&record, ids[1], ids[0], &clip),
        Err(Error::ReversedSelection)
    );
    record.analysis.segments.swap(0, 1);
    assert_eq!(
        propose(&record, ids[0], ids[0], &clip),
        Err(Error::NonmonotonicSegments)
    );
    record.analysis.segments.swap(0, 1);
    record.analysis.timing.rate = 48_000;
    assert_eq!(
        propose(&record, ids[0], ids[1], &clip),
        Err(Error::InvalidRecord)
    );
    record.analysis.timing.rate = 16_000;
    clip.source = ClipSource::Media {
        media: MediaId(8),
        video_stream: None,
        audio_stream: Some(3),
    };
    assert_eq!(
        propose(&record, ids[0], ids[1], &clip),
        Err(Error::UnsupportedClip)
    );
    clip.source = ClipSource::Media {
        media: record.media,
        video_stream: Some(3),
        audio_stream: Some(0),
    };
    assert_eq!(
        propose(&record, ids[0], ids[1], &clip),
        Err(Error::UnsupportedClip)
    );
    clip.source = ClipSource::Media {
        media: record.media,
        video_stream: None,
        audio_stream: Some(3),
    };
    clip.speed = Speed::STILL;
    assert_eq!(
        propose(&record, ids[0], ids[1], &clip),
        Err(Error::UnsupportedClip)
    );
    clip.speed = Speed::NORMAL;
    clip.duration = Time::ZERO;
    assert_eq!(
        propose(&record, ids[0], ids[1], &clip),
        Err(Error::InvalidClock)
    );
    clip.duration = Time(1_000_000);
    clip.source_len = Some(Time(1));
    assert_eq!(
        propose(&record, ids[0], ids[1], &clip),
        Err(Error::InvalidClock)
    );
    clip.source_len = None;
    clip.start = Time::MAX;
    assert_eq!(
        propose(&record, ids[0], ids[1], &clip),
        Err(Error::TimeOverflow)
    );
    clip.start = Time(101);
    clip.source_in = Time::MAX;
    assert_eq!(
        propose(&record, ids[0], ids[1], &clip),
        Err(Error::TimeOverflow)
    );
}
