//! Generated RGBA pixels and literal source clocks; no user media or devices.
use ct_media::proxy::{self, Limits, ProxyDecoder, ProxyError, ProxyIndex};
use ct_media::{FrameAt, VideoDecoder};
use ct_model::Time;
use std::sync::Arc;

#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;
mod proxy_alpha {
    pub mod fixture;
}
use proxy_alpha::fixture::{Fixture, literal_index};

fn limits() -> Limits {
    Limits {
        max_output_bytes: 64 * 1024 * 1024,
        max_frames: 20,
    }
}

fn pattern() -> Vec<u8> {
    // Poisoned transparent color, low alpha, quarter/half alpha, and opaque color.
    [
        [255, 0, 255, 0],
        [255, 127, 63, 1],
        [240, 80, 32, 64],
        [200, 100, 50, 128],
        [17, 34, 51, 255],
        [255, 0, 255, 0],
        [200, 100, 50, 128],
        [17, 34, 51, 255],
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .repeat(4)
}

#[test]
fn selected_alpha_stream_keeps_small_pixels_source_clock_and_single_premultiplication() {
    let fixture = Fixture::new();
    let first = [20, 40, 60, 255].repeat(32);
    let pixels = pattern();
    let source = fixture.video(
        "alpha.mkv",
        [8, 4],
        &[first.clone(), pixels.clone(), pixels.clone()],
    );
    let source = fixture.selected(&source);
    let info = ct_media::probe(&source).unwrap();
    assert_eq!(
        info.video.iter().map(|v| v.index).collect::<Vec<_>>(),
        [0, 1]
    );
    let mut original = VideoDecoder::open(&source, Some(1)).unwrap();
    assert_eq!(original.next_frame().unwrap().unwrap().rgba, first);
    assert_eq!(
        original.next_frame().unwrap().unwrap().rgba,
        pixels,
        "fixture must retain its literal alpha bytes"
    );
    drop(original);

    let output = fixture.path("preview.mkv");
    let index = proxy::generate(&source, 1, &output, limits(), &|| false, |_| {}).unwrap();
    assert_eq!(index.source_size(), (8, 4));
    assert_eq!(index.proxy_size(), (8, 4), "never upscale small input");
    assert_eq!(index.original_stream_index(), 1);
    assert_eq!(
        index.timestamps(),
        [Time::ZERO, Time::from_millis(40), Time::from_millis(80)]
    );
    let bytes = index.encode().unwrap();
    assert_eq!(
        &bytes[..8],
        b"CTPXIDX2",
        "later alpha upgrades an initially opaque stream"
    );
    assert_eq!(ProxyIndex::decode(&bytes).unwrap(), index);

    let mut storage = VideoDecoder::open(&output, Some(0)).unwrap();
    assert_eq!(storage.next_frame().unwrap().unwrap().rgba, first);
    let stored = storage.next_frame().unwrap().unwrap();
    assert_eq!(stored.pts, Time::from_millis(10));
    assert_eq!(stored.pixel(0, 0), [0, 0, 0, 0]);
    assert_eq!(stored.pixel(1, 0), [255, 0, 0, 1]);
    assert_eq!(stored.pixel(2, 0), [239, 80, 32, 64]);
    assert_eq!(
        stored.pixel(3, 0),
        [199, 100, 50, 128],
        "storage is straight, not premultiplied twice"
    );
    drop(storage);

    let mut decoded = ProxyDecoder::open(&output, Arc::new(index)).unwrap();
    decoded.set_premultiplied(true);
    for time in [Time::from_millis(80), Time::from_millis(40)] {
        let frame = decoded.frame_at(time).unwrap().unwrap();
        assert_eq!(frame.pts, time);
        assert_eq!(frame.pixel(0, 0), [0, 0, 0, 0]);
        assert_eq!(frame.pixel(1, 0), [1, 0, 0, 1]);
        assert_eq!(frame.pixel(2, 0), [60, 20, 8, 64]);
        assert_eq!(frame.pixel(3, 0), [100, 50, 25, 128]);
        assert_eq!(frame.pixel(4, 0), [17, 34, 51, 255]);
        assert!(matches!(
            decoded.frame_at_or_same(time, Some(time)).unwrap(),
            Some(FrameAt::Same)
        ));
    }
    assert_eq!(decoded.frame_at(Time::ZERO).unwrap().unwrap().rgba, first);
    drop(decoded);
    assert_eq!(ct_media::probe(&source).unwrap(), info);
}

#[test]
fn source_shrinks_in_premultiplied_space_before_straight_storage() {
    let fixture = Fixture::new();
    let mut pixels = Vec::with_capacity(2560 * 1440 * 4);
    // Each 2x2 cell is one opaque red pixel plus three poisoned transparent blue.
    // The exact area average is premultiplied (64,0,0,64), stored straight red.
    for y in 0..1440 {
        for x in 0..2560 {
            pixels.extend_from_slice(if x & 1 == 0 && y & 1 == 0 {
                &[255, 0, 0, 255]
            } else {
                &[0, 0, 255, 0]
            });
        }
    }
    let source = fixture.video("large.mkv", [2560, 1440], &[pixels]);
    let output = fixture.path("small.mkv");
    let index = proxy::generate(&source, 0, &output, limits(), &|| false, |_| {}).unwrap();
    assert_eq!(index.source_size(), (2560, 1440));
    assert_eq!(index.proxy_size(), (1280, 720));
    assert_eq!(&index.encode().unwrap()[..8], b"CTPXIDX2");
    let mut decoded = ProxyDecoder::open(&output, Arc::new(index)).unwrap();
    decoded.set_premultiplied(true);
    for size in [None, Some((640, 360)), Some((1, 1))] {
        decoded.set_max_output_size(size);
        let frame = decoded.frame_at(Time::ZERO).unwrap().unwrap();
        assert_eq!((frame.width, frame.height), size.unwrap_or((1280, 720)));
        assert!(
            frame
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| *p == [64, 0, 0, 64]),
            "alpha-aware shrinking must not leak hidden blue or darken red"
        );
    }
    drop(decoded);
}

#[path = "proxy_alpha/boundaries.rs"]
mod boundaries;
