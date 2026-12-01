use ct_engine::{composition::build_scene, scene_cache::SceneCache};
use ct_model::cursor::{CursorImage, CursorRecord, CursorWriter};
use ct_model::cursor_edit::{BuiltInCursor, CursorReplacement};
use ct_model::{Clip, ClipSource, MediaId, MediaInfo, MediaItem, Project, Time, VideoStreamInfo};
use ct_render::{ImageData, LayerContent};
use std::path::{Path, PathBuf};
use std::sync::Arc;
#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;
#[path = "cursor_edit/retry.rs"]
mod retry;
fn t(s: f64) -> Time {
    Time::from_seconds(s)
}
fn dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("cursor-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
fn fixture(name: &str) -> Project {
    let path = dir(name).join("recording.ctcursor");
    let mut writer = CursorWriter::new(std::fs::File::create(&path).unwrap(), 100, 100).unwrap();
    writer
        .image(
            1,
            &CursorImage {
                width: 4,
                height: 4,
                hotspot: [0, 0],
                rgba: vec![255; 64],
            },
        )
        .unwrap();
    for (seconds, x, y) in [(0.0, 10.0, 10.0), (1.0, 50.0, 90.0), (2.0, 90.0, 10.0)] {
        writer
            .write(&CursorRecord::Move {
                t: t(seconds),
                x,
                y,
                image: 1,
                visible: true,
            })
            .unwrap();
    }
    writer.flush().unwrap();
    let mut p = Project::default();
    p.settings.canvas = [100, 100];
    p.media.push(MediaItem {
        id: MediaId(1),
        path: "recording.mkv".into(),
        name: "Recording".into(),
        cursor: Some(path),
        info: MediaInfo {
            duration: t(3.0),
            container: "mkv".into(),
            video: vec![VideoStreamInfo {
                index: 0,
                width: 100,
                height: 100,
                frame_rate: None,
                codec: "ffv1".into(),
                pixel_format: "rgba".into(),
                rotation: 0,
                bit_rate: None,
                title: None,
            }],
            audio: vec![],
            file_size: 0,
            is_still_image: false,
        },
        provenance: None,
    });
    p.timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                t(2.0),
                ClipSource::Media {
                    media: MediaId(1),
                    video_stream: Some(0),
                    audio_stream: None,
                },
                Time::ZERO,
                Some(t(3.0)),
            ),
        )
        .unwrap();
    p
}
fn black() -> ImageData {
    ImageData {
        key: 123,
        serial: 123,
        width: 1,
        height: 1,
        rgba: Arc::new(vec![0, 0, 0, 255]),
    }
}
fn ppm(path: &Path, color: [u8; 3]) {
    let mut bytes = b"P6\n8 4\n255\n".to_vec();
    for _ in 0..32 {
        bytes.extend(color);
    }
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn edited_movement_and_hotspot_are_shared_by_scene_and_cache() {
    let mut p = fixture("geometry");
    let clip = &mut p.timeline.tracks[0].clips[0];
    clip.cursor
        .path
        .set_point(t(1.0), Some([0.25, 0.4]))
        .unwrap();
    clip.cursor.replacement = Some(CursorReplacement::BuiltIn(BuiltInCursor::Arrow));
    let mut cache = SceneCache::new();
    let scene = build_scene(&p, t(1.0), 1.0, &mut cache, |_| Some(black()));
    let cursor = scene.layers.last().unwrap();
    assert_eq!(cursor.transform.apply(5.0 / 32.0, 3.0 / 32.0), [25.0, 40.0]);
    let LayerContent::Image(image) = &cursor.content else {
        panic!("cursor raster")
    };
    assert_eq!((image.width, image.height), (32, 32));
    let original = cache
        .cursor_track(MediaId(1), p.media[0].cursor.as_ref().unwrap())
        .unwrap();
    assert_eq!(original.at(t(1.0)).unwrap().x, 50.0);
    p.timeline.tracks[0].clips[0].cursor.path = Default::default();
    let reverted = build_scene(&p, t(1.0), 1.0, &mut cache, |_| Some(black()));
    assert_eq!(
        reverted
            .layers
            .last()
            .unwrap()
            .transform
            .apply(5.0 / 32.0, 3.0 / 32.0),
        [50.0, 90.0]
    );
}

#[test]
fn missing_custom_image_falls_back_and_recovers_without_reopening() {
    let mut p = fixture("fallback");
    let path = dir("fallback").join("custom.ppm");
    let _ = std::fs::remove_file(&path);
    let replacement = CursorReplacement::Custom {
        path: path.clone(),
        hotspot: [1.0, 0.5],
    };
    p.timeline.tracks[0].clips[0].cursor.replacement = Some(replacement.clone());
    let mut cache = SceneCache::new();
    assert!(cache.cursor_assets.image(&replacement).is_err());
    let fallback = build_scene(&p, t(1.0), 1.0, &mut cache, |_| Some(black()));
    let LayerContent::Image(image) = &fallback.layers.last().unwrap().content else {
        panic!()
    };
    assert_eq!(image.width, 4);
    ppm(&path, [255, 0, 0]);
    let custom = build_scene(&p, t(1.0), 1.0, &mut cache, |_| Some(black()));
    let cursor = custom.layers.last().unwrap();
    assert_eq!(cursor.transform.apply(7.0 / 8.0, 1.5 / 4.0), [50.0, 90.0]);
    let (image, hotspot) = cache.cursor_assets.image(&replacement).unwrap();
    assert_eq!(hotspot, [7.0, 1.5]);
    assert_eq!(&image.rgba[..4], &[255, 0, 0, 255]);
    for shape in [
        BuiltInCursor::Arrow,
        BuiltInCursor::Ring,
        BuiltInCursor::Crosshair,
    ] {
        let (image, _) = cache
            .cursor_assets
            .image(&CursorReplacement::BuiltIn(shape))
            .unwrap();
        assert!(image.rgba.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
        assert!(image.rgba.as_chunks::<4>().0.iter().any(|p| p[3] == 0));
    }
}

#[test]
fn encoded_cursor_edits_match_preview_pixels() {
    use ct_engine::export::{ExportJob, ExportKind, export, render_frame};
    let mut p = fixture("export");
    let source = dir("export").join("black.mkv");
    assert!(
        std::process::Command::new(ffmpeg_tools::tool("ffmpeg"))
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=black:s=100x100:r=10:d=3",
                "-c:v",
                "ffv1"
            ])
            .arg(&source)
            .status()
            .unwrap()
            .success()
    );
    p.media[0].path = source;
    let custom = dir("export").join("cursor.ppm");
    ppm(&custom, [255, 255, 255]);
    p.timeline.tracks[0].clips[0].cursor.replacement = Some(CursorReplacement::Custom {
        path: custom,
        hotspot: [0.5, 0.5],
    });
    p.timeline.tracks[0].clips[0]
        .cursor
        .path
        .straighten(
            &ct_model::cursor::CursorTrack::load(p.media[0].cursor.as_ref().unwrap()).unwrap(),
            Time::ZERO,
            t(2.0),
        )
        .unwrap();
    let gpu = ct_render::headless_device().unwrap();
    let output = dir("export").join("edited.mkv");
    let job = ExportJob {
        path: output.clone(),
        range: (Time::ZERO, t(2.0)),
        size: [100, 100],
        frame_rate: ct_model::FrameRate::new(2, 1),
        kind: ExportKind::Video {
            passes: Default::default(),
            software_fallback: None,
            encoder: "ffv1".into(),
            rate: ct_media::RateControl::Quality(0),
            preset: None,
            keyframe_interval: None,
            audio: None,
        },
        chapters: true,
        mux: ct_media::MuxOptions {
            container: ct_media::Container::Matroska,
            fast_start: false,
        },
        fit: Default::default(),
        captions: Default::default(),
        mark_synthetic: true,
    };
    export(
        &p,
        &job,
        Some(&gpu),
        &std::sync::atomic::AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    let expected = render_frame(&p, t(1.0), [100, 100], Some(&gpu)).unwrap();
    let mut decoder = ct_media::VideoDecoder::open(&output, None).unwrap();
    let actual = decoder.frame_at(t(1.0)).unwrap().unwrap();
    let error = actual
        .rgba
        .iter()
        .zip(&expected)
        .map(|(a, b)| (f64::from(*a) - f64::from(*b)).abs())
        .sum::<f64>()
        / expected.len() as f64;
    assert!(error < 1.0, "preview/export difference {error}");
    assert!(expected.as_chunks::<4>().0.iter().any(|p| p[0] > 200));
}
