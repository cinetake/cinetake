use super::*;

#[derive(Debug, PartialEq)]
struct Snapshot {
    position: u64,
    cursor: usize,
    ring: Vec<[f32; 2]>,
    buffer: Vec<Complex<f64>>,
    scratch: Vec<Complex<f64>>,
    output: SpectrumFrame,
}

fn snapshot(analyzer: &SpectrumAnalyzer) -> Snapshot {
    Snapshot {
        position: analyzer.position,
        cursor: analyzer.cursor,
        ring: analyzer.ring.to_vec(),
        buffer: analyzer.buffer.to_vec(),
        scratch: analyzer.scratch.clone(),
        output: (*analyzer.output).clone(),
    }
}

#[test]
fn complete_chunk_validation_precedes_mutation_and_every_callback() {
    let prefix = signal(2399, |index| [sine(index, 13, 0.2), sine(index, 47, 0.4)]);
    let mut analyzer = SpectrumAnalyzer::new();
    analyzer.push(&prefix, |_| panic!("early output")).unwrap();
    let before = snapshot(&analyzer);
    let cases = [
        (vec![0.125, -0.25, 0.5], SpectrumError::OddSampleCount),
        (
            vec![0.125, -0.25, f32::NAN, 0.0],
            SpectrumError::NonFiniteSample,
        ),
        (
            vec![0.125, -0.25, 0.0, f32::INFINITY],
            SpectrumError::NonFiniteSample,
        ),
        (
            vec![0.125, -0.25, f32::NEG_INFINITY, 0.0],
            SpectrumError::NonFiniteSample,
        ),
    ];
    for (samples, error) in cases {
        assert_eq!(
            analyzer.push(&samples, |_| panic!("invalid chunk emitted")),
            Err(error)
        );
        assert_eq!(snapshot(&analyzer), before);
    }
    let tail = [0.125, -0.25, 0.5, -0.5];
    let mut actual = Vec::new();
    analyzer
        .push(&tail, |frame| actual.push(frame.clone()))
        .unwrap();
    let expected = collect(&[prefix, tail.to_vec()].concat(), 17);
    assert_eq!(actual, expected, "rejected chunks must remain retryable");
}

#[test]
fn counter_overflow_is_atomic_and_empty_push_is_always_a_noop() {
    let mut analyzer = SpectrumAnalyzer::new();
    analyzer
        .push(&signal(2880, |index| [sine(index, 5, 0.4), 0.0]), |_| {})
        .unwrap();
    analyzer.position = u64::MAX - 1;
    let before = snapshot(&analyzer);
    assert_eq!(
        analyzer.push(&[0.0; 4], |_| panic!("overflow emitted")),
        Err(SpectrumError::PositionOverflow)
    );
    assert_eq!(snapshot(&analyzer), before);
    analyzer.position = u64::MAX;
    let before = snapshot(&analyzer);
    analyzer
        .push(&[], |_| panic!("empty push emitted"))
        .unwrap();
    assert_eq!(snapshot(&analyzer), before);
    assert_eq!(
        analyzer.push(&[0.0; 2], |_| panic!("overflow emitted")),
        Err(SpectrumError::PositionOverflow)
    );
    assert_eq!(snapshot(&analyzer), before);
}

#[test]
fn all_buffers_and_callback_storage_are_reused_across_ring_wraps() {
    let mut analyzer = SpectrumAnalyzer::default();
    let pointers = (
        analyzer.ring.as_ptr(),
        analyzer.window.as_ptr(),
        analyzer.buffer.as_ptr(),
        analyzer.scratch.as_ptr(),
        analyzer.scratch.capacity(),
    );
    let expected_output = &*analyzer.output as *const SpectrumFrame;
    let block = signal(480, |index| [sine(index, 11, 0.3), -0.125]);
    let mut callbacks = 0;
    for _ in 0..64 {
        analyzer
            .push(&block, |frame| {
                assert_eq!(frame as *const SpectrumFrame, expected_output);
                callbacks += 1;
            })
            .unwrap();
    }
    assert_eq!(callbacks, 60);
    assert_eq!(
        pointers,
        (
            analyzer.ring.as_ptr(),
            analyzer.window.as_ptr(),
            analyzer.buffer.as_ptr(),
            analyzer.scratch.as_ptr(),
            analyzer.scratch.capacity(),
        )
    );
}
