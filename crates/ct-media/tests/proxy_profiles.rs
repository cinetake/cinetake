//! Literal contracts plus generated clocks and pixels; no user media or devices.
use ct_media::proxy::{self, Limits, Profile, ProxyDecoder, ProxyError, ProxyIndex};
use ct_media::{FrameAt, VideoDecoder};
use ct_model::Time;
use std::sync::Arc;

#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;
#[path = "proxy_profiles/fixture.rs"]
mod fixture;
use fixture::Fixture;

type ProfileCase = (Profile, (u32, u32), &'static [u8; 8], &'static [u8; 8]);
const PROFILES: [ProfileCase; 3] = [
    (Profile::P360, (640, 360), b"CTPXIDX3", b"CTPXIDX4"),
    (Profile::P720, (1280, 720), b"CTPXIDX1", b"CTPXIDX2"),
    (Profile::P1080, (1920, 1080), b"CTPXIDX5", b"CTPXIDX6"),
];

fn limits() -> Limits {
    Limits {
        max_output_bytes: 64 * 1024 * 1024,
        max_frames: 20,
    }
}

fn encoded(magic: &[u8; 8], width: u32, height: u32) -> Vec<u8> {
    let mut bytes = magic.to_vec();
    for value in [0_u32, 1920, 1080, width, height] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.extend(0_i64.to_le_bytes());
    bytes.extend(100_u64.to_le_bytes());
    bytes.extend(2_u32.to_le_bytes());
    bytes.extend(0_i64.to_le_bytes());
    bytes.extend(7_056_000_i64.to_le_bytes());
    bytes
}

#[test]
fn legacy_720_index_bytes_remain_unchanged() {
    for magic in [b"CTPXIDX1", b"CTPXIDX2"] {
        let bytes = encoded(magic, 1280, 720);
        assert_eq!(ProxyIndex::decode(&bytes).unwrap().encode().unwrap(), bytes);
    }
}

#[test]
fn smaller_profiles_have_distinct_opaque_and_alpha_contracts() {
    for (magic, alpha) in [(b"CTPXIDX3", false), (b"CTPXIDX4", true)] {
        let bytes = encoded(magic, 640, 360);
        let index = ProxyIndex::decode(&bytes).expect("360p profile must be recognized");
        assert_eq!(index.proxy_size(), (640, 360));
        assert_eq!(index.allows_alpha(), alpha);
        assert_eq!(index.encode().unwrap(), bytes);
        assert!(ProxyIndex::decode(&encoded(magic, 1280, 720)).is_err());
    }
}

#[test]
fn larger_profiles_have_distinct_opaque_and_alpha_contracts() {
    for (magic, alpha) in [(b"CTPXIDX5", false), (b"CTPXIDX6", true)] {
        let bytes = encoded(magic, 1920, 1080);
        let index = ProxyIndex::decode(&bytes).expect("1080p profile must be recognized");
        assert_eq!(index.proxy_size(), (1920, 1080));
        assert_eq!(index.allows_alpha(), alpha);
        assert_eq!(index.encode().unwrap(), bytes);
        assert!(ProxyIndex::decode(&encoded(magic, 1280, 720)).is_err());
    }
}

fn generated_large_frames(alpha: bool) {
    let fixture = Fixture::new();
    // Alpha appears after an opaque first frame. Each profile must upgrade its
    // own format contract and preserve straight storage without double premultiplication.
    let raw = if alpha {
        [[17, 34, 51, 255], [200, 100, 50, 128], [255, 0, 255, 0]]
    } else {
        [[17, 34, 51, 255], [200, 100, 50, 255], [80, 60, 40, 255]]
    };
    let straight = if alpha {
        [[17, 34, 51, 255], [199, 100, 50, 128], [0, 0, 0, 0]]
    } else {
        raw
    };
    let premultiplied = if alpha {
        [[17, 34, 51, 255], [100, 50, 25, 128], [0, 0, 0, 0]]
    } else {
        raw
    };
    let source = fixture.video(
        "large.mkv",
        [1920, 1080],
        &raw.map(|pixel| pixel.repeat(1920 * 1080)),
    );
    let original_bytes = std::fs::read(&source).unwrap();
    let times = [Time::ZERO, Time::from_millis(40), Time::from_millis(80)];
    let mut original = VideoDecoder::open(&source, Some(0)).unwrap();
    for (ordinal, expected) in raw.iter().enumerate() {
        let frame = original.next_frame().unwrap().unwrap();
        assert_eq!(frame.pts, times[ordinal]);
        assert!(frame.rgba.as_chunks::<4>().0.iter().all(|p| p == expected));
    }
    assert!(original.next_frame().unwrap().is_none());
    drop(original);

    for (profile, size, opaque_magic, alpha_magic) in PROFILES {
        let output = fixture.path(&format!("{profile:?}.mkv"));
        let mut progress = Vec::new();
        let index =
            proxy::generate_with_profile(&source, 0, &output, profile, limits(), &|| false, |p| {
                progress.push(p)
            })
            .unwrap();
        assert_eq!(index.profile(), profile);
        assert_eq!(index.source_size(), (1920, 1080));
        assert_eq!(index.proxy_size(), size);
        assert_eq!(index.timestamps(), times);
        assert_eq!(index.allows_alpha(), alpha);
        assert_eq!(progress.len(), 3);
        assert_eq!(progress.last().unwrap().source_time, times[2]);
        let bytes = index.encode().unwrap();
        assert_eq!(&bytes[..8], if alpha { alpha_magic } else { opaque_magic });
        assert_eq!(ProxyIndex::decode(&bytes).unwrap(), index);

        // Inspect the real file before using the proxy reader. Its storage clock
        // is ordinal, while ProxyDecoder must subsequently restore source time.
        let mut storage = VideoDecoder::open(&output, Some(0)).unwrap();
        for (ordinal, expected) in straight.iter().enumerate() {
            let frame = storage.next_frame().unwrap().unwrap();
            assert_eq!((frame.width, frame.height), size);
            assert_eq!(frame.pts, Time::from_millis(ordinal as i64 * 10));
            assert!(
                frame.rgba.as_chunks::<4>().0.iter().all(|p| p == expected),
                "{profile:?}, ordinal {ordinal}: straight RGBA storage"
            );
        }
        assert!(storage.next_frame().unwrap().is_none());
        drop(storage);

        let mut decoded = ProxyDecoder::open(&output, Arc::new(index)).unwrap();
        decoded.set_premultiplied(true);
        for ordinal in [2, 0, 1] {
            let frame = decoded.frame_at(times[ordinal]).unwrap().unwrap();
            assert_eq!(frame.pts, times[ordinal]);
            assert_eq!((frame.width, frame.height), size);
            assert!(
                frame
                    .rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|p| *p == premultiplied[ordinal]),
                "{profile:?}, ordinal {ordinal}: one premultiplication"
            );
            assert!(matches!(
                decoded
                    .frame_at_or_same(times[ordinal], Some(frame.pts))
                    .unwrap(),
                Some(FrameAt::Same)
            ));
        }
        drop(decoded);
    }
    assert_eq!(std::fs::read(&source).unwrap(), original_bytes);
}

#[test]
fn each_generated_opaque_profile_has_its_actual_size_pixels_and_source_clock() {
    generated_large_frames(false);
}

#[test]
fn each_generated_alpha_profile_has_its_actual_size_straight_pixels_and_source_clock() {
    generated_large_frames(true);
}

#[test]
fn all_profiles_preserve_small_odd_vfr_frames_without_upscaling() {
    let fixture = Fixture::new();
    let source = fixture.vfr();
    let before = std::fs::read(&source).unwrap();
    ffmpeg_next::init().unwrap();
    let header = ffmpeg_next::format::input(&source).unwrap();
    assert_eq!(header.stream(0).unwrap().start_time(), 250);
    assert_eq!(
        header.stream(0).unwrap().time_base(),
        ffmpeg_next::Rational(1, 1000)
    );
    drop(header);
    let times = [0, 31, 70, 180, 201, 630, 651, 1150, 1183].map(Time::from_millis);
    let mut original = VideoDecoder::open(&source, Some(0)).unwrap();
    let mut frames = Vec::new();
    while let Some(frame) = original.next_frame().unwrap() {
        frames.push(frame);
    }
    assert_eq!(frames.len(), times.len());
    for (frame, time) in frames.iter().zip(times) {
        assert_eq!((frame.width, frame.height), (65, 49));
        assert_eq!(frame.pts, time);
    }
    drop(original);
    for (profile, _, magic, _) in PROFILES {
        let output = fixture.path(&format!("{profile:?}.mkv"));
        let index =
            proxy::generate_with_profile(&source, 0, &output, profile, limits(), &|| false, |_| {})
                .unwrap();
        assert_eq!(index.profile(), profile);
        assert_eq!(index.source_size(), (65, 49));
        assert_eq!(index.proxy_size(), (65, 49));
        assert_eq!(index.timestamps(), times);
        assert_eq!(&index.encode().unwrap()[..8], magic);
        assert_eq!(index.tolerance(), Time::from_rational(1, 1, 2000) + Time(1));
        let tolerance = index.tolerance();
        let mut decoded = ProxyDecoder::open(&output, Arc::new(index)).unwrap();
        // Reverse boundary queries force seeks and distinguish source time from
        // a synthetic FPS clock. Just-before boundaries must retain the old ordinal.
        for ordinal in (1..times.len()).rev() {
            for (at, expected) in [
                (times[ordinal] - tolerance - Time(1), ordinal - 1),
                (times[ordinal] - tolerance, ordinal),
                (times[ordinal] + Time(1), ordinal),
            ] {
                let frame = decoded.frame_at(at).unwrap().unwrap();
                assert_eq!(frame.pts, times[expected]);
                assert_eq!((frame.width, frame.height), (65, 49));
                assert_eq!(frame.rgba, frames[expected].rgba);
            }
        }
        drop(decoded);
    }
    assert_eq!(std::fs::read(&source).unwrap(), before);
}

#[test]
fn every_opaque_profile_checks_raw_alpha_before_resize_and_latches_failure() {
    let fixture = Fixture::new();
    let mut pixels = [100, 100, 100, 255].repeat(32 * 24);
    pixels[3] = 254;
    let source = fixture.video("mislabelled.mkv", [32, 24], &[pixels]);
    let mut ordinary = VideoDecoder::open(&source, Some(0)).unwrap();
    ordinary.set_max_output_size(Some((1, 1)));
    assert_eq!(ordinary.next_frame().unwrap().unwrap().pixel(0, 0)[3], 255);
    drop(ordinary);
    for (_, _, magic, _) in PROFILES {
        // All profiles fit this small frame identically. Only the explicit
        // format contract distinguishes alpha authority, never returned dimensions.
        let mut bytes = magic.to_vec();
        for value in [0_u32, 32, 24, 32, 24] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.extend(Time::from_millis(1).0.to_le_bytes());
        bytes.extend(std::fs::metadata(&source).unwrap().len().to_le_bytes());
        bytes.extend(1_u32.to_le_bytes());
        bytes.extend(0_i64.to_le_bytes());
        let index = Arc::new(ProxyIndex::decode(&bytes).unwrap());
        let mut decoded = ProxyDecoder::open(&source, index).unwrap();
        decoded.set_max_output_size(Some((1, 1)));
        assert!(
            decoded
                .frame_at_or_same(Time::ZERO, Some(Time::ZERO))
                .is_err(),
            "shown PTS must not bypass raw validation for {magic:?}"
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
}

#[test]
fn all_profiles_clean_cancelled_and_limited_outputs_without_clobbering_existing_bytes() {
    let fixture = Fixture::new();
    let pixels = [200, 100, 50, 128].repeat(65 * 49);
    let source = fixture.video(
        "source.mkv",
        [65, 49],
        &[pixels.clone(), pixels.clone(), pixels],
    );
    let before = std::fs::read(&source).unwrap();
    for (profile, _, _, _) in PROFILES {
        let output = fixture.path(&format!("{profile:?}.mkv"));
        let cancel = std::cell::Cell::new(false);
        assert!(matches!(
            proxy::generate_with_profile(
                &source,
                0,
                &output,
                profile,
                limits(),
                &|| cancel.get(),
                |_| cancel.set(true),
            ),
            Err(ProxyError::Cancelled)
        ));
        assert!(cancel.get(), "cancel only after a real encoded frame");
        assert!(!output.exists());
        assert!(matches!(
            proxy::generate_with_profile(
                &source,
                0,
                &output,
                profile,
                Limits {
                    max_frames: 1,
                    ..limits()
                },
                &|| false,
                |_| {},
            ),
            Err(ProxyError::FrameLimit)
        ));
        assert!(!output.exists());
        let sentinel = b"pre-existing bytes outside this generation's ownership";
        std::fs::write(&output, sentinel).unwrap();
        assert!(proxy::generate_with_profile(
            &source, 0, &output, profile, limits(), &|| false, |_| {},
        ).is_err());
        assert_eq!(std::fs::read(&output).unwrap(), sentinel);
    }
    assert_eq!(std::fs::read(&source).unwrap(), before);
}
