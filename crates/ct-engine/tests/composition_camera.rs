//! Runtime-first T4 references. Unknown camera fields currently deserialize but
//! have no effect, so the renderer must fail these pixel assertions before wiring.
use ct_engine::{composition::build_scene, scene_cache::SceneCache};
use ct_model::{Clip, ClipSource, Project, Time, Timeline};
use ct_render::{Affine2, Compositor, Layer, LayerContent, RenderTarget, Scene, headless_device};
use serde_json::{Value, json};

#[path = "composition_camera/cursor.rs"]
mod cursor;
#[path = "composition_camera/effects.rs"]
mod effects;
#[path = "composition_camera/nested.rs"]
mod nested;
#[path = "composition_camera/output.rs"]
mod output;

const SIZE: [u32; 2] = [128, 96];
const BACKGROUND: [u8; 4] = [11, 13, 17, 255];
const RED: [u8; 4] = [232, 32, 48, 255];
const GREEN: [u8; 4] = [24, 208, 72, 255];
const BLUE: [u8; 4] = [32, 80, 240, 255];

fn project(tracks: usize) -> Project {
    let mut project = Project::default();
    project.settings.canvas = SIZE;
    project.settings.background = BACKGROUND;
    project.timeline = Timeline::with_tracks(tracks);
    project
}

fn box_clip(color: [u8; 4], center: [f32; 2], scale: f32) -> Clip {
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_seconds(3.0),
        ClipSource::Color(color),
        Time::ZERO,
        None,
    );
    clip.transform.position.value = [center[0] - 64.0, center[1] - 48.0];
    clip.transform.scale.value = scale;
    clip
}

fn camera_json(center: [f32; 2], extent: f32) -> Value {
    json!({"view": {"value": {"center": center, "extent": extent}, "keyframes": []}})
}

fn with_camera(project: &Project, camera: Value, exempt: &[usize]) -> Project {
    let mut document = serde_json::to_value(project).unwrap();
    document["timeline"]["camera"] = camera;
    for &track in exempt {
        document["timeline"]["tracks"][track]["camera_exempt"] = json!(true);
    }
    serde_json::from_value(document).unwrap()
}

fn reference_box(color: [u8; 4], center: [f32; 2], size: [f32; 2]) -> Layer {
    Layer::new(
        LayerContent::Solid(color.map(|value| f32::from(value) / 255.0)),
        Affine2::rect(center, size, 0.0),
    )
}

fn reference(layers: Vec<Layer>) -> Scene {
    Scene {
        size: SIZE,
        background: BACKGROUND.map(|value| f32::from(value) / 255.0),
        layers,
    }
}

fn assert_render_matches(actual: &Scene, expected: &Scene, label: &str) {
    assert_eq!(actual.size, expected.size);
    let gpu = headless_device().unwrap();
    let mut renderer = Compositor::new(&gpu.device, &gpu.queue);
    let target = RenderTarget::new(&gpu.device, expected.size);
    renderer.render(expected, &target);
    let expected = target.read_rgba(&gpu.device, &gpu.queue);
    renderer.render(actual, &target);
    let actual = target.read_rgba(&gpu.device, &gpu.queue);
    let mismatch = actual
        .as_chunks::<4>()
        .0
        .iter()
        .zip(expected.as_chunks::<4>().0.iter())
        .enumerate()
        .find(|(_, (actual, expected))| actual != expected);
    assert!(
        mismatch.is_none(),
        "{label}: first differing pixel {mismatch:?}; camera must transform composition coordinates"
    );
}

#[test]
fn camera_projects_its_viewport_without_rewriting_clip_placement() {
    let mut original = project(1);
    original
        .timeline
        .insert_clip(0, box_clip(RED, [48.0, 48.0], 0.25))
        .unwrap();
    // View [16,24]..[80,72] becomes the 128x96 output. The original 32x24
    // rectangle at [48,48] therefore becomes 64x48 at [64,48].
    let project = with_camera(&original, camera_json([0.375, 0.5], 0.5), &[]);
    let scene = build_scene(&project, Time::ZERO, 1.0, &mut SceneCache::new(), |_| None);
    let expected = reference(vec![reference_box(RED, [64.0, 48.0], [64.0, 48.0])]);
    assert_render_matches(&scene, &expected, "viewport projection");
    assert_eq!(
        project.timeline.tracks[0].clips[0].transform,
        original.timeline.tracks[0].clips[0].transform,
        "composition camera is independent of clip properties"
    );
}

#[test]
fn exempt_middle_track_keeps_its_depth_between_two_following_tracks() {
    let mut original = project(3);
    original
        .timeline
        .insert_clip(0, box_clip(RED, [48.0, 48.0], 0.5))
        .unwrap();
    original
        .timeline
        .insert_clip(1, box_clip(GREEN, [64.0, 48.0], 0.5))
        .unwrap();
    original
        .timeline
        .insert_clip(2, box_clip(BLUE, [56.0, 48.0], 0.25))
        .unwrap();
    let project = with_camera(&original, camera_json([0.375, 0.5], 0.5), &[1]);
    let scene = build_scene(&project, Time::ZERO, 1.0, &mut SceneCache::new(), |_| None);
    // The fixed green rectangle must cover the red but remain below the blue.
    // Separating all exempt tracks into a final overlay would fail this reference.
    let expected = reference(vec![
        reference_box(RED, [64.0, 48.0], [128.0, 96.0]),
        reference_box(GREEN, [64.0, 48.0], [64.0, 48.0]),
        reference_box(BLUE, [80.0, 48.0], [64.0, 48.0]),
    ]);
    assert_render_matches(&scene, &expected, "interleaved fixed track");
}

#[test]
fn camera_samples_its_own_keyframes_at_timeline_time() {
    let mut original = project(1);
    original
        .timeline
        .insert_clip(0, box_clip(RED, [48.0, 48.0], 0.25))
        .unwrap();
    let camera = json!({"view": {
        "value": {"center": [0.5, 0.5], "extent": 1.0},
        "keyframes": [
            {"time": Time::ZERO, "value": {"center": [0.5, 0.5], "extent": 1.0}, "easing": "Linear"},
            {"time": Time::from_seconds(2.0), "value": {"center": [0.375, 0.5], "extent": 0.5}, "easing": "Linear"}
        ]
    }});
    let project = with_camera(&original, camera, &[]);
    for (at, center, extent) in [
        (0.0, [0.5, 0.5], 1.0),
        (1.0, [0.4375, 0.5], 0.75),
        (2.0, [0.375, 0.5], 0.5),
    ] {
        let scene = build_scene(
            &project,
            Time::from_seconds(at),
            1.0,
            &mut SceneCache::new(),
            |_| None,
        );
        // Independent affine viewport reference, not the production camera helper.
        let projected = [
            (48.0 - center[0] * 128.0) / extent + 64.0,
            (48.0 - center[1] * 96.0) / extent + 48.0,
        ];
        let expected = reference(vec![reference_box(
            RED,
            projected,
            [32.0 / extent, 24.0 / extent],
        )]);
        assert_render_matches(&scene, &expected, &format!("timeline time {at}"));
    }
}

#[test]
fn identity_camera_is_pixel_identical_to_an_older_project() {
    let mut original = project(1);
    original
        .timeline
        .insert_clip(0, box_clip(RED, [48.0, 48.0], 0.25))
        .unwrap();
    let project = with_camera(&original, camera_json([0.5, 0.5], 1.0), &[]);
    let scene = build_scene(&project, Time::ZERO, 1.0, &mut SceneCache::new(), |_| None);
    let before = build_scene(&original, Time::ZERO, 1.0, &mut SceneCache::new(), |_| None);
    assert_render_matches(&scene, &before, "identity camera compatibility");
}
