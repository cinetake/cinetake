//! Enclosing spectral display survives nested and split annotation clocks.

use ct_draw::SpectrumDisplay;
use ct_engine::composition::{SceneOptions, build_scene, build_scene_with_options};
use ct_engine::scene_cache::SceneCache;
use ct_model::{Annotation, Clip, ClipSource, Group, Project, Speed, Time, Timeline};
use ct_render::{ImageData, LayerContent, Scene};

fn spectrum() -> Clip {
    let mut annotation = Annotation::audio_spectrum();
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

fn signal() -> SpectrumDisplay {
    std::array::from_fn(|channel| {
        std::array::from_fn(|band| (band + 1) as f32 / 32.0 * if channel == 0 { 1.0 } else { 0.5 })
    })
}

fn nested_project(speed: Speed) -> Project {
    let mut project = Project::default();
    project.settings.canvas = [128, 96];
    project.timeline = Timeline::with_tracks(2);
    project.timeline.insert_clip(0, spectrum()).unwrap();
    let mut child = Timeline::with_tracks(1);
    child.insert_clip(0, spectrum()).unwrap();
    let mut group = Clip::new(
        Time::from_seconds(1.0),
        Time::from_seconds(4.0),
        ClipSource::Group(Box::new(Group::new(child))),
        Time::from_seconds(2.0),
        Some(Time::from_seconds(30.0)),
    );
    group.speed = speed;
    project.timeline.insert_clip(1, group).unwrap();
    project.timeline.validate().unwrap();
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

fn render(
    project: &Project,
    at: Time,
    cache: &mut SceneCache,
    window: Option<&SpectrumDisplay>,
) -> Scene {
    build_scene_with_options(
        project,
        at,
        1.0,
        cache,
        |_| None,
        SceneOptions {
            audio_spectrum: window,
            ..Default::default()
        },
    )
}

#[test]
fn nested_spectrums_receive_outer_history_even_when_group_is_retimed_or_held() {
    for speed in [Speed::NORMAL, Speed::from_factor(2.0), Speed::STILL] {
        let project = nested_project(speed);
        let mut cache = SceneCache::new();
        let first_signal = signal();
        let before = render(
            &project,
            Time::from_seconds(1.5),
            &mut cache,
            Some(&first_signal),
        );
        let first = images(&before);
        assert_eq!(first.len(), 2);
        assert_eq!(
            first[0].rgba, first[1].rgba,
            "outer spectrum, not the nested clock"
        );
        let mut next_signal = first_signal;
        next_signal.reverse();
        let after = render(
            &project,
            Time::from_seconds(1.75),
            &mut cache,
            Some(&next_signal),
        );
        let next = images(&after);
        assert_eq!(next.len(), 2);
        assert_eq!(next[0].rgba, next[1].rgba);
        for (old, new) in first.iter().zip(next) {
            assert_ne!(old.serial, new.serial);
            assert_ne!(
                old.rgba, new.rgba,
                "held clips still follow current outer history"
            );
        }
    }
}

#[test]
fn pending_omits_old_spectra_while_known_zero_has_transparent_geometry() {
    let project = nested_project(Speed::NORMAL);
    let mut cache = SceneCache::new();
    let at = Time::from_seconds(1.5);
    assert_eq!(
        images(&render(&project, at, &mut cache, Some(&signal()))).len(),
        2
    );
    assert!(images(&render(&project, at, &mut cache, None)).is_empty());
    let silent = render(&project, at, &mut cache, Some(&[[0.0; 32]; 2]));
    assert_eq!(images(&silent).len(), 2);
    assert!(images(&silent).iter().all(|image| {
        image
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| pixel[3] == 0)
    }));
    assert!(images(&build_scene(&project, at, 1.0, &mut cache, |_| None)).is_empty());
}

#[test]
fn split_spectrum_preserves_supplied_history_and_clip_transform() {
    let mut project = Project::default();
    project.settings.canvas = [128, 96];
    let mut clip = spectrum();
    clip.transform.opacity.value = 0.4;
    clip.transform.position.value = [10.0, 5.0];
    let id = project.timeline.insert_clip(0, clip).unwrap();
    project
        .timeline
        .split(&[id], Time::from_seconds(5.0))
        .unwrap();
    let mut cache = SceneCache::new();
    let signal = signal();
    let before = render(&project, Time::from_seconds(4.0), &mut cache, Some(&signal));
    let after = render(&project, Time::from_seconds(6.0), &mut cache, Some(&signal));
    assert_eq!(images(&before)[0].rgba, images(&after)[0].rgba);
    assert_eq!(before.layers[0].transform, after.layers[0].transform);
    assert_eq!(after.layers[0].opacity, 0.4);
}

#[test]
fn focused_child_uses_its_supplied_composition_history() {
    let project = nested_project(Speed::NORMAL);
    let ClipSource::Group(group) = &project.timeline.tracks[1].clips[0].source else {
        unreachable!()
    };
    let mut focused = project.clone();
    focused.timeline = group.timeline.clone();
    let first = signal();
    let mut other = first;
    other.reverse();
    let root = render(
        &project,
        Time::from_seconds(1.5),
        &mut SceneCache::new(),
        Some(&first),
    );
    let child = render(
        &focused,
        Time::from_seconds(2.5),
        &mut SceneCache::new(),
        Some(&other),
    );
    assert_eq!(images(&child).len(), 1);
    assert_ne!(images(&root)[0].rgba, images(&child)[0].rgba);
}

#[test]
fn one_scene_preserves_bars_and_waveform_alongside_spectrum() {
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(3);
    for (track, annotation) in [
        Annotation::audio_level_bars(),
        Annotation::audio_waveform(),
        Annotation::audio_spectrum(),
    ]
    .into_iter()
    .enumerate()
    {
        project
            .timeline
            .insert_clip(
                track,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(2.0),
                    ClipSource::Annotation(Box::new(annotation)),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
    }
    let waveform = [ct_draw::WaveformBucket {
        min: [-0.5, -0.25],
        max: [0.75, 0.5],
    }; 100];
    let signal = signal();
    let mut cache = SceneCache::new();
    let all = build_scene_with_options(
        &project,
        Time::from_seconds(1.0),
        1.0,
        &mut cache,
        |_| None,
        SceneOptions {
            audio_levels: Some([0.125, 0.25]),
            audio_waveform: Some(&waveform),
            audio_spectrum: Some(&signal),
            ..Default::default()
        },
    );
    let before = images(&all);
    assert_eq!(before.len(), 3);
    let without_spectrum = build_scene_with_options(
        &project,
        Time::from_seconds(1.0),
        1.0,
        &mut cache,
        |_| None,
        SceneOptions {
            audio_levels: Some([0.125, 0.25]),
            audio_waveform: Some(&waveform),
            ..Default::default()
        },
    );
    let after = images(&without_spectrum);
    assert_eq!(after.len(), 2);
    for (old, current) in before[..2].iter().zip(after) {
        assert_eq!(old.serial, current.serial);
        assert_eq!(old.rgba, current.rgba);
    }
}
