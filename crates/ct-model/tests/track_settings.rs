use ct_model::{Annotation, Clip, ClipSource, Project, Time, Track, TrackId};

#[test]
fn track_height_is_optional_bounded_and_only_upgrades_projects_when_used() {
    let mut project = Project::default();
    let original = project.to_json(None).unwrap();
    assert_eq!(project.required_version(), 1);
    assert!(!original.contains("\"height\""));
    let track = &mut project.timeline.tracks[0];
    track.name = Some("Narration / Голос".into());
    track.set_display_height(120);
    assert_eq!(track.display_height(), 120.0);
    assert_eq!(project.required_version(), 8);
    let json = project.to_json(None).unwrap();
    let restored = Project::from_json(&json, None).unwrap();
    assert_eq!(restored.timeline, project.timeline);
    let track = &mut project.timeline.tracks[0];
    track.set_display_height(0);
    assert_eq!(track.display_height(), Track::DEFAULT_HEIGHT as f32);
    assert!(track.height.is_none());
    assert_eq!(project.required_version(), 1);
    track_height_maximum_is_bounded();
}

fn track_height_maximum_is_bounded() {
    let mut track = Track::new(TrackId(1));
    track.set_display_height(u16::MAX);
    assert_eq!(track.display_height(), Track::MAX_HEIGHT as f32);
    // Older or hand-edited documents cannot allocate an unbounded timeline row.
    track.height = Some(u16::MAX);
    assert_eq!(track.display_height(), Track::MAX_HEIGHT as f32);
}

#[test]
fn nested_track_height_is_preserved_by_grouping_and_version_detection() {
    let mut project = Project::default();
    project.timeline.tracks[0].set_display_height(96);
    let id = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Annotation(Box::new(Annotation::text("Nested"))),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let group_id = project.timeline.group_clips(&[id]).unwrap();
    for track in &mut project.timeline.tracks {
        track.set_display_height(Track::DEFAULT_HEIGHT);
    }
    assert!(project.timeline.has_track_heights());
    assert_eq!(project.required_version(), 8);
    let ClipSource::Group(group) = &project.timeline.clip(group_id).unwrap().source else {
        panic!("group fixture");
    };
    assert_eq!(group.timeline.tracks[0].display_height(), 96.0);
}
