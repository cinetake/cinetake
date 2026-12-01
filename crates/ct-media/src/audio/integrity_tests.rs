use super::*;
pub(super) use faults::Fault;

mod faults;
mod fixture;
use fixture::Fixture;

fn strict(fixture: &Fixture) -> AudioDecoder {
    AudioDecoder::open_with_policy(
        &fixture.path,
        None,
        48_000,
        2,
        AudioDecodePolicy::RejectObservedDamage,
    )
    .unwrap()
}

fn reason(result: Result<Option<AudioChunk>>) -> AudioDecodeFailure {
    match result {
        Err(MediaError::AudioIntegrity(reason)) => reason,
        _ => panic!("expected observed damage"),
    }
}

#[test]
fn strict_actual_loop_rejects_each_observed_damage_and_stays_failed_before_poll_or_seek() {
    let fixture = Fixture::new();
    for (fault, expected) in [
        (
            Fault::Read(ffmpeg::Error::InvalidData),
            AudioDecodeFailure::DemuxInvalidData,
        ),
        (Fault::CorruptPacket, AudioDecodeFailure::CorruptPacket),
        (Fault::SendInvalidData, AudioDecodeFailure::SendInvalidData),
        (
            Fault::Frame {
                corrupt: true,
                errors: 0,
                empty: false,
            },
            AudioDecodeFailure::CorruptFrame,
        ),
        (
            Fault::Frame {
                corrupt: false,
                errors: 4,
                empty: true,
            },
            AudioDecodeFailure::FrameDecodeErrors { flags: 4 },
        ),
    ] {
        let mut decoder = strict(&fixture);
        decoder.test_fault = Some(fault);
        assert_eq!(reason(decoder.next_chunk()), expected);
        assert_eq!(
            reason(decoder.next_chunk_interruptible(|| panic!("latched failure precedes polling"))),
            expected
        );
        assert!(
            matches!(decoder.seek(Time::ZERO), Err(MediaError::AudioIntegrity(actual)) if actual == expected)
        );
        assert_eq!(reason(decoder.next_chunk()), expected);
    }
}

#[test]
fn known_and_future_frame_error_bits_reject_before_returning_pcm() {
    let fixture = Fixture::new();
    for flags in [1, 2, 4, 8, 1 << 29] {
        let mut decoder = strict(&fixture);
        decoder.test_fault = Some(Fault::Frame {
            corrupt: false,
            errors: flags,
            empty: false,
        });
        assert_eq!(
            reason(decoder.next_chunk()),
            AudioDecodeFailure::FrameDecodeErrors { flags }
        );
    }
}

#[test]
fn tolerant_open_retains_existing_recovery_and_foreign_corruption_is_ignored() {
    let fixture = Fixture::new();
    for fault in [
        Fault::Read(ffmpeg::Error::InvalidData),
        Fault::CorruptPacket,
        Fault::SendInvalidData,
        Fault::Frame {
            corrupt: true,
            errors: 4 | (1 << 29),
            empty: false,
        },
    ] {
        let mut decoder = AudioDecoder::open(&fixture.path, None, 48_000, 2).unwrap();
        decoder.test_fault = Some(fault);
        assert!(decoder.next_chunk().unwrap().is_some());
        assert_eq!(decoder.decode_policy(), AudioDecodePolicy::Tolerant);
    }
    let mut decoder = strict(&fixture);
    decoder.test_fault = Some(Fault::ForeignCorruptPacket);
    let first = decoder.next_chunk().unwrap().unwrap();
    assert_eq!(first.samples, fixture.samples[..first.samples.len()]);
}

#[test]
fn strict_clean_pcm_and_cancellation_preserve_exact_samples_and_eof() {
    let fixture = Fixture::new();
    let mut decoder = strict(&fixture);
    assert!(matches!(
        decoder.next_chunk_interruptible(|| true),
        Err(MediaError::Cancelled)
    ));
    let mut actual = Vec::new();
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        actual.extend(chunk.samples);
    }
    assert_eq!(actual, fixture.samples);
    assert!(decoder.next_chunk().unwrap().is_none());
    decoder.seek(Time::ZERO).unwrap();
    assert!(decoder.next_chunk().unwrap().is_some());
}

#[test]
fn any_non_cancelled_error_is_terminal_only_for_strict_instances() {
    let fixture = Fixture::new();
    for policy in [
        AudioDecodePolicy::Tolerant,
        AudioDecodePolicy::RejectObservedDamage,
    ] {
        for fault in [
            Fault::Read(ffmpeg::Error::Other {
                errno: ffmpeg::util::error::EIO,
            }),
            Fault::InvalidRate,
        ] {
            let mut decoder =
                AudioDecoder::open_with_policy(&fixture.path, None, 48_000, 2, policy).unwrap();
            decoder.test_fault = Some(fault);
            let original = decoder.next_chunk();
            assert!(matches!(
                original,
                Err(MediaError::Ffmpeg(_)) | Err(MediaError::Unsupported(_))
            ));
            if policy == AudioDecodePolicy::RejectObservedDamage {
                assert_eq!(
                    reason(decoder.next_chunk()),
                    AudioDecodeFailure::PreviousFailure
                );
                assert!(matches!(
                    decoder.seek(Time::ZERO),
                    Err(MediaError::AudioIntegrity(
                        AudioDecodeFailure::PreviousFailure
                    ))
                ));
            } else {
                assert!(decoder.next_chunk().unwrap().is_some());
            }
        }
    }
}

#[test]
fn counted_origin_reopen_keeps_policy_and_failed_reopen_is_terminal() {
    let fixture = Fixture::new();
    let mut decoder = AudioDecoder::open_with_policy(
        &fixture.path,
        None,
        44_100,
        2,
        AudioDecodePolicy::RejectObservedDamage,
    )
    .unwrap();
    decoder.next_chunk().unwrap().unwrap();
    decoder.seek(Time::ZERO).unwrap();
    assert_eq!(
        decoder.decode_policy(),
        AudioDecodePolicy::RejectObservedDamage
    );
    decoder.test_fault = Some(Fault::Frame {
        corrupt: true,
        errors: 0,
        empty: false,
    });
    assert_eq!(
        reason(decoder.next_chunk()),
        AudioDecodeFailure::CorruptFrame
    );
    let mut decoder = AudioDecoder::open_with_policy(
        &fixture.path,
        None,
        44_100,
        2,
        AudioDecodePolicy::RejectObservedDamage,
    )
    .unwrap();
    decoder.next_chunk().unwrap().unwrap();
    decoder.path = fixture.path.with_extension("missing");
    assert!(!decoder.path.exists());
    assert!(matches!(
        decoder.seek(Time::ZERO),
        Err(MediaError::Open { .. })
    ));
    assert_eq!(
        reason(decoder.next_chunk()),
        AudioDecodeFailure::PreviousFailure
    );
}

#[test]
fn late_damage_after_valid_pcm_cannot_become_successful_eof() {
    let fixture = Fixture::new();
    let mut decoder = strict(&fixture);
    let first = decoder.next_chunk().unwrap().unwrap();
    assert!(!first.samples.is_empty());
    assert_eq!(first.samples, fixture.samples[..first.samples.len()]);
    decoder.test_fault = Some(Fault::Frame {
        corrupt: false,
        errors: 4,
        empty: false,
    });
    assert_eq!(
        reason(decoder.next_chunk()),
        AudioDecodeFailure::FrameDecodeErrors { flags: 4 }
    );
    assert_eq!(
        reason(decoder.next_chunk()),
        AudioDecodeFailure::FrameDecodeErrors { flags: 4 }
    );
}
