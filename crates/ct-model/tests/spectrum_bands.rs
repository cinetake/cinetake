//! Persisted visualizer choices must survive independently of runtime analysis.
use ct_model::{Annotation, Clip, ClipSource, Project, Time};
use serde_json::{Value, json};

fn with_bands(bands: Value) -> Annotation {
    let mut value = serde_json::to_value(Annotation::audio_spectrum()).unwrap();
    value["spectrum_bands"] = bands;
    serde_json::from_value(value).unwrap()
}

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

#[test]
fn default_spectrum_keeps_legacy_serialization_and_version() {
    let annotation = Annotation::audio_spectrum();
    assert!(
        serde_json::to_value(&annotation)
            .unwrap()
            .get("spectrum_bands")
            .is_none()
    );
    assert_eq!(project(annotation).required_version(), 14);
}

#[test]
fn selected_band_count_survives_roundtrip_and_requires_its_schema() {
    for bands in [8, 16] {
        let annotation = with_bands(json!(bands));
        assert_eq!(
            serde_json::to_value(&annotation).unwrap()["spectrum_bands"],
            bands
        );
        let project = project(annotation);
        assert_eq!(project.required_version(), 18);
        let json = project.to_json(None).unwrap();
        let restored = Project::from_json(&json, None).unwrap();
        assert_eq!(restored.timeline, project.timeline);
        assert_eq!(restored.required_version(), 18);
    }
}

#[test]
fn unsupported_band_counts_are_rejected_instead_of_silently_ignored() {
    for bands in [json!(0), json!(7), json!(64), json!(null), json!("Eight")] {
        let mut value = serde_json::to_value(Annotation::audio_spectrum()).unwrap();
        value["spectrum_bands"] = bands;
        assert!(serde_json::from_value::<Annotation>(value).is_err());
    }
}

#[test]
fn non_spectrum_annotations_cannot_keep_a_hidden_band_setting() {
    let mut annotation = with_bands(json!(8));
    annotation.kind = ct_model::annotation::AnnotationKind::AudioWaveform;
    assert!(project(annotation).to_json(None).is_err());
}

#[test]
fn nested_hidden_clipboard_roundtrip_and_reset_keep_only_used_requirements() {
    let mut project = project(with_bands(json!(16)));
    let id = project.timeline.tracks[0].clips[0].id;
    let copied = project.timeline.copy_clips(&[id]);
    let mut pasted = Project::default();
    pasted
        .timeline
        .paste(&copied, Time::from_seconds(3.0), 0)
        .unwrap();
    assert_eq!(pasted.required_version(), 18);
    assert_eq!(
        pasted.timeline.tracks[0].clips[0].source,
        project.timeline.tracks[0].clips[0].source
    );
    let child = std::mem::replace(&mut project.timeline, ct_model::Timeline::with_tracks(1));
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Group(Box::new(ct_model::Group::new(child))),
                Time::ZERO,
                Some(Time::from_seconds(2.0)),
            ),
        )
        .unwrap();
    project.timeline.tracks[0].hidden = true;
    assert_eq!(project.required_version(), 18);
    let saved = project.to_json(None).unwrap();
    assert_eq!(
        Project::from_json(&saved, None).unwrap().timeline,
        project.timeline
    );
    let ClipSource::Annotation(annotation) = &mut pasted.timeline.tracks[0].clips[0].source else {
        panic!("spectrum");
    };
    annotation.spectrum_bands = Default::default();
    assert_eq!(pasted.required_version(), 14);
    assert!(!pasted.to_json(None).unwrap().contains("spectrum_bands"));
    assert!(
        serde_json::to_value(with_bands(json!(32)))
            .unwrap()
            .get("spectrum_bands")
            .is_none()
    );
}
