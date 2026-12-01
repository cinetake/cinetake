//! Generated clocks and pictures; no user media or native devices.
use ct_media::proxy::{self, Limits, ProxyDecoder, ProxyError, ProxyIndex};
use ct_media::{FrameAt, VideoDecoder};
use ct_model::Time;
use std::sync::Arc;

#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;
#[path = "proxy/fixture.rs"]
mod fixture;
use fixture::Fixture;

fn limits() -> Limits {
    Limits {
        max_output_bytes: 64 * 1024 * 1024,
        max_frames: 1_000,
    }
}

#[test]
fn vfr_nonzero_origin_preserves_boundary_ordinal_original_pts_and_same() {
    let fixture = Fixture::new();
    let source = fixture.vfr();
    ffmpeg_next::init().unwrap();
    let header = ffmpeg_next::format::input(&source).unwrap();
    assert_eq!(
        header.stream(0).unwrap().start_time(),
        250,
        "fixture must retain its nonzero origin"
    );
    assert_eq!(
        header.stream(0).unwrap().time_base(),
        ffmpeg_next::Rational(1, 1000)
    );
    drop(header);
    let original_times: Vec<_> = [0, 31, 70, 180, 201, 630, 651, 1150, 1183]
        .map(Time::from_millis)
        .into();
    let output = fixture.path("preview.mkv");
    let mut progress = Vec::new();
    let index = proxy::generate(&source, 0, &output, limits(), &|| false, |p| {
        progress.push(p)
    })
    .unwrap();
    assert_eq!(index.timestamps(), original_times);
    assert_eq!(index.tolerance(), Time::from_rational(1, 1, 2000) + Time(1));
    assert_eq!(index.source_size(), (65, 49));
    assert_eq!(
        index.proxy_size(),
        (65, 49),
        "small odd dimensions are not conformed or upscaled"
    );
    assert_eq!(progress.len(), original_times.len());
    assert_eq!(
        progress.last().unwrap().source_time,
        *original_times.last().unwrap()
    );
    let encoded = index.encode().unwrap();
    assert_eq!(ProxyIndex::decode(&encoded).unwrap(), index);
    let index = Arc::new(index);
    let mut proxy = ProxyDecoder::open(&output, index.clone()).unwrap();
    let mut original = VideoDecoder::open(&source, Some(0)).unwrap();
    let mut source_frames = Vec::new();
    while let Some(frame) = original.next_frame().unwrap() {
        source_frames.push(frame);
    }
    assert_eq!(source_frames.len(), original_times.len());
    assert!(
        source_frames
            .windows(2)
            .all(|pair| pair[0].pixel(20, 20) != pair[1].pixel(20, 20)),
        "generated ordinal colors must differ"
    );
    let mut query = vec![(Time::ZERO, 0), (Time::from_seconds(10.0), 8)];
    for (ordinal, time) in original_times.iter().enumerate().skip(1) {
        let boundary = *time - index.tolerance();
        query.extend([
            (boundary - Time(1), ordinal - 1),
            (boundary, ordinal),
            (boundary + Time(1), ordinal),
        ]);
    }
    // Nonmonotone query order requires actual backward seeks in the stored video.
    for (at, ordinal) in query.into_iter().rev() {
        let frame = proxy.frame_at(at).unwrap().unwrap();
        assert_eq!(frame.pts, original_times[ordinal]);
        assert!(
            frame.rgba == source_frames[ordinal].rgba,
            "source ordinal {ordinal} at {at:?}"
        );
        assert!(matches!(
            proxy.frame_at_or_same(at, Some(frame.pts)).unwrap(),
            Some(FrameAt::Same)
        ));
        let reference = original.frame_at(at).unwrap().unwrap();
        assert_eq!(reference.pts, frame.pts);
        assert!(reference.rgba == frame.rgba);
    }
    proxy.seek(Time::from_millis(201)).unwrap();
    for time in &original_times[4..] {
        assert_eq!(proxy.next_frame().unwrap().unwrap().pts, *time);
    }
    assert!(proxy.next_frame().unwrap().is_none());
    assert!(proxy.is_exhausted());
    drop(proxy);
    drop(original);
}

#[test]
fn rational_source_clock_does_not_leak_the_private_hundred_fps_clock() {
    let fixture = Fixture::new();
    let source = fixture.rational();
    let output = fixture.path("rational-proxy.mkv");
    let index =
        Arc::new(proxy::generate(&source, 0, &output, limits(), &|| false, |_| {}).unwrap());
    let expected: Vec<_> = (0..12)
        .map(|n| Time::from_rational(n, 1001, 30000))
        .collect();
    assert_eq!(index.timestamps(), expected);
    let mut decoded = ProxyDecoder::open(&output, index.clone()).unwrap();
    for (ordinal, expected) in expected.into_iter().enumerate() {
        let frame = decoded.next_frame().unwrap().unwrap();
        assert_eq!(frame.pts, expected, "ordinal {ordinal}");
    }
    let mut storage = VideoDecoder::open(&output, Some(0)).unwrap();
    for ordinal in 0..12 {
        assert_eq!(
            storage.next_frame().unwrap().unwrap().pts,
            Time::from_millis(ordinal * 10)
        );
    }
    assert!(storage.next_frame().unwrap().is_none());
    decoded.set_skip(ct_media::Skip::NonKey);
    decoded.seek(Time::ZERO).unwrap();
    assert_eq!(decoded.next_frame().unwrap().unwrap().pts, Time::ZERO);
    assert_eq!(decoded.stream_index(), 0);
    drop(storage);
    drop(decoded);
}

#[test]
fn selected_nonconsecutive_stream_and_downscale_keep_original_identity() {
    let fixture = Fixture::new();
    let source = fixture.multistream();
    let metadata = ct_media::probe(&source).unwrap();
    assert_eq!(
        metadata.video.iter().map(|v| v.index).collect::<Vec<_>>(),
        vec![0, 2]
    );
    let output = fixture.path("camera.mkv");
    let index =
        Arc::new(proxy::generate(&source, 2, &output, limits(), &|| false, |_| {}).unwrap());
    assert_eq!(index.original_stream_index(), 2);
    assert_eq!(index.source_size(), (1600, 900));
    assert_eq!(index.proxy_size(), (1280, 720));
    let mut proxy = ProxyDecoder::open(&output, index).unwrap();
    assert_eq!(proxy.stream_index(), 2);
    assert_eq!(proxy.source_size(), (1600, 900));
    let frame = proxy.next_frame().unwrap().unwrap();
    assert_eq!((frame.width, frame.height), (1280, 720));
    let pixel = frame.pixel(500, 300);
    assert!(
        pixel[2] > 200 && pixel[0] < 30,
        "stream 2 is blue, stream 0 is red: {pixel:?}"
    );
    assert_eq!(
        ct_media::probe(&source).unwrap(),
        metadata,
        "generation must not alter original stream/audio metadata"
    );
    drop(proxy);
}

#[test]
fn cancellation_limits_and_existing_outputs_never_publish_or_remove_foreign_files() {
    let fixture = Fixture::new();
    let source = fixture.vfr();
    let output = fixture.path("new.mkv");
    assert!(matches!(
        proxy::generate(&source, 0, &output, limits(), &|| true, |_| {}),
        Err(ProxyError::Cancelled)
    ));
    assert!(!output.exists());
    let cancel = std::cell::Cell::new(false);
    assert!(matches!(
        proxy::generate(&source, 0, &output, limits(), &|| cancel.get(), |_| cancel
            .set(true)),
        Err(ProxyError::Cancelled)
    ));
    assert!(!output.exists());
    let tiny = Limits {
        max_frames: 2,
        ..limits()
    };
    assert!(matches!(
        proxy::generate(&source, 0, &output, tiny, &|| false, |_| {}),
        Err(ProxyError::FrameLimit)
    ));
    assert!(!output.exists());
    let tiny = Limits {
        max_output_bytes: 1,
        ..limits()
    };
    assert!(matches!(
        proxy::generate(&source, 0, &output, tiny, &|| false, |_| {}),
        Err(ProxyError::ByteLimit)
    ));
    assert!(!output.exists());
    std::fs::write(&output, b"foreign destination").unwrap();
    assert!(
        matches!(proxy::generate(&source, 0, &output, limits(), &|| false, |_| {}), Err(ProxyError::Io(error)) if error.kind() == std::io::ErrorKind::AlreadyExists)
    );
    assert_eq!(std::fs::read(&output).unwrap(), b"foreign destination");
    let before = std::fs::read(&source).unwrap();
    assert!(proxy::generate(&source, 0, &source, limits(), &|| false, |_| {}).is_err());
    assert_eq!(std::fs::read(&source).unwrap(), before);
}

#[test]
fn alpha_capable_input_is_supported_and_malformed_index_is_refused() {
    let fixture = Fixture::new();
    let source = fixture.alpha();
    let output = fixture.path("unsupported.mkv");
    let alpha_index = proxy::generate(&source, 0, &output, limits(), &|| false, |_| {}).unwrap();
    let mut alpha_decoder = ProxyDecoder::open(&output, Arc::new(alpha_index)).unwrap();
    assert!(alpha_decoder.next_frame().unwrap().is_some());
    drop(alpha_decoder);
    let output = fixture.path("index-checks.mkv");
    let source = fixture.vfr();
    let index = proxy::generate(&source, 0, &output, limits(), &|| false, |_| {}).unwrap();
    let encoded = index.encode().unwrap();
    for length in [0, 7, 47, encoded.len() - 1] {
        assert!(ProxyIndex::decode(&encoded[..length]).is_err());
    }
    for offset in [0, 12, 20, 44] {
        let mut invalid = encoded.clone();
        invalid[offset..offset + 4].fill(0xff);
        assert!(
            ProxyIndex::decode(&invalid).is_err(),
            "invalid field at {offset}"
        );
    }
    let mut duplicate = encoded.clone();
    duplicate.copy_within(48..56, 56);
    assert!(ProxyIndex::decode(&duplicate).is_err());
    let mut trailing = encoded;
    trailing.push(0);
    assert!(ProxyIndex::decode(&trailing).is_err());
    let corrupt = fixture.path("wrong-sized.mkv");
    std::fs::write(&corrupt, b"not the indexed file").unwrap();
    assert!(ProxyDecoder::open(&corrupt, Arc::new(index)).is_err());
}

#[path = "proxy/followup.rs"]
mod followup;

#[path = "proxy/benchmark.rs"]
mod benchmark;
