//! Spectrum projects persist only a used-only annotation kind and geometry.

use ct_model::annotation::{AnnotationKind, ShapeKind};
use ct_model::captions::CaptionFade;
use ct_model::{
    Annotation, Clip, ClipSource, Editor, Group, Project, ProjectError, Time, Timeline,
};
use serde_json::{Value, json};

#[path = "audio_spectrum/validation.rs"]
mod validation;

fn project(annotation: Annotation) -> Project {
    let mut project = Project::default();
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Annotation(Box::new(annotation)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project
}

fn spectrum() -> Project {
    project(Annotation::audio_spectrum())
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

#[test]
fn constructor_and_favorites_keep_geometry_without_any_runtime_spectrum() {
    let mut annotation = Annotation::audio_spectrum();
    assert_eq!(annotation.kind, AnnotationKind::AudioSpectrum);
    assert_eq!(annotation.size, [640.0, 240.0]);
    assert!(annotation.is_drawn());
    assert!(annotation.style.fill.is_some());
    assert!(annotation.text.is_none() && annotation.sketch.is_none());
    annotation.size = [320.0, 100.0];
    annotation.style.fill = Some([17, 89, 201, 180]);
    let value = serde_json::to_value(&annotation).unwrap();
    assert_eq!(value["kind"], "AudioSpectrum");
    assert_eq!(
        value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["kind", "size", "style", "text"]
    );
    let favorites = vec![annotation];
    let json = serde_json::to_string(&favorites).unwrap();
    assert_eq!(
        serde_json::from_str::<Vec<Annotation>>(&json).unwrap(),
        favorites
    );
    for runtime_field in ["bands", "amplitudes", "window", "cache", "version"] {
        assert!(!json.contains(runtime_field));
    }
    assert!(!ClipSource::Annotation(Box::new(favorites[0].clone())).has_audio());
}

#[test]
fn old_projects_bars_waveforms_and_caption_fades_keep_their_minimal_versions() {
    let golden = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/testdata/untouched_project.json"
    ))
    .replace("\r\n", "\n");
    let old = Project::from_json(&golden, None).unwrap();
    assert!(!old.uses_audio_spectrum());
    assert_eq!(old.required_version(), 1);
    assert_eq!(old.to_json(None).unwrap(), golden);
    for (annotation, version) in [
        (Annotation::audio_level_bars(), 11),
        (Annotation::audio_waveform(), 12),
    ] {
        let project = wrap(project(annotation));
        assert!(!project.uses_audio_spectrum());
        assert_eq!(project.required_version(), version);
        assert_eq!(saved(&project)["version"], version);
    }
    let mut faded = Project::default();
    faded
        .timeline
        .captions
        .add(Time::ZERO, Time::from_seconds(1.0), "Caption".into());
    faded.timeline.captions.cues[0].fade = Some(CaptionFade::preset(Time::from_seconds(1.0)));
    assert_eq!(faded.required_version(), 13);
    assert_eq!(saved(&faded)["version"], 13);
}

#[test]
fn hidden_nested_spectrum_requires_fourteen_but_not_the_actual_waveform_kind() {
    let mut project = wrap(wrap(spectrum()));
    project.timeline.tracks[0].hidden = true;
    project.timeline.tracks[0].muted = true;
    assert!(project.uses_audio_spectrum() && project.timeline.uses_audio_spectrum());
    assert!(project.uses_audio_levels() && project.timeline.uses_audio_levels());
    assert!(
        !project.uses_audio_waveform(),
        "capability and persisted-kind queries differ"
    );
    assert_eq!(project.required_version(), 14);
    let json = project.to_json(None).unwrap();
    assert_eq!(saved(&project)["version"], 14);
    assert_eq!(Project::from_json(&json, None).unwrap(), project);
    project.timeline.for_each_clip_mut(|clip| {
        if matches!(&clip.source, ClipSource::Annotation(a) if a.kind == AnnotationKind::AudioSpectrum) {
            clip.source = ClipSource::Annotation(Box::new(Annotation::audio_waveform()));
        }
    });
    assert!(!project.uses_audio_spectrum() && project.uses_audio_waveform());
    assert_eq!(project.required_version(), 12);
    assert_eq!(saved(&project)["version"], 12);
}

#[test]
fn undo_redo_removal_and_clipboard_preserve_only_actual_schema_requirements() {
    let initial = project(Annotation::shape(ShapeKind::Rectangle, [255; 4]));
    let original = initial.to_json(None).unwrap();
    let mut editor = Editor::new(initial);
    editor
        .apply("spectrum", |project| {
            project.timeline.tracks[0].clips[0].source =
                ClipSource::Annotation(Box::new(Annotation::audio_spectrum()));
            Ok::<_, ()>(())
        })
        .unwrap();
    assert_eq!(editor.project().required_version(), 14);
    editor.undo();
    assert_eq!(editor.project().to_json(None).unwrap(), original);
    editor.redo();
    assert_eq!(editor.project().required_version(), 14);
    let clip = &editor.project().timeline.tracks[0].clips[0];
    let copied = editor.project().timeline.copy_clips(&[clip.id]);
    let mut destination = Project::default();
    destination
        .timeline
        .paste(&copied, Time::from_seconds(3.0), 0)
        .unwrap();
    assert!(destination.uses_audio_spectrum());
    assert_eq!(destination.required_version(), 14);
    assert_eq!(destination.timeline.tracks[0].clips[0].source, clip.source);
    destination.timeline.tracks[0].clips.clear();
    assert!(!destination.uses_audio_spectrum());
    assert_eq!(destination.required_version(), 1);
}
