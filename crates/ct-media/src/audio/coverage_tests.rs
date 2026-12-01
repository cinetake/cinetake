//! Real native decode paths over owned generated PCM; no devices or user media.
use super::*;
use crate::audio::integrity_tests::Fault;

mod fixture;
use fixture::{Fixture, read_all};

fn timing_failure(result: Result<Option<AudioChunk>>) -> AudioTimingError {
    match result {
        Err(MediaError::AudioIntegrity(AudioDecodeFailure::Timing(error))) => error,
        _ => panic!("expected timing rejection"),
    }
}

#[test]
fn generated_wave_and_selected_matroska_preserve_pcm_and_classify_timestamp_resolution() {
    for rate in [44_100, 48_000] {
        for matroska in [false, true] {
            let fixture = Fixture::new(rate, matroska);
            let mut decoder = fixture.continuous();
            if matroska {
                assert_eq!(decoder.time_base, ffmpeg::Rational(1, 1000));
            }
            assert_eq!(decoder.timing_evidence(), None);
            assert_eq!(read_all(&mut decoder), fixture.samples);
            assert_eq!(
                decoder.timing_evidence(),
                Some(AudioTimingEvidence {
                    mono_stereo_only: true,
                    origin: Time::ZERO,
                    end: Time::from_samples(16_384, rate),
                    output_frames: 16_384,
                    precision: if matroska {
                        AudioTimingPrecision::QuantizedConsistent
                    } else {
                        AudioTimingPrecision::Exact
                    },
                })
            );
            assert!(decoder.next_chunk().unwrap().is_none());
        }
    }
}

#[test]
fn converted_matroska_keeps_native_evidence_and_exact_output_clock_through_drain() {
    for (input, output) in [(44_100, 48_000), (48_000, 44_100)] {
        let fixture = Fixture::new(input, true);
        let mut reference = fixture.open(output, AudioDecodePolicy::Tolerant);
        let expected = read_all(&mut reference);
        let mut decoder = fixture.open(output, AudioDecodePolicy::RequireContinuousTiming);
        let actual = read_all(&mut decoder);
        assert_eq!(actual, expected);
        let frames = actual.len() as u64 / 2;
        assert_eq!(
            decoder.timing_evidence(),
            Some(AudioTimingEvidence {
                mono_stereo_only: true,
                origin: Time::ZERO,
                end: Time::from_samples(frames as i64, output),
                output_frames: frames,
                precision: AudioTimingPrecision::QuantizedConsistent,
            })
        );
        assert!(frames.abs_diff(16_384 * u64::from(output) / u64::from(input)) <= 1);
    }
}

#[test]
fn generated_aac_recording_keeps_the_same_decoded_pcm_and_contiguous_output() {
    let fixture = Fixture::encoded(48_000, true, "aac");
    let sequence = |decoder: &mut AudioDecoder| {
        let mut origin = None;
        let mut frames = 0;
        let mut chunks = Vec::new();
        while let Some(chunk) = decoder.next_chunk().unwrap() {
            let anchor = *origin.get_or_insert(chunk.pts);
            assert_eq!(chunk.pts, anchor + Time::from_samples(frames, 48_000));
            frames += chunk.frames(2) as i64;
            chunks.push((chunk.pts, chunk.samples));
        }
        (origin.unwrap(), frames, chunks)
    };
    let expected = sequence(&mut fixture.open(48_000, AudioDecodePolicy::Tolerant));
    let mut decoder = fixture.continuous();
    assert_eq!(decoder.time_base, ffmpeg::Rational(1, 1000));
    let actual = sequence(&mut decoder);
    assert_eq!(actual, expected);
    assert!(
        actual.1 >= 16_384,
        "codec padding is decoded, not original-file completeness evidence"
    );
    assert_eq!(
        decoder.timing_evidence(),
        Some(AudioTimingEvidence {
            mono_stereo_only: true,
            origin: actual.0,
            end: actual.0 + Time::from_samples(actual.1, 48_000),
            output_frames: actual.1 as u64,
            precision: AudioTimingPrecision::QuantizedConsistent,
        })
    );
}

#[test]
fn actual_frames_require_reported_pts_and_reject_gap_overlap_and_best_effort_conflict() {
    let fixture = Fixture::new(48_000, false);
    for case in 0..5 {
        let mut decoder = fixture.continuous();
        let first = decoder.next_chunk().unwrap().unwrap();
        let expected = first.frames(2) as i64;
        let (pts, best) = match case {
            0 => (None, Some(expected)),
            1 => (Some(expected + 1), Some(expected + 1)),
            2 => (Some(expected - 1), Some(expected - 1)),
            3 => (Some(expected), Some(expected + 1)),
            _ => (Some(i64::MAX), Some(i64::MAX)),
        };
        decoder.test_fault = Some(Fault::Timing {
            pts,
            best_effort: best,
            rate: None,
        });
        let error = timing_failure(decoder.next_chunk());
        if case == 0 {
            assert_eq!(error, AudioTimingError::MissingTimestamp);
        } else {
            assert!(matches!(error, AudioTimingError::TimestampMismatch { .. }));
        }
        assert_eq!(decoder.timing_evidence(), None);
        assert_eq!(
            timing_failure(decoder.next_chunk_interruptible(|| panic!("failure precedes polling"))),
            error
        );
        assert!(
            matches!(decoder.seek(Time::ZERO), Err(MediaError::AudioIntegrity(AudioDecodeFailure::Timing(actual))) if actual == error)
        );
    }
}

#[test]
fn coarse_observable_jump_and_native_rate_change_reject_without_new_pcm() {
    let fixture = Fixture::new(48_000, true);
    for changed_rate in [false, true] {
        let mut decoder = fixture.continuous();
        let first = decoder.next_chunk().unwrap().unwrap();
        let expected = Time::from_samples(first.frames(2) as i64, 48_000).to_rational(1, 1000);
        let raw = if changed_rate {
            expected
        } else {
            expected + 10
        };
        decoder.test_fault = Some(Fault::Timing {
            pts: Some(raw),
            best_effort: Some(raw),
            rate: changed_rate.then_some(44_100),
        });
        let error = timing_failure(decoder.next_chunk());
        if changed_rate {
            assert_eq!(error, AudioTimingError::RateChanged);
        } else {
            assert_eq!(
                error,
                AudioTimingError::TimestampMismatch {
                    expected,
                    actual: raw
                }
            );
        }
        assert_eq!(decoder.timing_evidence(), None);
    }
}

#[test]
fn output_pts_and_tail_end_are_checked_on_actual_produced_frames() {
    let fixture = Fixture::new(48_000, false);
    for (start_ticks, end_ticks) in [(1, 0), (0, 1)] {
        let mut decoder = fixture.continuous();
        decoder.test_fault = Some(Fault::OutputTiming {
            start_ticks,
            end_ticks,
        });
        assert_eq!(
            timing_failure(decoder.next_chunk()),
            AudioTimingError::OutputPosition
        );
        assert_eq!(decoder.timing_evidence(), None);
        assert_eq!(
            timing_failure(decoder.next_chunk()),
            AudioTimingError::OutputPosition
        );
    }
}

#[test]
fn cancellation_is_resumable_but_continuous_mode_cannot_seek_or_erase_damage() {
    let fixture = Fixture::new(48_000, false);
    let mut decoder = fixture.continuous();
    assert!(matches!(
        decoder.next_chunk_interruptible(|| true),
        Err(MediaError::Cancelled)
    ));
    assert_eq!(read_all(&mut decoder), fixture.samples);
    let before = decoder.decoded_until;
    assert!(matches!(
        decoder.seek(Time::ZERO),
        Err(MediaError::AudioIntegrity(AudioDecodeFailure::Timing(
            AudioTimingError::SeekUnsupported
        )))
    ));
    assert_eq!(
        decoder.decoded_until, before,
        "seek failed before resetting native or output state"
    );
    assert_eq!(decoder.timing_evidence(), None);
    assert_eq!(
        timing_failure(decoder.next_chunk()),
        AudioTimingError::SeekUnsupported
    );
    let mut decoder = fixture.continuous();
    decoder.test_fault = Some(Fault::CorruptPacket);
    assert!(matches!(
        decoder.next_chunk(),
        Err(MediaError::AudioIntegrity(
            AudioDecodeFailure::CorruptPacket
        ))
    ));
    assert!(matches!(
        decoder.next_chunk(),
        Err(MediaError::AudioIntegrity(
            AudioDecodeFailure::CorruptPacket
        ))
    ));
}

#[test]
fn existing_modes_keep_timing_fallback_and_seek_without_coverage_claims() {
    let fixture = Fixture::new(48_000, false);
    for policy in [
        AudioDecodePolicy::Tolerant,
        AudioDecodePolicy::RejectObservedDamage,
    ] {
        let mut decoder = fixture.open(48_000, policy);
        decoder.test_fault = Some(Fault::Timing {
            pts: None,
            best_effort: Some(0),
            rate: None,
        });
        assert!(decoder.next_chunk().unwrap().is_some());
        decoder.seek(Time::ZERO).unwrap();
        assert!(decoder.next_chunk().unwrap().is_some());
        assert_eq!(decoder.timing_evidence(), None);
    }
}
