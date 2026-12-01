//! Composition-camera persistence and legacy compatibility through the file format.

use ct_model::{Clip, ClipSource, Group, Project, Time, Timeline};
use serde_json::{Value, json};

fn base() -> Project {
    let mut project = Project::default();
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(3.0),
                ClipSource::Color([220, 50, 20, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project
}

fn channel() -> Value {
    json!({"view": {
        "value": {"center": [0.5, 0.5], "extent": 1.0},
        "keyframes": [
            {"time": 0, "value": {"center": [0.5, 0.5], "extent": 1.0}, "easing": "EaseInOut"},
            {"time": Time::from_seconds(1.5), "value": {"center": [0.3, 0.65], "extent": 0.4}, "easing": "Hold"},
            {"time": Time::from_seconds(30.0), "value": {"center": [0.8, 0.2], "extent": 0.2}, "easing": "Linear"}
        ]
    }})
}

fn load(value: &Value) -> Project {
    Project::from_json(&value.to_string(), None).unwrap()
}

fn save(project: &Project) -> Value {
    serde_json::from_str(&project.to_json(None).unwrap()).unwrap()
}

#[test]
fn untouched_legacy_project_keeps_exact_bytes_without_camera_metadata() {
    let golden = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/testdata/untouched_project.json"
    ))
    .replace("\r\n", "\n");
    let project = Project::from_json(&golden, None).unwrap();
    assert_eq!(project.required_version(), 1);
    assert_eq!(project.to_json(None).unwrap(), golden);
}

#[test]
fn camera_channel_roundtrips_without_extending_composition_content() {
    let mut value = save(&base());
    value["timeline"]["camera"] = channel();
    let project = load(&value);
    assert_eq!(project.timeline.end(), Time::from_seconds(3.0));
    assert_eq!(save(&project)["timeline"]["camera"], channel());
    assert_eq!(load(&save(&project)), project);
}

#[test]
fn camera_use_requires_format_ten() {
    let mut value = save(&base());
    value["timeline"]["camera"] = channel();
    let project = load(&value);
    assert_eq!(project.required_version(), 10);
    assert_eq!(save(&project)["version"], 10);
}

#[test]
fn track_exemption_is_deliberate_use_even_without_a_camera() {
    let mut value = save(&base());
    value["timeline"]["tracks"][0]["camera_exempt"] = json!(true);
    let project = load(&value);
    assert_eq!(
        save(&project)["timeline"]["tracks"][0]["camera_exempt"],
        true
    );
    assert_eq!(project.required_version(), 10);
    assert_eq!(load(&save(&project)), project);
}

#[test]
fn an_empty_caption_lane_preserves_explicit_camera_follow() {
    let mut value = save(&base());
    value["timeline"]["captions"] = json!({"cues": [], "camera_follow": true});
    let project = load(&value);
    assert!(
        !project.timeline.captions.is_empty(),
        "the explicit lane setting must be serialized"
    );
    assert_eq!(
        save(&project)["timeline"]["captions"]["camera_follow"],
        true
    );
    assert_eq!(project.required_version(), 10);
    assert_eq!(project.timeline.end(), Time::from_seconds(3.0));
}

#[test]
fn nested_camera_and_flags_are_each_found_recursively_for_schema_gating() {
    let mut project = base();
    for _ in 0..2 {
        let child = std::mem::replace(&mut project.timeline, Timeline::with_tracks(1));
        project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(3.0),
                    ClipSource::Group(Box::new(Group::new(child))),
                    Time::ZERO,
                    Some(Time::from_seconds(3.0)),
                ),
            )
            .unwrap();
    }
    let pointer =
        "/timeline/tracks/0/clips/0/source/Group/timeline/tracks/0/clips/0/source/Group/timeline";
    for feature in 0..3 {
        let mut value = save(&project);
        let timeline = value.pointer_mut(pointer).unwrap();
        match feature {
            0 => timeline["camera"] = channel(),
            1 => timeline["tracks"][0]["camera_exempt"] = json!(true),
            _ => timeline["captions"] = json!({"cues": [], "camera_follow": true}),
        }
        let project = load(&value);
        assert_eq!(project.required_version(), 10, "nested feature {feature}");
        assert_eq!(save(&project).pointer(pointer), value.pointer(pointer));
        assert_eq!(load(&save(&project)), project);
    }
}

#[test]
fn an_identity_camera_is_still_an_explicit_camera_setting() {
    let mut value = save(&base());
    let identity = json!({"view": {"value": {"center": [0.5, 0.5], "extent": 1.0}}});
    value["timeline"]["camera"] = identity.clone();
    let project = load(&value);
    assert_eq!(save(&project)["timeline"]["camera"], identity);
    assert_eq!(project.required_version(), 10);
}

#[test]
fn explicit_unused_camera_defaults_do_not_upgrade_or_write_old_projects() {
    let original = base().to_json(None).unwrap();
    let mut value: Value = serde_json::from_str(&original).unwrap();
    value["timeline"]["camera"] = Value::Null;
    for track in value["timeline"]["tracks"].as_array_mut().unwrap() {
        track["camera_exempt"] = json!(false);
    }
    value["timeline"]["captions"] = json!({"cues": [], "camera_follow": false});
    let project = load(&value);
    assert_eq!(project.required_version(), 1);
    assert_eq!(project.to_json(None).unwrap(), original);
}

#[test]
fn camera_views_and_keys_are_validated_before_loading() {
    let invalid = [
        json!({"value": {"center": [0.5, 0.5], "extent": 0.0}}),
        json!({"value": {"center": [0.5, 0.5], "extent": 0.049}}),
        json!({"value": {"center": [0.5, 0.5], "extent": 1.01}}),
        json!({"value": {"center": [0.09, 0.5], "extent": 0.2}}),
        json!({"value": {"center": [0.5, 0.91], "extent": 0.2}}),
        json!({"value": {"center": [0.5, 0.5], "extent": 0.5}, "keyframes": [
            {"time": -1, "value": {"center": [0.5, 0.5], "extent": 0.5}, "easing": "Linear"}
        ]}),
        json!({"value": {"center": [0.5, 0.5], "extent": 0.5}, "keyframes": [
            {"time": 0, "value": {"center": [0.5, 0.5], "extent": 0.5}, "easing": "Linear"},
            {"time": 0, "value": {"center": [0.6, 0.5], "extent": 0.5}, "easing": "Linear"}
        ]}),
        json!({"value": {"center": [0.5, 0.5], "extent": 0.5}, "keyframes": [
            {"time": 10, "value": {"center": [0.5, 0.5], "extent": 0.5}, "easing": "Linear"},
            {"time": 5, "value": {"center": [0.6, 0.5], "extent": 0.5}, "easing": "Linear"}
        ]}),
    ];
    for view in invalid {
        let mut value = save(&base());
        value["timeline"]["camera"] = json!({"view": view});
        assert!(
            Project::from_json(&value.to_string(), None).is_err(),
            "accepted {view}"
        );
    }
}
