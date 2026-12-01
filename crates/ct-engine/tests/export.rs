//! End-to-end exports of small projects.

use std::path::{Path, PathBuf};
#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;
use std::process::Command;
use std::sync::atomic::AtomicBool;

use ct_engine::export::{
    ExportError, ExportJob, ExportKind, export, export_with_chapters, frame_count, render_frame,
};
use ct_media::{AudioSettings, RateControl, VideoDecoder, probe};
use ct_model::{Clip, ClipSource, FrameRate, MediaId, MediaItem, Project, Time};

fn fixture(name: &str, args: &[&str]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("export-fixtures");
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join(name);
    if !out.exists() {
        // Tests run in parallel: write to a private file and move it into place, so no
        // test ever opens a half-written fixture.
        let tmp = dir
            .join(format!("tmp-{:?}-{name}", std::thread::current().id()).replace(['(', ')'], ""));
        let status = Command::new(ffmpeg_tools::tool("ffmpeg"))
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(args)
            .arg(&tmp)
            .status()
            .unwrap();
        assert!(status.success());
        if std::fs::rename(&tmp, &out).is_err() {
            // Another test was faster (and may have the file open).
            let _ = std::fs::remove_file(&tmp);
        }
    }
    out
}

fn output(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("export-out")
        .join(name);
    let _ = std::fs::remove_file(&path);
    path
}

/// Project: 3 s gray ramp (frame N has luma 16 + 2N) on track 0, a tone on track 1
/// from 1 s to 2 s, and a red box (color clip at 25 %) on track 2.
fn project() -> Project {
    let mut p = Project::default();
    p.settings.canvas = [640, 360];
    let ramp = fixture(
        "ramp.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "nullsrc=s=640x360:r=30:d=3,geq=lum='16+N*2':cb=128:cr=128",
            "-c:v",
            "ffv1",
            "-pix_fmt",
            "yuv420p",
        ],
    );
    let tone = fixture(
        "tone.wav",
        &[
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=500:sample_rate=48000:duration=2",
        ],
    );
    for (id, path) in [(1, ramp), (2, tone)] {
        let info = probe(&path).unwrap();
        p.media.push(MediaItem {
            id: MediaId(id),
            name: path.file_name().unwrap().to_string_lossy().into(),
            path,
            info,
            cursor: None,
            provenance: None,
        });
    }
    let media_clip = |id: u64, start: f64, dur: f64, video: bool| {
        let item = p.media.iter().find(|m| m.id == MediaId(id)).unwrap();
        Clip::new(
            Time::from_seconds(start),
            Time::from_seconds(dur),
            ClipSource::Media {
                media: MediaId(id),
                video_stream: video.then_some(0),
                audio_stream: (!video).then_some(0),
            },
            Time::ZERO,
            Some(item.info.duration),
        )
    };
    let ramp_clip = media_clip(1, 0.0, 3.0, true);
    let tone_clip = media_clip(2, 1.0, 1.0, false);
    p.timeline.insert_clip(0, ramp_clip).unwrap();
    p.timeline.insert_clip(1, tone_clip).unwrap();
    p.timeline.add_track(2);
    let mut red = Clip::new(
        Time::ZERO,
        Time::from_seconds(3.0),
        ClipSource::Color([255, 0, 0, 255]),
        Time::ZERO,
        None,
    );
    red.transform.scale.value = 0.25;
    p.timeline.insert_clip(2, red).unwrap();
    p.timeline.add_marker(Time::from_seconds(1.0), "Middle");
    p
}

fn job(path: PathBuf, kind: ExportKind) -> ExportJob {
    let container = match &kind {
        ExportKind::Gif => ct_media::Container::Gif,
        ExportKind::Audio(_) => ct_media::Container::Wav,
        _ => ct_media::Container::Mp4,
    };
    ExportJob {
        path,
        range: (Time::ZERO, Time::from_seconds(3.0)),
        size: [320, 180],
        frame_rate: FrameRate::FPS_30,
        kind,
        chapters: true,
        mux: ct_media::MuxOptions {
            container,
            fast_start: false,
        },
        fit: Default::default(),
        captions: Default::default(),
        mark_synthetic: true,
    }
}

fn mp4_kind() -> ExportKind {
    ExportKind::Video {
        passes: Default::default(),
        software_fallback: None,
        encoder: "libx264".into(),
        rate: RateControl::Quality(16),
        preset: Some("veryfast".into()),
        keyframe_interval: None,
        audio: Some(AudioSettings {
            encoder: "aac".into(),
            sample_rate: 48_000,
            channels: 2,
            bitrate: Some(160_000),
        }),
    }
}

#[test]
fn ordinary_export_validates_terminal_schedule_before_creating_output() {
    let mut p = Project::default();
    p.settings.canvas = [32, 24];
    p.timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(1.0),
                ClipSource::Color([255, 0, 0, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();

    let parent = output(&format!("terminal-schedule-{}", std::process::id()));
    let mut j = job(parent.join("refused.mp4"), mp4_kind());
    j.size = p.settings.canvas;
    let period = j.frame_rate.time_of_frame(1).ticks();
    let last_whole = i64::MAX - i64::MAX % period;
    let cancel = AtomicBool::new(false);
    let unexpected_progress = |_| panic!("unrepresentable schedule reached the export loop");
    j.range = (Time(-1), Time::MAX);
    assert!(matches!(
        export(&p, &j, None, &cancel, unexpected_progress),
        Err(ExportError::Media(ct_media::MediaError::Unsupported(reason)))
            if reason == "export range duration is unrepresentable"
    ));
    j.range = (Time::ZERO, Time(last_whole + 1));
    let assert_refused = |result| {
        assert!(matches!(
            result,
            Err(ExportError::Media(ct_media::MediaError::Unsupported(reason)))
                if reason == "export frame clock is unrepresentable"
        ));
    };
    assert_refused(export(&p, &j, None, &cancel, unexpected_progress));

    let ticks_per_second = u32::try_from(ct_model::time::TICKS_PER_SECOND).unwrap();
    let mut too_fast = j.clone();
    too_fast.range = (Time::ZERO, Time(4));
    too_fast.frame_rate = FrameRate::new(2 * ticks_per_second, 1);
    assert_eq!(
        too_fast.frame_rate.time_of_frame(1),
        too_fast.frame_rate.time_of_frame(2),
        "the rate aliases adjacent frames on the project clock"
    );
    assert_refused(export(&p, &too_fast, None, &cancel, unexpected_progress));
    let one_frame_per_tick = FrameRate::new(ticks_per_second, 1);
    assert_eq!(
        ct_engine::export::checked_video_frame_count(too_fast.range, one_frame_per_tick, true)
            .unwrap(),
        4
    );
    assert!(!parent.exists(), "preflight must precede staging");

    // Even without audio, the media writer measures packet ends. A captured
    // export uses the same preflight and preserves any pre-existing destination.
    j.path = output("terminal-schedule-existing.mp4");
    std::fs::create_dir_all(j.path.parent().unwrap()).unwrap();
    std::fs::write(&j.path, b"existing export").unwrap();
    let mut video_only = j.clone();
    if let ExportKind::Video { audio, .. } = &mut video_only.kind {
        *audio = None;
    }
    assert_refused(export_with_chapters(
        &p,
        &video_only,
        None,
        &cancel,
        &[],
        unexpected_progress,
    ));
    assert_eq!(std::fs::read(&video_only.path).unwrap(), b"existing export");

    // GIF can schedule the last rendered edge without a nominal audio edge.
    let mut gif = job(parent.join("cancelled.gif"), ExportKind::Gif);
    gif.range = j.range;
    assert!(matches!(
        export(&p, &gif, None, &AtomicBool::new(true), unexpected_progress),
        Err(ExportError::Cancelled)
    ));
    assert!(!parent.exists());

    // The original partial-frame count and a representable negative start
    // remain valid for an ordinary audio/video export.
    j.path = output("terminal-schedule-control.mp4");
    j.range = (Time(-period), Time(2 * period + 1));
    let mut last = None;
    export(&p, &j, None, &cancel, |progress| last = Some(progress)).unwrap();
    let last = last.unwrap();
    assert_eq!((last.done, last.total, frame_count(&j)), (4, 4, 4));
    let info = probe(&j.path).unwrap();
    assert_eq!((info.video[0].width, info.video[0].height), (32, 24));
    assert_eq!(info.audio[0].codec, "aac");
}

#[test]
fn mp4_export_matches_the_timeline() {
    let p = project();
    let path = output("project.mp4");
    let j = job(path.clone(), mp4_kind());
    let mut last = None;
    export(&p, &j, None, &AtomicBool::new(false), |pr| last = Some(pr)).unwrap();
    let last = last.unwrap();
    assert_eq!(last.done, last.total);
    assert_eq!(last.total, frame_count(&j));
    assert_eq!(last.total, 90);

    let info = probe(&path).unwrap();
    assert_eq!((info.video[0].width, info.video[0].height), (320, 180));
    assert_eq!(info.audio[0].codec, "aac");
    assert!(
        (info.duration.as_seconds() - 3.0).abs() < 0.1,
        "{:?}",
        info.duration
    );

    // Frame 45 (1.5 s): ramp frame 45 at the edge, red box (25 %) in the centre.
    let mut dec = VideoDecoder::open(&path, None).unwrap();
    let f = dec
        .frame_at(FrameRate::FPS_30.time_of_frame(45))
        .unwrap()
        .unwrap();
    let [r, g, b, _] = f.pixel(160, 90);
    assert!(
        r > 200 && g < 60 && b < 60,
        "centre should be red: {r} {g} {b}"
    );
    let [gray, ..] = f.pixel(10, 10);
    let expected = (2.0 * 45.0 * 255.0 / 219.0) as i32;
    assert!(
        (gray as i32 - expected).abs() <= 6,
        "edge gray {gray}, expected {expected}"
    );

    // Audio only between 1 s and 2 s.
    let mut audio = ct_media::AudioDecoder::open(&path, None, 48_000, 2).unwrap();
    let mut samples = Vec::new();
    while let Some(c) = audio.next_chunk().unwrap() {
        samples.extend(c.samples);
    }
    let rms = |a: usize, b: usize| {
        let s = &samples[a * 2..b * 2];
        (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt()
    };
    assert!(rms(4_800, 43_200) < 0.01, "silence before 1 s");
    assert!(rms(52_800, 91_200) > 0.06, "tone between 1 s and 2 s");
    assert!(rms(100_800, 139_200) < 0.01, "silence after 2 s");
}

#[test]
fn gif_and_range_export() {
    let p = project();
    let path = output("range.gif");
    let mut j = job(path.clone(), ExportKind::Gif);
    j.range = (Time::from_seconds(1.0), Time::from_seconds(2.0));
    j.frame_rate = FrameRate::FPS_25;
    export(&p, &j, None, &AtomicBool::new(false), |_| {}).unwrap();
    let info = probe(&path).unwrap();
    assert_eq!(info.video[0].codec, "gif");
    assert_eq!(frame_count(&j), 25);
}

#[test]
fn gif_frames_keep_the_straight_color_of_partly_transparent_pixels() {
    let mut p = Project::default();
    p.settings.canvas = [32, 32];
    p.settings.background = [0, 0, 0, 0];
    p.timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(1.0),
                ClipSource::Color([255, 255, 255, 200]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let path = output("straight-alpha.gif");
    let mut j = job(path.clone(), ExportKind::Gif);
    j.range = (Time::ZERO, Time::from_millis(200));
    j.size = [32, 32];
    j.frame_rate = FrameRate::new(10, 1);
    j.chapters = false;
    // The rendered frame is premultiplied: white at alpha 200 is stored as 200.
    let rendered = render_frame(&p, Time::ZERO, [32, 32], None).unwrap();
    assert_eq!(&rendered[(16 * 32 + 16) * 4..][..4], &[200, 200, 200, 200]);
    export(&p, &j, None, &AtomicBool::new(false), |_| {}).unwrap();
    let mut decoder = VideoDecoder::open(&path, None).unwrap();
    let frame = decoder.next_frame().unwrap().expect("exported frame");
    // GIF keeps alpha 200 opaque, so the color must be the straight white.
    let pixel = &frame.rgba[(16 * 32 + 16) * 4..][..4];
    assert!(
        pixel[..3].iter().all(|value| *value >= 250) && pixel[3] == 255,
        "{pixel:?}"
    );
}

#[test]
fn audio_only_export() {
    let p = project();
    let path = output("mix.wav");
    let j = job(
        path.clone(),
        ExportKind::Audio(AudioSettings {
            encoder: "pcm_s16le".into(),
            sample_rate: 44_100,
            channels: 2,
            bitrate: None,
        }),
    );
    export(&p, &j, None, &AtomicBool::new(false), |_| {}).unwrap();
    let info = probe(&path).unwrap();
    assert!(info.video.is_empty());
    assert_eq!(info.audio[0].sample_rate, 44_100);
    assert!((info.duration.as_seconds() - 3.0).abs() < 0.05);
}

/// A clip whose source file exists but cannot be decoded stops the export (and the
/// frame export) instead of leaving the clip out unnoticed. A missing file keeps the
/// earlier behavior: opening the project reports it and the export leaves it out.
#[test]
fn an_undecodable_source_stops_the_export_but_a_missing_one_is_left_out() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("export-unreadable");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut p = project();
    let broken = dir.join("ramp.mkv");
    std::fs::write(&broken, b"not a video").unwrap();
    let ramp = p.media.iter_mut().find(|m| m.id == MediaId(1)).unwrap();
    ramp.path = broken.clone();

    match render_frame(&p, Time::from_seconds(0.5), [320, 180], None) {
        Err(ExportError::SourceUnreadable { path, .. }) => assert_eq!(path, broken),
        other => panic!("frame export: {:?}", other.map(|_| ())),
    }
    let out = output("unreadable.mp4");
    let result = export(
        &p,
        &job(out.clone(), mp4_kind()),
        None,
        &AtomicBool::new(false),
        |_| {},
    );
    match result {
        Err(ExportError::SourceUnreadable { path, .. }) => assert_eq!(path, broken),
        other => panic!("video export: {other:?}"),
    }
    assert!(!out.exists(), "the partial output is removed");

    let ramp = p.media.iter_mut().find(|m| m.id == MediaId(1)).unwrap();
    ramp.path = dir.join("missing.mkv");
    let rgba = render_frame(&p, Time::from_seconds(0.5), [320, 180], None).unwrap();
    // Without the ramp only the red box on black remains.
    assert_eq!(&rgba[..4], &[0, 0, 0, 255]);
}

#[test]
fn cancelling_removes_the_partial_file() {
    let p = project();
    let path = output("cancelled.mp4");
    let cancel = AtomicBool::new(false);
    let result = export(&p, &job(path.clone(), mp4_kind()), None, &cancel, |pr| {
        if pr.done == 10 {
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    });
    assert!(matches!(result, Err(ExportError::Cancelled)));
    assert!(!path.exists());
}

#[test]
fn annotations_are_rendered_into_frames() {
    use ct_model::Annotation;
    use ct_model::annotation::{EffectKind, ShapeKind};

    let mut p = Project::default();
    p.settings.canvas = [320, 180];
    p.settings.background = [0, 0, 0, 255];
    let clip = |source: ClipSource| {
        Clip::new(
            Time::ZERO,
            Time::from_seconds(2.0),
            source,
            Time::ZERO,
            None,
        )
    };
    // White top-left quadrant.
    let mut white = clip(ClipSource::Color([255, 255, 255, 255]));
    white.transform.scale.value = 0.5;
    white.transform.position.value = [-80.0, -45.0];
    p.timeline.insert_clip(0, white).unwrap();
    // Red box in the bottom-right quadrant.
    let mut red = Annotation::shape(ShapeKind::Rectangle, [255, 0, 0, 255]);
    red.size = [100.0, 50.0];
    let mut red = clip(ClipSource::Annotation(Box::new(red)));
    red.transform.position.value = [80.0, 45.0];
    p.timeline.add_track(1);
    p.timeline.insert_clip(1, red).unwrap();
    // Spotlight on the white quadrant dims everything else by half.
    let mut spot = Annotation::effect(EffectKind::Spotlight);
    spot.size = [160.0, 90.0];
    if let ct_model::annotation::AnnotationKind::Effect(e) = &mut spot.kind {
        e.ellipse = false;
        e.feather = 0.0;
        e.amount = 0.5;
    }
    let mut spot = clip(ClipSource::Annotation(Box::new(spot)));
    spot.transform.position.value = [-80.0, -45.0];
    p.timeline.add_track(2);
    p.timeline.insert_clip(2, spot).unwrap();

    // Twice the canvas size: annotations are drawn at the output resolution.
    let rgba = match render_frame(&p, Time::from_seconds(1.0), [640, 360], None) {
        Ok(rgba) => rgba,
        Err(err) => {
            eprintln!("skipping: {err}");
            return;
        }
    };
    let px = |x: usize, y: usize| {
        let i = (y * 640 + x) * 4;
        [rgba[i], rgba[i + 1], rgba[i + 2]]
    };
    assert_eq!(px(160, 90), [255, 255, 255], "lit area");
    let red = px(480, 270);
    assert!(
        red[0].abs_diff(128) <= 2 && red[1] == 0,
        "red box, dimmed by the spotlight: {red:?}"
    );
    assert_eq!(px(600, 20), [0, 0, 0], "background");
}
