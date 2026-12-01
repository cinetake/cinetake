//! Shared fade opacity, raster identity, stacking and nested source clocks.

use ct_engine::annotations::AnnotationCache;
use ct_engine::captions::{layers, subtitle_track};
use ct_engine::composition::build_scene;
use ct_engine::scene_cache::SceneCache;
use ct_model::{Clip, ClipSource, Group, Project, Speed, Time};
use ct_render::{LayerContent, Scene};

#[path = "caption_fade_render/durations.rs"]
mod durations;
#[path = "caption_fade_render/fixture.rs"]
mod fixture;
#[path = "caption_fade_render/output.rs"]
mod output;
#[path = "export_audio_levels/support.rs"]
mod output_support;
use fixture::{image, ms, near, project};

#[test]
fn opacity_uses_cue_local_time_without_rasterizing_each_phase() {
    let mut project = project();
    let mut cache = AnnotationCache::new();
    assert!(layers(&project, ms(999), 1.0, &mut cache).is_empty());
    let mut first = None;
    for (time, expected) in [
        (1000, 0.0),
        (1050, 0.25),
        (1100, 0.5),
        (1200, 1.0),
        (1500, 1.0),
        (1900, 0.5),
    ] {
        let rendered = layers(&project, ms(time), 1.0, &mut cache);
        assert_eq!(rendered.len(), 1, "active cue at {time}");
        let layer = &rendered[0];
        near(layer.opacity, expected);
        let current = image(layer);
        assert!(
            current
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] != 0)
        );
        if let Some((key, serial, transform)) = first {
            assert_eq!(
                (current.key, current.serial, layer.transform),
                (key, serial, transform)
            );
        } else {
            first = Some((current.key, current.serial, layer.transform));
        }
    }
    assert!(layers(&project, ms(2000), 1.0, &mut cache).is_empty());
    project.timeline.captions.cues[0].fade = None;
    let plain = layers(&project, ms(1050), 1.0, &mut cache);
    near(plain[0].opacity, 1.0);
    assert_eq!(
        image(&plain[0]).serial,
        first.unwrap().1,
        "removing animation retains text/background raster"
    );
}

#[test]
fn transparent_active_caption_keeps_overlap_layout_and_cached_images_stable() {
    let mut project = project();
    project
        .timeline
        .captions
        .add(ms(1000), ms(2000), "Second".into());
    let mut cache = AnnotationCache::new();
    let transparent = layers(&project, ms(1000), 1.0, &mut cache);
    let visible = layers(&project, ms(1200), 1.0, &mut cache);
    assert_eq!(
        transparent.len(),
        2,
        "zero opacity still occupies its stack slot"
    );
    assert_eq!(visible.len(), 2);
    near(transparent[0].opacity, 0.0);
    near(visible[0].opacity, 1.0);
    for index in 0..2 {
        assert_eq!(
            transparent[index].transform, visible[index].transform,
            "slot {index}"
        );
        assert_eq!(
            image(&transparent[index]).serial,
            image(&visible[index]).serial
        );
    }
    near(transparent[1].opacity, 1.0);
    near(visible[1].opacity, 1.0);
}

fn nested_scene(project: &Project, at: Time, cache: &mut SceneCache) -> Scene {
    build_scene(project, at, 1.0, cache, |_| None)
}

fn nested_opacity(scene: &Scene) -> f32 {
    assert_eq!(scene.layers.len(), 1);
    near(scene.layers[0].opacity, 0.4);
    let LayerContent::Composition(inner) = &scene.layers[0].content else {
        panic!("outer group")
    };
    assert_eq!(inner.layers.len(), 1);
    near(inner.layers[0].opacity, 0.5);
    let LayerContent::Composition(child) = &inner.layers[0].content else {
        panic!("inner group")
    };
    assert_eq!(child.layers.len(), 1);
    image(&child.layers[0]);
    child.layers[0].opacity
}

#[test]
fn nested_trimmed_speed_and_freeze_use_source_clock_without_restarting_the_fade() {
    let mut child = project();
    child.timeline.captions.cues[0].start = Time::ZERO;
    child.timeline.captions.cues[0].end = ms(1000);
    let mut inner = child.clone();
    inner.timeline = Project::default().timeline;
    let mut wrapper = Clip::new(
        ms(1000),
        ms(400),
        ClipSource::Group(Box::new(Group::new(child.timeline))),
        ms(75),
        Some(ms(1000)),
    );
    wrapper.speed = Speed::from_factor(2.0);
    wrapper.transform.opacity.value = 0.5;
    inner.timeline.insert_clip(0, wrapper).unwrap();
    let mut outer = inner.clone();
    outer.timeline = Project::default().timeline;
    let mut wrapper = Clip::new(
        ms(3000),
        ms(800),
        ClipSource::Group(Box::new(Group::new(inner.timeline))),
        ms(1000),
        Some(ms(1400)),
    );
    wrapper.speed = Speed::from_factor(0.5);
    wrapper.transform.opacity.value = 0.4;
    outer.timeline.insert_clip(0, wrapper).unwrap();
    outer.timeline.validate().unwrap();
    let mut cache = SceneCache::new();
    // child time = 75 ms + (outer time - 3000 ms): two opposite speed factors.
    for (at, expected) in [(3000, 0.375), (3075, 0.75), (3125, 1.0), (3750, 0.875)] {
        near(
            nested_opacity(&nested_scene(&outer, ms(at), &mut cache)),
            expected,
        );
    }
    let wrapper = &mut outer.timeline.tracks[0].clips[0];
    wrapper.source_in = ms(1050);
    wrapper.speed = Speed::STILL;
    // Frozen inner time 1050 ms maps to child time 175 ms, opacity 0.875.
    for at in [3000, 3200, 3799] {
        near(
            nested_opacity(&nested_scene(&outer, ms(at), &mut cache)),
            0.875,
        );
    }
}

#[test]
fn soft_subtitle_content_remains_static_while_fade_is_burn_in_only() {
    let animated = project();
    let mut plain = animated.clone();
    plain.timeline.captions.cues[0].fade = None;
    for codec in [
        ct_media::SubtitleCodec::Srt,
        ct_media::SubtitleCodec::MovText,
        ct_media::SubtitleCodec::Ass,
    ] {
        let range = (ms(1050), ms(1900));
        let actual = subtitle_track(&animated, range, codec);
        let expected = subtitle_track(&plain, range, codec);
        assert_eq!(actual.header, expected.header);
        assert_eq!(actual.cues.len(), 1);
        assert_eq!(actual.cues.len(), expected.cues.len());
        for (actual, expected) in actual.cues.iter().zip(&expected.cues) {
            assert_eq!(
                (actual.start, actual.end, &actual.text),
                (expected.start, expected.end, &expected.text)
            );
        }
    }
}
