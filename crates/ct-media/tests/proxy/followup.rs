//! Public API boundaries over immutable generated files, independent of private
//! decoder state. These tests do not replace/corrupt an open native file.
use super::{Fixture, FrameAt, Limits, ProxyDecoder, ProxyError, ProxyIndex, Time, limits, proxy};
use std::sync::Arc;

#[test]
fn missing_storage_ordinal_is_terminal_for_every_fallible_decoder_operation() {
    let fixture = Fixture::new();
    let source = fixture.vfr();
    let output = fixture.path("missing-ordinal.mkv");
    let valid = proxy::generate(&source, 0, &output, limits(), &|| false, |_| {}).unwrap();
    assert_eq!(valid.frame_count(), 9);
    // A structurally valid index with one absent physical picture. This models
    // a mismatched bundle, without modifying the immutable video or its length.
    let mut bytes = valid.encode().unwrap();
    bytes[44..48].copy_from_slice(&10_u32.to_le_bytes());
    bytes.extend_from_slice(&Time::from_seconds(2.0).0.to_le_bytes());
    let mismatched = Arc::new(ProxyIndex::decode(&bytes).unwrap());
    let mut decoder = ProxyDecoder::open(&output, mismatched).unwrap();
    for expected in valid.timestamps() {
        assert_eq!(decoder.next_frame().unwrap().unwrap().pts, *expected);
    }
    assert!(
        !decoder.is_exhausted(),
        "declared ordinal9 is still pending"
    );
    let original_error = decoder.next_frame().unwrap_err();
    assert!(
        matches!(original_error, ProxyError::Index(_)),
        "missing physical ordinal: {original_error:?}"
    );
    let conversions = decoder.conversions();
    assert!(matches!(
        decoder.seek(Time::ZERO),
        Err(ProxyError::DecoderFailed)
    ));
    assert!(matches!(
        decoder.frame_at(Time::ZERO),
        Err(ProxyError::DecoderFailed)
    ));
    assert!(matches!(
        decoder.frame_at_or_same(Time::ZERO, Some(Time::ZERO)),
        Err(ProxyError::DecoderFailed)
    ));
    assert!(matches!(
        decoder.next_frame(),
        Err(ProxyError::DecoderFailed)
    ));
    // Configuration methods have no fallible return, but cannot revive a failed
    // instance or make a later read convert another picture.
    decoder.set_max_output_size(Some((32, 24)));
    decoder.set_premultiplied(true);
    decoder.set_skip(ct_media::Skip::NonKey);
    assert!(matches!(
        decoder.next_frame(),
        Err(ProxyError::DecoderFailed)
    ));
    assert_eq!(decoder.conversions(), conversions);
    drop(decoder);
    // Failure belongs to this instance: the valid bundle remains readable.
    let mut healthy = ProxyDecoder::open(&output, Arc::new(valid)).unwrap();
    assert_eq!(healthy.next_frame().unwrap().unwrap().pts, Time::ZERO);
    drop(healthy);
}

#[test]
fn before_first_and_extreme_requests_clamp_without_overflow_or_storage_time() {
    let fixture = Fixture::new();
    let source = fixture.vfr();
    let output = fixture.path("extreme-requests.mkv");
    let index =
        Arc::new(proxy::generate(&source, 0, &output, limits(), &|| false, |_| {}).unwrap());
    let mut decoder = ProxyDecoder::open(&output, index.clone()).unwrap();
    let first = decoder.frame_at(Time::ZERO).unwrap().unwrap();
    let last_time = Time::from_millis(1183);
    assert_eq!(index.timestamps().last(), Some(&last_time));
    let last = decoder.frame_at(last_time).unwrap().unwrap();
    assert!(
        first.rgba != last.rgba,
        "distinct generated endpoint pictures"
    );
    for at in [Time(i64::MIN), Time(-1), Time::from_seconds(-10.0)] {
        let frame = decoder.frame_at(at).unwrap().unwrap();
        assert_eq!(frame.pts, Time::ZERO);
        assert!(frame.rgba == first.rgba, "before-first query {at:?}");
        assert!(matches!(
            decoder.frame_at_or_same(at, Some(Time::ZERO)).unwrap(),
            Some(FrameAt::Same)
        ));
    }
    for at in [Time(i64::MAX), Time(i64::MAX - 1)] {
        let frame = decoder.frame_at(at).unwrap().unwrap();
        assert_eq!(frame.pts, last_time);
        assert!(frame.rgba == last.rgba, "after-last query {at:?}");
        assert!(matches!(
            decoder.frame_at_or_same(at, Some(last_time)).unwrap(),
            Some(FrameAt::Same)
        ));
    }
    decoder.seek(Time(i64::MIN)).unwrap();
    assert_eq!(decoder.next_frame().unwrap().unwrap().pts, Time::ZERO);
    decoder.seek(Time(i64::MAX)).unwrap();
    assert_eq!(decoder.next_frame().unwrap().unwrap().pts, last_time);
    assert!(decoder.next_frame().unwrap().is_none());
    drop(decoder);
}

#[test]
fn exact_frame_cap_succeeds_and_one_fewer_cleans_up() {
    let fixture = Fixture::new();
    let source = fixture.vfr();
    let output = fixture.path("exact-cap.mkv");
    let cap = Limits {
        max_frames: 9,
        ..limits()
    };
    let index = proxy::generate(&source, 0, &output, cap, &|| false, |_| {}).unwrap();
    assert_eq!(index.frame_count(), 9);
    assert_eq!(
        std::fs::metadata(&output).unwrap().len(),
        index.video_bytes()
    );
    let too_small = fixture.path("one-fewer.mkv");
    assert!(matches!(
        proxy::generate(
            &source,
            0,
            &too_small,
            Limits {
                max_frames: 8,
                ..limits()
            },
            &|| false,
            |_| {}
        ),
        Err(ProxyError::FrameLimit)
    ));
    assert!(!too_small.exists());
    for frames in [0, proxy::MAX_FRAMES + 1] {
        let invalid = fixture.path("invalid-cap.mkv");
        assert!(matches!(
            proxy::generate(
                &source,
                0,
                &invalid,
                Limits {
                    max_frames: frames,
                    ..limits()
                },
                &|| false,
                |_| {}
            ),
            Err(ProxyError::FrameLimit)
        ));
        assert!(!invalid.exists());
    }
    assert_eq!(
        std::fs::metadata(&output).unwrap().len(),
        index.video_bytes(),
        "unrelated completed bundle survives rejected jobs"
    );
}

#[test]
fn binary_index_exact_capacity_and_rejected_neighbor_lengths() {
    // Independently encode the fixed binary layout. This exercises the real
    // 32MiB parser boundary without generating millions of native pictures.
    const HEADER: usize = 48;
    const BYTES: usize = 32 * 1024 * 1024;
    let count = (BYTES - HEADER) / 8;
    assert_eq!(proxy::MAX_INDEX_BYTES, BYTES);
    assert_eq!(proxy::MAX_FRAMES, count);
    let mut bytes = Vec::with_capacity(BYTES + 8);
    bytes.extend_from_slice(b"CTPXIDX1");
    for value in [7_u32, 64, 48, 64, 48] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&0_i64.to_le_bytes());
    bytes.extend_from_slice(&1_u64.to_le_bytes());
    bytes.extend_from_slice(&(count as u32).to_le_bytes());
    for ordinal in 0..count {
        bytes.extend_from_slice(&(ordinal as i64).to_le_bytes());
    }
    assert_eq!(bytes.len(), BYTES);
    let index = ProxyIndex::decode(&bytes).unwrap();
    assert_eq!(index.frame_count(), count);
    assert_eq!(index.timestamps()[0], Time::ZERO);
    assert_eq!(
        *index.timestamps().last().unwrap(),
        Time((count - 1) as i64)
    );
    let encoded = index.encode().unwrap();
    assert!(
        encoded == bytes,
        "checked encode preserves the exact accepted cap"
    );
    drop(encoded);
    drop(index);
    assert!(ProxyIndex::decode(&bytes[..BYTES - 1]).is_err());
    bytes[44..48].copy_from_slice(&((count + 1) as u32).to_le_bytes());
    // Huge count on only a header must fail before a data-dependent allocation.
    assert!(ProxyIndex::decode(&bytes[..HEADER]).is_err());
    bytes.extend_from_slice(&(count as i64).to_le_bytes());
    assert_eq!(bytes.len(), BYTES + 8);
    assert!(ProxyIndex::decode(&bytes).is_err());
    bytes[44..48].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(ProxyIndex::decode(&bytes[..HEADER]).is_err());
}
