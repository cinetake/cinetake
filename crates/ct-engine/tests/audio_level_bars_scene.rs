//! Runtime signal routing is independent of annotation and nested source clocks.

use ct_engine::composition::{SceneOptions, build_scene, build_scene_with_options};
use ct_engine::scene_cache::SceneCache;
use ct_model::{Annotation, Clip, ClipSource, Group, Project, Speed, Time, Timeline};
use ct_render::{ImageData, LayerContent, Scene};

fn bar() -> Clip {
    let mut annotation = Annotation::audio_level_bars();
    annotation.size = [100.0, 60.0];
    annotation.style.fill = Some([240, 40, 80, 255]);
    Clip::new(
        Time::ZERO,
        Time::from_seconds(20.0),
        ClipSource::Annotation(Box::new(annotation)),
        Time::ZERO,
        None,
    )
}

fn nested_project(speed: Speed) -> Project {
    let mut project = Project::default();
    project.settings.canvas = [128, 96];
    project.timeline = Timeline::with_tracks(2);
    project.timeline.insert_clip(0, bar()).unwrap();
    let mut child = Timeline::with_tracks(1);
    child.insert_clip(0, bar()).unwrap();
    let mut group = Clip::new(
        Time::from_seconds(1.0),
        Time::from_seconds(4.0),
        ClipSource::Group(Box::new(Group::new(child))),
        Time::from_seconds(2.0),
        Some(Time::from_seconds(30.0)),
    );
    group.speed = speed;
    project.timeline.insert_clip(1, group).unwrap();
    project
}

fn images(scene: &Scene) -> Vec<&ImageData> {
    let mut result = Vec::new();
    for layer in &scene.layers {
        match &layer.content {
            LayerContent::PremultipliedImage(image) => result.push(image),
            LayerContent::Composition(child) => result.extend(images(child)),
            _ => {}
        }
    }
    result
}

fn render(project: &Project, at: Time, cache: &mut SceneCache, levels: Option<[f32; 2]>) -> Scene {
    build_scene_with_options(
        project,
        at,
        1.0,
        cache,
        |_| None,
        SceneOptions {
            audio_levels: levels,
            ..SceneOptions::default()
        },
    )
}

#[test]
fn nested_bars_receive_outer_levels_even_when_the_group_is_retimed_or_held() {
    for speed in [Speed::NORMAL, Speed::from_factor(2.0), Speed::STILL] {
        let project = nested_project(speed);
        let mut cache = SceneCache::new();
        let scene = render(
            &project,
            Time::from_seconds(1.5),
            &mut cache,
            Some([1.0, 0.01]),
        );
        let first = images(&scene);
        assert_eq!(
            first.len(),
            2,
            "root and nested annotation must both receive the signal"
        );
        assert_eq!(
            (first[0].width, first[0].height),
            (first[1].width, first[1].height)
        );
        assert_eq!(
            first[0].rgba, first[1].rgba,
            "outer mix, not a nested source-time lookup"
        );
        assert!(first[0].rgba.iter().any(|byte| *byte != 0));
        let next = render(
            &project,
            Time::from_seconds(1.75),
            &mut cache,
            Some([0.01, 1.0]),
        );
        let second = images(&next);
        assert_eq!(second.len(), 2);
        assert_eq!(second[0].rgba, second[1].rgba);
        for (before, after) in first.iter().zip(second) {
            assert_ne!(before.serial, after.serial);
            assert_ne!(
                before.rgba, after.rgba,
                "even a held group follows current outer signal"
            );
        }
    }
}

#[test]
fn pending_omits_bars_but_known_silence_is_an_image_and_does_not_reuse_old_signal() {
    let project = nested_project(Speed::NORMAL);
    let at = Time::from_seconds(1.5);
    let mut cache = SceneCache::new();
    let ready = render(&project, at, &mut cache, Some([1.0, 0.1]));
    assert_eq!(images(&ready).len(), 2);
    let pending = render(&project, at, &mut cache, None);
    assert!(images(&pending).is_empty());
    let silent = render(&project, at, &mut cache, Some([0.0, 0.0]));
    let silent = images(&silent);
    assert_eq!(silent.len(), 2);
    assert!(
        silent
            .iter()
            .all(|image| image.rgba.iter().all(|byte| *byte == 0))
    );
    assert!(
        images(&build_scene(&project, at, 1.0, &mut cache, |_| None)).is_empty(),
        "legacy wrapper has no runtime analysis; it cannot invent levels"
    );
}

#[test]
fn split_annotation_uses_supplied_signal_and_normal_clip_geometry() {
    let mut project = Project::default();
    project.settings.canvas = [128, 96];
    let mut clip = bar();
    clip.transform.opacity.value = 0.4;
    clip.transform.position.value = [10.0, 5.0];
    let original = project.timeline.insert_clip(0, clip).unwrap();
    project
        .timeline
        .split(&[original], Time::from_seconds(5.0))
        .unwrap();
    let mut cache = SceneCache::new();
    let before = render(
        &project,
        Time::from_seconds(4.0),
        &mut cache,
        Some([1.0, 0.01]),
    );
    let after = render(
        &project,
        Time::from_seconds(6.0),
        &mut cache,
        Some([1.0, 0.01]),
    );
    assert_eq!(
        images(&before)[0].rgba,
        images(&after)[0].rgba,
        "split local clocks do not offset signal"
    );
    assert_eq!(before.layers[0].transform, after.layers[0].transform);
    assert_eq!(after.layers[0].opacity, 0.4);
    let changed = render(
        &project,
        Time::from_seconds(6.5),
        &mut cache,
        Some([0.0, 1.0]),
    );
    assert_ne!(images(&after)[0].rgba, images(&changed)[0].rgba);
}

#[test]
fn focused_child_can_receive_its_own_signal_without_any_parent_peak_inheritance() {
    let project = nested_project(Speed::NORMAL);
    let ClipSource::Group(group) = &project.timeline.tracks[1].clips[0].source else {
        unreachable!()
    };
    let mut focused = project.clone();
    focused.timeline = group.timeline.clone();
    let root = render(
        &project,
        Time::from_seconds(1.5),
        &mut SceneCache::new(),
        Some([1.0, 0.0]),
    );
    let child = render(
        &focused,
        Time::from_seconds(2.5),
        &mut SceneCache::new(),
        Some([0.0, 1.0]),
    );
    assert_eq!(images(&child).len(), 1);
    assert_ne!(
        images(&root)[0].rgba,
        images(&child)[0].rgba,
        "the caller's focused-composition signal controls its own render"
    );
}
