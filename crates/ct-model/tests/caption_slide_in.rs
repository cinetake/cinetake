use ct_model::{
    Clip, ClipSource, Group, Project, ProjectError, Time,
    captions::{Caption, CaptionSlideIn},
};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

#[test]
fn caption_slide_in_preserves_phase_through_split_retime_and_save() {
    let legacy = r#"{"id":7,"start":0,"end":705600000,"text":"Old"}"#;
    let cue: Caption = serde_json::from_str(legacy).unwrap();
    assert_eq!(serde_json::to_string(&cue).unwrap(), legacy);

    let mut project = Project::default();
    let id = project
        .timeline
        .captions
        .add(ms(100), ms(1100), "Whole cue".into());
    let default_bytes = project.to_json(None).unwrap();
    assert_eq!(project.required_version(), 3);
    project.timeline.captions.cue_mut(id).unwrap().slide_in =
        Some(CaptionSlideIn::preset(ms(1000)));
    assert_eq!(project.required_version(), 43);
    let mut unchanged = project.clone();
    unchanged.timeline.captions.cue_mut(id).unwrap().slide_in = None;
    assert_eq!(unchanged.to_json(None).unwrap(), default_bytes);

    let track = &mut project.timeline.captions;
    track.split_at(ms(225));
    let tail = &track.cues[1];
    assert_eq!(tail.start, ms(225));
    assert_eq!(tail.slide_in.as_ref().unwrap().progress_at(Time::ZERO), 0.5);
    track.map_times(|t| Time(t.ticks() * 2));
    let tail = &track.cues[1];
    assert_eq!(tail.start, ms(450));
    assert_eq!(tail.slide_in.as_ref().unwrap().progress_at(ms(125)), 0.75);

    let mut nested = Project::default();
    nested
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(2200),
                ClipSource::Group(Box::new(Group::new(project.timeline))),
                Time::ZERO,
                Some(ms(2200)),
            ),
        )
        .unwrap();
    assert_eq!(nested.required_version(), 43);
    let json = nested.to_json(None).unwrap();
    assert_eq!(Project::from_json(&json, None).unwrap(), nested);
    let mut old_schema: serde_json::Value = serde_json::from_str(&json).unwrap();
    old_schema["version"] = 42.into();
    assert!(matches!(
        Project::from_json(&old_schema.to_string(), None),
        Err(ProjectError::Invalid(message)) if message.contains("caption slide in requires format 43")
    ));
}
