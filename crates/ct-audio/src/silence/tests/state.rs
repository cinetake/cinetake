use super::*;

fn snapshot(detector: &SilenceDetector) -> (u64, u32, u32, Option<u64>, bool) {
    (
        detector.position,
        detector.window_len,
        detector.window_peak.to_bits(),
        detector.quiet_start,
        detector.finished,
    )
}

#[test]
fn invalid_settings_reject_before_stream_creation() {
    for threshold_db in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -120.001, 0.001] {
        assert!(matches!(
            SilenceDetector::new(SilenceSettings {
                threshold_db,
                ..settings(1, 1, 0, 0)
            }),
            Err(SilenceError::InvalidThreshold)
        ));
    }
    assert!(matches!(
        SilenceDetector::new(settings(0, 1, 0, 0)),
        Err(SilenceError::InvalidWindow)
    ));
    assert!(matches!(
        SilenceDetector::new(settings(1, 0, 0, 0)),
        Err(SilenceError::InvalidMinimum)
    ));
}

#[test]
fn boundary_settings_need_no_rate_or_window_allocation() {
    for threshold_db in [-120.0, 0.0] {
        let mut detector = SilenceDetector::new(SilenceSettings {
            threshold_db,
            ..settings(u32::MAX, 3, 0, 0)
        })
        .unwrap();
        let mut output = Vec::new();
        detector.push(&[0.0; 6], |span| output.push(span)).unwrap();
        assert!(output.is_empty());
        detector.finish(|span| output.push(span));
        assert_eq!(
            output,
            [SilenceSpan {
                quiet: 0..3,
                cut: 0..3
            }]
        );
    }
}

#[test]
fn empty_all_loud_and_too_short_streams_emit_no_candidates() {
    assert!(detect(&[], settings(3, 1, 0, 0)).is_empty());
    assert!(detect(&[0.3; 14], settings(3, 1, 0, 0)).is_empty());
    assert!(detect(&[0.0; 14], settings(3, 8, 0, 0)).is_empty());
}

#[test]
fn malformed_chunks_are_atomic_even_after_their_valid_prefix_would_emit() {
    let mut detector = SilenceDetector::new(settings(2, 2, 0, 0)).unwrap();
    detector
        .push(&[0.0; 4], |_| panic!("quiet run is not closed"))
        .unwrap();
    let before = snapshot(&detector);
    let mut emitted = Vec::new();
    for (chunk, expected) in [
        (vec![0.5, 0.0, 0.0, 0.0, 0.0], SilenceError::OddSampleCount),
        (
            vec![0.5, 0.0, 0.0, 0.0, f32::NAN, 0.0],
            SilenceError::NonFiniteSample,
        ),
        (
            vec![0.5, 0.0, 0.0, 0.0, 0.0, f32::INFINITY],
            SilenceError::NonFiniteSample,
        ),
        (
            vec![0.5, 0.0, 0.0, 0.0, f32::NEG_INFINITY, 0.0],
            SilenceError::NonFiniteSample,
        ),
    ] {
        assert_eq!(
            detector.push(&chunk, |span| emitted.push(span)),
            Err(expected)
        );
        assert_eq!(snapshot(&detector), before);
        assert!(emitted.is_empty());
    }
    detector
        .push(&[], |_| panic!("empty push cannot emit"))
        .unwrap();
    assert_eq!(snapshot(&detector), before);
    detector
        .push(&[f32::MAX, -f32::MAX, 0.0, 0.0], |span| emitted.push(span))
        .unwrap();
    detector.finish(|span| emitted.push(span));
    assert_eq!(
        emitted,
        [SilenceSpan {
            quiet: 0..2,
            cut: 0..2
        }]
    );
}

#[test]
fn position_overflow_rejects_before_emission_and_accepts_the_last_representable_frame() {
    let mut detector = SilenceDetector::new(settings(1, 1, 0, 0)).unwrap();
    // Private boundary fixture represents an already-consumed long stream. The
    // public API still always starts at zero and exposes no seek/reset operation.
    detector.position = u64::MAX - 2;
    detector.quiet_start = Some(u64::MAX - 4);
    let before = snapshot(&detector);
    assert_eq!(
        detector.push(&[1.0; 6], |_| panic!("overflow chunk must not emit")),
        Err(SilenceError::PositionOverflow)
    );
    assert_eq!(snapshot(&detector), before);
    let mut spans = Vec::new();
    detector.push(&[1.0; 4], |span| spans.push(span)).unwrap();
    assert_eq!(detector.position(), u64::MAX);
    assert_eq!(
        spans,
        [SilenceSpan {
            quiet: u64::MAX - 4..u64::MAX - 2,
            cut: u64::MAX - 4..u64::MAX - 2
        }]
    );
    assert_eq!(
        detector.push(&[0.0; 2], |_| panic!("overflow chunk must not emit")),
        Err(SilenceError::PositionOverflow)
    );
    detector
        .push(&[], |_| {
            panic!("empty push at MAX is valid but emits nothing")
        })
        .unwrap();
    detector.finish(|_| panic!("last window was loud"));
}

#[test]
fn finished_stream_rejects_all_pushes_without_changing_emissions() {
    let mut detector = SilenceDetector::new(settings(4, 1, 0, 0)).unwrap();
    detector
        .push(&[0.0; 2], |_| panic!("partial window"))
        .unwrap();
    let mut spans = Vec::new();
    detector.finish(|span| spans.push(span));
    let before = snapshot(&detector);
    assert!(detector.is_finished());
    for samples in [&[][..], &[0.0, 0.0][..], &[f32::NAN][..]] {
        assert_eq!(
            detector.push(samples, |_| panic!("finished stream must not emit")),
            Err(SilenceError::Finished)
        );
        assert_eq!(snapshot(&detector), before);
    }
    detector.finish(|_| panic!("second finish must not emit"));
    assert_eq!(
        spans,
        [SilenceSpan {
            quiet: 0..1,
            cut: 0..1
        }]
    );
    let mut empty = SilenceDetector::new(settings(1, 1, 0, 0)).unwrap();
    empty.finish(|_| panic!("empty input is not a silence run"));
    assert!(empty.is_finished());
    assert_eq!(empty.position(), 0);
}

#[test]
fn padding_near_the_frame_limit_cannot_wrap_into_a_candidate() {
    for (head, tail) in [(u64::MAX, 0), (0, u64::MAX), (u64::MAX, u64::MAX), (2, 2)] {
        let mut detector = SilenceDetector::new(settings(1, 1, head, tail)).unwrap();
        detector.position = u64::MAX;
        detector.quiet_start = Some(u64::MAX - 4);
        detector.finish(|_| panic!("padding exhausts the quiet run"));
        assert!(detector.is_finished());
    }
    let mut detector = SilenceDetector::new(settings(1, 1, 1, 2)).unwrap();
    detector.position = u64::MAX;
    detector.quiet_start = Some(u64::MAX - 4);
    let mut spans = Vec::new();
    detector.finish(|span| spans.push(span));
    assert_eq!(
        spans,
        [SilenceSpan {
            quiet: u64::MAX - 4..u64::MAX,
            cut: u64::MAX - 3..u64::MAX - 2
        }]
    );
}
