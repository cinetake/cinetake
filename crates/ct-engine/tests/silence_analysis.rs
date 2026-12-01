//! Real generated sources only; no user recordings or capture devices.

#[path = "silence_analysis/fixture.rs"]
mod fixture;

use ct_audio::silence::SilenceSettings;
use ct_engine::silence_analysis::{AnalysisError, Limits, Request, SAMPLE_RATE, Source, analyze};
use ct_media::AudioTimingPrecision;
use ct_model::Time;

fn request(path: &std::path::Path, stream_index: Option<usize>) -> Request {
    Request {
        source: Source {
            path: path.into(),
            stream_index,
        },
        settings: SilenceSettings {
            threshold_db: -50.0,
            window_frames: 480,
            minimum_frames: 4_800,
            keep_start_frames: 480,
            keep_end_frames: 960,
        },
        limits: Limits {
            max_frames: 2 * u64::from(SAMPLE_RATE),
            max_candidates: 10,
        },
    }
}

fn at(frame: i64) -> Time {
    Time::from_samples(frame, SAMPLE_RATE)
}

#[test]
fn generated_wave_reports_exact_runs_without_inventing_a_tail() {
    let fixture = fixture::Fixture::wave(48_000, 48_123);
    let request = request(&fixture.path, None);
    let report = analyze(&request, &|| false).unwrap();
    assert_eq!(report.timing.precision, AudioTimingPrecision::Exact);
    assert_eq!(report.timing.output_frames, 48_123);
    assert_eq!(report.timing.origin, Time::ZERO);
    assert_eq!(report.timing.end, at(48_123));
    assert_eq!(report.candidates.len(), 2);
    assert_eq!(report.candidates[0].quiet, at(0)..at(14_400));
    assert_eq!(report.candidates[0].cut, at(480)..at(13_440));
    assert_eq!(report.candidates[1].quiet, at(33_600)..at(48_123));
    assert_eq!(report.candidates[1].cut, at(34_080)..at(47_163));
    let mut bounded = request;
    bounded.limits.max_frames = 48_122;
    assert!(matches!(
        analyze(&bounded, &|| false),
        Err(AnalysisError::FrameLimit)
    ));
    bounded.limits.max_frames = 48_123;
    bounded.limits.max_candidates = 1;
    assert!(matches!(
        analyze(&bounded, &|| false),
        Err(AnalysisError::CandidateLimit)
    ));
}

#[test]
fn resampled_wave_preserves_real_extent_and_sound_region() {
    let fixture = fixture::Fixture::wave(44_100, 44_100);
    let report = analyze(&request(&fixture.path, None), &|| false).unwrap();
    assert_eq!(report.timing.output_frames, 48_000);
    assert_eq!(report.timing.end, at(48_000));
    assert_eq!(report.candidates.len(), 2);
    // Conversion may ring into adjacent 10-ms windows; known sound stays out.
    assert!(report.candidates[0].cut.end <= at(14_400));
    assert!(report.candidates[1].cut.start >= at(33_600));
    assert_eq!(report.candidates[1].quiet.end, report.timing.end);
}

#[test]
fn generated_aac_matroska_keeps_selected_stream_and_quantized_evidence() {
    let fixture = fixture::Fixture::aac_matroska();
    let info = ct_media::probe(&fixture.path).unwrap();
    assert_eq!(info.audio.len(), 2);
    let quiet = analyze(&request(&fixture.path, Some(info.audio[0].index)), &|| {
        false
    })
    .unwrap();
    let sound = analyze(&request(&fixture.path, Some(info.audio[1].index)), &|| {
        false
    })
    .unwrap();
    assert_eq!(
        quiet.timing.precision,
        AudioTimingPrecision::QuantizedConsistent
    );
    assert_eq!(
        sound.timing.precision,
        AudioTimingPrecision::QuantizedConsistent
    );
    assert_eq!(quiet.candidates.len(), 1);
    assert_eq!(
        quiet.candidates[0].quiet,
        quiet.timing.origin..quiet.timing.end
    );
    assert_eq!(quiet.candidates[0].cut.start, quiet.timing.origin + at(480));
    assert_eq!(quiet.candidates[0].cut.end, quiet.timing.end - at(960));
    assert!(sound.candidates.is_empty());
    for report in [quiet, sound] {
        assert!((47_000..=50_048).contains(&report.timing.output_frames));
        assert_eq!(
            report.timing.end - report.timing.origin,
            at(report.timing.output_frames as i64)
        );
    }
    assert!(matches!(
        analyze(&request(&fixture.path, Some(999)), &|| false),
        Err(AnalysisError::Media(_))
    ));
}
