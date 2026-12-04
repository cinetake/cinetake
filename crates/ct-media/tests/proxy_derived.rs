//! Derived indexed videos (background removal masks): each stored picture is computed
//! from one source picture and is found again by the source's own clock, also when
//! the source timestamps do not fall on the storage grid.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use ct_media::proxy::{Limits, Profile, ProxyDecoder, ProxyError, generate_derived};
use ct_media::{MediaWriter, RateControl, VideoDecoder, VideoSettings};
use ct_model::{FrameRate, Time};

struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "ct-proxy-derived-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const FRAMES: u8 = 12;

/// Frame `i` is a uniform grey of `shade(i)`, at an NTSC rate whose timestamps are not
/// multiples of the 10 ms storage step.
fn shade(i: u8) -> u8 {
    20 + i * 15
}

fn source(dir: &Dir) -> PathBuf {
    let path = dir.0.join("source.mkv");
    let mut writer = MediaWriter::create(
        &path,
        Some(&VideoSettings {
            encoder: "ffv1".into(),
            width: 32,
            height: 16,
            frame_rate: FrameRate::new(30_000, 1_001),
            rate: RateControl::Quality(0),
            keyframe_interval: Some(1),
            preset: None,
        }),
        None,
        &[],
    )
    .unwrap();
    for i in 0..FRAMES {
        let v = shade(i);
        writer
            .write_video(&[v, v, v, 255].repeat(32 * 16), 32, 16)
            .unwrap();
    }
    writer.finish().unwrap();
    path
}

fn limits() -> Limits {
    Limits {
        max_output_bytes: 64 << 20,
        max_frames: 1_000,
    }
}

/// The mask of a picture: its inverted grey in every channel, opaque.
fn invert(frame: &mut ct_media::VideoFrame) -> ct_media::proxy::Result<()> {
    for pixel in frame.rgba.as_chunks_mut::<4>().0 {
        let v = 255 - pixel[0];
        *pixel = [v, v, v, 255];
    }
    Ok(())
}

fn first_value(path: &Path, decoder: &mut ProxyDecoder, t: Time) -> u8 {
    let frame = decoder
        .frame_at(t)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .expect("derived picture");
    frame.rgba[0]
}

#[test]
fn derived_pictures_follow_the_source_clock() {
    let dir = Dir::new();
    let source = source(&dir);
    let output = dir.0.join("mask.mkv");
    let mut calls = 0;
    let index = generate_derived(
        &source,
        0,
        &output,
        Profile::default(),
        limits(),
        &|| false,
        |_| {},
        |frame| {
            calls += 1;
            invert(frame)
        },
    )
    .unwrap();
    assert_eq!(calls, usize::from(FRAMES));
    assert_eq!(index.frame_count(), usize::from(FRAMES));
    assert!(!index.allows_alpha());

    let index = Arc::new(index);
    let mut original = VideoDecoder::open(&source, Some(0)).unwrap();
    let pts: Vec<Time> = (0..FRAMES)
        .map(|_| original.next_frame().unwrap().unwrap().pts)
        .collect();
    assert_eq!(index.timestamps(), &pts[..]);

    // At, just after and just before the end of every source picture, in random
    // order, the derived picture belongs to the picture the original decoder shows.
    let mut times = Vec::new();
    for (i, start) in pts.iter().enumerate() {
        let end = pts
            .get(i + 1)
            .copied()
            .unwrap_or(*start + Time::from_millis(33));
        times.extend([*start, *start + Time::from_millis(1), end - Time(1)]);
    }
    times.reverse();
    times.rotate_left(7);
    let mut derived = ProxyDecoder::open(&output, Arc::clone(&index)).unwrap();
    let mut original = VideoDecoder::open(&source, Some(0)).unwrap();
    for t in times {
        let shown = original.frame_at(t).unwrap().expect("source picture").rgba[0];
        assert_eq!(
            first_value(&output, &mut derived, t),
            255 - shown,
            "at {t:?}"
        );
    }
}

#[test]
fn derived_pictures_must_keep_their_size() {
    let dir = Dir::new();
    let source = source(&dir);
    let output = dir.0.join("mask.mkv");
    let result = generate_derived(
        &source,
        0,
        &output,
        Profile::default(),
        limits(),
        &|| false,
        |_| {},
        |frame| {
            frame.rgba.truncate(4);
            Ok(())
        },
    );
    assert!(
        matches!(result, Err(ProxyError::Unsupported(_))),
        "{result:?}"
    );
    assert!(!output.exists(), "a refused derivation leaves no file");
}

#[test]
fn a_failing_derivation_stops_and_cleans_up() {
    let dir = Dir::new();
    let source = source(&dir);
    let output = dir.0.join("mask.mkv");
    let mut calls = 0;
    let result = generate_derived(
        &source,
        0,
        &output,
        Profile::default(),
        limits(),
        &|| false,
        |_| {},
        |_| {
            calls += 1;
            if calls == 3 {
                Err(ProxyError::Cancelled)
            } else {
                Ok(())
            }
        },
    );
    assert!(matches!(result, Err(ProxyError::Cancelled)), "{result:?}");
    assert_eq!(calls, 3);
    assert!(!output.exists());
}

use ct_media::proxy::{Span, generate_derived_span};

#[test]
fn spans_store_the_pictures_shown_in_them_after_a_lead() {
    let dir = Dir::new();
    let source = source(&dir);
    let mut original = VideoDecoder::open(&source, Some(0)).unwrap();
    let pts: Vec<Time> = (0..FRAMES)
        .map(|_| original.next_frame().unwrap().unwrap().pts)
        .collect();
    // From inside picture 5 to the start of picture 9, with a lead of two pictures.
    let span = Span {
        start: pts[5] + Time::from_millis(10),
        end: pts[9],
        lead: pts[2] - pts[0],
    };
    let output = dir.0.join("span.mkv");
    let mut derived_shades = Vec::new();
    let index = generate_derived_span(
        &source,
        0,
        &output,
        Profile::default(),
        span,
        limits(),
        &|| false,
        |_| {},
        |frame| {
            derived_shades.push(frame.rgba[0]);
            invert(frame)
        },
    )
    .unwrap();
    // Pictures before the span went through the derivation first, in order.
    let first_stored = derived_shades
        .iter()
        .position(|&v| v == shade(5))
        .expect("picture 5 derived");
    assert!(
        first_stored >= 2,
        "lead pictures derived: {derived_shades:?}"
    );
    assert!(derived_shades.windows(2).all(|w| w[0] < w[1]), "in order");
    // Stored: picture 5 (shown at the start) up to picture 9 at most.
    let stored = index.timestamps();
    assert_eq!(stored.first(), Some(&pts[5]));
    assert!(stored.len() <= 5 && stored.len() >= 4, "{stored:?}");
    assert!(stored.iter().all(|t| pts[5..=9].contains(t)));

    let index = Arc::new(index);
    let mut decoder = ProxyDecoder::open(&output, Arc::clone(&index)).unwrap();
    let mut original = VideoDecoder::open(&source, Some(0)).unwrap();
    let mut t = span.start;
    while t < span.end {
        let shown = original.frame_at(t).unwrap().unwrap().rgba[0];
        assert_eq!(
            first_value(&output, &mut decoder, t),
            255 - shown,
            "at {t:?}"
        );
        t += Time::from_millis(7);
    }
}

#[test]
fn empty_spans_are_refused_and_spans_after_the_end_hold_the_last_picture() {
    let dir = Dir::new();
    let source = source(&dir);
    let span = |start, end| Span {
        start,
        end,
        lead: Time::ZERO,
    };
    let empty = dir.0.join("empty.mkv");
    let at = Time::from_millis(100);
    let result = generate_derived_span(
        &source,
        0,
        &empty,
        Profile::default(),
        span(at, at),
        limits(),
        &|| false,
        |_| {},
        invert,
    );
    assert!(result.is_err());
    assert!(!empty.exists());
    // A decoder shows the last picture at any later time; so does the derived video.
    let after = dir.0.join("after.mkv");
    let index = generate_derived_span(
        &source,
        0,
        &after,
        Profile::default(),
        span(Time::from_seconds(30.0), Time::from_seconds(31.0)),
        limits(),
        &|| false,
        |_| {},
        invert,
    )
    .unwrap();
    let mut original = VideoDecoder::open(&source, Some(0)).unwrap();
    let last = original
        .frame_at(Time::from_seconds(30.0))
        .unwrap()
        .unwrap();
    assert_eq!(index.timestamps(), &[last.pts]);
}
