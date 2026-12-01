//! Waveforms persist only annotation geometry and promote the schema only on use.

use ct_model::annotation::{AnnotationKind, ShapeKind};
use ct_model::{
    Annotation, Clip, ClipSource, Editor, Group, Project, ProjectError, Time, Timeline,
};
use serde_json::{Value, json};

#[path = "audio_waveform/validation.rs"]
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

fn waveform() -> Project {
    project(Annotation::audio_waveform())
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
fn display_window_uses_new_format_only_for_a_nondefault_waveform() {
    use ct_model::annotation::WaveformDisplayWindow;
    use serde_json::json;

    assert_eq!(waveform().required_version(), 12);
    for window in [
        WaveformDisplayWindow::QuarterSecond,
        WaveformDisplayWindow::HalfSecond,
    ] {
        let mut annotation = Annotation::audio_waveform();
        annotation.waveform_window_ms = window;
        let value = serde_json::to_value(&annotation).unwrap();
        assert_eq!(value["waveform_window_ms"], json!(window.millis()));
        assert_eq!(
            serde_json::from_value::<Annotation>(value).unwrap(),
            annotation
        );

        let nested = wrap(project(annotation));
        assert_eq!(nested.required_version(), 44);
        let mut json = saved(&nested);
        assert_eq!(
            Project::from_json(&json.to_string(), None)
                .unwrap()
                .timeline,
            nested.timeline
        );
        json["version"] = json!(43);
        assert!(Project::from_json(&json.to_string(), None).is_err());
    }

    let mut invalid = Annotation::audio_spectrum();
    invalid.waveform_window_ms = WaveformDisplayWindow::QuarterSecond;
    assert!(project(invalid).to_json(None).is_err());
    let mut invalid = serde_json::to_value(Annotation::audio_waveform()).unwrap();
    invalid["waveform_window_ms"] = json!(750);
    assert!(serde_json::from_value::<Annotation>(invalid).is_err());
}

#[test]
fn constructor_and_favorites_store_no_runtime_window() {
    let mut annotation = Annotation::audio_waveform();
    let copied_kind = annotation.kind;
    assert!(matches!(copied_kind, AnnotationKind::AudioWaveform));
    assert!(matches!(annotation.kind, AnnotationKind::AudioWaveform));
    assert!(annotation.is_drawn());
    assert!(
        annotation
            .size
            .into_iter()
            .all(|value| value.is_finite() && value > 0.0)
    );
    assert!(annotation.style.fill.is_some());
    assert!(annotation.text.is_none() && annotation.sketch.is_none());
    annotation.size = [400.0, 160.0];
    annotation.style.fill = Some([17, 89, 201, 180]);
    let value = serde_json::to_value(&annotation).unwrap();
    assert_eq!(value["kind"], "AudioWaveform");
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
    assert!(!json.contains("window") && !json.contains("cache") && !json.contains("version"));
    assert!(!ClipSource::Annotation(Box::new(favorites[0].clone())).has_audio());
}

#[test]
fn old_project_and_bars_keep_their_existing_serialization_and_schema() {
    let golden = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/testdata/untouched_project.json"
    ))
    .replace("\r\n", "\n");
    let old = Project::from_json(&golden, None).unwrap();
    assert!(!old.uses_audio_waveform() && !old.uses_audio_levels());
    assert_eq!(old.required_version(), 1);
    assert_eq!(old.to_json(None).unwrap(), golden);
    let bars = wrap(project(Annotation::audio_level_bars()));
    assert!(bars.uses_audio_levels() && !bars.uses_audio_waveform());
    assert_eq!(bars.required_version(), 11);
    assert_eq!(saved(&bars)["version"], 11);
}

#[test]
fn nested_hidden_waveform_needs_twelve_and_removal_preserves_remaining_bars() {
    let mut project = wrap(wrap(waveform()));
    project.timeline.tracks[0].hidden = true;
    project.timeline.tracks[0].muted = true;
    assert!(project.uses_audio_waveform() && project.timeline.uses_audio_waveform());
    assert!(project.uses_audio_levels() && project.timeline.uses_audio_levels());
    assert_eq!(project.required_version(), 12);
    let json = project.to_json(None).unwrap();
    assert_eq!(saved(&project)["version"], 12);
    assert_eq!(Project::from_json(&json, None).unwrap(), project);
    project.timeline.for_each_clip_mut(|clip| {
        if matches!(&clip.source, ClipSource::Annotation(a) if a.kind == AnnotationKind::AudioWaveform) {
            clip.source = ClipSource::Annotation(Box::new(Annotation::audio_level_bars()));
        }
    });
    assert!(!project.uses_audio_waveform() && project.uses_audio_levels());
    assert_eq!(project.required_version(), 11);
}

#[test]
fn insert_undo_redo_and_clipboard_preserve_waveform_requirements() {
    let initial = project(Annotation::shape(ShapeKind::Rectangle, [255; 4]));
    let original = initial.to_json(None).unwrap();
    let mut editor = Editor::new(initial);
    editor
        .apply("waveform", |project| {
            project.timeline.tracks[0].clips[0].source =
                ClipSource::Annotation(Box::new(Annotation::audio_waveform()));
            Ok::<_, ()>(())
        })
        .unwrap();
    assert_eq!(editor.project().required_version(), 12);
    editor.undo();
    assert_eq!(editor.project().to_json(None).unwrap(), original);
    editor.redo();
    assert_eq!(editor.project().required_version(), 12);
    let clip = &editor.project().timeline.tracks[0].clips[0];
    let copied = editor.project().timeline.copy_clips(&[clip.id]);
    let mut destination = Project::default();
    destination
        .timeline
        .paste(&copied, Time::from_seconds(3.0), 0)
        .unwrap();
    assert!(destination.uses_audio_waveform());
    assert_eq!(destination.required_version(), 12);
    assert_eq!(destination.timeline.tracks[0].clips[0].source, clip.source);
}
