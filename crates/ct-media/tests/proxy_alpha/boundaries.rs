use super::*;

#[test]
fn alpha_index_is_explicit_opaque_v1_bytes_stay_exact_and_unknown_versions_fail() {
    let fixture = Fixture::new();
    let source = fixture.video("index.mkv", [8, 4], &[[20, 40, 60, 255].repeat(32)]);
    let v1 = literal_index(&source, [8, 4], false);
    assert_eq!(ProxyIndex::decode(&v1).unwrap().encode().unwrap(), v1);
    let mut v2 = v1.clone();
    v2[..8].copy_from_slice(b"CTPXIDX2");
    assert_eq!(ProxyIndex::decode(&v2).unwrap().encode().unwrap(), v2);
    let mut unknown = v1.clone();
    unknown[..8].copy_from_slice(b"CTPXIDX9");
    assert!(ProxyIndex::decode(&unknown).is_err());
    for bytes in [v1, v2] {
        let mut short = bytes.clone();
        short.pop();
        assert!(ProxyIndex::decode(&short).is_err());
        let mut extra = bytes.clone();
        extra.push(0);
        assert!(ProxyIndex::decode(&extra).is_err());
        let mut count = bytes;
        count[44..48].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(ProxyIndex::decode(&count).is_err());
    }
}

#[test]
fn opaque_v1_rejects_a_tiny_alpha_pixel_before_downscaling_and_latches_failure() {
    let fixture = Fixture::new();
    let mut pixels = [100, 100, 100, 255].repeat(32 * 24);
    pixels[3] = 254;
    let source = fixture.video("mislabelled.mkv", [32, 24], &[pixels]);
    // This immutable physical file is alpha, while its structurally valid index
    // explicitly promises opaque V1. A 1x1 returned picture alone hides the fault.
    let index = Arc::new(ProxyIndex::decode(&literal_index(&source, [32, 24], false)).unwrap());
    let mut ordinary = VideoDecoder::open(&source, Some(0)).unwrap();
    ordinary.set_max_output_size(Some((1, 1)));
    assert_eq!(
        ordinary.next_frame().unwrap().unwrap().pixel(0, 0)[3],
        255,
        "the resampling counterexample must actually conceal alpha"
    );
    drop(ordinary);
    let mut decoded = ProxyDecoder::open(&source, index).unwrap();
    decoded.set_max_output_size(Some((1, 1)));
    assert!(
        decoded
            .frame_at_or_same(Time::ZERO, Some(Time::ZERO))
            .is_err(),
        "a forged shown PTS must not skip raw opaque validation"
    );
    assert!(matches!(
        decoded.seek(Time::ZERO),
        Err(ProxyError::DecoderFailed)
    ));
    assert!(matches!(
        decoded.frame_at(Time::ZERO),
        Err(ProxyError::DecoderFailed)
    ));
    assert!(matches!(
        decoded.next_frame(),
        Err(ProxyError::DecoderFailed)
    ));
    drop(decoded);
}

#[test]
fn opaque_alpha_capable_storage_is_still_v1_and_readable_when_resized() {
    let fixture = Fixture::new();
    let source = fixture.video(
        "opaque-bgra.mkv",
        [32, 24],
        &[[17, 34, 51, 255].repeat(32 * 24)],
    );
    let output = fixture.path("opaque-proxy.mkv");
    let index = proxy::generate(&source, 0, &output, limits(), &|| false, |_| {}).unwrap();
    assert_eq!(&index.encode().unwrap()[..8], b"CTPXIDX1");
    let mut decoded = ProxyDecoder::open(&output, Arc::new(index)).unwrap();
    decoded.set_max_output_size(Some((1, 1)));
    assert_eq!(
        decoded.next_frame().unwrap().unwrap().pixel(0, 0),
        [17, 34, 51, 255]
    );
    drop(decoded);
}

#[test]
fn alpha_generation_cancel_and_limits_clean_owned_output_but_preserve_source() {
    let fixture = Fixture::new();
    let source = fixture.video(
        "cancel-alpha.mkv",
        [8, 4],
        &[pattern(), pattern(), pattern()],
    );
    let before = std::fs::read(&source).unwrap();
    let output = fixture.path("cancelled.mkv");
    let cancel = std::cell::Cell::new(false);
    assert!(matches!(
        proxy::generate(&source, 0, &output, limits(), &|| cancel.get(), |_| cancel
            .set(true)),
        Err(ProxyError::Cancelled)
    ));
    assert!(
        cancel.get(),
        "cancellation must occur after a real encoded alpha picture"
    );
    assert!(!output.exists());
    assert!(matches!(
        proxy::generate(
            &source,
            0,
            &output,
            Limits {
                max_frames: 1,
                ..limits()
            },
            &|| false,
            |_| {}
        ),
        Err(ProxyError::FrameLimit)
    ));
    assert!(!output.exists());
    assert_eq!(std::fs::read(&source).unwrap(), before);
}
