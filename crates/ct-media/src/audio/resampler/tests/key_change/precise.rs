//! Proven timestamp breaks still drain the previous filter before new input.

use super::*;

#[test]
fn fractional_origin_preserves_single_sample_breaks_and_pending_cancellation() {
    check(49, 1024, -1);
    check(49, 1024, 1);
}

#[test]
fn fractional_origin_forces_an_overlap_when_absolute_rounding_would_hide_it() {
    check(49, 1025, -1);
}

#[test]
fn fractional_origin_forces_a_gap_when_absolute_rounding_would_hide_it() {
    check(46, 1032, 1);
}

fn check(prefix: usize, frames: usize, jump: i64) {
    let seed = Seed::new();
    let boundary = Time::from_samples(prefix as i64 * 1024, 48_000);
    let mut decoder = AudioDecoder::open(&seed.0, None, 48_000, 2).unwrap();
    let mut prefix = prepared(48_000, 2, prefix * 1024, Time::ZERO, 0.125);
    prefix.frame.set_pts(Some(0));
    decoder.resample(prefix.frame).unwrap().unwrap();
    let mut first = prepared(44_100, 2, frames, boundary, 0.25);
    first.frame.set_pts(Some(boundary.to_rational(1, 48_000)));
    let expected_old = complete(&first);
    assert!(decoder.resample(first.frame).unwrap().is_none());
    let first = decoder.next_chunk().unwrap().unwrap();
    assert_eq!(first.pts, boundary);
    let old_frames = first.frames(2);
    let mut old_samples = first.samples;
    let expected = boundary + Time::from_samples(frames as i64 + jump, 44_100);
    let timestamp = expected.to_rational(1, 48_000);
    let raw_time = Time::from_samples(timestamp, 48_000);
    let mut next = prepared(44_100, 2, 1024, raw_time, 0.5);
    next.frame.set_pts(Some(timestamp));
    let expected_new = complete(&next);
    assert!(
        decoder.resample(next.frame).unwrap().is_none(),
        "a real {jump}-sample timestamp break must start a new segment"
    );
    assert_eq!(decoder.pending.as_ref().unwrap().pts, raw_time);
    assert!(matches!(
        decoder.next_chunk_interruptible(|| true),
        Err(MediaError::Cancelled)
    ));
    assert_eq!(decoder.pending.as_ref().unwrap().pts, raw_time);
    let tail = decoder.next_chunk().unwrap().unwrap();
    assert_eq!(
        tail.pts,
        boundary + Time::from_samples(old_frames as i64, 48_000)
    );
    old_samples.extend(tail.samples);
    assert_eq!(
        old_samples, expected_old,
        "the complete old tail is retained"
    );
    assert!(decoder.pending.is_some());
    let new = decoder.next_chunk().unwrap().unwrap();
    assert_eq!(new.pts, raw_time);
    assert!(decoder.pending.is_none());
    let mut new_samples = new.samples;
    while let Some(tail) = decoder.drain_segment().unwrap() {
        assert_eq!(
            tail.pts,
            raw_time + Time::from_samples(new_samples.len() as i64 / 2, 48_000)
        );
        new_samples.extend(tail.samples);
    }
    assert_eq!(
        new_samples, expected_new,
        "cancellation retains all new samples"
    );
}
