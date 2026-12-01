use super::*;

#[test]
fn waveform_geometry_is_validated_recursively_before_save_and_load() {
    for size in [
        [0.0, 20.0],
        [20.0, -1.0],
        [f32::NAN, 20.0],
        [20.0, f32::INFINITY],
        [f32::NEG_INFINITY, 20.0],
    ] {
        for nested in [false, true] {
            let mut project = if nested {
                wrap(wrap(waveform()))
            } else {
                waveform()
            };
            project.timeline.for_each_clip_mut(|clip| {
                if let ClipSource::Annotation(annotation) = &mut clip.source {
                    annotation.size = size;
                }
            });
            assert!(
                project.timeline.validate().is_err(),
                "size {size:?}, nested {nested}"
            );
            assert!(matches!(
                project.to_json(None),
                Err(ProjectError::Invalid(_))
            ));
        }
    }
    let original = serde_json::to_value(wrap(wrap(waveform()))).unwrap();
    let pointer = "/timeline/tracks/0/clips/0/source/Group/timeline/tracks/0/clips/0/source/Group/timeline/tracks/0/clips/0/source/Annotation/size";
    for size in [[0.0, 20.0], [20.0, 0.0], [-1.0, 20.0], [20.0, -1.0]] {
        let mut value = original.clone();
        value["version"] = json!(12);
        *value.pointer_mut(pointer).unwrap() = json!(size);
        assert!(matches!(
            Project::from_json(&value.to_string(), None),
            Err(ProjectError::Invalid(_))
        ));
    }
}

#[test]
fn legacy_annotations_retain_their_narrow_existing_geometry_policy() {
    let mut annotation = Annotation::shape(ShapeKind::Rectangle, [255; 4]);
    annotation.size = [0.0, -5.0];
    let project = project(annotation);
    project.timeline.validate().unwrap();
    assert!(!project.uses_audio_waveform() && !project.uses_audio_levels());
    assert_eq!(project.required_version(), 1);
    assert_eq!(
        Project::from_json(&project.to_json(None).unwrap(), None).unwrap(),
        project
    );
}
