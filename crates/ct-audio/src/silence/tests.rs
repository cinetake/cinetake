use super::*;

mod reference;
mod state;

fn settings(
    window_frames: u32,
    minimum_frames: u64,
    keep_start_frames: u64,
    keep_end_frames: u64,
) -> SilenceSettings {
    SilenceSettings {
        threshold_db: -20.0,
        window_frames,
        minimum_frames,
        keep_start_frames,
        keep_end_frames,
    }
}

fn detect(samples: &[f32], settings: SilenceSettings) -> Vec<SilenceSpan> {
    let mut detector = SilenceDetector::new(settings).unwrap();
    let mut result = Vec::new();
    detector.push(samples, |span| result.push(span)).unwrap();
    detector.finish(|span| result.push(span));
    result
}

#[test]
fn both_channels_absolute_peaks_prevent_cancellation_and_impulse_dilution() {
    let mut samples = vec![0.0; 8 * 6];
    // Each window is four frames. A single sample on either channel makes it loud.
    samples[8] = 0.11;
    samples[9] = -0.11;
    samples[3 * 8 + 7] = -0.11;
    assert_eq!(
        detect(&samples, settings(4, 4, 0, 0)),
        [
            SilenceSpan {
                quiet: 0..4,
                cut: 0..4
            },
            SilenceSpan {
                quiet: 8..12,
                cut: 8..12
            },
            SilenceSpan {
                quiet: 16..24,
                cut: 16..24
            },
        ]
    );
}

#[test]
fn threshold_is_inclusive_and_adjacent_float_above_it_is_loud() {
    let threshold = 0.1_f32;
    let below = f32::from_bits(threshold.to_bits() - 1);
    let above = f32::from_bits(threshold.to_bits() + 1);
    let samples = [
        below, -threshold, threshold, -below, above, 0.0, 0.0, -above, 0.0, -0.0,
    ];
    assert_eq!(
        detect(&samples, settings(1, 1, 0, 0)),
        [
            SilenceSpan {
                quiet: 0..2,
                cut: 0..2
            },
            SilenceSpan {
                quiet: 4..5,
                cut: 4..5
            },
        ]
    );
    let mut zero_db = settings(1, 1, 0, 0);
    zero_db.threshold_db = 0.0;
    assert_eq!(
        detect(&[1.0, -1.0, 1.1, 0.0], zero_db),
        [SilenceSpan {
            quiet: 0..1,
            cut: 0..1
        }]
    );
}

#[test]
fn completed_run_waits_for_a_complete_loud_window_or_eof() {
    let mut detector = SilenceDetector::new(settings(4, 4, 1, 1)).unwrap();
    let mut spans = Vec::new();
    detector.push(&[0.0; 8], |span| spans.push(span)).unwrap();
    assert!(spans.is_empty());
    detector.push(&[0.5, 0.0], |span| spans.push(span)).unwrap();
    assert!(
        spans.is_empty(),
        "the next fixed window is still incomplete"
    );
    detector.push(&[0.0; 6], |span| spans.push(span)).unwrap();
    assert_eq!(
        spans,
        [SilenceSpan {
            quiet: 0..4,
            cut: 1..3
        }]
    );
    detector.finish(|span| spans.push(span));
    detector.finish(|_| panic!("finish must not duplicate completed runs"));
    assert_eq!(detector.position(), 8);
    assert_eq!(spans.len(), 1);
}

#[test]
fn eof_partial_window_uses_actual_length_and_does_not_pad_minimum() {
    assert_eq!(
        detect(&[0.0; 12], settings(4, 6, 1, 2)),
        [SilenceSpan {
            quiet: 0..6,
            cut: 1..4
        }]
    );
    assert!(detect(&[0.0; 10], settings(4, 6, 0, 0)).is_empty());
    let mut samples = vec![0.0; 10];
    samples[9] = 0.2;
    assert_eq!(
        detect(&samples, settings(4, 4, 0, 0)),
        [SilenceSpan {
            quiet: 0..4,
            cut: 0..4
        }]
    );
    assert_eq!(
        detect(&[0.0; 2], settings(4, 1, 0, 0)),
        [SilenceSpan {
            quiet: 0..1,
            cut: 0..1
        }]
    );
}

#[test]
fn minimum_applies_before_padding_and_exhausted_cuts_are_dropped() {
    let quiet = [0.0; 12];
    assert_eq!(
        detect(&quiet, settings(2, 6, 2, 3)),
        [SilenceSpan {
            quiet: 0..6,
            cut: 2..3
        }]
    );
    for (start, end) in [
        (3, 3),
        (7, 0),
        (0, 7),
        (u64::MAX, 1),
        (1, u64::MAX),
        (u64::MAX, u64::MAX),
    ] {
        assert!(detect(&quiet, settings(2, 6, start, end)).is_empty());
    }
    assert!(detect(&quiet, settings(2, 7, 0, 0)).is_empty());
}

#[test]
fn long_stream_emits_incrementally_without_retaining_completed_spans() {
    let mut detector = SilenceDetector::new(settings(2, 2, 0, 0)).unwrap();
    let block = [0.0, 0.0, 0.0, 0.0, 0.2, -0.2, 0.0, 0.0];
    let mut count = 0_u64;
    for _ in 0..100_000 {
        detector
            .push(&block, |span| {
                assert_eq!(
                    span,
                    SilenceSpan {
                        quiet: count * 4..count * 4 + 2,
                        cut: count * 4..count * 4 + 2
                    }
                );
                count += 1;
            })
            .unwrap();
    }
    detector.finish(|_| panic!("the final window was loud"));
    assert_eq!(count, 100_000);
    assert_eq!(detector.position(), 400_000);
    assert!(
        !std::mem::needs_drop::<SilenceDetector>(),
        "detector owns no dynamic storage"
    );
}
