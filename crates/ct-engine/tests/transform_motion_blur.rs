//! Generated scene clocks and literal premultiplied pixels; no production sampler oracle.
use std::sync::Arc;

use ct_engine::composition::{build_scene, hit_test, placements, source_time};
use ct_engine::freeze_region::{StillPatch, apply_still};
use ct_engine::scene_cache::SceneCache;
use ct_model::effects::{FreezeRegion, MotionBlur};
use ct_model::{
    Animatable, Clip, ClipId, ClipSource, Easing, FrameRate, Group, MediaId, MediaInfo, MediaItem,
    Project, Speed, Time, Timeline, VideoStreamInfo,
};
use ct_render::{Compositor, ImageData, LayerContent, RenderTarget, Scene};

#[path = "transform_motion_blur/boundaries.rs"]
mod boundaries;

#[path = "transform_motion_blur/camera_blur.rs"]
mod camera_blur;

#[path = "transform_motion_blur/camera_iris.rs"]
mod camera_iris;

const SIZE: [u32; 2] = [192, 96];
const CENTERS: [u32; 9] = [32, 48, 64, 80, 96, 112, 128, 144, 160];

#[test]
fn fully_offscreen_exposure_retires_its_source_and_output_rasters() {
    let (mut p, id) = direct();
    let clip = clip_mut(&mut p, id);
    for key in &mut clip.transform.position.keyframes {
        key.value[0] += 80_000.0;
    }
    let result = scene(&p, ms(2500));
    let LayerContent::Exposure(exposure) = &result.layers[0].content else {
        panic!("exposure boundary")
    };
    assert_eq!(exposure.source.size, [1; 2]);
    assert!(exposure.source.layers.is_empty());
    assert_eq!(
        exposure.size, [1; 2],
        "culled exposure output must not regrow during demand preparation"
    );
}

#[test]
fn huge_offscreen_exposure_keeps_the_visible_sample_on_the_output_grid() {
    let (mut p, id) = direct();
    let clip = clip_mut(&mut p, id);
    clip.transform.position = Animatable::constant([0.0, 0.0]);
    for tenth in 0..=10 {
        clip.transform
            .position
            .set_at(ms(tenth * 100), [(tenth - 5) as f32 * 20_000.0, 0.0], true);
    }
    for key in &mut clip.transform.position.keyframes {
        key.easing = Easing::Hold;
    }
    let result = scene(&p, ms(2500));
    let image = pixels(&result);
    assert_eq!(
        at(&image, 96, 48),
        [28, 0, 0, 28],
        "one of nine samples is visible at native spatial detail"
    );
    assert_eq!(
        at(&image, 102, 48),
        [0; 4],
        "the visible eight-pixel tile must not spread across the output"
    );
}

#[test]
fn extreme_offscreen_exposure_keeps_the_visible_sample_on_the_output_grid() {
    let (mut p, id) = direct();
    let clip = clip_mut(&mut p, id);
    clip.transform.position = Animatable::constant([0.0, 0.0]);
    for tenth in 0..=10 {
        clip.transform.position.set_at(
            ms(tenth * 100),
            [(tenth - 5) as f32 * 20_000_000.0, 0.0],
            true,
        );
    }
    for key in &mut clip.transform.position.keyframes {
        key.easing = Easing::Hold;
    }
    let result = scene(&p, ms(2500));
    let image = pixels(&result);
    assert_eq!(
        at(&image, 96, 48),
        [28, 0, 0, 28],
        "one of nine samples is visible at native spatial detail"
    );
    assert_eq!(
        at(&image, 102, 48),
        [0; 4],
        "the visible eight-pixel tile must not spread across the output"
    );
}

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}
fn project() -> Project {
    let mut p = Project::default();
    p.settings.canvas = SIZE;
    p.settings.background = [0; 4];
    p.timeline = Timeline::with_tracks(2);
    p
}
fn moving(start: i64) -> Clip {
    let mut c = Clip::new(
        ms(start),
        ms(1000),
        ClipSource::Color([255, 0, 0, 255]),
        Time::ZERO,
        None,
    );
    c.transform.scale.value = 1.0 / 24.0;
    c.transform.position.set_at(Time::ZERO, [-80.0, 0.0], true);
    c.transform.position.set_at(ms(1000), [80.0, 0.0], true);
    for key in &mut c.transform.position.keyframes {
        key.easing = Easing::Linear;
    }
    c.effects.motion_blur = Some(MotionBlur {
        exposure: ms(900),
        include_camera: false,
        include_content: false,
    });
    c
}
fn direct() -> (Project, ClipId) {
    let mut p = project();
    let id = p.timeline.insert_clip(0, moving(2000)).unwrap();
    (p, id)
}
fn clip_mut(p: &mut Project, id: ClipId) -> &mut Clip {
    let r = p.timeline.find(id).unwrap();
    &mut p.timeline.tracks[r.track].clips[r.index]
}
fn scene(p: &Project, at: Time) -> Scene {
    build_scene(p, at, 1.0, &mut SceneCache::new(), |_| None)
}
fn pixels(scene: &Scene) -> Vec<u8> {
    let gpu = ct_render::headless_device().unwrap();
    let target = RenderTarget::new(&gpu.device, scene.size);
    Compositor::new(&gpu.device, &gpu.queue).render(scene, &target);
    target.read_rgba(&gpu.device, &gpu.queue)
}
fn at(bytes: &[u8], x: u32, y: u32) -> [u8; 4] {
    let offset = ((y * SIZE[0] + x) * 4) as usize;
    bytes[offset..offset + 4].try_into().unwrap()
}
fn nine_red(bytes: &[u8], y: u32, value: u8) {
    for x in CENTERS {
        assert_eq!(
            at(bytes, x, y),
            [value, 0, 0, value],
            "equal-weight transform sample at x={x}, y={y}"
        );
    }
    for x in [16, 40, 56, 72, 88, 104, 120, 136, 152, 176] {
        assert_eq!(
            at(bytes, x, y),
            [0; 4],
            "gap must remain transparent at x={x}"
        );
    }
}
fn exposure_count(scene: &Scene) -> usize {
    scene
        .layers
        .iter()
        .map(|layer| match &layer.content {
            LayerContent::Exposure(exposure) => 1 + exposure_count(&exposure.source),
            LayerContent::Composition(child) => exposure_count(child),
            _ => 0,
        })
        .sum()
}
fn images<'a>(scene: &'a Scene, out: &mut Vec<&'a ImageData>) {
    for layer in &scene.layers {
        match &layer.content {
            LayerContent::Image(image) | LayerContent::PremultipliedImage(image) => out.push(image),
            LayerContent::Exposure(exposure) => images(&exposure.source, out),
            LayerContent::Composition(child) => images(child, out),
            _ => {}
        }
    }
}

#[test]
fn nonzero_owner_start_uses_nine_literal_midpoint_positions_and_normalized_alpha() {
    let (p, _) = direct();
    let before = p.clone();
    let result = scene(&p, ms(2500));
    nine_red(&pixels(&result), 48, 28);
    assert_eq!(exposure_count(&result), 1);
    assert_eq!(p, before, "painting must not mutate the project");
}

#[test]
fn exposure_samples_transform_but_keeps_opacity_at_the_center_time() {
    let (mut p, id) = direct();
    let c = clip_mut(&mut p, id);
    c.transform.opacity.set_at(Time::ZERO, 0.0, true);
    c.transform.opacity.set_at(ms(1000), 1.0, true);
    for key in &mut c.transform.opacity.keyframes {
        key.easing = Easing::Linear;
    }
    // At center, 0.5 opacity produces 128, then a ninth is 14. All positions
    // have the SAME coverage; sampling each full Placement gives 3..26 instead.
    nine_red(&pixels(&scene(&p, ms(2500))), 48, 14);
}

#[test]
fn active_start_clamp_keeps_duplicate_weights_and_inactive_centers_stay_empty() {
    let (p, _) = direct();
    let rendered = pixels(&scene(&p, ms(2000)));
    // Five samples clamp to the start's x=16; four later samples occupy32..80.
    assert_eq!(at(&rendered, 16, 48), [142, 0, 0, 142]);
    for x in [32, 48, 64, 80] {
        assert_eq!(at(&rendered, x, 48), [28, 0, 0, 28]);
    }
    assert_eq!(at(&rendered, 96, 48), [0; 4]);
    for time in [ms(1999), ms(3000)] {
        let result = scene(&p, time);
        assert_eq!(exposure_count(&result), 0);
        assert!(pixels(&result).iter().all(|value| *value == 0));
    }
}

#[test]
fn authored_scale_and_rotation_samples_have_literal_axis_aligned_coverage() {
    let (mut p, id) = direct();
    let clip = clip_mut(&mut p, id);
    clip.transform.position = Animatable::constant([0.0, 0.0]);
    for tenth in 0..=10 {
        let odd = tenth % 2 == 1;
        clip.transform.scale.set_at(
            ms(tenth * 100),
            if odd { 1.0 / 12.0 } else { 1.0 / 24.0 },
            true,
        );
        clip.transform
            .rotation
            .set_at(ms(tenth * 100), if odd { 0.0 } else { 90.0 }, true);
    }
    for key in &mut clip.transform.scale.keyframes {
        key.easing = Easing::Hold;
    }
    for key in &mut clip.transform.rotation.keyframes {
        key.easing = Easing::Hold;
    }
    // At100..900ms there are five16x8 rectangles and four90-degree8x4
    // rectangles. Their center and y=51 rows have all9 samples; x=99/102
    // have exactly the five wide rectangles. No production sampler is used.
    let result = pixels(&scene(&p, ms(2500)));
    assert_eq!(at(&result, 96, 48), [255, 0, 0, 255]);
    assert_eq!(at(&result, 96, 51), [255, 0, 0, 255]);
    for x in [99, 102] {
        assert_eq!(at(&result, x, 48), [142, 0, 0, 142]);
    }
    assert_eq!(at(&result, 96, 54), [0; 4]);
}

#[test]
fn nested_speed_and_still_groups_use_the_child_owner_clock_once() {
    let expected = pixels(&scene(&direct().0, ms(2500)));
    nine_red(&expected, 48, 28);
    for (speed, source_in, outer_times) in [
        (Speed::from_factor(2.0), ms(200), [ms(3250), ms(3250)]),
        (Speed::STILL, ms(700), [ms(3000), ms(3400)]),
    ] {
        let mut child = Timeline::with_tracks(1);
        child.insert_clip(0, moving(200)).unwrap();
        let mut p = project();
        let mut wrapper = Clip::new(
            ms(3000),
            ms(500),
            ClipSource::Group(Box::new(Group::new(child))),
            source_in,
            Some(ms(1200)),
        );
        wrapper.speed = speed;
        p.timeline.insert_clip(0, wrapper).unwrap();
        p.timeline.validate().unwrap();
        for time in outer_times {
            assert_eq!(
                pixels(&scene(&p, time)),
                expected,
                "nested own clock {speed:?} at {time:?}"
            );
        }
    }
}

#[test]
fn no_effect_zero_and_static_transform_keep_exact_old_pixels_and_fast_path() {
    let (mut p, id) = direct();
    clip_mut(&mut p, id).effects.motion_blur = None;
    let old = scene(&p, ms(2500));
    let expected = pixels(&old);
    assert_eq!(at(&expected, 96, 48), [255, 0, 0, 255]);
    assert_eq!(at(&expected, 32, 48), [0; 4]);
    assert_eq!(exposure_count(&old), 0);
    clip_mut(&mut p, id).effects.motion_blur = Some(MotionBlur {
        exposure: Time::ZERO,
        include_camera: false,
        include_content: false,
    });
    let zero = scene(&p, ms(2500));
    assert_eq!(exposure_count(&zero), 0);
    assert_eq!(pixels(&zero), expected);
    let c = clip_mut(&mut p, id);
    c.transform.position = Animatable::constant([0.0, 0.0]);
    c.effects.motion_blur = None;
    c.source = ClipSource::Color([71, 149, 233, 173]);
    let old_static = pixels(&scene(&p, ms(2500)));
    clip_mut(&mut p, id).effects.motion_blur = Some(MotionBlur {
        exposure: ms(900),
        include_camera: false,
        include_content: false,
    });
    let static_blur = scene(&p, ms(2500));
    assert_eq!(
        exposure_count(&static_blur),
        0,
        "constant transforms retain the old raster path"
    );
    assert_eq!(pixels(&static_blur), old_static);
}

#[test]
fn exposure_trails_do_not_expand_center_time_selection_or_hit_geometry() {
    let (mut p, id) = direct();
    let blurred = placements(&p, ms(2500));
    assert_eq!(hit_test(&p, ms(2500), [96.0, 48.0]), Some(id));
    assert_eq!(hit_test(&p, ms(2500), [32.0, 48.0]), None);
    nine_red(&pixels(&scene(&p, ms(2500))), 48, 28);
    clip_mut(&mut p, id).effects.motion_blur = None;
    assert_eq!(placements(&p, ms(2500)), blurred);
    assert_eq!(hit_test(&p, ms(2500), [96.0, 48.0]), Some(id));
    assert_eq!(hit_test(&p, ms(2500), [32.0, 48.0]), None);
}

fn media(p: &mut Project) -> MediaId {
    let media = p.new_media_id();
    let stream = |index, rotation| VideoStreamInfo {
        index,
        width: SIZE[0],
        height: SIZE[1],
        frame_rate: Some(FrameRate::FPS_30),
        codec: "generated-memory-only".into(),
        pixel_format: "rgba".into(),
        rotation,
        bit_rate: None,
        title: None,
    };
    p.media.push(MediaItem {
        id: media,
        path: "generated-memory-only.mkv".into(),
        name: "Synthetic center frame".into(),
        cursor: None,
        info: MediaInfo {
            duration: ms(20_000),
            container: "synthetic".into(),
            video: vec![stream(9, 90), stream(7, 0)],
            audio: vec![],
            file_size: 0,
            is_still_image: false,
        },
        provenance: None,
    });
    media
}
fn image(key: u64, rgba: Arc<Vec<u8>>) -> ImageData {
    ImageData {
        key,
        serial: ImageData::next_serial(),
        width: SIZE[0],
        height: SIZE[1],
        rgba,
    }
}

#[test]
fn one_center_frame_and_its_actual_frozen_patch_are_retained_by_identity() {
    let (mut p, id) = direct();
    let media = media(&mut p);
    let c = clip_mut(&mut p, id);
    c.source = ClipSource::Media {
        media,
        video_stream: Some(7),
        audio_stream: None,
    };
    c.source_len = Some(ms(20_000));
    c.source_in = ms(5000);
    c.speed = Speed::from_factor(2.0);
    c.effects.freeze = Some(FreezeRegion {
        frame: ms(3000),
        rect: [0.0, 0.0, 0.5, 1.0],
        ..Default::default()
    });
    assert_eq!(
        source_time(&p, p.timeline.clip(id).unwrap(), ms(2500)),
        ms(6000)
    );
    let patch = StillPatch::of(&p, p.timeline.clip(id).unwrap()).unwrap();
    assert_eq!(patch.rect, [0.0, 0.0, 0.5, 1.0]);
    let mut bytes = [0, 0, 255, 255].repeat((SIZE[0] * SIZE[1]) as usize);
    let frozen = [255, 0, 0, 255].repeat((SIZE[0] * SIZE[1]) as usize);
    apply_still(&mut bytes, SIZE, &frozen, &patch);
    let rgba = Arc::new(bytes);
    let supplied = image(id.0, rgba.clone());
    let mut requested = Vec::new();
    let result = build_scene(&p, ms(2500), 1.0, &mut SceneCache::new(), |runtime| {
        requested.push(runtime);
        Some(supplied.clone())
    });
    assert_eq!(
        requested,
        vec![id],
        "frame lookup exactly once at the caller's center picture"
    );
    let mut found = Vec::new();
    images(&result, &mut found);
    assert_eq!(
        found.len(),
        1,
        "reuse a complete center picture, not nine copies"
    );
    assert_eq!(
        (found[0].key, found[0].serial),
        (supplied.key, supplied.serial)
    );
    assert!(Arc::ptr_eq(&found[0].rgba, &rgba));
    let rendered = pixels(&result);
    for center in CENTERS {
        assert_eq!(
            at(&rendered, center - 3, 48),
            [28, 0, 0, 28],
            "frozen left sample at {center}"
        );
        assert_eq!(
            at(&rendered, center + 2, 48),
            [0, 0, 28, 28],
            "live right sample at {center}"
        );
    }
}

#[test]
fn equal_local_ids_in_sibling_owners_keep_distinct_single_center_requests() {
    let mut p = project();
    let media = media(&mut p);
    let mut local_ids = Vec::new();
    for (track, y) in [(0, -12.0), (1, 12.0)] {
        let mut child = Timeline::with_tracks(1);
        let mut leaf = moving(200);
        leaf.source = ClipSource::Media {
            media,
            video_stream: Some(7),
            audio_stream: None,
        };
        leaf.source_len = Some(ms(20_000));
        local_ids.push(child.insert_clip(0, leaf).unwrap());
        let mut wrapper = Clip::new(
            ms(3000),
            ms(500),
            ClipSource::Group(Box::new(Group::new(child))),
            ms(200),
            Some(ms(1200)),
        );
        wrapper.speed = Speed::from_factor(2.0);
        wrapper.transform.position.value[1] = y;
        p.timeline.insert_clip(track, wrapper).unwrap();
    }
    assert_eq!(
        local_ids[0], local_ids[1],
        "fixture really reuses local IDs"
    );
    let rgba = Arc::new([255, 0, 0, 255].repeat((SIZE[0] * SIZE[1]) as usize));
    let mut requested = Vec::new();
    let result = build_scene(&p, ms(3250), 1.0, &mut SceneCache::new(), |runtime| {
        requested.push(runtime);
        Some(image(runtime.0, rgba.clone()))
    });
    assert_eq!(requested.len(), 2);
    assert_ne!(
        requested[0], requested[1],
        "local IDs need separate center-frame identities"
    );
    let rendered = pixels(&result);
    nine_red(&rendered, 36, 28);
    nine_red(&rendered, 60, 28);
}

#[path = "transform_motion_blur/styles.rs"]
mod styles;

#[path = "transform_motion_blur/camera.rs"]
mod camera;
