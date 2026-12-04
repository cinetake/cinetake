//! Opt-in owning-camera state only; Engine/UI sampling is exercised separately.
use ct_model::effects::MotionBlur;
use ct_model::{Clip, ClipId, ClipSource, Editor, Group, MediaId, Project, Time};

fn clip_mut(project: &mut Project, id: ClipId) -> &mut Clip {
    let at = project.timeline.find(id).unwrap();
    &mut project.timeline.tracks[at.track].clips[at.index]
}
fn fixture(include_camera: bool, exposure: Time) -> (Project, ClipId) {
    let mut project = Project::default();
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([20, 40, 60, 255]),
        Time::ZERO,
        None,
    );
    clip.effects.motion_blur = Some(MotionBlur {
        exposure,
        include_camera,
        include_content: false,
    });
    let id = project.timeline.insert_clip(0, clip).unwrap();
    (project, id)
}
fn nested() -> Project {
    let (child, _) = fixture(true, Time::from_millis(20));
    let mut project = Project::default();
    let clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Group(Box::new(Group::new(child.timeline))),
        Time::ZERO,
        Some(Time::from_millis(2000)),
    );
    project.timeline.insert_clip(0, clip).unwrap();
    project.timeline.tracks[0].hidden = true;
    project.timeline.tracks[0].muted = true;
    project.timeline.tracks[0].locked = true;
    project
}

#[test]
fn camera_motion_default_false_preserves_literal_legacy_bytes_and_sample_policy() {
    const LEGACY: &str = r#"{"exposure":14112037}"#;
    let legacy: MotionBlur = serde_json::from_str(LEGACY).unwrap();
    assert!(!legacy.include_camera);
    assert_eq!(legacy.exposure, Time(14_112_037));
    assert_eq!(serde_json::to_string(&legacy).unwrap(), LEGACY);
    assert_eq!(
        serde_json::from_str::<MotionBlur>(r#"{"exposure":14112037,"include_camera":false}"#)
            .unwrap(),
        legacy
    );
    assert!(!MotionBlur::default().include_camera);
    assert_eq!(MotionBlur::default().exposure, Time::from_millis(20));
    assert_eq!(MotionBlur::SAMPLES, 9);
    assert_eq!(MotionBlur::MAX_EXPOSURE, Time::from_millis(1000));
    for exposure in [Time::ZERO, Time(14_112_037), MotionBlur::MAX_EXPOSURE] {
        let (project, _) = fixture(false, exposure);
        assert_eq!(project.required_version(), 17);
        let saved = project.to_json(None).unwrap();
        assert!(!saved.contains("include_camera"));
        assert_eq!(
            Project::from_json(&saved, None)
                .unwrap()
                .to_json(None)
                .unwrap(),
            saved
        );
    }
    let mut exposure = MotionBlur {
        exposure: Time(18),
        include_camera: false,
        include_content: false,
    };
    for (center, literal) in [
        (10, [10, 10, 10, 10, 10, 12, 14, 16, 18]),
        (20, [12, 14, 16, 18, 20, 22, 24, 26, 28]),
        (39, [31, 33, 35, 37, 39, 39, 39, 39, 39]),
    ] {
        let ordinary = exposure
            .sample_times(Time(center), Time(10), Time(30))
            .unwrap();
        assert_eq!(ordinary.map(Time::ticks), literal);
        exposure.include_camera = true;
        assert_eq!(
            exposure.sample_times(Time(center), Time(10), Time(30)),
            Some(ordinary),
            "opt-in state does not change the midpoint/active-span policy"
        );
        exposure.include_camera = false;
    }
    for invalid in [
        r#"{"include_camera":1}"#,
        r#"{"include_camera":"true"}"#,
        r#"{"include_camera":null}"#,
    ] {
        assert!(serde_json::from_str::<MotionBlur>(invalid).is_err());
    }
    let untouched = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/testdata/untouched_project.json"
    ))
    .replace("\r\n", "\n");
    let project = Project::from_json(&untouched, None).unwrap();
    assert_eq!(project.required_version(), 1);
    assert_eq!(project.to_json(None).unwrap(), untouched);
}

#[test]
fn camera_motion_used_version38_clone_undo_and_nested_owners_persist_exactly() {
    let (original, id) = fixture(false, Time::from_millis(20));
    let old_bytes = original.to_json(None).unwrap();
    let mut editor = Editor::new(original.clone());
    editor
        .apply("Include owning camera", |project| {
            clip_mut(project, id)
                .effects
                .motion_blur
                .as_mut()
                .unwrap()
                .include_camera = true;
            Ok::<_, ct_model::EditError>(())
        })
        .unwrap();
    let mut expected = original.clone();
    clip_mut(&mut expected, id)
        .effects
        .motion_blur
        .as_mut()
        .unwrap()
        .include_camera = true;
    assert_eq!(editor.project(), &expected);
    assert_eq!(editor.project().required_version(), 38);
    let saved = editor.project().to_json(None).unwrap();
    let value: serde_json::Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(value["version"], 38);
    assert!(saved.contains("\"include_camera\": true"));
    let restored = Project::from_json(&saved, None).unwrap();
    assert_eq!(restored.timeline, expected.timeline);
    assert_eq!(restored.settings, expected.settings);
    assert_eq!(restored.to_json(None).unwrap(), saved);
    let revision = editor.revision();
    let undo = editor.undo_id();
    editor
        .apply("Equal opt-in", |project| {
            clip_mut(project, id)
                .effects
                .motion_blur
                .as_mut()
                .unwrap()
                .include_camera = true;
            Ok::<_, ct_model::EditError>(())
        })
        .unwrap();
    assert_eq!((editor.revision(), editor.undo_id()), (revision, undo));
    assert!(editor.undo());
    assert_eq!(editor.project(), &original);
    assert_eq!(editor.project().to_json(None).unwrap(), old_bytes);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.project(), &expected);
    for exposure in [Time::ZERO, MotionBlur::MAX_EXPOSURE] {
        let (project, _) = fixture(true, exposure);
        assert_eq!(
            project.required_version(),
            38,
            "used opt-in state requires38 even with zero exposure"
        );
        assert_eq!(project.clone(), project);
        assert_eq!(
            Project::from_json(&project.to_json(None).unwrap(), None)
                .unwrap()
                .required_version(),
            38
        );
    }
    let nested = nested();
    assert_eq!(
        nested.required_version(),
        38,
        "hidden/locked nested ownership cannot hide used state"
    );
    let nested_bytes = nested.to_json(None).unwrap();
    let restored = Project::from_json(&nested_bytes, None).unwrap();
    assert_eq!(restored.timeline, nested.timeline);
    assert_eq!(restored.to_json(None).unwrap(), nested_bytes);
    let mut wrapper = Project::default();
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Group(Box::new(Group::new(fixture(false, Time::ZERO).0.timeline))),
        Time::ZERO,
        Some(Time::from_millis(2000)),
    );
    clip.effects.motion_blur = Some(MotionBlur {
        exposure: Time::ZERO,
        include_camera: true,
        include_content: false,
    });
    wrapper.timeline.insert_clip(0, clip).unwrap();
    assert_eq!(
        wrapper.required_version(),
        38,
        "an eligible Group wrapper may itself opt in"
    );
    assert_eq!(
        Project::from_json(&wrapper.to_json(None).unwrap(), None)
            .unwrap()
            .required_version(),
        38
    );
}

#[test]
fn camera_motion_old_declarations_and_existing_exposure_source_guards_refuse() {
    for project in [fixture(true, Time::ZERO).0, nested()] {
        let mut value = serde_json::to_value(&project).unwrap();
        for version in [1, 16, 17, 18, 37] {
            value["version"] = serde_json::json!(version);
            let error = Project::from_json(&value.to_string(), None).unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("camera-inclusive motion blur requires format 38")
            );
        }
    }
    let (legacy, id) = fixture(false, Time(14_112_037));
    let old_bytes = legacy.to_json(None).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&old_bytes).unwrap();
    value["timeline"]["tracks"][0]["clips"][0]["effects"]["motion_blur"]["include_camera"] =
        serde_json::json!(false);
    let parsed = Project::from_json(&value.to_string(), None).unwrap();
    assert_eq!(parsed.required_version(), 17);
    assert_eq!(parsed.to_json(None).unwrap(), old_bytes);
    for exposure in [
        Time(-1),
        Time(MotionBlur::MAX_EXPOSURE.ticks() + 1),
        Time(i64::MAX),
    ] {
        let (project, _) = fixture(true, exposure);
        assert!(project.to_json(None).is_err());
        assert!(project.timeline.validate().is_err());
        assert!(Project::from_json(&serde_json::to_string(&project).unwrap(), None).is_err());
    }
    let mut unsupported = legacy;
    let clip = clip_mut(&mut unsupported, id);
    clip.effects.motion_blur.as_mut().unwrap().include_camera = true;
    clip.source = ClipSource::Media {
        media: MediaId(0),
        video_stream: None,
        audio_stream: Some(3),
    };
    assert!(
        unsupported
            .timeline
            .validate()
            .unwrap_err()
            .contains("transform motion blur is unsupported")
    );
    assert!(unsupported.to_json(None).is_err());
}
