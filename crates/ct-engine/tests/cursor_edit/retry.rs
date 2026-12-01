//! Generated downstream controls for the recorder's unresolved image-zero policy.

use super::*;
use ct_engine::export::{ExportJob, ExportKind, export, render_frame};
use ct_model::cursor::CursorTrack;
use ct_render::{Compositor, RenderTarget};

struct Fixture {
    root: PathBuf,
    project: Project,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let name = format!("retry-{label}-{}-{unique}", std::process::id());
        let base = Path::new(env!("CARGO_TARGET_TMPDIR"));
        std::fs::create_dir_all(base).unwrap();
        let root = base.join(format!("cursor-{name}"));
        std::fs::create_dir(&root).unwrap();
        let project = fixture(&name);
        let owned = Self { root, project };
        let mut bytes = Vec::new();
        {
            let mut writer = CursorWriter::new(&mut bytes, 100, 100).unwrap();
            for (seconds, image) in [(0.0, 0), (0.1, 1), (0.2, 0)] {
                if image == 1 {
                    writer
                        .image(
                            image,
                            &CursorImage {
                                width: 4,
                                height: 4,
                                hotspot: [1, 2],
                                rgba: vec![255; 64],
                            },
                        )
                        .unwrap();
                }
                writer
                    .write(&CursorRecord::Move {
                        t: t(seconds),
                        x: 50.0,
                        y: 50.0,
                        image,
                        visible: true,
                    })
                    .unwrap();
            }
            writer.flush().unwrap();
        }
        std::fs::write(owned.project.media[0].cursor.as_ref().unwrap(), bytes).unwrap();
        owned
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // Only this fixture's exclusively created directory is eligible for cleanup.
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn unresolved_cursor_samples_never_borrow_a_later_acquired_shape() {
    let fixture = Fixture::new("scene");
    let project = &fixture.project;
    let track = CursorTrack::load(project.media[0].cursor.as_ref().unwrap()).unwrap();
    assert!(!track.images.contains_key(&0));
    assert_eq!(track.images.len(), 1);
    assert_eq!(track.images[&1].hotspot, [1, 2]);
    let mut cache = SceneCache::new();
    // The complete parsed log already contains image 1 at every observation.
    // Reusing the cache in both time directions must not leak it into image 0.
    for (seconds, present) in [
        (0.0, false),
        (0.15, true),
        (0.05, false),
        (0.2, false),
        (0.1, true),
    ] {
        assert_eq!(track.at(t(seconds)).unwrap().image, u32::from(present));
        let scene = build_scene(project, t(seconds), 1.0, &mut cache, |_| Some(black()));
        assert_eq!(
            scene.layers.len(),
            if present { 2 } else { 1 },
            "at {seconds}"
        );
        if present {
            let cursor = scene.layers.last().unwrap();
            let LayerContent::Image(image) = &cursor.content else {
                panic!("recorded cursor must be an image")
            };
            assert_eq!((image.width, image.height), (4, 4));
            assert_eq!(&**image.rgba, &[255; 64]);
            for (actual, expected) in cursor
                .transform
                .apply(0.0, 0.0)
                .into_iter()
                .zip([49.0, 48.0])
            {
                assert!((actual - expected).abs() < 0.001);
            }
        }
    }
    let root = fixture.root.clone();
    drop(cache);
    drop(fixture);
    assert!(!root.exists(), "owned cursor fixture must be removed");
}

fn assert_cursor_pixels(rgba: &[u8], present: bool) {
    assert_eq!(rgba.len(), 100 * 100 * 4);
    let at = (49 * 100 + 50) * 4;
    assert!(rgba[at + 3] > 250);
    if present {
        assert!(rgba[at..at + 3].iter().all(|value| *value > 240));
        assert!(
            rgba.as_chunks::<4>()
                .0
                .iter()
                .filter(|pixel| pixel[0] > 200)
                .count()
                >= 4
        );
    } else {
        assert!(
            rgba.as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[..3].iter().all(|value| *value < 8))
        );
    }
    assert!(rgba[..3].iter().all(|value| *value < 8));
}

#[test]
fn unresolved_and_recovered_cursor_pixels_match_preview_and_encoded_export() {
    let mut fixture = Fixture::new("export");
    let source = fixture.root.join("black.mkv");
    assert!(
        std::process::Command::new(ffmpeg_tools::tool("ffmpeg"))
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=black:s=100x100:r=10:d=0.3",
                "-c:v",
                "ffv1",
            ])
            .arg(&source)
            .status()
            .unwrap()
            .success()
    );
    fixture.project.media[0].path = source;
    let project = &fixture.project;
    let gpu = ct_render::headless_device().unwrap();
    let output = fixture.root.join("recovered.mkv");
    let job = ExportJob {
        path: output.clone(),
        range: (Time::ZERO, t(0.3)),
        size: [100, 100],
        frame_rate: ct_model::FrameRate::new(10, 1),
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
        project,
        &job,
        Some(&gpu),
        &std::sync::atomic::AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    let mut decoder = ct_media::VideoDecoder::open(&output, None).unwrap();
    let mut cache = SceneCache::new();
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    let target = RenderTarget::new(&gpu.device, [100, 100]);
    for (seconds, present) in [(0.0, false), (0.1, true), (0.2, false)] {
        let scene = build_scene(project, t(seconds), 1.0, &mut cache, |_| Some(black()));
        compositor.render(&scene, &target);
        let preview = target.read_rgba(&gpu.device, &gpu.queue);
        let frame_export = render_frame(project, t(seconds), [100, 100], Some(&gpu)).unwrap();
        let video_export = decoder.frame_at(t(seconds)).unwrap().unwrap();
        for actual in [
            preview.as_slice(),
            frame_export.as_slice(),
            video_export.rgba.as_slice(),
        ] {
            assert_cursor_pixels(actual, present);
            let error = actual
                .iter()
                .zip(&preview)
                .map(|(a, b)| (f64::from(*a) - f64::from(*b)).abs())
                .sum::<f64>()
                / actual.len() as f64;
            assert!(
                error < 1.0,
                "cursor preview/export difference {error} at {seconds}"
            );
        }
    }
    let root = fixture.root.clone();
    drop(decoder);
    drop(cache);
    drop(fixture);
    assert!(!root.exists(), "owned cursor fixture must be removed");
}
