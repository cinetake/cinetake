//! Independent rational clocks and actual scene witnesses for scoped audio metadata.

use std::sync::Arc;

use ct_engine::audio_levels::scopes::{
    ScopeError, ScopeLimits, ScopeManifest, ScopedRequest, SourceKey,
};
use ct_engine::composition::{SceneOptions, build_scene_with_options};
use ct_engine::scene_cache::SceneCache;
use ct_model::animation::{Easing, Keyframe};
use ct_model::annotation::AudioVisualizerSource as Source;
use ct_model::{
    Animatable, Annotation, Clip, ClipId, ClipSource, Group, Project, Speed, Time, Timeline,
};
use ct_render::{Layer, LayerContent};

#[path = "audio_scope_clock/arithmetic.rs"]
mod arithmetic;
#[path = "audio_scope_clock/scene.rs"]
mod scene;

const STAMP: [u8; 4] = [31, 83, 157, 255];

fn s(seconds: f64) -> Time {
    Time::from_seconds(seconds)
}

fn annotation(timeline: &mut Timeline, track: usize, source: Source) -> ClipId {
    let mut annotation = Annotation::audio_waveform();
    annotation.audio_source = source;
    // Its own start/source clock deliberately differs from the owning timeline.
    timeline
        .insert_clip(
            track,
            Clip::new(
                s(7.0),
                s(2.0),
                ClipSource::Annotation(Box::new(annotation)),
                s(13.0),
                None,
            ),
        )
        .unwrap()
}

fn insert_group(timeline: &mut Timeline, track: usize, child: Timeline, clock: [f64; 5]) -> ClipId {
    let [start, duration, source_in, speed, length] = clock;
    let mut clip = Clip::new(
        s(start),
        s(duration),
        ClipSource::Group(Box::new(Group::new(child))),
        s(source_in),
        Some(s(length)),
    );
    clip.speed = Speed::from_factor(speed);
    timeline.insert_clip(track, clip).unwrap()
}

struct Fixture {
    project: Project,
    path: Vec<ClipId>,
    local: ClipId,
    composition: ClipId,
    target: ct_model::TrackId,
}

fn fixture() -> Fixture {
    let mut inside = Timeline::with_tracks(3);
    let target = inside.tracks[0].id;
    let mut stamp = Clip::new(
        Time::ZERO,
        s(20.0),
        ClipSource::Color(STAMP),
        Time::ZERO,
        None,
    );
    stamp.transform.opacity = Animatable {
        value: 0.0,
        keyframes: vec![
            Keyframe {
                time: Time::ZERO,
                value: 0.0,
                easing: Easing::Linear,
            },
            Keyframe {
                time: s(10.0),
                value: 1.0,
                easing: Easing::Linear,
            },
        ],
    };
    inside.insert_clip(0, stamp).unwrap();
    let local = annotation(&mut inside, 1, Source::TrackPreMaster(target));
    let composition = annotation(&mut inside, 2, Source::Composition);
    let mut middle = Timeline::with_tracks(1);
    let inner = insert_group(&mut middle, 0, inside, [4.0, 4.0, 1.0, 0.5, 20.0]);
    let mut project = Project::default();
    project.settings.canvas = [64, 48];
    let outer = insert_group(&mut project.timeline, 0, middle, [10.0, 2.0, 2.0, 2.0, 8.0]);
    project.timeline.validate().unwrap();
    Fixture {
        project,
        path: vec![outer, inner],
        local,
        composition,
        target,
    }
}

fn group_mut<'a>(timeline: &'a mut Timeline, path: &[ClipId]) -> &'a mut Clip {
    let (first, rest) = path.split_first().unwrap();
    let place = timeline.find(*first).unwrap();
    let clip = &mut timeline.tracks[place.track].clips[place.index];
    if rest.is_empty() {
        return clip;
    }
    let ClipSource::Group(group) = &mut clip.source else {
        panic!("group")
    };
    group_mut(&mut group.timeline, rest)
}

fn time(manifest: &ScopeManifest, path: &[ClipId], id: ClipId, at: Time) -> Time {
    match manifest.request(path, id, at).unwrap() {
        ScopedRequest::Source(source) => source.time(),
        ScopedRequest::Unbound => panic!("expected admitted source"),
    }
}

fn stamp_opacities(layers: &[Layer], found: &mut Vec<f32>) {
    for layer in layers {
        match &layer.content {
            LayerContent::Solid(color) if *color == STAMP.map(|value| f32::from(value) / 255.0) => {
                found.push(layer.opacity);
            }
            LayerContent::Composition(child) => stamp_opacities(&child.layers, found),
            _ => {}
        }
        if let Some(matte) = &layer.matte {
            stamp_opacities(&matte.layers, found);
        }
    }
}
