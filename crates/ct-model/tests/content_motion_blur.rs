//! Opt-in content sampling state only; Engine/UI sampling is exercised separately.
use ct_model::effects::MotionBlur;
use ct_model::{Clip, ClipSource, Group, Project, Time};

fn project(blur: MotionBlur, nested: bool) -> Project {
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([20, 40, 60, 255]),
        Time::ZERO,
        None,
    );
    clip.effects.motion_blur = Some(blur);
    let mut project = Project::default();
    if nested {
        let mut inner = Project::default();
        inner.timeline.insert_clip(0, clip).unwrap();
        let group = Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Group(Box::new(Group::new(inner.timeline))),
            Time::ZERO,
            Some(Time::from_millis(2000)),
        );
        project.timeline.insert_clip(0, group).unwrap();
    } else {
        project.timeline.insert_clip(0, clip).unwrap();
    }
    project
}

fn content(exposure: Time) -> MotionBlur {
    MotionBlur {
        exposure,
        include_camera: false,
        include_content: true,
    }
}

#[test]
fn content_default_false_keeps_literal_legacy_bytes_and_versions() {
    const LEGACY: &str = r#"{"exposure":14112037,"include_camera":true}"#;
    let legacy: MotionBlur = serde_json::from_str(LEGACY).unwrap();
    assert!(!legacy.include_content);
    assert_eq!(serde_json::to_string(&legacy).unwrap(), LEGACY);
    assert!(!MotionBlur::default().include_content);
    let transform = project(MotionBlur::default(), false);
    assert_eq!(transform.required_version(), 17);
    assert!(!transform.to_json(None).unwrap().contains("include_content"));
    let camera = project(legacy, false);
    assert_eq!(camera.required_version(), 38);
}

#[test]
fn content_option_requires_and_round_trips_format_51_also_when_nested() {
    for nested in [false, true] {
        for exposure in [Time::ZERO, Time::from_millis(20), MotionBlur::MAX_EXPOSURE] {
            let original = project(content(exposure), nested);
            assert!(original.uses_content_motion_blur());
            assert_eq!(original.required_version(), 51);
            let json = original.to_json(None).unwrap();
            let value: serde_json::Value = serde_json::from_str(&json).unwrap();
            assert_eq!(value["version"], 51);
            assert!(json.contains("\"include_content\": true"));
            let reopened = Project::from_json(&json, None).unwrap();
            assert_eq!(reopened, original);

            // An older version cannot claim the option: refuse instead of rendering a
            // different (center-only) picture after an older editor dropped it.
            let downgraded = json.replace("\"version\": 51", "\"version\": 50");
            assert_ne!(downgraded, json);
            let error = Project::from_json(&downgraded, None).unwrap_err();
            assert!(error.to_string().contains("format 51"), "{error}");
        }
    }
}
