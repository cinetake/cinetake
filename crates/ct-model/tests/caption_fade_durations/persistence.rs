use super::*;
use ct_model::Project;

#[test]
fn custom_durations_keep_the_existing_curve_shape_and_used_only_version() {
    let fade = CaptionFade::with_durations(Time(101), Time(37), Time(19)).unwrap();
    assert_eq!(
        serde_json::to_value(&fade).unwrap(),
        serde_json::json!({
            "opacity": { "value": 1.0, "keyframes": [
                { "time": 0, "value": 0.0, "easing": "Linear" },
                { "time": 37, "value": 1.0, "easing": "Linear" },
                { "time": 82, "value": 1.0, "easing": "Linear" },
                { "time": 101, "value": 0.0, "easing": "Linear" }
            ] }
        })
    );
    let mut project = Project::default();
    project
        .timeline
        .captions
        .add(Time(10), Time(111), "Caption".into());
    let plain = project.to_json(None).unwrap();
    project.timeline.captions.cues[0].fade = Some(fade);
    assert_eq!(project.required_version(), 13);
    let json = project.to_json(None).unwrap();
    let reloaded = Project::from_json(&json, None).unwrap();
    assert_eq!(reloaded, project);
    assert_eq!(
        reloaded.timeline.captions.cues[0]
            .fade
            .as_ref()
            .unwrap()
            .durations(Time(101)),
        Some((Time(37), Time(19)))
    );
    project.timeline.captions.cues[0].fade = None;
    assert_eq!(project.to_json(None).unwrap(), plain);
}
