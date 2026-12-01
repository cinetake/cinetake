//! Integer sample-boundary controls independent of demux timestamp quantization.

use super::*;

const RATE: u32 = 48_000;

fn stereo(values: &[f32]) -> Vec<f32> {
    values.iter().flat_map(|value| [*value, -*value]).collect()
}

fn chunk(start: i64, values: &[f32]) -> AudioChunk {
    AudioChunk {
        pts: ct_model::Time::from_samples(start, RATE),
        samples: stereo(values),
    }
}

fn read(
    buffer: &mut SourceBuffer,
    start: i64,
    frames: usize,
    chunks: &mut VecDeque<AudioChunk>,
    reads: &mut usize,
) -> Vec<f32> {
    let mut output = vec![99.0; frames * 2];
    buffer
        .read_from(start, &mut output, RATE, &RenderControl::never(), || {
            *reads += 1;
            Ok(chunks.pop_front())
        })
        .unwrap();
    output
}

#[test]
fn one_sample_gap_stays_at_its_boundary_with_old_frames_buffered() {
    let mut buffer = SourceBuffer::default();
    let mut chunks = VecDeque::from([chunk(0, &[1.0, 2.0, 3.0]), chunk(4, &[4.0, 5.0])]);
    let mut reads = 0;
    assert_eq!(
        read(&mut buffer, 0, 2, &mut chunks, &mut reads),
        stereo(&[1.0, 2.0])
    );
    assert_eq!(buffer.samples.len(), 2, "one old frame remains");
    assert_eq!(
        read(&mut buffer, 2, 5, &mut chunks, &mut reads),
        stereo(&[3.0, 0.0, 4.0, 5.0, 0.0])
    );
    assert_eq!(reads, 3, "two chunks and real EOF");
    assert!(buffer.exhausted);
}

#[test]
fn one_sample_overlap_keeps_earlier_audio_and_drops_only_the_later_prefix() {
    let mut buffer = SourceBuffer::default();
    let mut chunks = VecDeque::from([chunk(0, &[1.0, 2.0, 3.0, 4.0]), chunk(3, &[5.0, 6.0, 7.0])]);
    let mut reads = 0;
    assert_eq!(
        read(&mut buffer, 0, 2, &mut chunks, &mut reads),
        stereo(&[1.0, 2.0])
    );
    assert_eq!(buffer.samples.len(), 4);
    assert_eq!(
        read(&mut buffer, 2, 5, &mut chunks, &mut reads),
        stereo(&[3.0, 4.0, 6.0, 7.0, 0.0])
    );
    assert_eq!(reads, 3);
}

#[test]
fn a_wholly_old_chunk_is_discarded_before_reading_the_next_valid_payload() {
    let mut buffer = SourceBuffer::default();
    let mut chunks = VecDeque::from([
        chunk(0, &[1.0, 2.0, 3.0]),
        chunk(1, &[90.0, 91.0]),
        chunk(3, &[4.0, 5.0]),
    ]);
    let mut reads = 0;
    assert_eq!(
        read(&mut buffer, 0, 5, &mut chunks, &mut reads),
        stereo(&[1.0, 2.0, 3.0, 4.0, 5.0])
    );
    assert_eq!(reads, 3);
    assert!(buffer.samples.is_empty());
}

#[test]
fn negative_requests_and_negative_priming_are_silent_before_source_zero() {
    let mut buffer = SourceBuffer::default();
    let mut chunks = VecDeque::from([chunk(-2, &[11.0, 12.0, 13.0, 14.0, 15.0, 16.0])]);
    let mut reads = 0;
    assert_eq!(
        read(&mut buffer, -3, 7, &mut chunks, &mut reads),
        stereo(&[0.0, 0.0, 0.0, 13.0, 14.0, 15.0, 16.0])
    );
    assert_eq!(reads, 1);
    assert_eq!(
        read(&mut buffer, 4, 3, &mut chunks, &mut reads),
        vec![0.0; 6]
    );
    assert_eq!(reads, 2);
}

#[test]
fn a_six_hour_gap_retains_one_future_chunk_without_silence_allocation_or_read_ahead() {
    const FUTURE: i64 = 6 * 60 * 60 * RATE as i64;
    let mut buffer = SourceBuffer::default();
    let mut chunks = VecDeque::from([chunk(0, &[1.0, 2.0]), chunk(FUTURE, &[3.0, 4.0, 5.0])]);
    let mut reads = 0;
    assert_eq!(
        read(&mut buffer, 0, 8, &mut chunks, &mut reads),
        stereo(&[1.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0])
    );
    assert_eq!(reads, 2);
    assert_eq!(buffer.start, FUTURE);
    assert_eq!(buffer.samples.len(), 6);
    assert!(
        buffer.samples.capacity() <= 32,
        "storage holds payload, never the gap"
    );
    assert!(!buffer.exhausted, "the future payload is still unread");
    for start in [8, FUTURE / 2, FUTURE - 10] {
        assert_eq!(
            read(&mut buffer, start, 4, &mut chunks, &mut reads),
            vec![0.0; 8]
        );
        assert_eq!(reads, 2, "a retained future chunk needs no decoder call");
        assert_eq!(buffer.samples.len(), 6);
    }
    assert_eq!(
        read(&mut buffer, FUTURE - 1, 6, &mut chunks, &mut reads),
        stereo(&[0.0, 3.0, 4.0, 5.0, 0.0, 0.0])
    );
    assert_eq!(reads, 3);
    assert!(buffer.exhausted);
    assert_eq!(
        read(&mut buffer, FUTURE + 5, 4, &mut chunks, &mut reads),
        vec![0.0; 8]
    );
    assert_eq!(reads, 3, "real EOF is not repeatedly read");
}

#[test]
fn continuous_variable_chunks_and_empty_frames_preserve_every_sample() {
    let values: Vec<f32> = (1..=23).map(|value| value as f32).collect();
    for pull in [1, 2, 5, 11] {
        let mut buffer = SourceBuffer::default();
        let mut chunks = VecDeque::from([
            chunk(0, &[]),
            chunk(0, &values[..1]),
            chunk(1, &values[1..8]),
            chunk(8, &[]),
            chunk(8, &values[8..10]),
            chunk(10, &values[10..]),
        ]);
        let mut reads = 0;
        let mut result = Vec::new();
        let mut at = 0;
        while at < values.len() {
            let count = pull.min(values.len() - at);
            result.extend(read(&mut buffer, at as i64, count, &mut chunks, &mut reads));
            at += count;
        }
        assert_eq!(result, stereo(&values), "pull size {pull}");
        assert_eq!(reads, 6, "no speculative EOF read at an exact request end");
        assert_eq!(
            read(&mut buffer, at as i64, 2, &mut chunks, &mut reads),
            vec![0.0; 4]
        );
        assert_eq!(reads, 7);
    }
}

#[test]
fn cancelling_with_a_future_chunk_preserves_payload_and_is_not_eof() {
    let mut buffer = SourceBuffer::default();
    let mut chunks = VecDeque::from([chunk(100, &[1.0, 2.0, 3.0])]);
    let mut reads = 0;
    assert_eq!(
        read(&mut buffer, 0, 4, &mut chunks, &mut reads),
        vec![0.0; 8]
    );
    let retained = buffer.samples.clone();
    let requested = || true;
    let control = RenderControl::new(&requested);
    let mut output = vec![99.0; 8];
    let result = buffer.read_from(4, &mut output, RATE, &control, || {
        panic!("cancellation must precede reading or consuming a retained chunk")
    });
    assert!(matches!(result, Err(ct_media::MediaError::Cancelled)));
    assert_eq!(output, vec![0.0; 8]);
    assert_eq!(buffer.samples, retained);
    assert_eq!(buffer.start, 100);
    assert!(!buffer.exhausted);
    assert_eq!(
        read(&mut buffer, 100, 3, &mut chunks, &mut reads),
        stereo(&[1.0, 2.0, 3.0])
    );
    assert_eq!(reads, 1, "resume consumes the retained chunk");
}

#[test]
fn decoder_cancellation_does_not_become_eof_and_later_reads_can_resume() {
    let mut buffer = SourceBuffer::default();
    let mut output = vec![99.0; 6];
    let result = buffer.read_from(0, &mut output, RATE, &RenderControl::never(), || {
        Err(ct_media::MediaError::Cancelled)
    });
    assert!(matches!(result, Err(ct_media::MediaError::Cancelled)));
    assert!(!buffer.exhausted);
    let mut chunks = VecDeque::from([chunk(0, &[1.0, 2.0, 3.0])]);
    let mut reads = 0;
    assert_eq!(
        read(&mut buffer, 0, 3, &mut chunks, &mut reads),
        stereo(&[1.0, 2.0, 3.0])
    );
    assert_eq!(reads, 1);
}

#[test]
fn terminal_decode_error_is_reported_once_then_reads_are_silent() {
    let mut buffer = SourceBuffer::default();
    let mut output = vec![99.0; 6];
    let result = buffer.read_from(0, &mut output, RATE, &RenderControl::never(), || {
        Err(ct_media::MediaError::Unsupported(
            "synthetic terminal failure".into(),
        ))
    });
    assert!(matches!(result, Err(ct_media::MediaError::Unsupported(_))));
    assert!(buffer.exhausted);
    buffer
        .read_from(3, &mut output, RATE, &RenderControl::never(), || {
            panic!("a terminal source must not be reopened by a subsequent read")
        })
        .unwrap();
    assert_eq!(output, vec![0.0; 6]);
}

#[test]
fn non_finite_decoded_samples_play_as_silence() {
    let mut buffer = SourceBuffer::default();
    let mut chunks = VecDeque::from([AudioChunk {
        pts: ct_model::Time::ZERO,
        samples: vec![0.5, f32::INFINITY, f32::NAN, -0.25, f32::NEG_INFINITY, 1e30],
    }]);
    let mut reads = 0;
    assert_eq!(
        read(&mut buffer, 0, 3, &mut chunks, &mut reads),
        [0.5, 0.0, 0.0, -0.25, 0.0, 1e30],
        "finite samples stay exactly as decoded"
    );
}
