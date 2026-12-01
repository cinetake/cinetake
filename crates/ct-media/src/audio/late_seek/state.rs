//! Cancellation and first-frame boundaries of the late rate confirmation.

use super::*;

#[test]
fn late_seek_cancel_after_reopening_retains_latest_discard_target() {
    let fixture = Fixture::new(44_100);
    let mut decoder = fixture.open();
    decoder.seek(Time::from_samples(100_000, RATE)).unwrap();
    let target = Time::from_samples(SEEK, RATE);
    decoder.seek(target).unwrap();
    let mut checks = 0;
    assert!(matches!(
        decoder.next_chunk_interruptible(|| {
            checks += 1;
            checks == 8
        }),
        Err(MediaError::Cancelled)
    ));
    assert!(
        decoder.counted_from_origin,
        "the real changed-rate frame already reopened the decoder"
    );
    assert_eq!(decoder.packet_seek, None);
    assert_eq!(decoder.discard_before, Some(target));
    let first = decoder.next_chunk().unwrap().unwrap();
    let end = first.pts + Time::from_samples(first.frames(2) as i64, RATE);
    assert!(
        first.pts <= target && end > target,
        "reopening must discard all chunks before the latest seek target"
    );
    assert_reference(&mut decoder, &fixture);
}

#[test]
fn late_seek_empty_invalid_and_eof_frames_do_not_leave_stale_targets() {
    let fixture = Fixture::new(44_100);
    let mut decoder = fixture.open();
    let target = Time::from_samples(SEEK, RATE);
    decoder.seek(target).unwrap();
    assert!(decoder.resample(frame::Audio::empty()).unwrap().is_none());
    assert_eq!(decoder.packet_seek, Some(target));
    let mut invalid = frame::Audio::new(
        ffmpeg::format::Sample::F32(ffmpeg::format::sample::Type::Packed),
        16,
        ChannelLayout::STEREO,
    );
    invalid.set_rate(0);
    assert!(matches!(
        decoder.resample(invalid),
        Err(MediaError::Unsupported(_))
    ));
    assert_eq!(decoder.packet_seek, Some(target));
    decoder.seek(Time::from_seconds(20.0)).unwrap();
    assert!(decoder.next_chunk().unwrap().is_none());
    assert_eq!(decoder.packet_seek, None);
    assert_eq!(decoder.discard_before, None);
    decoder.seek(Time::from_samples(SEEK, RATE)).unwrap();
    assert_reference(&mut decoder, &fixture);
}

#[test]
fn strict_policy_survives_real_header_rate_correction_reopen() {
    let fixture = Fixture::new(44_100);
    let mut decoder = fixture.open_with_policy(AudioDecodePolicy::RejectObservedDamage);
    decoder.seek(Time::from_samples(SEEK, RATE)).unwrap();
    assert!(!decoder.counted_from_origin);
    let first = decoder.next_chunk().unwrap().unwrap();
    assert!(!first.samples.is_empty());
    assert!(
        decoder.counted_from_origin,
        "actual changed-rate frame reopened from origin"
    );
    assert_eq!(
        decoder.decode_policy(),
        AudioDecodePolicy::RejectObservedDamage
    );
    decoder.test_fault = Some(crate::audio::integrity_tests::Fault::Frame {
        corrupt: true,
        errors: 0,
        empty: false,
    });
    assert!(matches!(
        decoder.next_chunk(),
        Err(MediaError::AudioIntegrity(AudioDecodeFailure::CorruptFrame))
    ));
}
