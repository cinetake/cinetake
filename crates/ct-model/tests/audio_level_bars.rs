//! The persisted visualizer stores style/geometry, never measured audio or caches.

use ct_model::annotation::{AnnotationKind, ShapeKind};
use ct_model::{Annotation, Clip, ClipSource, Group, Project, ProjectError, Time, Timeline};
use serde_json::{Value, json};

#[path = "audio_level_bars/validation.rs"]
mod validation;

fn project(source: ClipSource) -> Project {
    let mut project = Project::default();
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                source,
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project
}

fn bars() -> Project {
    project(ClipSource::Annotation(Box::new(
        Annotation::audio_level_bars(),
    )))
}

fn wrap(mut project: Project) -> Project {
    let child = std::mem::replace(&mut project.timeline, Timeline::with_tracks(1));
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_seconds(2.0)),
            ),
        )
        .unwrap();
    project
}

fn saved(project: &Project) -> Value {
    serde_json::from_str(&project.to_json(None).unwrap()).unwrap()
}

fn change_size(project: &mut Project, size: [f32; 2]) {
    project.timeline.for_each_clip_mut(|clip| {
        if let ClipSource::Annotation(annotation) = &mut clip.source {
            annotation.size = size;
        }
    });
}

#[test]
fn constructor_keeps_the_kind_copyable_and_persists_only_existing_annotation_fields() {
    let annotation = Annotation::audio_level_bars();
    let kind = annotation.kind;
    assert!(matches!(kind, AnnotationKind::AudioLevelBars));
    assert!(matches!(annotation.kind, AnnotationKind::AudioLevelBars));
    assert!(annotation.is_drawn());
    assert!(
        annotation
            .size
            .into_iter()
            .all(|value| value.is_finite() && value > 0.0)
    );
    assert!(annotation.style.fill.is_some());
    assert!(annotation.text.is_none() && annotation.sketch.is_none());
    let value = serde_json::to_value(&annotation).unwrap();
    assert_eq!(value["kind"], "AudioLevelBars");
    assert_eq!(
        value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["kind", "size", "style", "text"]
    );
    assert_eq!(
        serde_json::from_value::<Annotation>(value).unwrap(),
        annotation
    );
    assert!(!ClipSource::Annotation(Box::new(annotation)).has_audio());
}

#[test]
fn old_project_retains_exact_bytes_and_old_required_version_without_using_bars() {
    let golden = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/testdata/untouched_project.json"
    ))
    .replace("\r\n", "\n");
    let project = Project::from_json(&golden, None).unwrap();
    assert!(!project.uses_audio_levels() && !project.timeline.uses_audio_levels());
    assert_eq!(project.required_version(), 1);
    assert_eq!(project.to_json(None).unwrap(), golden);
}

#[test]
fn only_actual_use_promotes_save_to_eleven_and_removal_restores_the_old_bytes() {
    let mut project = project(ClipSource::Color([12, 34, 56, 255]));
    let original = project.to_json(None).unwrap();
    let old_source = project.timeline.tracks[0].clips[0].source.clone();
    project.timeline.tracks[0].clips[0].source =
        ClipSource::Annotation(Box::new(Annotation::audio_level_bars()));
    assert!(project.uses_audio_levels());
    assert_eq!(project.required_version(), 11);
    assert_eq!(saved(&project)["version"], 11);
    assert_eq!(
        Project::from_json(&project.to_json(None).unwrap(), None).unwrap(),
        project
    );
    project.timeline.tracks[0].clips[0].source = old_source;
    assert!(!project.uses_audio_levels());
    assert_eq!(project.required_version(), 1);
    assert_eq!(project.to_json(None).unwrap(), original);
}

#[test]
fn nested_hidden_use_requires_eleven_and_removing_the_last_bar_preserves_groups() {
    let mut project = wrap(wrap(bars()));
    project.timeline.tracks[0].hidden = true;
    project.timeline.tracks[0].muted = true;
    assert!(project.timeline.uses_audio_levels() && project.uses_audio_levels());
    assert_eq!(project.required_version(), 11);
    assert_eq!(saved(&project)["version"], 11);
    let loaded = Project::from_json(&project.to_json(None).unwrap(), None).unwrap();
    assert_eq!(loaded, project);
    project.timeline.for_each_clip_mut(|clip| {
        if matches!(&clip.source, ClipSource::Annotation(a)
            if matches!(a.kind, AnnotationKind::AudioLevelBars))
        {
            clip.source = ClipSource::Color([12, 34, 56, 255]);
        }
    });
    assert!(!project.uses_audio_levels());
    assert_eq!(project.required_version(), 4);
    assert_eq!(saved(&project)["version"], 4);
}

#[test]
fn favorite_payload_and_clipboard_copy_keep_kind_style_without_analysis_state() {
    let mut annotation = Annotation::audio_level_bars();
    annotation.size = [180.0, 320.0];
    annotation.style.fill = Some([20, 120, 220, 180]);
    // Settings stores favorites as Vec<Annotation>; no project version belongs here.
    let favorites = vec![annotation.clone()];
    let json = serde_json::to_string(&favorites).unwrap();
    assert_eq!(
        serde_json::from_str::<Vec<Annotation>>(&json).unwrap(),
        favorites
    );
    assert!(!json.contains("version") && !json.contains("peak") && !json.contains("cache"));
    let source = project(ClipSource::Annotation(Box::new(annotation.clone())));
    let id = source.timeline.tracks[0].clips[0].id;
    let copied = source.timeline.copy_clips(&[id]);
    let mut destination = Project::default();
    destination
        .timeline
        .paste(&copied, Time::from_seconds(3.0), 0)
        .unwrap();
    let ClipSource::Annotation(pasted) = &destination.timeline.tracks[0].clips[0].source else {
        panic!("clipboard changed the visualizer source");
    };
    assert_eq!(**pasted, annotation);
    assert!(destination.uses_audio_levels());
    assert_eq!(destination.required_version(), 11);
}
