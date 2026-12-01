use super::*;

#[test]
fn save_and_timeline_validation_reject_nonpositive_or_nonfinite_bar_sizes_recursively() {
    for size in [
        [0.0, 20.0],
        [20.0, 0.0],
        [-1.0, 20.0],
        [20.0, -1.0],
        [f32::NAN, 20.0],
        [20.0, f32::INFINITY],
        [f32::NEG_INFINITY, 20.0],
    ] {
        for nested in [false, true] {
            let mut project = if nested { wrap(wrap(bars())) } else { bars() };
            change_size(&mut project, size);
            assert!(
                project.timeline.validate().is_err(),
                "accepted {size:?}, nested={nested}"
            );
            assert!(
                matches!(project.to_json(None), Err(ProjectError::Invalid(_))),
                "save accepted {size:?}, nested={nested}"
            );
        }
    }
}

#[test]
fn loading_rejects_invalid_finite_sizes_inside_nested_annotations() {
    let project = wrap(wrap(bars()));
    let original = serde_json::to_value(project).unwrap();
    let pointer = "/timeline/tracks/0/clips/0/source/Group/timeline/tracks/0/clips/0/source/Group/timeline/tracks/0/clips/0/source/Annotation/size";
    for size in [[0.0, 20.0], [20.0, 0.0], [-1.0, 20.0], [20.0, -1.0]] {
        let mut value = original.clone();
        value["version"] = json!(11);
        *value.pointer_mut(pointer).unwrap() = json!(size);
        assert!(
            matches!(
                Project::from_json(&value.to_string(), None),
                Err(ProjectError::Invalid(_))
            ),
            "load accepted {size:?}"
        );
    }
}

#[test]
fn narrow_dimension_validation_preserves_existing_legacy_annotation_rules() {
    let mut annotation = Annotation::shape(ShapeKind::Rectangle, [255; 4]);
    annotation.size = [0.0, -5.0];
    let project = project(ClipSource::Annotation(Box::new(annotation)));
    assert!(!project.uses_audio_levels());
    assert_eq!(project.required_version(), 1);
    project.timeline.validate().unwrap();
    let json = project.to_json(None).unwrap();
    assert_eq!(Project::from_json(&json, None).unwrap(), project);
}
