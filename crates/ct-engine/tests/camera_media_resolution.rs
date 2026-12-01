//! Camera zoom must request native media detail before decoding downsamples it.
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ct_engine::{TimelinePlayer, composition::build_scene, scene_cache::SceneCache};
use ct_model::camera::{CameraView, CompositionCamera};
use ct_model::{Animatable, Clip, ClipSource, MediaItem, Project, Time};
use ct_render::{Compositor, RenderTarget, headless_device};

const SOURCE: [u32; 2] = [2560, 1280];
const OUTPUT: [u32; 2] = [128, 64];

#[path = "camera_media_resolution/demand.rs"]
mod demand;
#[path = "camera_media_resolution/gpu_limit.rs"]
mod gpu_limit;
#[path = "camera_media_resolution/matte_cache.rs"]
mod matte_cache;

struct Fixture {
    project: Project,
    directory: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.directory.join("original-checkerboard.ppm"));
        let _ = std::fs::remove_dir(&self.directory);
    }
}

fn color(x: u32, y: u32) -> [u8; 3] {
    let value = if (x / 2 + y / 2).is_multiple_of(2) {
        224
    } else {
        32
    };
    [value; 3]
}

fn fixture() -> Fixture {
    fixture_sized(SOURCE)
}

fn fixture_sized(source: [u32; 2]) -> Fixture {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("camera-media-{}-{unique}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("original-checkerboard.ppm");
    let mut bytes = format!("P6\n{} {}\n255\n", source[0], source[1]).into_bytes();
    for y in 0..source[1] {
        for x in 0..source[0] {
            bytes.extend(color(x, y));
        }
    }
    std::fs::write(&path, bytes).unwrap();
    let mut project = Project::default();
    project.settings.canvas = OUTPUT;
    let media = project.new_media_id();
    let info = ct_media::probe(&path).unwrap();
    let stream = info.video[0].index;
    project.media.push(MediaItem {
        id: media,
        path,
        name: "Original checkerboard".into(),
        cursor: None,
        info,
        provenance: None,
    });
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(1.0),
                ClipSource::Media {
                    media,
                    video_stream: Some(stream),
                    audio_stream: None,
                },
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project.timeline.camera = Some(CompositionCamera {
        view: Animatable::constant(CameraView {
            center: [0.5; 2],
            extent: 0.05,
        }),
    });
    Fixture { project, directory }
}

#[test]
fn camera_media_matte_keeps_the_native_detail_required_by_its_output() {
    let mut fixture = fixture_sized([5120, 1280]);
    fixture.project.settings.canvas = [256, 64];
    let media = fixture.project.media[0].id;
    let clip = &mut fixture.project.timeline.tracks[0].clips[0];
    clip.source = ClipSource::Color([255; 4]);
    clip.effects.matte = Some(ct_model::matte::Matte {
        source: ct_model::matte::MatteSource::Media(media),
        mode: ct_model::matte::MatteMode::Luma,
    });
    let scene = build_scene(
        &fixture.project,
        Time::ZERO,
        1.0,
        &mut SceneCache::new(),
        |_| None,
    );
    fn find_image(layers: &[ct_render::Layer]) -> Option<[u32; 2]> {
        for layer in layers {
            if let ct_render::LayerContent::PremultipliedImage(image) = &layer.content {
                return Some([image.width, image.height]);
            }
            if let ct_render::LayerContent::Composition(scene) = &layer.content
                && let Some(size) = find_image(&scene.layers)
            {
                return Some(size);
            }
            if let Some(matte) = &layer.matte
                && let Some(size) = find_image(&matte.layers)
            {
                return Some(size);
            }
        }
        None
    }
    assert_eq!(
        find_image(&scene.layers),
        Some([5120, 1280]),
        "the matte's 20x camera projects an exact 256x64 native crop"
    );
    // A hidden track matte at the same clock and position is an independent
    // full-detail decode path. The two owners must produce identical pixels.
    let mut reference = fixture.project.clone();
    let source_track = reference.timeline.tracks[1].id;
    let track = &mut reference.timeline.tracks[1];
    track.hidden = true;
    reference
        .timeline
        .insert_clip(
            1,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(1.0),
                ClipSource::Media {
                    media,
                    video_stream: Some(reference.media[0].info.video[0].index),
                    audio_stream: None,
                },
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    reference.timeline.tracks[0].clips[0]
        .effects
        .matte
        .as_mut()
        .unwrap()
        .source = ct_model::matte::MatteSource::Track(source_track);
    let gpu = headless_device().unwrap();
    let expected =
        ct_engine::export::render_frame(&reference, Time::ZERO, [256, 64], Some(&gpu)).unwrap();
    let actual =
        ct_engine::export::render_frame(&fixture.project, Time::ZERO, [256, 64], Some(&gpu))
            .unwrap();
    assert!(
        expected
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[0] > 180),
        "track-matte reference red range {:?}; media matte range {:?}",
        expected
            .as_chunks::<4>()
            .0
            .iter()
            .map(|pixel| pixel[0])
            .min()
            .zip(
                expected
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|pixel| pixel[0])
                    .max()
            ),
        actual
            .as_chunks::<4>()
            .0
            .iter()
            .map(|pixel| pixel[0])
            .min()
            .zip(actual.as_chunks::<4>().0.iter().map(|pixel| pixel[0]).max())
    );
    assert!(
        expected
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[0] < 80)
    );
    assert_eq!(
        actual, expected,
        "media matte and hidden track matte retain identical native checkerboard detail"
    );
}

fn await_frame(player: &mut TimelinePlayer, id: ct_model::ClipId) -> ct_render::ImageData {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        player.update();
        if player.frames_ready()
            && let Some(image) = player.frame(id)
        {
            return image;
        }
        assert!(
            Instant::now() < deadline,
            "preview did not settle after its conversion size changed"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn paused_resize_reconverts_same_source_frame_and_reuses_unchanged_size() {
    let mut fixture = fixture();
    fixture
        .project
        .timeline
        .camera
        .as_mut()
        .unwrap()
        .view
        .value
        .extent = 0.5;
    let id = fixture.project.timeline.tracks[0].clips[0].id;
    let mut player = TimelinePlayer::new(Arc::new(fixture.project.clone()), None, || {});
    player.set_max_frame_size(Some((160, 80)));
    let small = await_frame(&mut player, id);
    assert_eq!([small.width, small.height], [320, 160]);
    player.set_max_frame_size(Some((320, 160)));
    let larger = await_frame(&mut player, id);
    assert_eq!([larger.width, larger.height], [640, 320]);
    assert_ne!(larger.serial, small.serial);
    assert_eq!(await_frame(&mut player, id).serial, larger.serial);
    player.set_max_frame_size(Some((160, 80)));
    assert_eq!(await_frame(&mut player, id).width, 320);
    // A camera edit at the same timestamp also invalidates the previous conversion.
    fixture
        .project
        .timeline
        .camera
        .as_mut()
        .unwrap()
        .view
        .value
        .extent = 0.05;
    player.set_project(Arc::new(fixture.project.clone()));
    let native = await_frame(&mut player, id);
    assert_eq!([native.width, native.height], SOURCE);
}

#[test]
fn nested_camera_and_group_crop_preserve_preview_export_native_detail() {
    let mut fixture = fixture();
    let mut child = fixture.project.timeline.clone();
    child.camera.as_mut().unwrap().view.value.extent = 0.1;
    fixture.project.timeline = ct_model::Timeline::with_tracks(1);
    fixture.project.timeline.camera = Some(CompositionCamera {
        view: Animatable::constant(CameraView {
            center: [0.5; 2],
            extent: 0.5,
        }),
    });
    let mut wrapper = Clip::new(
        Time::ZERO,
        Time::from_seconds(1.0),
        ClipSource::Group(Box::new(ct_model::Group {
            timeline: child,
            canvas: Some([256, 128]),
        })),
        Time::ZERO,
        None,
    );
    wrapper.transform.crop.value = [0.1, 0.2, 0.3, 0.4];
    fixture.project.timeline.insert_clip(0, wrapper).unwrap();
    let gpu = headless_device().unwrap();
    let actual =
        ct_engine::export::render_frame(&fixture.project, Time::ZERO, OUTPUT, Some(&gpu)).unwrap();
    // The wrapper's crop exposes the central source region without rescaling it.
    // Only compare inside that geometric crop, away from its fractional borders.
    let expected = reference();
    for y in 16..40 {
        for x in 20..100 {
            let at = ((y * OUTPUT[0] + x) * 4) as usize;
            assert_eq!(
                &actual[at..at + 4],
                &expected[at..at + 4],
                "nested native crop at {x},{y}"
            );
        }
    }
    let mut player = TimelinePlayer::new(Arc::new(fixture.project.clone()), None, || {});
    player.set_max_frame_size(Some((OUTPUT[0], OUTPUT[1])));
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        player.update();
        if player.frames_ready() {
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    let target = RenderTarget::new(&gpu.device, OUTPUT);
    let mut renderer = Compositor::new(&gpu.device, &gpu.queue);
    let scene = build_scene(
        &fixture.project,
        Time::ZERO,
        1.0,
        &mut SceneCache::new(),
        |id| player.frame(id),
    );
    renderer.render(&scene, &target);
    assert_eq!(
        actual,
        target.read_rgba(&gpu.device, &gpu.queue),
        "nested preview/export parity includes the complete cropped boundary"
    );
}

fn reference() -> Vec<u8> {
    let [left, top] = [(SOURCE[0] - OUTPUT[0]) / 2, (SOURCE[1] - OUTPUT[1]) / 2];
    let mut bytes = Vec::new();
    for y in 0..OUTPUT[1] {
        for x in 0..OUTPUT[0] {
            bytes.extend(color(left + x, top + y));
            bytes.push(255);
        }
    }
    bytes
}

fn assert_native_detail(actual: &[u8], label: &str) {
    let expected = reference();
    assert!(
        expected
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[0] == 224)
            .count()
            > 1000
    );
    assert!(
        expected
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[0] == 32)
            .count()
            > 1000
    );
    let mismatch = actual
        .iter()
        .zip(&expected)
        .enumerate()
        .find(|(_, (a, b))| a != b);
    assert_eq!(actual.len(), expected.len());
    assert!(
        mismatch.is_none(),
        "{label}: first differing byte {mismatch:?}; camera view is an exact native 128x64 crop, not an enlarged low-resolution full image"
    );
}

#[test]
fn exported_frame_camera_zoom_preserves_native_source_detail() {
    let fixture = fixture();
    let gpu = headless_device().unwrap();
    let rgba =
        ct_engine::export::render_frame(&fixture.project, Time::ZERO, OUTPUT, Some(&gpu)).unwrap();
    assert_native_detail(&rgba, "frame export");
}

#[test]
fn paused_preview_camera_zoom_preserves_the_same_native_source_detail() {
    let fixture = fixture();
    let mut player = TimelinePlayer::new(Arc::new(fixture.project.clone()), None, || {});
    // The editor currently supplies its actual preview target as this limit.
    player.set_max_frame_size(Some((OUTPUT[0], OUTPUT[1])));
    let id = fixture.project.timeline.tracks[0].clips[0].id;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        player.update();
        if player.frame(id).is_some() && player.frames_ready() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "preview decoder did not deliver the first image"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    let gpu = headless_device().unwrap();
    let target = RenderTarget::new(&gpu.device, OUTPUT);
    let mut renderer = Compositor::new(&gpu.device, &gpu.queue);
    let scene = build_scene(
        &fixture.project,
        Time::ZERO,
        1.0,
        &mut SceneCache::new(),
        |id| player.frame(id),
    );
    renderer.render(&scene, &target);
    assert_native_detail(&target.read_rgba(&gpu.device, &gpu.queue), "paused preview");
}
