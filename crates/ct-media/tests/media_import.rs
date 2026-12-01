//! Import-time probing and decoding of ordinary media files. Fixtures come from the
//! FFmpeg command-line tool (an independent implementation of the muxers/encoders).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;

use ct_media::{AudioDecoder, MediaError, VideoDecoder, probe, thumbnail_display, waveform};
use ct_model::{MediaKind, Time};

fn folder(label: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "media-import-{label}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn generate(args: &[&str], out: &Path) {
    let output = Command::new(ffmpeg_tools::tool("ffmpeg"))
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(args)
        .arg(out)
        .output()
        .expect("install FFmpeg tools or set FFMPEG_BIN/FFMPEG_DIR");
    assert!(
        output.status.success(),
        "generating {}: {}",
        out.display(),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn close(actual: Time, expected: Time, tolerance: Time, what: &str) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{what}: {actual:?} is not within {tolerance:?} of {expected:?}"
    );
}

/// Inserts an EXIF APP1 segment with one IFD0 orientation tag after the SOI.
fn with_orientation(jpeg: &[u8], tag: u16) -> Vec<u8> {
    let mut tiff = b"MM\0\x2a".to_vec();
    tiff.extend(8_u32.to_be_bytes());
    tiff.extend(1_u16.to_be_bytes());
    tiff.extend(0x0112_u16.to_be_bytes());
    tiff.extend(3_u16.to_be_bytes());
    tiff.extend(1_u32.to_be_bytes());
    tiff.extend(tag.to_be_bytes());
    tiff.extend([0; 2]);
    tiff.extend(0_u32.to_be_bytes());
    let mut payload = b"Exif\0\0".to_vec();
    payload.extend(tiff);
    assert_eq!(&jpeg[..2], b"\xFF\xD8");
    let mut bytes = jpeg[..2].to_vec();
    bytes.extend([0xFF, 0xE1]);
    bytes.extend(((payload.len() + 2) as u16).to_be_bytes());
    bytes.extend(payload);
    bytes.extend(&jpeg[2..]);
    bytes
}

#[test]
fn jpeg_exif_orientation_sets_the_display_rotation() {
    let dir = folder("exif");
    let plain = dir.join("plain.jpg");
    generate(
        &["-f", "lavfi", "-i", "testsrc=size=64x32", "-frames:v", "1"],
        &plain,
    );
    let original = std::fs::read(&plain).unwrap();
    let info = probe(&plain).unwrap();
    assert!(info.is_still_image);
    assert_eq!(info.video[0].rotation, 0);
    // Mirrored tags (2/4/5/7) cannot be represented and keep the stored layout.
    for (tag, rotation) in [(1, 0), (3, 180), (6, 90), (8, 270), (5, 0), (2, 0)] {
        let path = dir.join(format!("orientation-{tag}.jpg"));
        std::fs::write(&path, with_orientation(&original, tag)).unwrap();
        let info = probe(&path).unwrap();
        assert!(info.is_still_image, "tag {tag}");
        assert_eq!(info.kind(), Some(MediaKind::Image));
        let video = &info.video[0];
        assert_eq!(
            [video.width, video.height],
            [64, 32],
            "coded size, tag {tag}"
        );
        assert_eq!(video.rotation, rotation, "tag {tag}");
        let display = if rotation % 180 == 90 {
            [32, 64]
        } else {
            [64, 32]
        };
        assert_eq!(info.display_size(), Some(display), "tag {tag}");
    }
}

#[test]
fn selected_streams_keep_their_own_clock_and_the_file_its_duration() {
    // Captions, playback and export rely on selected-stream-relative clocks
    // (docs/caption-generation-setup.md): no container or video start offset.
    let dir = folder("origin");
    // Matroska audio delayed by 500 ms against the video, and the reverse.
    let late_audio = dir.join("late-audio.mkv");
    generate(
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc=s=64x48:r=10:d=2",
            "-itsoffset",
            "0.5",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000:duration=1.5",
            "-c:v",
            "ffv1",
            "-c:a",
            "pcm_s16le",
        ],
        &late_audio,
    );
    let late_video = dir.join("late-video.mkv");
    generate(
        &[
            "-itsoffset",
            "0.5",
            "-f",
            "lavfi",
            "-i",
            "testsrc=s=64x48:r=10:d=1.5",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000:duration=2",
            "-c:v",
            "ffv1",
            "-c:a",
            "pcm_s16le",
        ],
        &late_video,
    );
    let tolerance = Time::from_millis(1);
    for path in [&late_audio, &late_video] {
        let info = probe(path).unwrap();
        close(
            info.duration,
            Time::from_seconds(2.0),
            tolerance,
            "duration",
        );
        let mut video = VideoDecoder::open(path, None).unwrap();
        let first = video.next_frame().unwrap().unwrap();
        close(first.pts, Time::ZERO, tolerance, "first video frame");
        let mut audio = AudioDecoder::open(path, None, 48_000, 2).unwrap();
        let chunk = audio.next_chunk().unwrap().unwrap();
        close(chunk.pts, Time::ZERO, tolerance, "first audio chunk");
        let target = Time::from_seconds(1.25);
        audio.seek(target).unwrap();
        let mut chunk = audio.next_chunk().unwrap().unwrap();
        assert!(chunk.pts <= target + tolerance, "{:?}", chunk.pts);
        assert!(chunk.trim_before(target, 48_000, 2));
        close(chunk.pts, target, tolerance, "seeked audio");
    }
}

#[test]
fn percent_signs_name_the_literal_file_not_an_image_sequence() {
    let dir = folder("percent");
    let literal = dir.join("frame%03d.png");
    generate(
        &["-f", "lavfi", "-i", "color=c=red:s=32x16", "-frames:v", "1"],
        &dir.join("red.png"),
    );
    std::fs::rename(dir.join("red.png"), &literal).unwrap();
    generate(
        &["-f", "lavfi", "-i", "color=c=blue:s=16x8", "-frames:v", "1"],
        &dir.join("frame000.png"),
    );
    let info = probe(&literal).unwrap();
    assert_eq!([info.video[0].width, info.video[0].height], [32, 16]);
    assert!(info.is_still_image);
    let frame = VideoDecoder::open(&literal, None)
        .unwrap()
        .next_frame()
        .unwrap()
        .unwrap();
    assert_eq!([frame.width, frame.height], [32, 16]);
    let [r, _, b, _] = frame.pixel(0, 0);
    assert!(r > 200 && b < 50, "decoded a sibling file: {r} {b}");

    let percent_folder = dir.join("100%");
    std::fs::create_dir(&percent_folder).unwrap();
    let zoom = percent_folder.join("Zoom 100%.png");
    std::fs::copy(&literal, &zoom).unwrap();
    assert_eq!(probe(&zoom).unwrap().video[0].width, 32);
}

#[cfg(windows)]
#[test]
fn names_with_unpaired_surrogates_open_without_panicking() {
    use std::os::windows::ffi::OsStringExt;
    let dir = folder("surrogate");
    let png = dir.join("red.png");
    generate(
        &["-f", "lavfi", "-i", "color=c=red:s=32x16", "-frames:v", "1"],
        &png,
    );
    let name: Vec<u16> = [0xD800].into_iter().chain("a.png".encode_utf16()).collect();
    let path = dir.join(std::ffi::OsString::from_wide(&name));
    assert!(path.to_str().is_none(), "fixture name must not be UTF-8");
    std::fs::copy(&png, &path).unwrap();
    let info = probe(&path).unwrap();
    assert_eq!([info.video[0].width, info.video[0].height], [32, 16]);
    let frame = VideoDecoder::open(&path, None)
        .unwrap()
        .next_frame()
        .unwrap()
        .unwrap();
    assert!(frame.pixel(0, 0)[0] > 200);

    let missing = dir.join(std::ffi::OsString::from_wide(&[0xDC00, 0x41]));
    assert!(matches!(probe(&missing), Err(MediaError::Open { .. })));
    assert!(matches!(
        VideoDecoder::open(&missing, None),
        Err(MediaError::Open { .. })
    ));
    assert!(matches!(
        AudioDecoder::open(&missing, None, 48_000, 2),
        Err(MediaError::Open { .. })
    ));
    assert!(waveform(&missing, None, 100, &AtomicBool::new(false)).is_err());
    // Explorer, `rd` and `git worktree remove` cannot delete a non-UTF-16 name, so
    // the fixture does not outlive the test.
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn containers_without_a_duration_report_their_scanned_length() {
    let dir = folder("duration");
    // A live/MediaRecorder-style WebM has no Duration element.
    let webm = dir.join("live.webm");
    generate(
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc=s=64x48:r=10:d=2",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000:duration=2",
            "-c:v",
            "libvpx",
            "-b:v",
            "200k",
            "-c:a",
            "libopus",
            "-f",
            "webm",
            "-live",
            "1",
        ],
        &webm,
    );
    let info = probe(&webm).unwrap();
    assert!(!info.is_still_image);
    assert_eq!(info.kind(), Some(MediaKind::Video));
    close(
        info.duration,
        Time::from_seconds(2.0),
        Time::from_millis(30),
        "WebM",
    );

    // Raw MJPEG (IP cameras): ten JPEG packets are a video, not a still image.
    let mjpeg = dir.join("camera.mjpeg");
    generate(
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc=s=64x48:r=10:d=1",
            "-c:v",
            "mjpeg",
            "-f",
            "mjpeg",
        ],
        &mjpeg,
    );
    let info = probe(&mjpeg).unwrap();
    assert!(!info.is_still_image);
    assert_eq!(info.kind(), Some(MediaKind::Video));
    assert!(info.duration > Time::ZERO);
    let mut decoder = VideoDecoder::open(&mjpeg, None).unwrap();
    let mut last = Time::ZERO;
    let mut frames = 0;
    while let Some(frame) = decoder.next_frame().unwrap() {
        last = frame.pts;
        frames += 1;
    }
    assert_eq!(frames, 10);
    assert!(last < info.duration, "{last:?} {:?}", info.duration);

    // One picture without a duration is still a still image.
    let single = dir.join("single.mjpeg");
    generate(
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc=s=64x48",
            "-frames:v",
            "1",
            "-c:v",
            "mjpeg",
            "-f",
            "mjpeg",
        ],
        &single,
    );
    let info = probe(&single).unwrap();
    assert!(info.is_still_image);
    assert_eq!(info.duration, Time::ZERO);
}

#[test]
fn waveform_peaks_stay_at_source_time_across_a_timestamp_gap() {
    let dir = folder("waveform-gap");
    let path = dir.join("gap.mkv");
    // Silence until 1 s, then a tone; frames from 1.024 s on are stamped 1 s later.
    generate(
        &[
            "-f",
            "lavfi",
            "-i",
            "aevalsrc='if(gte(t,1),0.8*sin(2*PI*440*t),0)':s=16000:d=2,\
             asetpts='PTS+gte(T,1)/TB'",
            "-c:a",
            "pcm_s16le",
        ],
        &path,
    );
    let wave = waveform(&path, None, 100, &AtomicBool::new(false)).unwrap();
    assert_eq!(wave.buckets_per_second, 100);
    let len = wave.peaks.len();
    assert!((299..=301).contains(&len), "{len} buckets");
    assert!(wave.peaks[50] < 5, "silence before the tone");
    // The gap plays as silence and the following tone keeps its source time.
    for bucket in [110, 150, 190] {
        assert!(wave.peaks[bucket] < 5, "gap bucket {bucket}");
    }
    for bucket in [210, 250, 290] {
        assert!(wave.peaks[bucket] > 150, "tone bucket {bucket}");
    }
}

#[test]
fn large_pictures_import_and_render_without_refusal() {
    // Projects may hold 100-200 MP photos and panoramas; nothing may drop them.
    let dir = folder("pixels");
    let photo = dir.join("photo.png");
    generate(
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=gray:s=9000x8000",
            "-frames:v",
            "1",
            "-pix_fmt",
            "gray",
        ],
        &photo,
    );
    let info = probe(&photo).unwrap();
    assert_eq!([info.video[0].width, info.video[0].height], [9000, 8000]);
    let mut decoder = VideoDecoder::open(&photo, None).unwrap();
    decoder.set_max_output_size(Some((900, 800)));
    decoder.set_premultiplied(true);
    let frame = decoder.next_frame().unwrap().unwrap();
    assert_eq!([frame.width, frame.height], [900, 800]);

    // Transparent pictures above the full-size budget go through a bounded
    // intermediate size and keep their colors at soft edges.
    let cutout = dir.join("cutout.png");
    generate(
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=6400x6400,format=rgba,             drawbox=x=3200:y=0:w=3200:h=6400:color=black@0:t=fill:replace=1",
            "-frames:v",
            "1",
        ],
        &cutout,
    );
    let mut decoder = VideoDecoder::open(&cutout, None).unwrap();
    decoder.set_max_output_size(Some((640, 640)));
    decoder.set_premultiplied(true);
    let frame = decoder.next_frame().unwrap().unwrap();
    assert_eq!([frame.width, frame.height], [640, 640]);
    assert_eq!(frame.pixel(100, 320), [255, 0, 0, 255]);
    assert_eq!(frame.pixel(540, 320)[3], 0);
    for x in 0..frame.width {
        let [r, _, _, a] = frame.pixel(x, 320);
        assert!(r <= a && a - r <= 16, "dark fringe at {x}: {r} {a}");
    }
}

#[test]
fn rotated_streams_get_upright_thumbnails() {
    let dir = folder("rotated");
    let source = dir.join("source.mkv");
    // Left half red, right half blue.
    generate(
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=64x48:r=10:d=1,drawbox=x=32:y=0:w=32:h=48:color=blue:t=fill",
            "-c:v",
            "ffv1",
        ],
        &source,
    );
    let rotated = dir.join("rotated.mkv");
    // A counterclockwise display matrix: 270 degrees clockwise.
    generate(
        &[
            "-display_rotation",
            "90",
            "-i",
            source.to_str().unwrap(),
            "-c",
            "copy",
        ],
        &rotated,
    );
    let info = probe(&rotated).unwrap();
    let video = &info.video[0];
    assert_eq!(video.rotation, 270);
    let frame = thumbnail_display(
        &rotated,
        Some(video.index),
        Time::ZERO,
        video.rotation,
        320,
        180,
    )
    .unwrap();
    // 64x48 coded is 48x64 upright (thumbnails never upscale).
    assert_eq!([frame.width, frame.height], [48, 64]);
    let top = frame.pixel(frame.width / 2, 2);
    let bottom = frame.pixel(frame.width / 2, frame.height - 3);
    assert!(
        top[2] > 200 && top[0] < 50,
        "right edge turns to the top: {top:?}"
    );
    assert!(
        bottom[0] > 200 && bottom[2] < 50,
        "left edge turns to the bottom: {bottom:?}"
    );
    // Unrotated streams keep the plain thumbnail.
    let plain = thumbnail_display(&source, Some(0), Time::ZERO, 0, 320, 180).unwrap();
    assert_eq!([plain.width, plain.height], [64, 48]);
    // Bounds apply to the upright picture.
    let small = thumbnail_display(&rotated, Some(0), Time::ZERO, 270, 32, 32).unwrap();
    assert_eq!([small.width, small.height], [24, 32]);
}

#[test]
fn image_sequences_bake_each_photos_exif_orientation() {
    let dir = folder("sequence-exif");
    let plain = dir.join("plain.jpg");
    // Left half red, right half blue, stored landscape.
    generate(
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=64x32,drawbox=x=32:y=0:w=32:h=32:color=blue:t=fill",
            "-frames:v",
            "1",
        ],
        &plain,
    );
    let original = std::fs::read(&plain).unwrap();
    for number in 1..=2 {
        std::fs::write(
            dir.join(format!("shot{number}.jpg")),
            with_orientation(&original, 6),
        )
        .unwrap();
    }
    let plan = ct_media::image_sequence::discover(&dir.join("shot1.jpg")).unwrap();
    assert_eq!(plan.frames.len(), 2);
    let output = dir.join("sequence.mkv");
    let info = ct_media::image_sequence::conform(
        &plan,
        ct_model::FrameRate::FPS_30,
        &output,
        &AtomicBool::new(false),
        |_, _| {},
    )
    .unwrap();
    assert_eq!(info.video[0].rotation, 0);
    assert_eq!(info.display_size(), Some([32, 64]), "portrait copy");
    let frame = VideoDecoder::open(&output, None)
        .unwrap()
        .next_frame()
        .unwrap()
        .unwrap();
    // A clockwise quarter turn brings the left (red) edge to the top.
    let [r, _, b, _] = frame.pixel(16, 4);
    assert!(r > 200 && b < 60, "top {r} {b}");
    let [r, _, b, _] = frame.pixel(16, 59);
    assert!(b > 200 && r < 60, "bottom {r} {b}");
}

#[test]
fn image_sequences_with_mixed_orientation_tags_follow_the_first_picture() {
    let dir = folder("sequence-mixed");
    let plain = dir.join("plain.jpg");
    generate(
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=64x32,drawbox=x=32:y=0:w=32:h=32:color=blue:t=fill",
            "-frames:v",
            "1",
        ],
        &plain,
    );
    let original = std::fs::read(&plain).unwrap();
    // Equally coded pictures whose orientation sensor flipped between shots.
    for (first, second, display) in [(6, 1, [32, 64]), (1, 6, [64, 32])] {
        let shots = dir.join(format!("tags-{first}-{second}"));
        std::fs::create_dir(&shots).unwrap();
        for (number, tag) in [(1, first), (2, second)] {
            std::fs::write(
                shots.join(format!("shot{number}.jpg")),
                with_orientation(&original, tag),
            )
            .unwrap();
        }
        let plan = ct_media::image_sequence::discover(&shots.join("shot1.jpg")).unwrap();
        assert_eq!(plan.frames.len(), 2);
        let output = shots.join("sequence.mkv");
        let info = ct_media::image_sequence::conform(
            &plan,
            ct_model::FrameRate::FPS_30,
            &output,
            &AtomicBool::new(false),
            |_, _| {},
        )
        .unwrap();
        assert_eq!(info.display_size(), Some(display), "tags {first}, {second}");
        let mut decoder = VideoDecoder::open(&output, None).unwrap();
        let one = decoder.next_frame().unwrap().unwrap();
        let two = decoder.next_frame().unwrap().unwrap();
        assert_eq!([two.width, two.height], [one.width, one.height]);
        assert_eq!(two.pixel(4, 4)[..3], one.pixel(4, 4)[..3]);
    }
}
