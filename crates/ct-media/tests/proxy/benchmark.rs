//! Reproducible generated-media measurement, not a wall-time acceptance gate.
use super::{Fixture, Limits, ProxyDecoder, Time, VideoDecoder, proxy};
use ct_media::VideoFrame;
use std::hint::black_box;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

const COUNT: usize = 180;
const FIT: (u32, u32) = (1280, 720);

#[test]
#[ignore = "generated 4K profile benchmark; run explicitly in release"]
fn generated_heavy_source_decode_seek_and_disk_cost() {
    if cfg!(debug_assertions) {
        panic!("run this measurement with --release");
    }
    let fixture = Fixture::new();
    let source = fixture.path("generated-4k-long-gop.mp4");
    let generate_started = Instant::now();
    let encoded = Command::new(super::ffmpeg_tools::tool("ffmpeg"))
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-n",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=3840x2160:rate=30",
            "-frames:v",
            "180",
            "-an",
            "-c:v",
            "libx264",
            "-preset",
            "medium",
            "-crf",
            "18",
            "-g",
            "120",
            "-keyint_min",
            "120",
            "-sc_threshold",
            "0",
            "-bf",
            "3",
            "-threads",
            "2",
            "-pix_fmt",
            "yuv420p",
            "-video_track_timescale",
            "30000",
        ])
        .arg(&source)
        .output()
        .unwrap();
    assert!(
        encoded.status.success(),
        "owned heavy fixture: {}",
        String::from_utf8_lossy(&encoded.stderr)
    );
    let fixture_seconds = generate_started.elapsed().as_secs_f64();
    let original = ct_media::probe(&source).unwrap();
    assert_eq!(original.video.len(), 1);
    assert_eq!(
        (original.video[0].width, original.video[0].height),
        (3840, 2160)
    );
    assert!(original.audio.is_empty());
    let output = fixture.path("generated-4k-proxy.mkv");
    let started = Instant::now();
    let mut progress = 0;
    let index = Arc::new(
        proxy::generate(
            &source,
            original.video[0].index,
            &output,
            Limits {
                max_frames: COUNT,
                max_output_bytes: 1024 * 1024 * 1024,
            },
            &|| false,
            |step| progress = step.frames,
        )
        .unwrap(),
    );
    let generation_seconds = started.elapsed().as_secs_f64();
    assert_eq!(progress, COUNT);
    assert_eq!(index.frame_count(), COUNT);
    assert_eq!(index.proxy_size(), FIT);
    let expected: Vec<_> = (0..COUNT)
        .map(|n| Time::from_rational(n as i64, 1, 30))
        .collect();
    assert_eq!(index.timestamps(), expected);
    let source_bytes = std::fs::metadata(&source).unwrap().len();
    let proxy_bytes = std::fs::metadata(&output).unwrap().len();
    let index_bytes = index.encode().unwrap().len();
    eprintln!(
        "proxy_profile fixed=ffv1-bgra-1280x720 ordinal_fps=100 original=3840x2160-h264-gop120-b3 frames={COUNT} source_seconds=6 fixture_encode_s={fixture_seconds:.6} generation_including_full_verification_s={generation_seconds:.6} generation_source_fps={:.3} source_bytes={source_bytes} proxy_video_bytes={proxy_bytes} index_bytes={index_bytes} bundle_to_source_ratio={:.6}",
        COUNT as f64 / generation_seconds,
        (proxy_bytes + index_bytes as u64) as f64 / source_bytes as f64
    );

    // Untimed pixel/PTS oracle: proxy storage must preserve the very same source
    // decoder's fixed-size output before timing measurements can be interpreted.
    let mut reference = open_original(&source, Some(FIT));
    let mut stored = ProxyDecoder::open(&output, index.clone()).unwrap();
    for ordinal in [0, 127, 31, 179] {
        let a = reference.frame_at(expected[ordinal]).unwrap().unwrap();
        let b = stored.frame_at(expected[ordinal]).unwrap().unwrap();
        assert_eq!(a.pts, expected[ordinal]);
        assert_eq!(b.pts, expected[ordinal]);
        assert_eq!((a.width, a.height), FIT);
        assert!(
            a.rgba == b.rgba,
            "fixed-size pixel parity at ordinal {ordinal}"
        );
    }
    drop(stored);
    drop(reference);

    for pass in 0..3 {
        for (name, size) in [("original_native", None), ("original_fit720", Some(FIT))] {
            let open = Instant::now();
            let mut decoder = open_original(&source, size);
            let open_seconds = open.elapsed().as_secs_f64();
            sequential(name, pass, open_seconds, &expected, || {
                decoder.next_frame().unwrap()
            });
        }
        let open = Instant::now();
        let mut decoder = ProxyDecoder::open(&output, index.clone()).unwrap();
        let open_seconds = open.elapsed().as_secs_f64();
        sequential("proxy720", pass, open_seconds, &expected, || {
            decoder.next_frame().unwrap()
        });
    }

    // Same fixed shuffled requests, fresh decoders, existing warm filesystem
    // cache. Includes both large backward seeks and forward requests.
    let order = [
        179, 3, 129, 35, 160, 68, 0, 149, 91, 10, 177, 54, 120, 23, 169, 78, 1, 140, 110, 9, 158,
        47, 119, 2,
    ];
    let mut original = open_original(&source, Some(FIT));
    seeks("original_fit720", &expected, &order, |at| {
        original.frame_at(at).unwrap().unwrap()
    });
    drop(original);
    let mut stored = ProxyDecoder::open(&output, index).unwrap();
    seeks("proxy720", &expected, &order, |at| {
        stored.frame_at(at).unwrap().unwrap()
    });
    drop(stored);
    assert_eq!(std::fs::metadata(&source).unwrap().len(), source_bytes);
    assert_eq!(std::fs::metadata(&output).unwrap().len(), proxy_bytes);
}

fn open_original(path: &Path, size: Option<(u32, u32)>) -> VideoDecoder {
    let mut decoder = VideoDecoder::open(path, Some(0)).unwrap();
    decoder.set_max_output_size(size);
    decoder
}

fn sequential(
    name: &str,
    pass: usize,
    open_seconds: f64,
    expected: &[Time],
    mut next: impl FnMut() -> Option<VideoFrame>,
) {
    let started = Instant::now();
    let mut count = 0;
    while let Some(frame) = next() {
        assert!(count < expected.len(), "extra {name} picture");
        assert_eq!(frame.pts, expected[count]);
        black_box((
            frame.width,
            frame.height,
            frame.pixel(frame.width / 2, frame.height / 2),
        ));
        count += 1;
    }
    let elapsed = started.elapsed().as_secs_f64();
    assert_eq!(count, expected.len());
    eprintln!(
        "proxy_decode route={name} pass={pass} open_s={open_seconds:.6} frames={count} decode_s={elapsed:.6} fps={:.3}",
        count as f64 / elapsed
    );
}

fn seeks(
    name: &str,
    expected: &[Time],
    order: &[usize],
    mut frame_at: impl FnMut(Time) -> VideoFrame,
) {
    let mut times = Vec::with_capacity(order.len());
    for &ordinal in order {
        let start = Instant::now();
        let frame = frame_at(expected[ordinal]);
        times.push(start.elapsed());
        assert_eq!(
            frame.pts, expected[ordinal],
            "seek route={name} ordinal={ordinal}"
        );
        black_box(frame.pixel(frame.width / 2, frame.height / 2));
    }
    let total: Duration = times.iter().copied().sum();
    times.sort_unstable();
    let median = times[times.len() / 2].as_secs_f64() * 1000.0;
    let p95 = times[(times.len() * 95).div_ceil(100) - 1].as_secs_f64() * 1000.0;
    let maximum = times.last().unwrap().as_secs_f64() * 1000.0;
    eprintln!(
        "proxy_seek route={name} requests={} total_s={:.6} median_ms={median:.3} p95_ms={p95:.3} max_ms={maximum:.3}",
        order.len(),
        total.as_secs_f64()
    );
}
