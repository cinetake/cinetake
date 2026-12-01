//! Synthetic PCM and injected reader failures; no filesystem or device access.

use std::cell::Cell;
use std::collections::VecDeque;

use ct_media::{AudioChunk, AudioTimingPrecision};

use super::{read::Reader, *};

struct Fake {
    chunks: VecDeque<Result<AudioChunk, MediaError>>,
    timing: Option<AudioTimingEvidence>,
    reads: usize,
}

impl Reader for Fake {
    fn next(&mut self, _: &dyn Fn() -> bool) -> Result<Option<AudioChunk>, MediaError> {
        self.reads += 1;
        self.chunks.pop_front().transpose()
    }

    fn evidence(&self) -> Option<AudioTimingEvidence> {
        self.timing
    }
}

fn request() -> Request {
    Request {
        source: Source {
            path: "synthetic-only".into(),
            stream_index: Some(3),
        },
        settings: SilenceSettings {
            threshold_db: -40.0,
            window_frames: 4,
            minimum_frames: 4,
            keep_start_frames: 1,
            keep_end_frames: 1,
        },
        limits: Limits {
            max_frames: 100,
            max_candidates: 10,
        },
    }
}

fn time(frames: i64) -> Time {
    Time::from_samples(frames, SAMPLE_RATE)
}

fn fake() -> Fake {
    let values = [vec![0.0; 8], vec![0.5; 4], vec![0.0; 9]].concat();
    let mut position = 0;
    // Deliberately cross both fixed-window and quiet-run boundaries.
    let chunks = values
        .chunks(7)
        .map(|values| {
            let chunk = AudioChunk {
                pts: time(position - 5),
                samples: values.iter().flat_map(|&value| [value, -value]).collect(),
            };
            position += values.len() as i64;
            Ok(chunk)
        })
        .collect();
    Fake {
        chunks,
        timing: Some(AudioTimingEvidence {
            origin: time(-5),
            end: time(16),
            output_frames: 21,
            precision: AudioTimingPrecision::Exact,
            mono_stereo_only: true,
        }),
        reads: 0,
    }
}

#[test]
fn source_ranges_cover_only_received_frames_including_partial_tail() {
    let report = read::analyze_reader(&request(), &|| false, &mut fake()).unwrap();
    assert_eq!(report.source, request().source);
    assert_eq!(report.timing.origin, time(-5));
    assert_eq!(report.timing.end, time(16));
    assert_eq!(
        report.candidates,
        vec![
            Candidate {
                quiet: time(-5)..time(3),
                cut: time(-4)..time(2)
            },
            Candidate {
                quiet: time(7)..time(16),
                cut: time(8)..time(15)
            },
        ]
    );
}

#[test]
fn quantized_consistent_source_coverage_is_reported_without_upgrading_precision() {
    let mut reader = fake();
    reader.timing.as_mut().unwrap().precision = AudioTimingPrecision::QuantizedConsistent;
    let report = read::analyze_reader(&request(), &|| false, &mut reader).unwrap();
    assert_eq!(
        report.timing.precision,
        AudioTimingPrecision::QuantizedConsistent
    );
    assert_eq!(report.candidates.len(), 2);
}

#[test]
fn exact_frame_budget_succeeds_but_one_frame_less_discards_all() {
    let mut request = request();
    request.limits.max_frames = 21;
    assert!(read::analyze_reader(&request, &|| false, &mut fake()).is_ok());
    request.limits.max_frames = 20;
    assert!(matches!(
        read::analyze_reader(&request, &|| false, &mut fake()),
        Err(AnalysisError::FrameLimit)
    ));
}

#[test]
fn candidate_budget_includes_trailing_candidate_at_eof() {
    let mut request = request();
    request.limits.max_candidates = 2;
    assert!(read::analyze_reader(&request, &|| false, &mut fake()).is_ok());
    for limit in [0, 1] {
        request.limits.max_candidates = limit;
        assert!(matches!(
            read::analyze_reader(&request, &|| false, &mut fake()),
            Err(AnalysisError::CandidateLimit)
        ));
    }
}

#[test]
fn late_decode_failure_discards_previously_discovered_quiet_runs() {
    let mut reader = fake();
    reader
        .chunks
        .push_back(Err(MediaError::Unsupported("injected late damage".into())));
    assert!(matches!(
        read::analyze_reader(&request(), &|| false, &mut reader),
        Err(AnalysisError::Media(_))
    ));
    assert_eq!(reader.reads, 4);
}

#[test]
fn missing_or_inconsistent_coverage_never_produces_candidates() {
    for variant in 0..4 {
        let mut reader = fake();
        match variant {
            0 => reader.timing = None,
            1 => reader.timing.as_mut().unwrap().output_frames = 20,
            2 => reader.timing.as_mut().unwrap().end = time(17),
            _ => reader.timing.as_mut().unwrap().origin = Time::MAX,
        }
        assert!(matches!(
            read::analyze_reader(&request(), &|| false, &mut reader),
            Err(AnalysisError::CoverageMismatch | AnalysisError::TimeOverflow)
        ));
    }
}

#[test]
fn cancellation_before_read_after_progress_and_at_final_publication_is_terminal() {
    for interrupt_at in [1, 4, 9] {
        let polls = Cell::new(0);
        let interrupted = || {
            polls.set(polls.get() + 1);
            polls.get() >= interrupt_at
        };
        assert!(matches!(
            read::analyze_reader(&request(), &interrupted, &mut fake()),
            Err(AnalysisError::Cancelled)
        ));
        assert_eq!(polls.get(), interrupt_at);
    }
    let mut reader = fake();
    reader.chunks.push_back(Err(MediaError::Cancelled));
    assert!(matches!(
        read::analyze_reader(&request(), &|| false, &mut reader),
        Err(AnalysisError::Cancelled)
    ));
}

#[test]
fn empty_or_invalid_pcm_is_not_silence() {
    let mut empty = fake();
    empty.chunks.clear();
    assert!(matches!(
        read::analyze_reader(&request(), &|| false, &mut empty),
        Err(AnalysisError::NoAudio)
    ));
    for samples in [vec![0.0], vec![f32::NAN, 0.0], vec![0.0, f32::INFINITY]] {
        let mut reader = fake();
        reader.chunks.push_back(Ok(AudioChunk {
            pts: time(16),
            samples,
        }));
        assert!(matches!(
            read::analyze_reader(&request(), &|| false, &mut reader),
            Err(AnalysisError::Detector(_))
        ));
    }
}

#[test]
fn invalid_configuration_precedes_source_access() {
    let mut request = request();
    for frames in [0, MAX_FRAMES + 1] {
        request.limits.max_frames = frames;
        assert!(matches!(
            analyze(&request, &|| false),
            Err(AnalysisError::InvalidLimits)
        ));
    }
    request.limits.max_frames = MAX_FRAMES;
    request.limits.max_candidates = MAX_CANDIDATES + 1;
    assert!(matches!(
        analyze(&request, &|| false),
        Err(AnalysisError::InvalidLimits)
    ));
    request.limits.max_candidates = 1;
    request.settings.threshold_db = f32::NAN;
    assert!(matches!(
        analyze(&request, &|| false),
        Err(AnalysisError::Detector(_))
    ));
    let request = super::tests::request();
    assert!(matches!(
        analyze(&request, &|| true),
        Err(AnalysisError::Cancelled)
    ));
}

#[test]
fn source_time_conversion_rejects_overflow_without_wrapping() {
    assert_eq!(read::frame_time(time(-2), 3).unwrap(), time(1));
    assert!(matches!(
        read::frame_time(Time::MAX, 1),
        Err(AnalysisError::TimeOverflow)
    ));
    assert!(matches!(
        read::frame_time(Time::ZERO, u64::MAX),
        Err(AnalysisError::TimeOverflow)
    ));
}

#[test]
fn nonstandard_native_layout_discards_provisional_stereo_silence() {
    let mut reader = fake();
    reader.timing.as_mut().unwrap().mono_stereo_only = false;
    assert!(matches!(
        read::analyze_reader(&request(), &|| false, &mut reader),
        Err(AnalysisError::UnsupportedChannelLayout)
    ));
}
