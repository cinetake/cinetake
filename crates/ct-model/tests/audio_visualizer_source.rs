//! Persisted audio references belong to the annotation's immediate timeline.

use ct_model::annotation::{AudioVisualizerSource as Source, ShapeKind};
use ct_model::{
    Annotation, Clip, ClipSource, Editor, Group, Project, ProjectError, Time, Timeline, TrackId,
};
use serde_json::{Value, json};

#[path = "audio_visualizer_source/editing.rs"]
mod editing;
#[path = "audio_visualizer_source/remap.rs"]
mod remap;
#[path = "audio_visualizer_source/validation.rs"]
mod validation;

fn insert(timeline: &mut Timeline, track: usize, annotation: Annotation) {
    timeline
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

fn insert_group(timeline: &mut Timeline, track: usize, child: Timeline) {
    timeline
        .insert_clip(
            track,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_seconds(2.0)),
            ),
        )
        .unwrap();
}

fn project(annotation: Annotation) -> Project {
    let mut project = Project::default();
    insert(&mut project.timeline, 0, annotation);
    project
}

fn bound_timeline() -> Timeline {
    let mut timeline = Timeline::with_tracks(2);
    let mut annotation = Annotation::audio_spectrum();
    annotation.audio_source = Source::TrackPreMaster(timeline.tracks[1].id);
    insert(&mut timeline, 0, annotation);
    timeline
}

fn annotation(timeline: &Timeline, track: usize) -> &Annotation {
    match &timeline.tracks[track].clips[0].source {
        ClipSource::Annotation(annotation) => annotation,
        _ => panic!("expected annotation"),
    }
}

fn annotation_mut(timeline: &mut Timeline, track: usize) -> &mut Annotation {
    match &mut timeline.tracks[track].clips[0].source {
        ClipSource::Annotation(annotation) => annotation,
        _ => panic!("expected annotation"),
    }
}

fn child(timeline: &Timeline, track: usize) -> &Timeline {
    match &timeline.tracks[track].clips[0].source {
        ClipSource::Group(group) => &group.timeline,
        _ => panic!("expected group"),
    }
}

fn saved(project: &Project) -> Value {
    serde_json::from_str(&project.to_json(None).unwrap()).unwrap()
}

#[test]
fn default_sources_preserve_old_bytes_and_minimal_versions() {
    let golden = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/testdata/untouched_project.json"
    ))
    .replace("\r\n", "\n");
    let old = Project::from_json(&golden, None).unwrap();
    assert_eq!(old.required_version(), 1);
    assert_eq!(old.to_json(None).unwrap(), golden);
    for (value, version) in [
        (Annotation::audio_level_bars(), 11),
        (Annotation::audio_waveform(), 12),
        (Annotation::audio_spectrum(), 14),
    ] {
        assert_eq!(value.audio_source, Source::Composition);
        let raw = serde_json::to_value(&value).unwrap();
        assert!(raw.get("audio_source").is_none());
        assert_eq!(serde_json::from_value::<Annotation>(raw).unwrap(), value);
        let project = project(value);
        assert_eq!(project.required_version(), version);
        assert_eq!(saved(&project)["version"], version);
        assert!(!project.to_json(None).unwrap().contains("audio_source"));
    }
}

#[test]
fn each_nondefault_source_uses_fifteen_and_round_trips_only_identity() {
    for constructor in [
        Annotation::audio_level_bars,
        Annotation::audio_waveform,
        Annotation::audio_spectrum,
    ] {
        for unbound in [false, true] {
            let mut project = project(constructor());
            let target = project.timeline.tracks[1].id;
            annotation_mut(&mut project.timeline, 0).audio_source = if unbound {
                Source::Unbound
            } else {
                Source::TrackPreMaster(target)
            };
            assert_eq!(project.required_version(), 15);
            let json = project.to_json(None).unwrap();
            assert_eq!(saved(&project)["version"], 15);
            assert_eq!(Project::from_json(&json, None).unwrap(), project);
            let raw = serde_json::to_value(annotation(&project.timeline, 0)).unwrap();
            assert_eq!(
                raw["audio_source"],
                if unbound {
                    json!("Unbound")
                } else {
                    json!({"TrackPreMaster": target.0})
                }
            );
            assert_eq!(
                raw.as_object().unwrap().len(),
                5,
                "kind, size, style, text and source; no runtime scope/cache"
            );
        }
    }
}

#[test]
fn hidden_nested_binding_requires_fifteen_and_reset_restores_fourteen() {
    let mut middle = Timeline::with_tracks(1);
    insert_group(&mut middle, 0, bound_timeline());
    let mut project = Project::default();
    insert_group(&mut project.timeline, 0, middle);
    project.timeline.tracks[0].hidden = true;
    project.timeline.tracks[0].muted = true;
    assert_eq!(project.required_version(), 15);
    assert_eq!(saved(&project)["version"], 15);
    project.timeline.for_each_clip_mut(|clip| {
        if let ClipSource::Annotation(annotation) = &mut clip.source {
            annotation.audio_source = Source::Composition;
        }
    });
    assert_eq!(project.required_version(), 14);
    assert!(!project.to_json(None).unwrap().contains("audio_source"));
}
