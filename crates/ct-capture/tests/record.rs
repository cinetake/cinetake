//! Real recordings on the machine running the tests (needs a desktop session):
//! `cargo test -p ct-capture -- --ignored --test-threads=1`

#![cfg(windows)]

#[path = "common/owned_recording.rs"]
mod owned_recording;
#[path = "common/recording_oracle.rs"]
mod recording_oracle;

use std::path::{Path, PathBuf};
use std::time::Duration;

use ct_capture::{CaptureSource, Recorder, RecordingSettings, win};
use ct_model::cursor::CursorTrack;
use ct_model::media::stream_title;

fn out(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("recordings");
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

fn settings(source: CaptureSource, output: PathBuf) -> RecordingSettings {
    RecordingSettings {
        source,
        fps: 30,
        microphone: None,
        system_audio: true,
        keystrokes: false,
        hardware_encoding: true,
        webcam: None,
        output,
    }
}

#[test]
#[ignore = "records the screen"]
fn records_the_primary_display_with_system_audio() {
    let monitors = win::monitors();
    assert!(!monitors.is_empty(), "at least one display");
    let primary = &monitors[0];
    println!(
        "display: {} {}×{} at {:?}",
        primary.name, primary.width, primary.height, primary.origin
    );
    let path = out("display.mkv");
    let recorder = Recorder::start(settings(
        CaptureSource::Monitor(primary.index),
        path.clone(),
    ))
    .unwrap();
    std::thread::sleep(Duration::from_secs(2));
    let recording = recorder.stop().unwrap();
    println!("{recording:?}");
    assert!(recording.frames >= 30, "{} frames", recording.frames);

    let info = ct_media::probe(&path).unwrap();
    assert_eq!(info.video[0].title.as_deref(), Some("Screen"));
    assert_eq!(info.video[0].width, primary.width & !1);
    // Every stream starts with the recording, the picture too, although its encoder
    // takes a moment to open.
    assert_streams_start_together(&path, &[stream_title::SCREEN]);
    assert!(
        (info.duration.as_seconds() - 2.0).abs() < 0.4,
        "{:?}",
        info.duration
    );
    assert!(
        info.audio
            .iter()
            .any(|a| a.title.as_deref() == Some("System audio"))
    );

    let cursor = CursorTrack::load(&recording.cursor_path).unwrap();
    assert_eq!(cursor.size, [primary.width & !1, primary.height & !1]);
    assert!(
        !cursor.samples.is_empty(),
        "the cursor position is logged at least once"
    );
    assert!(!cursor.images.is_empty(), "the cursor shape is stored");
}

/// Checks that every stream of `path` with packets starts within one frame (at 30 fps)
/// of the recording's start, and that the streams titled `required` have packets.
/// System audio delivers nothing while the machine plays no sound, so its stream may
/// be empty.
fn assert_streams_start_together(path: &Path, required: &[&str]) {
    let info = ct_media::probe(path).unwrap();
    let spans = stream_spans(path);
    let streams: Vec<(usize, String)> = info
        .video
        .iter()
        .map(|v| (v.index, v.title.clone()))
        .chain(info.audio.iter().map(|a| (a.index, a.title.clone())))
        .map(|(index, title)| (index, title.unwrap_or_default()))
        .collect();
    for title in required {
        assert!(streams.iter().any(|(_, t)| t == title), "no {title} stream");
    }
    for (index, title) in &streams {
        let (start, _) = spans[*index];
        println!("{title} starts at {start:.3} s");
        if start.is_finite() {
            assert!(
                start <= 1.0 / 30.0,
                "the {title} stream starts at {start:.3} s"
            );
        } else {
            assert!(
                !required.contains(&title.as_str()),
                "the {title} stream is empty"
            );
        }
    }
}

/// When each stream of a file begins and ends: the earliest and latest timestamp of
/// its packets, in seconds; infinite for a stream without packets.
fn stream_spans(path: &Path) -> Vec<(f64, f64)> {
    ct_media::init();
    let mut input = ct_media::ffmpeg::format::input(path).unwrap();
    let mut spans = vec![(f64::INFINITY, f64::NEG_INFINITY); input.nb_streams() as usize];
    for (stream, packet) in input.packets() {
        if let Some(pts) = packet.pts() {
            let base = stream.time_base();
            let t = pts as f64 * base.numerator() as f64 / base.denominator() as f64;
            let span = &mut spans[stream.index()];
            *span = (span.0.min(t), span.1.max(t));
        }
    }
    spans
}

/// A screen, microphone and webcam handed over from a running preview share one
/// recording clock and one container. Requires explicit consent for real capture.
#[test]
#[ignore = "records the screen and needs a camera and a microphone"]
fn screen_sound_and_webcam_start_together() {
    use ct_capture::{CameraResolution, Webcam, WebcamSettings};
    use recording_oracle::{Recorded, check};

    // Own only this unique directory, including any automatically named sidecar.
    // It is removed on success and best-effort on unwinding. No desktop media is
    // copied into screenshot folders or retained as an acceptance artifact.
    let files = owned_recording::OwnedRecording::new();
    let device = ct_capture::webcam::cameras()
        .into_iter()
        .next()
        .expect("a camera is connected");
    let preview = Webcam::open(&device.id, CameraResolution::Automatic);
    let start = std::time::Instant::now();
    let camera_size = loop {
        if let Some(frame) = preview.latest() {
            // The native encoder crops an odd far edge to an even dimension.
            break [frame.width & !1, frame.height & !1];
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "{:?}",
            preview.state()
        );
        std::thread::sleep(Duration::from_millis(10));
    };
    let primary = win::monitors().remove(0);
    let path = files.path();
    let settings = RecordingSettings {
        // A microphone supplies sound or silence continuously; optional loopback
        // may produce no packets when the machine plays no sound.
        microphone: Some(None),
        webcam: Some(WebcamSettings {
            device: device.id.clone(),
            resolution: CameraResolution::Automatic,
        }),
        ..settings(CaptureSource::Monitor(primary.index), path)
    };
    let opening = std::time::Instant::now();
    let recorder = Recorder::start_with_camera(settings, Some(preview)).unwrap();
    println!("recording started after {:?}", opening.elapsed());
    std::thread::sleep(Duration::from_secs(2));
    let recording = recorder.stop().unwrap();
    assert_eq!(recording.webcam_error, None);
    let report = check(Recorded {
        path: &recording.path,
        legacy_webcam: recording.webcam.as_deref(),
        duration: recording.duration,
    })
    .unwrap();
    assert_eq!(
        report.size, camera_size,
        "the handed-over camera keeps its mode"
    );
    assert_eq!(report.first_pixel[3], 255, "native webcam output is opaque");
    assert_eq!(report.last_pixel[3], 255);
    println!(
        "webcam stream {}: {}×{}",
        report.stream_index, report.size[0], report.size[1]
    );
    drop(recording);
    // All decoders, the recorder, the microphone and the preview are closed now.
    files.clean();
}

#[test]
#[ignore = "records the screen"]
fn region_recording_excludes_pauses() {
    let primary = win::monitors().remove(0);
    let path = out("region.mkv");
    let recorder = Recorder::start(RecordingSettings {
        system_audio: false,
        ..settings(
            CaptureSource::Region {
                monitor: primary.index,
                rect: [100, 100, 640, 360],
            },
            path.clone(),
        )
    })
    .unwrap();
    std::thread::sleep(Duration::from_millis(800));
    recorder.pause();
    std::thread::sleep(Duration::from_millis(800));
    recorder.resume();
    std::thread::sleep(Duration::from_millis(800));
    let recording = recorder.stop().unwrap();
    let info = ct_media::probe(&path).unwrap();
    assert_eq!((info.video[0].width, info.video[0].height), (640, 360));
    assert!(
        (info.duration.as_seconds() - 1.6).abs() < 0.35,
        "pause excluded: {:?}",
        info.duration
    );
    assert!(info.audio.is_empty());
    assert!((recording.duration.as_seconds() - 1.6).abs() < 0.35);
}
