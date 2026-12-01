use ct_model::{Clip, ClipSource, Project, Time};
use serde_json::{Value, json};

fn legacy_v9() -> String {
    // The existing golden file's bytes, with a link saved in the version-9 shape.
    // This deliberately does not generate the expected representation with new code.
    include_str!("../src/testdata/untouched_project.json")
        .replace("\r\n", "\n")
        .replace("\"version\": 1,", "\"version\": 9,")
        .replace(
            "\"name\": \"Intro\",",
            "\"link\": 11,\n            \"name\": \"Intro\",",
        )
}

#[test]
fn version_nine_fixture_keeps_its_bytes_and_link_semantics() {
    let golden = legacy_v9();
    let loaded = Project::from_json(&golden, None).unwrap();
    assert_eq!(loaded.required_version(), 9);
    assert!(
        loaded
            .timeline
            .clips_recursive()
            .iter()
            .all(|clip| clip.sync_group.is_none())
    );
    assert_eq!(loaded.to_json(None).unwrap(), golden);
}

fn base() -> Project {
    let mut project = Project::default();
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(3.0),
                ClipSource::Color([255; 4]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project
}

fn check_new_feature(change: impl Fn(&mut Value)) {
    let base = base();
    let mut value = serde_json::to_value(&base).unwrap();
    change(&mut value["timeline"]["tracks"][0]["clips"][0]);
    let mut project: Project = serde_json::from_value(value).unwrap();
    assert_eq!(project.required_version(), 10);
    let json = project.to_json(None).unwrap();
    assert_eq!(Project::from_json(&json, None).unwrap(), project);
    let id = project.timeline.tracks[0].clips[0].id;
    project.timeline.group_clips(&[id]).unwrap();
    assert_eq!(
        project.required_version(),
        10,
        "nested use also requires format 10"
    );
    let json = project.to_json(None).unwrap();
    assert_eq!(Project::from_json(&json, None).unwrap(), project);
    assert_eq!(base.required_version(), 1);
}

#[test]
fn animated_crop_requires_ten_even_inside_groups() {
    check_new_feature(|clip| {
        clip["transform"]["crop"] = json!({
            "value": [0.0, 0.0, 0.0, 0.0],
            "keyframes": [{"time": 0, "value": [0.1, 0.0, 0.0, 0.0], "easing": "Linear"}]
        })
    });
}

#[test]
fn extended_transitions_and_explicit_easing_require_ten() {
    for kind in [
        json!("Iris"),
        json!("Blur"),
        json!({"Cube": "Left"}),
        json!({"PageFlip": "Down"}),
    ] {
        check_new_feature(|clip| {
            clip["transitions"] = json!({
                "start": {"kind": kind, "duration": Time::from_seconds(1.0)}
            })
        });
    }
    check_new_feature(|clip| {
        clip["transitions"] = json!({
            "start": {"kind": "Fade", "duration": Time::from_seconds(1.0), "easing": "Linear"}
        })
    });
}

#[test]
fn target_clicks_and_optional_sound_require_ten() {
    check_new_feature(|clip| clip["cursor"] = json!({"click_sound": {"volume": 0.5}}));
    check_new_feature(|clip| {
        clip["cursor"] = json!({"clicks": {
            "left": [255,255,255,230], "right": [255,120,60,230],
            "radius": 34.0, "duration": 0.45, "style": "Target"
        }})
    });
}
